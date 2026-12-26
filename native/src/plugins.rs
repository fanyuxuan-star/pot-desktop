use crate::win;
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

pub type Res<T> = Result<T, String>;
pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Plugin {
    pub name: String,
    pub kind: String,
    pub driver: String,
    pub url: String,
    pub model: String,
    pub key_env: String,
    pub direct: bool,
    pub stream: bool,
    pub prompt: String,
    pub entry: String,
    #[serde(skip)]
    pub dir: PathBuf,
}

impl Plugin {
    pub fn check(&self) -> Res<()> {
        if self.name.trim().is_empty() {
            return Err("缺少名称".into());
        }
        match (self.kind.as_str(), self.driver.as_str()) {
            ("translate", "openai") => {
                let url = reqwest::Url::parse(&self.url).map_err(err)?;
                if !matches!(url.scheme(), "http" | "https")
                    || url.host().is_none()
                    || self.model.trim().is_empty()
                {
                    return Err("请填写 HTTP 地址和模型名称".into());
                }
            }
            ("translate" | "ocr" | "tts", "process") => {
                let entry = Path::new(&self.entry);
                if entry.file_name() != Some(entry.as_os_str())
                    || !self.entry.ends_with(".exe")
                    || !self.dir.join(entry).is_file()
                {
                    return Err("插件需要同目录的 .exe 文件".into());
                }
            }
            _ => return Err("不支持的插件类型或驱动".into()),
        }
        Ok(())
    }
    pub fn profile() -> Self {
        Self {
            name: "内网模型".into(),
            kind: "translate".into(),
            driver: "openai".into(),
            url: "http://127.0.0.1:11434/v1".into(),
            model: String::new(),
            direct: true,
            stream: true,
            ..Default::default()
        }
    }
    pub fn route(&self) -> &str {
        match self.driver.as_str() {
            "windows" | "windows-en" => "Windows 本机",
            "process" => "独立进程",
            _ if self.direct => "网络 · 直连",
            _ => "网络 · 系统代理设置",
        }
    }
}
pub fn discover(root: &Path) -> (Vec<Plugin>, Vec<String>) {
    let mut list = vec![];
    for (kind, name, driver) in [
        ("translate", "Google 翻译", "google"),
        ("ocr", "Windows OCR", "windows"),
        ("ocr", "Windows OCR · 英文优先", "windows-en"),
        ("tts", "Windows 语音", "windows"),
        ("tts", "小米 MiMo TTS", "mimo"),
    ] {
        list.push(Plugin {
            kind: kind.into(),
            name: name.into(),
            driver: driver.into(),
            ..Default::default()
        });
    }
    let mut warnings = vec![];
    let mut dirs: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for dir in dirs {
        let path = dir.join("plugin.json");
        if !path.is_file() {
            continue;
        }
        let parse = || -> Res<Plugin> {
            let raw = fs::read_to_string(&path).map_err(err)?;
            let mut p: Plugin =
                serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(err)?;
            p.dir = dir.clone();
            p.check()?;
            if list.iter().any(|x| x.name == p.name && x.kind == p.kind) {
                return Err("同类插件重名".into());
            }
            Ok(p)
        };
        match parse() {
            Ok(p) => list.push(p),
            Err(e) => warnings.push(format!("{}: {e}", path.display())),
        }
    }
    (list, warnings)
}

pub(crate) fn client(direct: bool) -> Res<&'static Client> {
    static DIRECT: OnceLock<Res<Client>> = OnceLock::new();
    static SYSTEM: OnceLock<Res<Client>> = OnceLock::new();
    let cell = if direct { &DIRECT } else { &SYSTEM };
    cell.get_or_init(|| {
        let b = Client::builder()
            .connect_timeout(Duration::from_secs(7))
            .timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::none());
        if direct { b.no_proxy() } else { b }.build().map_err(err)
    })
    .as_ref()
    .map_err(Clone::clone)
}
pub(crate) fn http(resp: reqwest::Result<Response>) -> Res<Response> {
    let r = resp.map_err(|e| format!("网络连接失败：{}", e.without_url()))?;
    if !r.status().is_success() {
        return Err(format!("服务返回 {}，请检查地址、密钥和模型。", r.status()));
    }
    Ok(r)
}
fn decode_stream(reader: impl BufRead, mut delta: impl FnMut(&str)) -> Res<String> {
    let mut text = String::new();
    for line in reader.lines() {
        let line = line.map_err(err)?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        if data.is_empty() {
            continue;
        }
        let row: Value = serde_json::from_str(data).map_err(err)?;
        if row.get("error").is_some() {
            return Err("模型返回流式错误".into());
        }
        if let Some(s) = row
            .pointer("/choices/0/delta/content")
            .and_then(Value::as_str)
        {
            text.push_str(s);
            delta(s);
        }
    }
    nonempty(text)
}
fn nonempty(s: String) -> Res<String> {
    if s.trim().is_empty() {
        Err("未获取到文字，请检查插件或换一张图片。".into())
    } else {
        Ok(s)
    }
}
pub fn run(p: &Plugin, input: &str, target: &str, delta: impl FnMut(&str)) -> Res<String> {
    match p.driver.as_str() {
        "google" => {
            let r = http(
                client(false)?
                    .get("https://translate.googleapis.com/translate_a/single")
                    .query(&[
                        ("client", "gtx"),
                        ("sl", "auto"),
                        ("tl", target),
                        ("dt", "t"),
                        ("q", input),
                    ])
                    .send(),
            )?;
            let value: Value = r.json().map_err(|e| err(e.without_url()))?;
            nonempty(
                value[0]
                    .as_array()
                    .ok_or("翻译结果格式错误")?
                    .iter()
                    .filter_map(|x| x[0].as_str())
                    .collect(),
            )
        }
        "openai" => {
            let base = p.url.trim_end_matches('/');
            let url = if base.ends_with("/chat/completions") {
                base.to_string()
            } else {
                format!("{base}/chat/completions")
            };
            let prompt = if p.prompt.trim().is_empty() {
                format!("Translate the user's text into {target}. Return only the translation. Preserve formatting.")
            } else {
                p.prompt.replace("{{target}}", target)
            };
            let mut req = client(p.direct)?
                .post(url)
                .json(&json!({"model":p.model,"stream":p.stream,
              "messages":[{"role":"system","content":prompt},{"role":"user","content":input}]}));
            if !p.key_env.is_empty() {
                let key = std::env::var(&p.key_env)
                    .map_err(|_| format!("未设置环境变量 {}，设置后请重启。", p.key_env))?;
                req = req.bearer_auth(key);
            }
            let r = http(req.send())?;
            if p.stream
                && !r
                    .headers()
                    .get("content-type")
                    .and_then(|x| x.to_str().ok())
                    .unwrap_or("")
                    .contains("application/json")
            {
                decode_stream(BufReader::new(r), delta)
            } else {
                let result: Value = r.json().map_err(|e| err(e.without_url()))?;
                nonempty(
                    result
                        .pointer("/choices/0/message/content")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                )
            }
        }
        "windows" | "windows-en" if p.kind == "ocr" => {
            nonempty(win::ocr(input, p.driver == "windows-en")?)
        }
        "windows" => win::speak(input),
        "process" => process(p, input, target),
        _ => Err("未知插件类型".into()),
    }
}

fn process(p: &Plugin, input: &str, target: &str) -> Res<String> {
    p.check()?;
    let msg = json!({"version":1,"kind":p.kind,"input":input,"target":target});
    let mut cmd = Command::new(p.dir.join(&p.entry));
    cmd.current_dir(&p.dir);
    let (mut child, rx) = spawn(cmd, msg)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(format!("插件异常退出：{status}")),
            Ok(None) if start.elapsed() < Duration::from_secs(60) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("插件超时或进程异常".into());
            }
        }
    }
    rx.recv_timeout(Duration::from_secs(1)).map_err(err)?
}

pub type Reply = std::sync::mpsc::Receiver<Res<String>>;
pub fn spawn(mut cmd: Command, msg: Value) -> Res<(std::process::Child, Reply)> {
    let tts = msg["kind"] == "tts";
    let mut child = cmd
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let collect = || -> std::io::Result<String> {
            writeln!(stdin, "{msg}")?;
            drop(stdin);
            let mut s = String::new();
            stdout.take(2_000_000).read_to_string(&mut s)?;
            Ok(s)
        };
        let _ = tx.send(
            collect()
                .map_err(err)
                .and_then(|raw| decode_reply(&raw, tts)),
        );
    });
    Ok((child, rx))
}

fn decode_reply(raw: &str, tts: bool) -> Res<String> {
    let value: Value = serde_json::from_str(raw.trim()).map_err(err)?;
    if let Some(error) = value["error"].as_str() {
        return Err(error.into());
    }
    if tts && value["ok"] == true {
        return Ok("朗读完成".into());
    }
    nonempty(value["text"].as_str().unwrap_or_default().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires packaged Paddle plugin next to POT_TEST_IMAGE"]
    fn paddle_offline() {
        let image = PathBuf::from(std::env::var("POT_TEST_IMAGE").unwrap());
        let (list, _) = discover(&image.parent().unwrap().join("plugins"));
        let p = list.iter().find(|x| x.name == "Paddle · 英文离线").unwrap();
        let text = run(p, image.to_str().unwrap(), "en", |_| {}).unwrap();
        assert!(
            text.contains("Please review the attached document."),
            "{text}"
        );
    }
    #[test]
    #[ignore = "online test with fixed synthetic text"]
    fn live_translation() {
        let p = Plugin {
            driver: "google".into(),
            kind: "translate".into(),
            ..Default::default()
        };
        let text = run(&p, "Good morning", "zh-CN", |_| {}).unwrap();
        println!("Good morning => {text}");
        assert!(text.contains('早'));
    }
    #[test]
    #[ignore = "build --example probe first"]
    fn process_contract() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/release/examples");
        for (k, s, want) in [
            ("translate", "你好", "en:你好"),
            ("ocr", "test.png", "image accepted"),
            ("tts", "hello", "朗读完成"),
        ] {
            let p = Plugin {
                name: "fixture".into(),
                kind: k.into(),
                driver: "process".into(),
                entry: "probe.exe".into(),
                dir: dir.clone(),
                ..Default::default()
            };
            assert_eq!(run(&p, s, "en", |_| {}).unwrap(), want);
            if k == "ocr" {
                assert_eq!(run(&p, "bad", "en", |_| {}).unwrap_err(), "bad input");
            }
        }
    }
    #[test]
    fn load_profiles() {
        let dir = std::env::temp_dir().join(format!("pot-plugins-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for name in ["local", "external", "invalid"] {
            let path = dir.join(name);
            fs::create_dir(&path).unwrap();
            let p = Plugin {
                name: name.into(),
                model: if name == "invalid" {
                    String::new()
                } else {
                    "test".into()
                },
                direct: name == "local",
                ..Plugin::profile()
            };
            fs::write(path.join("plugin.json"), serde_json::to_vec(&p).unwrap()).unwrap();
        }
        let (list, warnings) = discover(&dir);
        assert_eq!(warnings.len(), 1);
        assert!(list.iter().any(|p| p.name == "local" && p.direct));
        assert!(list.iter().any(|p| p.name == "external" && !p.direct));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn stream() {
        let mut seen = String::new();
        let lines="data: {\"choices\":[{\"delta\":{\"content\":\"您\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"好\"}}]}\r\ndata: [DONE]\n";
        assert_eq!(
            decode_stream(lines.as_bytes(), |s| seen.push_str(s)).unwrap(),
            "您好"
        );
        assert_eq!(seen, "您好");
        assert!(decode_stream("data: [DONE]".as_bytes(), |_| {}).is_err());
    }
    #[test]
    fn rejects_parent_path() {
        let p = Plugin {
            kind: "ocr".into(),
            name: "a".into(),
            driver: "process".into(),
            entry: "../test.exe".into(),
            ..Default::default()
        };
        assert!(p.check().is_err());
    }
    #[test]
    fn loopback() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let p = Plugin {
            url: format!("http://{}/v1", listener.local_addr().unwrap()),
            model: "demo".into(),
            ..Plugin::profile()
        };
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut r = BufReader::new(&mut socket);
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            assert!(line.starts_with("POST /v1/chat/completions "));
            let mut n = 0;
            loop {
                line.clear();
                r.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length: ") {
                    n = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; n];
            r.read_exact(&mut body).unwrap();
            let v: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(v["messages"][1]["content"], "hello");
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {{\"choices\":[{{\"delta\":{{\"content\":\"你好\"}}}}]}}\n\ndata: [DONE]\n").unwrap();
        });
        assert_eq!(run(&p, "hello", "zh-CN", |_| {}).unwrap(), "你好");
        server.join().unwrap();
    }
}

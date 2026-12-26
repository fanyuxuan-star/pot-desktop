use crate::plugins::{client, err, http, Res};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read},
    ptr::null_mut,
};
use windows_sys::{
    core::w,
    Win32::{Media::Audio::*, Security::Credentials::*},
};

const API: &str = "https://api.xiaomimimo.com/v1/chat/completions";
const CREDENTIAL: *const u16 = w!("PotNative/MiMo");
const LIMIT: u64 = 48 * 1024 * 1024;
pub const MODELS: [&str; 3] = [
    "mimo-v2.5-tts",
    "mimo-v2.5-tts-voicedesign",
    "mimo-v2.5-tts-voiceclone",
];
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub model: usize,
    pub voice: String,
    pub style: String,
    pub sample: String,
}

pub fn save_key(key: &str) -> Res<()> {
    let mut bytes = key.trim().as_bytes().to_vec();
    if bytes.is_empty() || bytes.len() > 2048 {
        return Err("请填写有效的 MiMo API Key".into());
    }
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: CREDENTIAL.cast_mut(),
        UserName: w!("MiMo").cast_mut(),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    bytes.fill(0);
    if ok == 0 {
        return Err("无法保存到 Windows 凭据管理器".into());
    }
    Ok(())
}
fn key() -> Res<String> {
    let mut ptr = null_mut();
    unsafe {
        if CredReadW(CREDENTIAL, CRED_TYPE_GENERIC, 0, &mut ptr) != 0 {
            let c = &*ptr;
            let value = if !c.CredentialBlob.is_null() && c.CredentialBlobSize > 0 {
                String::from_utf8(
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
                        .to_vec(),
                )
                .ok()
            } else {
                None
            };
            CredFree(ptr.cast());
            if let Some(k) = value {
                return Ok(k);
            }
        }
    }
    std::env::var("MIMO_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| "请在「服务 → 小米 MiMo」保存 API Key，或设置 MIMO_API_KEY".into())
}

fn request(s: &Settings, text: &str) -> Res<Value> {
    let model = MODELS.get(s.model).ok_or("请选择 MiMo 模型")?;
    let mut messages = vec![];
    let mut style = s.style.trim();
    if s.model == 1 && style.is_empty() {
        style = "清晰自然、温和流畅，适合日常播报。";
    }
    if !style.is_empty() {
        messages.push(json!({"role":"user","content":style}));
    }
    messages.push(json!({"role":"assistant","content":text}));
    let audio = match s.model {
        0 => {
            json!({"format":"pcm16","voice":if s.voice.trim().is_empty(){"mimo_default"}else{s.voice.trim()}})
        }
        1 => json!({"format":"wav","optimize_text_preview":true}),
        _ => {
            let path = std::path::Path::new(s.sample.trim().trim_matches('"'));
            if !path.is_absolute() || !path.is_file() {
                return Err("请填写本机 WAV 或 MP3 样本的完整路径".into());
            }
            let mime = match path
                .extension()
                .and_then(|v| v.to_str())
                .unwrap_or_default()
                .to_lowercase()
                .as_str()
            {
                "mp3" => "mpeg",
                "wav" => "wav",
                _ => return Err("请选择 WAV 或 MP3".into()),
            };
            let mut data = vec![];
            std::fs::File::open(path)
                .map_err(err)?
                .take(10_485_761)
                .read_to_end(&mut data)
                .map_err(err)?;
            if data.is_empty() || data.len() > 10_485_760 {
                return Err("样本需非空且不超过 10 MB".into());
            }
            json!({"format":"wav","voice":format!("data:audio/{mime};base64,{}",STANDARD.encode(data))})
        }
    };
    let mut body = json!({"model":model,"messages":messages,"audio":audio});
    if s.model == 0 {
        body["stream"] = json!(true);
    }
    Ok(body)
}

fn parse_audio(reader: impl Read, stream: bool) -> Res<Vec<u8>> {
    let reader = BufReader::new(reader.take(LIMIT));
    let mut bytes = vec![];
    let mut append = |v: Value| -> Res<()> {
        if v.get("error").is_some_and(|e| !e.is_null()) {
            return Err("MiMo 合成失败，请核对模型与音色".into());
        }
        if let Some(data) = v
            .pointer("/choices/0/delta/audio/data")
            .or_else(|| v.pointer("/choices/0/message/audio/data"))
            .and_then(Value::as_str)
        {
            let payload = data.rsplit(',').next().unwrap_or("").trim();
            STANDARD
                .decode_vec(payload, &mut bytes)
                .map_err(|_| "MiMo 音频编码错误")?;
        }
        Ok(())
    };
    if stream {
        for line in reader.lines() {
            let line = line.map_err(err)?;
            if let Some(data) = line.trim().strip_prefix("data:").map(str::trim) {
                if data == "[DONE]" {
                    break;
                }
                if !data.is_empty() {
                    append(serde_json::from_str(data).map_err(err)?)?;
                }
            }
        }
    } else {
        append(serde_json::from_reader(reader).map_err(err)?)?;
    }
    if bytes.is_empty() {
        return Err("MiMo 未返回音频".into());
    }
    if !stream || bytes.starts_with(b"RIFF") {
        if bytes.len() < 44
            || !bytes.starts_with(b"RIFF")
            || &bytes[8..12] != b"WAVE"
            || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize + 8 != bytes.len()
        {
            return Err("MiMo WAV 格式不正确".into());
        }
        return Ok(bytes);
    }
    if bytes.len() % 2 != 0 {
        return Err("MiMo PCM 数据不完整".into());
    }
    let n = bytes.len() as u32;
    let mut wav = Vec::with_capacity(44 + bytes.len());
    wav.extend(b"RIFF");
    wav.extend((n + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(24000u32.to_le_bytes());
    wav.extend(48000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(n.to_le_bytes());
    wav.extend(bytes);
    Ok(wav)
}

fn synth(url: &str, key: &str, s: &Settings, text: &str) -> Res<Vec<u8>> {
    let body = request(s, text)?;
    let r = http(
        client(url != API)?
            .post(url)
            .bearer_auth(key)
            .json(&body)
            .send(),
    )?;
    let stream = s.model == 0
        && !r
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .contains("application/json");
    parse_audio(r, stream)
}
pub fn speak(s: Settings, text: &str) -> Res<String> {
    let bytes = synth(API, &key()?, &s, text)?;
    // The child owns this buffer until synchronous playback finishes or the child is stopped.
    if unsafe {
        PlaySoundW(
            bytes.as_ptr().cast(),
            null_mut(),
            SND_MEMORY | SND_SYNC | SND_NODEFAULT,
        )
    } == 0
    {
        return Err("MiMo 音频播放失败，请检查输出设备".into());
    }
    Ok("朗读完成".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_sse() {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        );
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut r = BufReader::new(&mut socket);
            let mut lines = String::new();
            while !lines.ends_with("\r\n\r\n") {
                assert_ne!(r.read_line(&mut lines).unwrap(), 0);
            }
            assert!(lines.starts_with("POST /v1/chat/completions "));
            let headers = lines.to_lowercase();
            assert!(headers.contains("authorization: bearer fixture"));
            let n = headers
                .lines()
                .find_map(|s| s.strip_prefix("content-length: "))
                .unwrap()
                .parse()
                .unwrap();
            let mut body = vec![0; n];
            r.read_exact(&mut body).unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["model"], "mimo-v2.5-tts");
            assert_eq!(body["messages"][0]["content"], "hello");
            assert_eq!(body["stream"], true);
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {{\"choices\":[{{\"delta\":{{\"audio\":{{\"data\":\"AAA=\"}}}}}}]}}\n\ndata: [DONE]\n").unwrap();
        });
        let result = synth(&url, "fixture", &Settings::default(), "hello").unwrap();
        assert_eq!(result.len(), 46);
        server.join().unwrap();
    }

    #[test]
    fn chat_and_audio() {
        let s = Settings {
            style: "slow".into(),
            ..Default::default()
        };
        let body = request(&s, "hello").unwrap();
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["audio"]["voice"], "mimo_default");
        let chunk = "data: {\"choices\":[{\"delta\":{\"audio\":{\"data\":\"AAA=\"}}}]}\n\n";
        let wav = parse_audio(format!("{chunk}{chunk}data: [DONE]\n").as_bytes(), true).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 48);
        let packet = json!({"choices":[{"message":{"audio":{"data":STANDARD.encode(&wav)}}}]});
        assert_eq!(
            parse_audio(packet.to_string().as_bytes(), false).unwrap(),
            wav
        );
        let design = request(
            &Settings {
                model: 1,
                ..Default::default()
            },
            "test",
        )
        .unwrap();
        assert_eq!(design["audio"]["format"], "wav");
        assert!(design.get("stream").is_none());
        assert!(request(
            &Settings {
                model: 2,
                ..Default::default()
            },
            "test"
        )
        .is_err());
        assert!(parse_audio(&b"data: [DONE]\n"[..], true).is_err());
    }
}

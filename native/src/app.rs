use crate::{
    plugins::{self, err, Plugin, Res},
    win::{self, Key},
};
use eframe::egui::{Context, ViewportCommand};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Instant,
};
pub const LANGS: [(&str, &str); 6] = [
    ("zh-CN", "简体中文"),
    ("en", "English"),
    ("ja", "日本语"),
    ("ko", "韩语"),
    ("de", "德语"),
    ("fr", "法语"),
];

#[derive(Serialize, Deserialize, Clone)]
pub struct Record {
    pub source: String,
    pub result: String,
    pub engine: String,
    pub target: String,
    pub time: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub selected: [String; 3],
    pub lang: usize,
    pub auto: bool,
    pub history: Vec<Record>,
    pub remember: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            selected: [
                "Google 翻译".into(),
                "Windows OCR".into(),
                "Windows 语音".into(),
            ],
            lang: 0,
            auto: false,
            history: vec![],
            remember: true,
        }
    }
}
pub const KINDS: [&str; 3] = ["translate", "ocr", "tts"];
enum Event {
    Part(u64, String),
    Done(u64, usize, String, String, Res<String>, u128),
}
pub struct App {
    pub ctx: Context,
    pub root: PathBuf,
    pub state: State,
    pub list: Vec<Plugin>,
    pub warnings: Vec<String>,
    pub input: String,
    pub output: String,
    pub status: String,
    pub failure: bool,
    pub working: Option<usize>,
    pub current: usize,
    pub focus: bool,
    pub pin: bool,
    pub draft: Option<Plugin>,
    pub confirm: bool,
    pub search: String,
    pub key_warning: String,
    pub result_caption: String,
    pub preview: Option<usize>,
    generation: u64,
    events: Receiver<Event>,
    tx: Sender<Event>,
    keys: Receiver<Key>,
}
impl App {
    pub fn new(ctx: Context, root: PathBuf) -> Self {
        let (tx, events) = mpsc::channel();
        let (key_tx, keys) = mpsc::channel();
        let mut state: State = fs::read(root.join("state.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        state.lang = state.lang.min(LANGS.len() - 1);
        let mut a = Self {
            ctx: ctx.clone(),
            root,
            state,
            list: vec![],
            warnings: vec![],
            input: String::new(),
            output: String::new(),
            status: "就绪".into(),
            failure: false,
            working: None,
            current: 0,
            focus: true,
            pin: false,
            draft: None,
            confirm: false,
            search: String::new(),
            key_warning: String::new(),
            result_caption: String::new(),
            preview: None,
            generation: 0,
            events,
            tx,
            keys,
        };
        a.reload();
        if std::env::args().any(|s| s == "--smoke") {
            a.state = State::default();
            a.state.remember = false;
            a.state.selected[0] = "离线词典 · 示例".into();
            a.input = "Please review the attached document.".into();
            a.preview = Some(0);
            a.translate();
        } else {
            win::hotkeys(ctx, key_tx);
        }
        a
    }
    pub fn save(&mut self) {
        let path = self.root.join("state.tmp");
        let save = || -> Res<()> {
            fs::write(&path, serde_json::to_vec(&self.state).map_err(err)?).map_err(err)?;
            fs::rename(path, self.root.join("state.json")).map_err(err)
        };
        if let Err(e) = save() {
            self.note(format!("保存失败：{e}"), true)
        }
    }
    pub fn reload(&mut self) {
        let root = self.root.join("plugins");
        if let Err(e) = fs::create_dir_all(&root) {
            self.note(err(e), true)
        }
        (self.list, self.warnings) = plugins::discover(&root);
    }
    pub fn save_plugin(&mut self, p: Plugin) -> Res<()> {
        p.check()?;
        if self.list.iter().any(|x| {
            x.name == p.name && x.kind == p.kind && (p.dir.as_os_str().is_empty() || p.dir != x.dir)
        }) {
            return Err("已有同名服务".into());
        }
        let path = if p.dir.as_os_str().is_empty() {
            self.root.join("plugins").join(format!(
                "model-{}",
                std::time::UNIX_EPOCH
                    .elapsed()
                    .unwrap_or_default()
                    .as_millis()
            ))
        } else {
            p.dir.clone()
        };
        fs::create_dir_all(&path).map_err(err)?;
        fs::write(
            path.join("plugin.tmp"),
            serde_json::to_vec_pretty(&p).map_err(err)?,
        )
        .map_err(err)?;
        fs::rename(path.join("plugin.tmp"), path.join("plugin.json")).map_err(err)?;
        self.state.selected[0] = p.name;
        self.reload();
        self.save();
        Ok(())
    }
    pub fn note(&mut self, s: impl Into<String>, fail: bool) {
        self.status = s.into();
        self.failure = fail
    }
    pub fn provider(&self, kind: usize) -> Option<&Plugin> {
        self.list
            .iter()
            .find(|p| p.kind == KINDS[kind] && p.name == self.state.selected[kind])
    }
    pub fn invalidate(&mut self) {
        self.generation += 1;
        self.working = None;
        self.output.clear();
        self.result_caption.clear();
        self.note("就绪", false);
    }
    pub fn launch(&mut self, kind: usize, input: String) {
        if kind != 1 && input.trim().is_empty() {
            self.note("请先输入文字", true);
            return;
        }
        let Some(p) = self.provider(kind).cloned() else {
            self.note("插件不存在，请在服务页重新选择", true);
            return;
        };
        if self.working.is_some() {
            self.note("任务正在运行，请先停止等待。", true);
            return;
        }
        self.generation += 1;
        let id = self.generation;
        if kind == 0 {
            self.output.clear();
            self.result_caption.clear()
        }
        self.working = Some(kind);
        self.note(["翻译中…", "正在识别图片…", "正在朗读…"][kind], false);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let target = LANGS[self.state.lang].0.to_string();
        thread::spawn(move || {
            let now = Instant::now();
            let mut temp = None;
            let mut invoke = || -> Res<String> {
                let arg = if kind == 1 && input.is_empty() {
                    temp = Some(win::clipboard_image()?);
                    temp.as_ref().unwrap().to_string_lossy().to_string()
                } else {
                    input.clone()
                };
                plugins::run(&p, &arg, &target, |s| {
                    let _ = tx.send(Event::Part(id, s.into()));
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                })
            };
            let result = invoke();
            if let Some(path) = temp {
                let _ = fs::remove_file(path);
            }
            let _ = tx.send(Event::Done(
                id,
                kind,
                input,
                p.name,
                result,
                now.elapsed().as_millis(),
            ));
            ctx.request_repaint();
        });
    }
    pub fn translate(&mut self) {
        self.launch(0, self.input.trim().to_string())
    }
    pub fn receive(&mut self) {
        while let Ok(key) = self.keys.try_recv() {
            if let Key::Warning(e) = key {
                self.key_warning = e;
                continue;
            }
            self.current = 0;
            self.ctx
                .send_viewport_cmd(ViewportCommand::Minimized(false));
            self.ctx.send_viewport_cmd(ViewportCommand::Focus);
            match key {
                Key::Input => self.focus = true,
                Key::Text(Ok(t)) => {
                    self.invalidate();
                    self.input = t;
                    if self.state.auto {
                        self.translate()
                    }
                }
                Key::Text(Err(e)) => self.note(e, true),
                Key::Image => self.launch(1, String::new()),
                _ => {}
            }
        }
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Part(id, s) if id == self.generation => self.output.push_str(&s),
                Event::Done(id, kind, input, name, r, ms) if id == self.generation => {
                    self.working = None;
                    match r {
                        Ok(text) => {
                            self.note(format!("{name}  ·  {ms} ms"), false);
                            if kind == 0 {
                                self.output = text;
                                let target = LANGS[self.state.lang].1.to_string();
                                self.result_caption = format!("{name}  ·  {target}");
                                if self.state.remember {
                                    self.state.history.insert(
                                        0,
                                        Record {
                                            source: input,
                                            result: self.output.clone(),
                                            engine: name,
                                            target,
                                            time: std::time::UNIX_EPOCH
                                                .elapsed()
                                                .unwrap_or_default()
                                                .as_secs(),
                                        },
                                    );
                                    self.state.history.truncate(100);
                                    self.save();
                                }
                            } else if kind == 1 {
                                self.input = text;
                                self.output.clear();
                                self.result_caption.clear();
                                self.current = 0;
                            }
                        }
                        Err(msg) => self.note(msg, true),
                    }
                }
                _ => {}
            }
        }
    }
}

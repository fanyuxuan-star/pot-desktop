use crate::{
    desktop::{self, Key, Shortcuts},
    plugins::{self, err, Plugin, Res},
    win,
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
    pub auto: bool, // legacy clipboard shortcut
    pub auto_selection: bool,
    pub auto_ocr: bool,
    pub mimo: crate::mimo::Settings,
    pub history: Vec<Record>,
    pub remember: bool,
    pub shortcuts: Shortcuts,
    pub theme: usize,
    pub font: usize,
    pub size: u32,
    pub tray_close: bool,
    pub compare: Vec<String>,
    pub compact: bool,
    pub enter: bool,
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
            auto_selection: true,
            auto_ocr: true,
            mimo: Default::default(),
            history: vec![],
            remember: true,
            shortcuts: Shortcuts::default(),
            theme: 0,
            font: 0,
            size: 18,
            tray_close: false,
            compare: vec![],
            compact: false,
            enter: false,
        }
    }
}
pub const KINDS: [&str; 3] = ["translate", "ocr", "tts"];
enum Event {
    Part(u64, String, String),
    Done(u64, usize, String, String, Res<String>, u128, bool),
}
#[derive(Default)]
pub struct Translation {
    pub name: String,
    pub text: String,
    pub error: String,
    pub elapsed: Option<u128>,
}
pub struct App {
    pub results: Vec<Translation>,
    pub comparing: bool,
    pub shortcuts: Shortcuts,
    pub control: Option<desktop::Control>,
    pub tray: bool,
    pub quitting: bool,
    pub autostart: bool,
    pub probing: bool,
    pub probe_phase: usize,
    pub monitor_report: String,
    pub ctx: Context,
    pub root: PathBuf,
    pub state: State,
    pub list: Vec<Plugin>,
    pub warnings: Vec<String>,
    pub input: String,
    pub output: String,
    pub status: String,
    pub failure: bool,
    pub speech: Option<crate::speech::Speech>,
    pub mimo_key: String,
    pub working: Option<usize>,
    pub current: usize,
    pub focus: bool,
    pub pin: bool,
    pub draft: Option<Plugin>,
    pub confirm: bool,
    pub search: String,
    pub recording: Option<crate::recorder::Recorder>,
    pub rebinding: bool,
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
        state.font = state.font.min(2);
        state.theme = state.theme.min(2);
        state.size = state.size.clamp(14, 28);
        crate::ui::theme(&ctx, state.theme, state.font);
        let probing = std::env::args().any(|s| s == "--monitor-test");
        let mut a = Self {
            probing,
            probe_phase: 0,
            monitor_report: String::new(),
            results: vec![],
            comparing: false,
            shortcuts: state.shortcuts.clone(),
            control: None,
            tray: false,
            quitting: false,
            autostart: desktop::autostart(),
            ctx: ctx.clone(),
            root,
            state,
            list: vec![],
            warnings: vec![],
            input: String::new(),
            output: String::new(),
            status: "就绪".into(),
            failure: false,
            speech: None,
            mimo_key: String::new(),
            working: None,
            current: 0,
            focus: true,
            pin: false,
            draft: None,
            confirm: false,
            search: String::new(),
            key_warning: String::new(),
            recording: None,
            rebinding: false,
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
            if std::env::args().any(|x| x == "--compare-test") {
                a.state.compare = vec!["Google 翻译".into()];
                a.comparing = true;
            }
            a.preview = Some(0);
            a.translate();
        } else {
            a.control = Some(desktop::start(ctx, key_tx, a.state.shortcuts.clone()));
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
        self.comparing = false;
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
    pub fn stop_speech(&mut self) {
        if self.speech.take().is_some() {
            self.note("已停止朗读", false);
        }
    }
    pub fn reading(&self, source: usize) -> bool {
        self.speech.as_ref().is_some_and(|s| s.source == source)
    }
    pub fn read(&mut self, source: usize, text: &str) {
        let same = self.reading(source);
        self.stop_speech();
        if same {
            return;
        }
        let Some(p) = self.provider(2) else {
            self.note("请选择语音插件", true);
            return;
        };
        match crate::speech::Speech::start(
            source,
            p,
            text,
            LANGS[self.state.lang].0,
            &self.state.mimo,
        ) {
            Ok(s) => {
                self.speech = Some(s);
                self.note("正在朗读…", false);
                self.ctx.request_repaint();
            }
            Err(e) => self.note(e, true),
        }
    }
    pub fn invalidate(&mut self) {
        self.stop_speech();
        self.generation += 1;
        self.working = None;
        self.output.clear();
        self.results.clear();
        self.result_caption.clear();
        self.note("就绪", false);
    }
    pub fn launch(&mut self, kind: usize, input: String) {
        self.launch_with_image(kind, input, None)
    }
    fn launch_with_image(
        &mut self,
        kind: usize,
        input: String,
        mut image: Option<crate::snipping::Image>,
    ) {
        self.stop_speech();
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
        let mut providers = vec![p];
        if kind == 0 {
            self.output.clear();
            self.result_caption.clear();
            self.results.clear();
            if self.comparing {
                for other in self
                    .list
                    .iter()
                    .filter(|p| {
                        p.kind == "translate"
                            && p.name != self.state.selected[0]
                            && self.state.compare.contains(&p.name)
                    })
                    .take(2)
                {
                    providers.push(other.clone())
                }
            }
            self.results = providers
                .iter()
                .map(|p| Translation {
                    name: p.name.clone(),
                    ..Default::default()
                })
                .collect();
        }
        self.working = Some(kind);
        self.note(["翻译中…", "正在识别图片…", "正在朗读…"][kind], false);
        for p in providers {
            let captured = image.is_some();
            let image = image.take();
            let input = input.clone();
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            let target = LANGS[self.state.lang].0.to_string();
            thread::spawn(move || {
                let now = Instant::now();
                let mut temp = None;
                let invoke = || -> Res<String> {
                    let arg = if kind == 1 && input.is_empty() {
                        temp = Some(match image {
                            Some(data) => win::save_image(data)?,
                            None => win::clipboard_image()?,
                        });
                        temp.as_ref().unwrap().to_string_lossy().to_string()
                    } else {
                        input.clone()
                    };
                    plugins::run(&p, &arg, &target, |s| {
                        let _ = tx.send(Event::Part(id, p.name.clone(), s.into()));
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
                    captured,
                ));
                ctx.request_repaint();
            });
        }
    }
    pub fn translate(&mut self) {
        self.launch(0, self.input.trim().to_string())
    }
    pub fn record(&mut self, slot: Option<usize>) {
        if let Some(c) = &self.control {
            c.recording(slot.is_some());
        }
        self.recording = slot.map(crate::recorder::Recorder::new);
    }
    pub fn shortcut_failure(&mut self, e: String) {
        self.record(None);
        self.rebinding = false;
        self.shortcuts = self.state.shortcuts.clone();
        self.key_warning = e.clone();
        self.note(e, true);
    }
    pub fn apply_keys(&mut self) {
        self.record(None);
        if self.rebinding {
            return;
        }
        if let Some(c) = &self.control {
            match c.apply(self.shortcuts.clone()) {
                Ok(()) => {
                    self.rebinding = true;
                    self.note("正在注册快捷键…", false)
                }
                Err(e) => self.shortcut_failure(e),
            }
        }
    }
    pub fn receive(&mut self) {
        if let Some(s) = &mut self.speech {
            if let Some(result) = s.poll() {
                self.speech = None;
                match result {
                    Ok(msg) => self.note(msg, false),
                    Err(e) => self.note(e, true),
                }
            } else {
                self.ctx
                    .request_repaint_after(std::time::Duration::from_millis(60));
            }
        }
        while let Ok(key) = self.keys.try_recv() {
            match key {
                Key::Captured(name) => {
                    if let Some(r) = &mut self.recording {
                        r.registered(name)
                    }
                    continue;
                }
                Key::Warning(e) => {
                    self.shortcut_failure(e);
                    continue;
                }
                Key::Tray(on) => {
                    self.tray = on;
                    if on && std::env::args().any(|s| s == "--background") {
                        desktop::hide()
                    }
                    continue;
                }
                Key::Applied(cfg) => {
                    self.rebinding = false;
                    self.shortcuts = cfg.clone();
                    self.state.shortcuts = cfg;
                    self.key_warning.clear();
                    self.note("快捷键与唤窗设置已生效", false);
                    self.save();
                    continue;
                }
                Key::Quit => {
                    self.quitting = true;
                    self.ctx.send_viewport_cmd(ViewportCommand::Close);
                    continue;
                }
                _ => {}
            }
            self.record(None);
            self.current = 0;
            self.ctx
                .send_viewport_cmd(ViewportCommand::Minimized(false));
            self.ctx.send_viewport_cmd(ViewportCommand::Focus);
            self.stop_speech();
            let auto = if matches!(&key, Key::Selection(_)) {
                self.state.auto_selection
            } else {
                self.state.auto
            };
            match key {
                Key::Input => self.focus = true,
                Key::Selection(Ok(t)) | Key::Text(Ok(t)) => {
                    self.invalidate();
                    self.input = t;
                    self.comparing = false;
                    if auto {
                        self.translate()
                    }
                }
                Key::Selection(Err(e)) | Key::Text(Err(e)) => self.note(e, true),
                Key::Image(Ok(image)) => {
                    self.invalidate();
                    self.launch_with_image(1, String::new(), Some(image));
                }
                Key::Image(Err(e)) => self.note(e, true),
                _ => {}
            }
        }
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Part(id, name, s) if id == self.generation => {
                    if let Some(row) = self.results.iter_mut().find(|row| row.name == name) {
                        row.text.push_str(&s);
                    }
                }
                Event::Done(id, kind, input, name, r, ms, captured) if id == self.generation => {
                    if kind == 0 {
                        if let Some(row) = self.results.iter_mut().find(|row| row.name == name) {
                            row.elapsed = Some(ms);
                            match &r {
                                Ok(s) => row.text = s.clone(),
                                Err(e) => row.error = e.clone(),
                            }
                        }
                    }
                    let pending = kind == 0 && self.results.iter().any(|row| row.elapsed.is_none());
                    if !pending {
                        self.working = None;
                    }
                    match r {
                        Ok(text) => {
                            self.note(format!("{name}  ·  {ms} ms"), false);
                            if kind == 0 {
                                let target = LANGS[self.state.lang].1.to_string();
                                self.result_caption = format!("{name}  ·  {target}");
                                if self.state.remember {
                                    self.state.history.insert(
                                        0,
                                        Record {
                                            source: input,
                                            result: text,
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
                                self.results.clear();
                                self.comparing = false;
                                self.output.clear();
                                self.result_caption.clear();
                                self.current = 0;
                                if captured && self.state.auto_ocr && !self.input.trim().is_empty()
                                {
                                    self.translate();
                                }
                            }
                        }
                        Err(msg) => self.note(msg, true),
                    }
                    if kind == 0 && self.results.len() > 1 {
                        let n = self.results.iter().filter(|r| r.elapsed.is_some()).count();
                        let err = self.results.iter().filter(|r| !r.error.is_empty()).count();
                        self.note(
                            format!("对比完成 {n}/{}  ·  {err} 项失败", self.results.len()),
                            err != 0,
                        );
                    }
                }
                _ => {}
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "brief selection window on a synthetic image and local Windows OCR"]
    fn fixture_drag_to_ocr() {
        let image = crate::snipping::tests::fixture_drag();
        let dir = std::env::temp_dir().join(format!("pot-snip-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut app = App::new(Context::default(), dir.clone());
        let (tx, rx) = mpsc::channel();
        app.keys = rx;
        app.state.auto_ocr = false;
        app.current = 3;
        app.working = Some(0);
        tx.send(Key::Image(Ok(image))).unwrap();
        for _ in 0..500 {
            app.receive();
            if app.working.is_none() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        println!("558x100 -> {}", app.input);
        assert!(!app.failure, "{}", app.status);
        assert_eq!(app.input.replace(' ', "").to_lowercase(), "hellowindows");
        assert_eq!(app.current, 0);
        assert!(app.output.is_empty() && app.working.is_none());
        drop(app);
        fs::remove_dir(dir.join("plugins")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[ignore = "Windows OCR and packaged POT_TEST_GLOSSARY directory; no network"]
    fn shortcut_translation_flow() {
        let dir = std::env::temp_dir().join(format!("pot-flow-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut app = App::new(Context::default(), dir.clone());
        let (tx, rx) = mpsc::channel();
        app.keys = rx;
        app.state.remember = false;
        app.list.push(Plugin {
            kind: "translate".into(),
            name: "test".into(),
            driver: "process".into(),
            entry: "glossary.exe".into(),
            dir: PathBuf::from(std::env::var_os("POT_TEST_GLOSSARY").unwrap()),
            ..Default::default()
        });
        app.state.selected[0] = "test".into();
        let wait = |a: &mut App| {
            for _ in 0..500 {
                a.receive();
                if a.working.is_none() {
                    break;
                }
                thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(!a.failure && a.working.is_none(), "{}", a.status);
        };
        app.input = "typing".into();
        tx.send(Key::Input).unwrap();
        wait(&mut app);
        assert!(app.results.is_empty());
        tx.send(Key::Selection(Ok("hello".into()))).unwrap();
        wait(&mut app);
        assert_eq!(app.results[0].text, "你好");
        app.state.auto_selection = false;
        tx.send(Key::Selection(Ok("world".into()))).unwrap();
        wait(&mut app);
        assert!(app.results.is_empty());
        assert_eq!(app.input, "world");
        for dark in [false, true] {
            tx.send(Key::Image(Ok(crate::snipping::tests::tiny_word(dark))))
                .unwrap();
            wait(&mut app);
            println!(
                "42x17 dark={dark} -> {} -> {}",
                app.input, app.results[0].text
            );
            assert_eq!(app.input.trim().to_lowercase().replace(' ', ""), "hello");
            assert_eq!(app.results[0].text, "你好");
        }
        app.save();
        let state: State =
            serde_json::from_slice(&fs::read(dir.join("state.json")).unwrap()).unwrap();
        assert!(state.auto_ocr && !state.auto_selection && !state.auto);
        drop(app);
        fs::remove_file(dir.join("state.json")).unwrap();
        fs::remove_dir(dir.join("plugins")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn legacy_settings_compatible() {
        let state:State=serde_json::from_str(r#"{"selected":["my-api","Windows OCR","Windows 语音"],"lang":1,"auto":true,"remember":false,"history":[]}"#).unwrap();
        assert_eq!(state.selected[0], "my-api");
        assert!(
            state.shortcuts.follow && state.compare.is_empty() && !state.remember && state.auto
        );
        assert_eq!(state.size, 18);
        assert!(state.auto_selection && state.auto_ocr);
    }
}

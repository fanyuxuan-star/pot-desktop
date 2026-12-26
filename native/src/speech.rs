//! One child per utterance. Stopping drops only that child, including its
//! blocking SAPI/WinMM playback or in-flight synthesis request.
use crate::{
    mimo,
    plugins::{self, err, Plugin, Res},
    win,
};
use serde_json::{json, Value};
use std::{
    process::{Child, Command},
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};

pub struct Speech {
    pub source: usize, // 0: original, 1..: result rows
    child: Child,
    reply: plugins::Reply,
    start: Instant,
}
impl Speech {
    pub fn start(
        source: usize,
        p: &Plugin,
        text: &str,
        target: &str,
        settings: &mimo::Settings,
    ) -> Res<Self> {
        if text.trim().is_empty() {
            return Err("请先输入文字".into());
        }
        let mut msg = json!({"version":1,"kind":"tts","input":text,"target":target});
        let cmd = if p.driver == "process" {
            p.check()?;
            let mut c = Command::new(p.dir.join(&p.entry));
            c.current_dir(&p.dir);
            c
        } else {
            msg["driver"] = json!(p.driver);
            if p.driver == "mimo" {
                msg["mimo"] = json!(settings);
            }
            #[cfg(not(test))]
            let exe = std::env::current_exe().map_err(err)?;
            #[cfg(test)]
            let exe = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target/release/pot-native.exe");
            let mut c = Command::new(exe);
            c.arg("--speech-worker");
            c
        };
        let (child, reply) = plugins::spawn(cmd, msg)?;
        Ok(Self {
            source,
            child,
            reply,
            start: Instant::now(),
        })
    }

    pub fn poll(&mut self) -> Option<Res<String>> {
        if self.start.elapsed() > Duration::from_secs(1800) {
            return Some(Err("朗读超时".into()));
        }
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) if status.success() => match self.reply.try_recv() {
                Ok(value) => Some(value),
                Err(TryRecvError::Empty) => None,
                Err(_) => Some(Err("朗读未返回状态".into())),
            },
            _ => Some(Err("朗读进程异常退出".into())),
        }
    }
}
impl Drop for Speech {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub fn worker() {
    fn run() -> Res<String> {
        let msg: Value = serde_json::from_reader(std::io::stdin().lock()).map_err(err)?;
        let text = msg["input"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("缺少朗读内容")?;
        match msg["driver"].as_str() {
            Some("windows") => win::speak(text),
            Some("mimo") => mimo::speak(
                serde_json::from_value(msg["mimo"].clone()).map_err(err)?,
                text,
            ),
            _ => Err("未知语音插件".into()),
        }
    }
    let result = match run() {
        Ok(_) => json!({"ok":true}),
        Err(e) => json!({"error":e}),
    };
    println!("{result}");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "brief audible SAPI test with compiled Windows release"]
    fn sapi_cancel() {
        let p = Plugin {
            driver: "windows".into(),
            kind: "tts".into(),
            ..Default::default()
        };
        let start = |s| Speech::start(0, &p, s, "en", &Default::default()).unwrap();
        let mut first = start("Testing the stop button. This sentence should not be completed.");
        std::thread::sleep(Duration::from_millis(450));
        assert!(first.poll().is_none());
        let t = Instant::now();
        drop(first);
        println!("SAPI stop: {} ms", t.elapsed().as_millis());
        let mut next = start("Hello");
        loop {
            assert!(t.elapsed() < Duration::from_secs(10));
            if let Some(result) = next.poll() {
                assert_eq!(result.unwrap(), "朗读完成");
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    #[test]
    #[ignore = "build probe.exe first"]
    fn stop_and_restart() {
        let plugin = Plugin {
            driver: "process".into(),
            kind: "tts".into(),
            entry: "probe.exe".into(),
            name: "test".into(),
            dir: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target/release/examples"),
            ..Default::default()
        };
        let start = |s| Speech::start(0, &plugin, s, "en", &Default::default()).unwrap();
        let mut first = start("wait");
        std::thread::sleep(Duration::from_millis(90));
        assert!(first.poll().is_none());
        let now = Instant::now();
        drop(first);
        let mut next = start("hello");
        loop {
            assert!(now.elapsed() < Duration::from_secs(2));
            if let Some(result) = next.poll() {
                assert_eq!(result.unwrap(), "朗读完成");
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("stop + restart: {} ms", now.elapsed().as_millis());
    }
}

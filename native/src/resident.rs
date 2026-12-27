//! The resident process owns only the tray and shortcuts. Each visible session
//! uses a disposable copy of this executable, so no OpenGL driver stays loaded
//! while idle. The only IPC is inherited anonymous pipes, not a listening port.
use crate::{
    app::{App, Translation},
    desktop::{self, Control, Key, Shortcuts},
    plugins::{err, Res},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{ChildStdin, Command, Stdio},
    sync::mpsc::{self, Sender},
    thread,
    time::Instant,
};

#[derive(Serialize, Deserialize, Default)]
pub struct Session {
    input: String,
    output: String,
    caption: String,
    results: Vec<Translation>,
    comparing: bool,
    pin: bool,
    size: Option<[f32; 2]>,
}
impl Session {
    pub fn take(a: &mut App) -> Self {
        let size = a
            .ctx
            .input(|i| i.viewport().inner_rect.map(|r| [r.width(), r.height()]));
        Self {
            input: std::mem::take(&mut a.input),
            output: std::mem::take(&mut a.output),
            caption: std::mem::take(&mut a.result_caption),
            results: std::mem::take(&mut a.results),
            comparing: a.comparing,
            pin: a.pin,
            size,
        }
    }
    fn restore(self, a: &mut App) {
        a.input = self.input;
        a.output = self.output;
        a.result_caption = self.caption;
        a.results = self.results;
        a.comparing = self.comparing;
        a.pin = self.pin;
        use eframe::egui::{ViewportCommand, WindowLevel};
        if self.pin {
            a.ctx
                .send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        }
        if let Some([w, h]) = self.size {
            a.ctx
                .send_viewport_cmd(ViewportCommand::InnerSize(eframe::egui::vec2(w, h)));
        }
    }
}
#[derive(Serialize, Deserialize)]
pub enum Request {
    Ready,
    Presented,
    Apply(Shortcuts),
    Recording(bool),
    Snip,
    Sleep(Session),
    Quit,
}
pub fn request(cmd: &Request) -> Res<()> {
    let mut out = io::stdout().lock();
    write_line(&mut out, cmd).map_err(err)
}
fn write_line(out: &mut impl Write, v: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(v)?;
    line.push(b'\n');
    out.write_all(&line)?;
    out.flush()
}
fn read_line<T: serde::de::DeserializeOwned>(r: &mut impl BufRead) -> io::Result<T> {
    let mut buf = Vec::new();
    if r.read_until(b'\n', &mut buf)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(serde_json::from_slice(&buf)?)
}

#[derive(Serialize, Deserialize)]
enum Packet<T> {
    Event(T),
    Capture(Res<(usize, usize)>),
}
fn forward(out: &mut impl Write, key: &Key) -> io::Result<()> {
    match key {
        Key::Image(Ok(img)) => {
            write_line(out, &Packet::<Key>::Capture(Ok((img.width, img.height))))?;
            out.write_all(&img.bytes)?;
            out.flush()
        }
        Key::Image(Err(e)) => write_line(out, &Packet::<Key>::Capture(Err(e.clone()))),
        other => write_line(out, &Packet::Event(other)),
    }
}
fn receive(r: &mut impl BufRead) -> io::Result<Key> {
    Ok(match read_line::<Packet<Key>>(r)? {
        Packet::Event(k) => k,
        Packet::Capture(Err(e)) => Key::Image(Err(e)),
        Packet::Capture(Ok((width, height))) => {
            let n = width
                .checked_mul(height)
                .filter(|n| (1..=100_000_000).contains(n))
                .ok_or(io::ErrorKind::InvalidData)?;
            let mut data = vec![0; n * 4];
            r.read_exact(&mut data)?;
            Key::Image(Ok(arboard::ImageData {
                width,
                height,
                bytes: data.into(),
            }))
        }
    })
}
pub fn connect(a: &mut App, tx: Sender<Key>) {
    let stdin = io::stdin();
    let Ok((state, tray, warning)) = read_line::<(Session, bool, String)>(&mut stdin.lock()) else {
        a.quitting = true;
        a.ctx
            .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        return;
    };
    state.restore(a);
    a.tray = tray;
    a.key_warning = warning;
    a.control = Some(Control::remote());
    let ctx = a.ctx.clone();
    thread::spawn(move || {
        let mut stream = stdin.lock();
        while let Ok(k) = receive(&mut stream) {
            if tx.send(k).is_err() {
                return;
            }
            ctx.request_repaint();
        }
        let _ = tx.send(Key::Quit);
        ctx.request_repaint();
    });
}

// Keep UI Automation and its providers out of the long-lived tray process.
// Only the source HWND goes in; the selected text never touches argv or disk.
pub fn selection_worker() {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let Ok(source) = read_line::<usize>(&mut io::stdin().lock()) else {
        return;
    };
    if source != 0 && unsafe { GetForegroundWindow() } as usize == source {
        let _ = write_line(&mut io::stdout().lock(), &crate::win::selection());
    }
}
pub fn probe_selection(source: usize, timeout: std::time::Duration) -> Res<String> {
    let mut child = Command::new(std::env::current_exe().map_err(err)?)
        .arg("--selection-worker")
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = read_line::<Res<String>>(&mut BufReader::new(output));
        let _ = tx.send(result);
    });
    let response = write_line(&mut input, &source).map_err(err).and_then(|_| {
        rx.recv_timeout(timeout)
            .map_err(|_| "系统读取选区超时，请重新选择文字。".to_owned())?
            .map_err(|_| "读取选区失败，请重新选择文字。".to_owned())?
    });
    // Even a provider hung in COM teardown must not block the hotkey thread.
    thread::spawn(move || {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::{
            Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject,
        };
        if unsafe { WaitForSingleObject(child.as_raw_handle(), 250) } != WAIT_OBJECT_0 {
            let _ = child.kill();
        }
        let _ = child.wait();
    });
    response
}

enum Event {
    Action(Key),
    Command(Request),
    Closed,
}
fn open(
    tx: Sender<Event>,
    session: &Session,
    tray: bool,
    warning: &str,
    cycle: usize,
) -> io::Result<ChildStdin> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--ui-worker")
        .env("POT_TEST_CYCLE", cycle.to_string())
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    thread::spawn(move || {
        while let Ok(cmd) = read_line(&mut output) {
            if tx.send(Event::Command(cmd)).is_err() {
                break;
            }
        }
        let _ = child.wait();
        let _ = tx.send(Event::Closed);
    });
    write_line(&mut input, &(session, tray, warning))?;
    Ok(input)
}

pub fn run(root: &Path, start: Instant) -> io::Result<()> {
    let mut background = std::env::args().any(|arg| arg == "--background");
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Config {
        shortcuts: Shortcuts,
    }
    let cfg: Config = fs::read(root.join("state.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let (tx, rx) = mpsc::channel();
    let notify = tx.clone();
    let control = desktop::listen(cfg.shortcuts, move |k| {
        let _ = notify.send(Event::Action(k));
    });
    let mut tray = false;
    let mut ui = None;
    let mut warning = String::new();
    let mut session = Session::default();
    let mut sleeping = false;
    let mut queued = Vec::new();
    let bench = std::env::var_os("POT_BENCH").is_some();
    let test = bench && std::env::args().any(|arg| arg == "--tray-test");
    let mut cycle = usize::from(test);
    let mut launched = start;
    let mut report = String::new();
    while let Ok(event) = rx.recv() {
        let key = match event {
            Event::Action(Key::Tray(on)) => {
                tray = on;
                if bench {
                    let _ = fs::write(
                        root.join("tray-ready.txt"),
                        start.elapsed().as_millis().to_string(),
                    );
                }
                if test && background {
                    thread::sleep(std::time::Duration::from_millis(900));
                    launched = Instant::now();
                } else if background && tray && warning.is_empty() {
                    continue;
                }
                if test {
                    Key::Selection(Ok("hello".into()))
                } else {
                    Key::Input
                }
            }
            Event::Action(Key::Warning(e)) => {
                warning = e.clone();
                if ui.is_none() && !tray {
                    background = false;
                    continue;
                }
                Key::Warning(e)
            }
            Event::Action(Key::Quit) if ui.is_none() => break,
            Event::Action(k) => k,
            Event::Command(Request::Presented) => {
                if bench {
                    report += &format!("present_ms={}\n", launched.elapsed().as_millis());
                }
                continue;
            }
            Event::Command(Request::Ready) => {
                if bench {
                    report += &format!("layout_ms={}\n", launched.elapsed().as_millis());
                    fs::write(root.join("startup.txt"), &report)?;
                }
                continue;
            }
            Event::Command(Request::Quit) => break,
            Event::Command(Request::Sleep(saved)) => {
                session = saved;
                sleeping = true;
                control.recording(false);
                continue;
            }
            Event::Command(Request::Recording(on)) => {
                control.recording(on);
                continue;
            }
            Event::Command(Request::Snip) => match control.snip() {
                Ok(()) => continue,
                Err(e) => Key::Warning(e),
            },
            Event::Command(Request::Apply(cfg)) => match control.apply(cfg) {
                Ok(()) => continue,
                Err(e) => Key::Warning(e),
            },
            Event::Closed => {
                ui = None;
                control.recording(false);
                if test {
                    report += &format!(
                        "closed={} restored={} tray={}\n",
                        cycle,
                        sleeping
                            && session.input == "hello"
                            && session.results.first().is_some_and(|r| r.text == "你好"),
                        tray
                    );
                    fs::write(root.join("startup.txt"), &report)?;
                    if !sleeping || cycle == 5 {
                        break;
                    }
                    cycle += 1;
                    thread::sleep(std::time::Duration::from_millis(500));
                    launched = Instant::now();
                    queued.push(Key::Input);
                }
                sleeping = false;
                if queued.is_empty() {
                    if !tray {
                        break;
                    }
                    continue;
                }
                for k in queued.drain(..) {
                    let _ = tx.send(Event::Action(k));
                }
                continue;
            }
        };
        if matches!(key, Key::Applied(_)) {
            warning.clear();
        }
        if sleeping {
            queued.push(key);
            continue;
        }
        if ui.is_none() {
            if bench && !test && (background || !report.is_empty()) {
                launched = Instant::now();
            }
            ui = Some(open(tx.clone(), &session, tray, &warning, cycle)?);
            session = Session::default();
        }
        if let Err(e) = forward(ui.as_mut().unwrap(), &key) {
            if e.kind() != io::ErrorKind::BrokenPipe {
                return Err(e);
            }
            sleeping = true;
            queued.push(key);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pipes_preserve_text_and_rgba() {
        let mut wire = Vec::new();
        forward(&mut wire, &Key::Selection(Ok("a\n中".into()))).unwrap();
        forward(
            &mut wire,
            &Key::Image(Ok(arboard::ImageData {
                width: 1,
                height: 1,
                bytes: vec![0, 10, 20, 255].into(),
            })),
        )
        .unwrap();
        forward(&mut wire, &Key::Quit).unwrap();
        let mut r = &wire[..];
        assert!(matches!(receive(&mut r),Ok(Key::Selection(Ok(s))) if s=="a\n中"));
        assert!(matches!(receive(&mut r),Ok(Key::Image(Ok(i))) if i.bytes.as_ref()==[0,10,20,255]));
        assert!(matches!(receive(&mut r), Ok(Key::Quit)));
    }
}

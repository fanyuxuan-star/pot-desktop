use crate::{plugins::Res, snipping};
use eframe::egui::Context;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, OnceLock,
    },
    thread,
    time::Duration,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            DataExchange::GetClipboardSequenceNumber, LibraryLoader::GetModuleHandleW, Memory::*,
            Registry::*, Threading::GetCurrentThreadId,
        },
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
                NOTIFYICONDATAW,
            },
            WindowsAndMessaging::*,
        },
    },
};
pub const TITLE: &str = "Pot Native 0.2.6";
fn window() -> HWND {
    unsafe { FindWindowW(null(), w!("Pot Native 0.2.6")) }
}
// Keep native window controls, hit-testing and snapping. Older Windows versions
// ignore unsupported attributes and retain their system caption colors.
pub fn style_caption(dark: bool, background: [u8; 3], foreground: [u8; 3]) -> bool {
    use windows_sys::Win32::Graphics::Dwm::*;
    let color = |[r, g, b]: [u8; 3]| u32::from_le_bytes([r, g, b, 0]);
    unsafe {
        let hwnd = window();
        if hwnd.is_null() {
            return false;
        }
        for (attr, value) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
            (DWMWA_CAPTION_COLOR, color(background)),
            (DWMWA_TEXT_COLOR, color(foreground)),
        ] {
            DwmSetWindowAttribute(
                hwnd,
                attr as u32,
                (&value as *const u32).cast(),
                size_of::<u32>() as u32,
            );
        }
        true
    }
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}
// All coordinates here are physical pixels, not egui logical points.
fn fit(p: i32, lo: i32, hi: i32, n: i32, gap: i32) -> i32 {
    let end = (hi - n).max(lo);
    (if p + gap <= end {
        p + gap
    } else if p - gap - n >= lo {
        p - gap - n
    } else {
        p - n / 2
    })
    .clamp(lo, end)
}
unsafe fn work(m: HMONITOR) -> Option<RECT> {
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    (GetMonitorInfoW(m, &mut mi) != 0).then_some(mi.rcWork)
}
unsafe fn position(hwnd: HWND, pt: POINT) {
    let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let Some(area) = work(monitor) else { return };
    let mut dpi = GetDpiForWindow(hwnd).max(96);
    let mut dy = dpi;
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
    let gap = (12 * dpi / 96) as i32;
    let from = GetDpiForWindow(hwnd).max(96) as i32;
    let mut original = RECT::default();
    if GetWindowRect(hwnd, &mut original) == 0 {
        return;
    }
    // Snapshot before moving. Windows may resize the outer frame once while
    // processing the move; never multiply that already-scaled size again.
    let width = (((original.right - original.left) * dpi as i32 + from / 2) / from)
        .min(area.right - area.left);
    let height = (((original.bottom - original.top) * dpi as i32 + from / 2) / from)
        .min(area.bottom - area.top);
    // Re-read after WM_DPICHANGED: winit can resize the frame crossing a scale boundary.
    for _ in 0..2 {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return;
        }
        let x = fit(pt.x, area.left, area.right, width, gap);
        let y = fit(pt.y, area.top, area.bottom, height, gap);
        if x == r.left && y == r.top && width == r.right - r.left && height == r.bottom - r.top {
            break;
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
fn show(p: POINT, follow: bool) {
    unsafe {
        let h = window();
        if h.is_null() {
            return;
        }
        if IsIconic(h) != 0 || (follow && IsZoomed(h) != 0) {
            ShowWindow(h, SW_RESTORE);
        }
        if follow {
            position(h, p);
        }
        if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOW);
        }
        SetForegroundWindow(h);
    }
}
pub fn activate() {
    unsafe {
        let tray = FindWindowExW(HWND_MESSAGE, null_mut(), w!("PotNativeTray"), null());
        if tray.is_null() || PostMessageW(tray, ICON, 0, WM_LBUTTONUP as LPARAM) == 0 {
            show(cursor(), true);
        }
    }
}
pub fn place_initial() {
    unsafe {
        let h = window();
        if !h.is_null() {
            position(h, cursor())
        }
    }
}

pub fn monitor_probe(step: usize) -> Option<String> {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
        if let Some(r) = work(m) {
            (*(data as *mut Vec<RECT>)).push(r)
        }
        1
    }
    unsafe {
        let mut workspaces: Vec<RECT> = vec![];
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect),
            &mut workspaces as *mut _ as isize,
        );
        let h = window();
        let mut index = 0;
        for a in workspaces {
            for (x, y) in [
                (a.left + 5, a.top + 5),
                ((a.left + a.right) / 2, (a.top + a.bottom) / 2),
                (a.right - 4, a.bottom - 4),
            ] {
                let current = index;
                index += 1;
                if current != step / 2 {
                    continue;
                }
                if step % 2 == 0 {
                    position(h, POINT { x, y });
                    return Some(String::new());
                }
                let mut r = RECT::default();
                GetWindowRect(h, &mut r);
                let ok = r.left >= a.left
                    && r.top >= a.top
                    && r.right <= a.right
                    && r.bottom <= a.bottom
                    && r.right > r.left;
                return Some(format!(
                    "point={x},{y} dpi={} rect={},{},{},{} inside={ok}\n",
                    GetDpiForWindow(h),
                    r.left,
                    r.top,
                    r.right,
                    r.bottom
                ));
            }
        }
        None
    }
}

// Each of the three read-only system fonts is mapped at most once. Keep views
// valid until process exit, so ab_glyph can borrow bytes without cloning TTCs.
pub fn font(index: usize) -> Option<&'static [u8]> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    static FONTS: [OnceLock<Option<&'static [u8]>>; 3] = [const { OnceLock::new() }; 3];
    *FONTS.get(index)?.get_or_init(|| unsafe {
        let path = std::path::PathBuf::from(std::env::var_os("WINDIR")?)
            .join("Fonts")
            .join(["msyh.ttc", "simsun.ttc", "simhei.ttf"][index]);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .ok()?;
        let len = file.metadata().ok()?.len() as usize;
        let mapping = CreateFileMappingW(file.as_raw_handle(), null(), PAGE_READONLY, 0, 0, null());
        if mapping.is_null() {
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, len);
        CloseHandle(mapping);
        if view.Value.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(view.Value.cast::<u8>(), len))
    })
}

const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const ENTRY: *const u16 = w!("PotNative");
fn command() -> Res<Vec<u16>> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" --background\0", exe.display())
        .encode_utf16()
        .collect())
}
pub fn autostart() -> bool {
    let Ok(cmd) = command() else { return false };
    let mut buf = vec![0u16; cmd.len()];
    let mut size = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            ENTRY,
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        ) == 0
            && buf == cmd
    }
}
pub fn set_autostart(on: bool) -> Res<()> {
    let cmd = command()?;
    let code = unsafe {
        if on {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                ENTRY,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, ENTRY)
        }
    };
    if code == 0 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(code as i32).to_string())
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Shortcuts {
    pub keys: [String; 4],
    pub follow: bool,
    pub copy: bool,
}
impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            keys: ["Q", "I", "V", "O"].map(|k| format!("Ctrl+Alt+{k}")),
            follow: true,
            copy: false,
        }
    }
}
pub fn win_down() -> bool {
    unsafe { GetKeyState(VK_LWIN as i32) < 0 || GetKeyState(VK_RWIN as i32) < 0 }
}
pub fn main_held(name: &str) -> bool {
    parse(name).is_ok_and(|(_, vk)| unsafe { GetKeyState(vk as i32) < 0 })
}
type Combo = (u32, u32);
fn parse(s: &str) -> Res<Combo> {
    let mut mods = 0;
    let mut keys = vec![];
    for piece in s.split('+') {
        let part = piece.trim().to_ascii_uppercase();
        match part.as_str() {
            "CTRL" => mods |= MOD_CONTROL,
            "SHIFT" => mods |= MOD_SHIFT,
            "ALT" => mods |= MOD_ALT,
            "WIN" => mods |= MOD_WIN,
            "SPACE" => keys.push(32),
            "ENTER" => keys.push(13),
            t if t.len() == 1 && t.as_bytes()[0].is_ascii_alphanumeric() => {
                keys.push(t.as_bytes()[0] as u32)
            }
            t => {
                if let Some(f) = t
                    .strip_prefix('F')
                    .and_then(|k| k.parse::<u32>().ok())
                    .filter(|n| (1..=24).contains(n))
                {
                    keys.push(111 + f)
                } else {
                    return Err(format!("无法识别：{s}"));
                }
            }
        }
    }
    if keys.len() != 1 || (mods == 0 && !(112..=135).contains(&keys[0])) {
        return Err(format!("请使用组合键或 F 键：{s}"));
    }
    if (mods == MOD_CONTROL && matches!(keys[0], 13 | 67 | 86 | 88 | 65 | 90))
        || (mods == MOD_ALT && keys[0] == 115)
    {
        return Err(format!("与常用编辑操作冲突：{s}"));
    }
    Ok((mods, keys[0]))
}
pub const ACTIONS: [&str; 4] = ["划词翻译", "输入翻译", "剪贴板", "文字识别"];
impl Shortcuts {
    pub fn alt_numbers(&mut self) {
        self.keys[3] = "Alt+1".into();
        self.keys[1] = "Alt+2".into();
        self.keys[0] = "Alt+3".into();
    }
    fn action(&self, combo: Combo) -> Option<usize> {
        self.keys.iter().position(|s| parse(s).ok() == Some(combo))
    }
    fn parse_all(&self) -> Res<Vec<Combo>> {
        let mut v = vec![];
        for s in &self.keys {
            let c = parse(s)?;
            if let Some(other) = v.iter().position(|existing| *existing == c) {
                return Err(format!(
                    "{} 与 {} 重复：{s}",
                    ACTIONS[other],
                    ACTIONS[v.len()]
                ));
            }
            v.push(c)
        }
        Ok(v)
    }
}
fn bind(active: &mut Vec<(Combo, i32)>, cfg: &Shortcuts, initial: bool) -> Res<()> {
    let combos = cfg.parse_all()?;
    let mut new = vec![];
    let mut errors = vec![];
    unsafe {
        for (i, &c) in combos.iter().enumerate() {
            if active.iter().any(|(k, _)| *k == c) {
                continue;
            }
            let id = (1..20)
                .find(|&id| !active.iter().chain(new.iter()).any(|(_, n)| *n == id))
                .unwrap();
            if RegisterHotKey(null_mut(), id, c.0 | MOD_NOREPEAT, c.1) == 0 {
                let code = GetLastError();
                let why = if code == ERROR_HOTKEY_ALREADY_REGISTERED {
                    "已被占用".into()
                } else {
                    std::io::Error::from_raw_os_error(code as i32).to_string()
                };
                errors.push(format!("{} {}：{why}", ACTIONS[i], cfg.keys[i]));
            } else {
                new.push((c, id))
            }
        }
        if errors.is_empty() || initial {
            active.retain(|(k, id)| {
                if combos.contains(k) {
                    true
                } else {
                    UnregisterHotKey(null_mut(), *id);
                    false
                }
            });
            active.extend(new);
        } else {
            for (_, id) in new {
                UnregisterHotKey(null_mut(), id);
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("注册失败：{}", errors.join("；")))
    }
}
fn clipboard() -> Res<String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.get_text())
        .map_err(|_| "剪贴板中没有文字".to_owned())
}
fn selected(copy: bool) -> Res<String> {
    let source = unsafe { GetForegroundWindow() };
    if source.is_null() {
        return Err("请先选中要翻译的文字。".into());
    }
    let first = crate::resident::probe_selection(
        source as usize,
        Duration::from_millis(if copy { 160 } else { 600 }),
    );
    if unsafe { GetForegroundWindow() } != source {
        return Err("前台窗口已切换，请重新划词。".into());
    }
    if first.is_ok() || !copy {
        return first;
    }
    unsafe {
        for _ in 0..100 {
            if [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .all(|k| GetAsyncKeyState(*k as i32) >= 0)
            {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        if source.is_null()
            || GetForegroundWindow() != source
            || [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|k| GetAsyncKeyState(*k as i32) < 0)
        {
            return Err("请松开快捷键再试，复制时需要保持原窗口处于前台。".into());
        }
        let before = GetClipboardSequenceNumber();
        let inputs = [
            (VK_CONTROL, 0),
            (67, 0),
            (67, KEYEVENTF_KEYUP),
            (VK_CONTROL, KEYEVENTF_KEYUP),
        ]
        .map(|(key, flags)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
        if SendInput(4, inputs.as_ptr(), size_of::<INPUT>() as i32) != 4 {
            return Err("当前窗口未接受 Ctrl+C，请手动复制后使用剪贴板快捷键。".into());
        }
        for _ in 0..55 {
            thread::sleep(Duration::from_millis(10));
            if GetForegroundWindow() != source {
                break;
            }
            if GetClipboardSequenceNumber() != before {
                if let Ok(t) = clipboard() {
                    if !t.trim().is_empty() {
                        return Ok(t);
                    }
                }
            }
        }
    }
    Err("未复制到新的选中文字，请重新划词或手动复制。".into())
}
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Key {
    Input,
    Selection(Res<String>),
    Text(Res<String>),
    #[serde(skip)]
    Image(Res<snipping::Image>),
    Warning(String),
    Applied(Shortcuts),
    Captured(String),
    Tray(bool),
    Quit,
}
const REBIND: u32 = WM_APP + 3;
const ICON: u32 = WM_APP + 4;
const CLICK: u32 = WM_APP + 5;
const SNIP: u32 = WM_APP + 7;
const END: u32 = WM_APP + 6;
pub struct Control(Option<Local>);
struct Local {
    join: Option<thread::JoinHandle<()>>,
    thread: u32,
    tx: Sender<Shortcuts>,
    recording: Arc<AtomicBool>,
}
impl Control {
    pub fn remote() -> Self {
        Self(None)
    }
    pub fn snip(&self) -> Res<()> {
        let Some(local) = &self.0 else {
            return crate::resident::request(&crate::resident::Request::Snip);
        };
        if unsafe { PostThreadMessageW(local.thread, SNIP, 0, 0) } == 0 {
            return Err("截图线程无响应".into());
        }
        Ok(())
    }
    pub fn recording(&self, on: bool) {
        if let Some(local) = &self.0 {
            local.recording.store(on, Ordering::SeqCst);
        } else {
            let _ = crate::resident::request(&crate::resident::Request::Recording(on));
        }
    }
    pub fn apply(&self, cfg: Shortcuts) -> Res<()> {
        cfg.parse_all()?;
        let Some(local) = &self.0 else {
            return crate::resident::request(&crate::resident::Request::Apply(cfg));
        };
        local.tx.send(cfg).map_err(|e| e.to_string())?;
        if unsafe { PostThreadMessageW(local.thread, REBIND, 0, 0) } == 0 {
            return Err("快捷键线程无响应".into());
        }
        Ok(())
    }
}
impl Drop for Local {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread, END, 0, 0);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == ICON {
        PostThreadMessageW(GetCurrentThreadId(), CLICK, wp, lp);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
unsafe fn tray() -> NOTIFYICONDATAW {
    let module = GetModuleHandleW(null());
    let class = w!("PotNativeTray");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: module,
        lpszClassName: class,
        ..Default::default()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        0,
        class,
        null(),
        0,
        0,
        0,
        0,
        0,
        HWND_MESSAGE,
        null_mut(),
        module,
        null(),
    );
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: ICON,
        hIcon: LoadIconW(module, 1 as _),
        ..Default::default()
    };
    if data.hIcon.is_null() {
        data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    }
    for (dst, u) in data.szTip.iter_mut().zip(TITLE.encode_utf16()) {
        *dst = u
    }
    data
}
pub fn start(ctx: Context, tx: Sender<Key>, cfg: Shortcuts) -> Control {
    listen(cfg, move |k| {
        let _ = tx.send(k);
        ctx.request_repaint();
    })
}
pub fn listen(mut cfg: Shortcuts, post: impl Fn(Key) + Send + 'static) -> Control {
    let recording = Arc::new(AtomicBool::new(false));
    let capturing = recording.clone();
    let (cmd, rx) = mpsc::channel();
    let (id, ready) = mpsc::channel();
    let join = thread::spawn(move || unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut msg = MSG::default();
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let _ = id.send(GetCurrentThreadId());
        let mut active = vec![];
        if let Err(e) = bind(&mut active, &cfg, true) {
            post(Key::Warning(e))
        }
        let data = tray();
        let has_tray = !data.hWnd.is_null() && Shell_NotifyIconW(NIM_ADD, &data) != 0;
        post(Key::Tray(has_tray));
        let mut snip: Option<snipping::Session> = None;
        let mut restore = false;
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if let Some(session) = &mut snip {
                if session.owns(&msg) {
                    if let Some(result) = session.handle(&msg) {
                        drop(snip.take());
                        match result {
                            snipping::Outcome::Cancel => {
                                if restore {
                                    ShowWindow(window(), SW_SHOWNOACTIVATE);
                                }
                            }
                            snipping::Outcome::Selected(image) => {
                                show(cursor(), cfg.follow);
                                post(Key::Image(image));
                            }
                        }
                    }
                    continue;
                }
                if matches!(msg.message, WM_HOTKEY | SNIP | CLICK) {
                    continue;
                }
            }
            let point = cursor();
            let action = match msg.message {
                END => break,
                REBIND => {
                    if let Ok(next) = rx.try_recv() {
                        match bind(&mut active, &next, false) {
                            Ok(()) => {
                                cfg = next;
                                post(Key::Applied(cfg.clone()));
                            }
                            Err(e) => post(Key::Warning(e)),
                        }
                    }
                    continue;
                }
                CLICK if msg.lParam as u32 == WM_LBUTTONUP => Key::Input,
                CLICK if msg.lParam as u32 == WM_RBUTTONUP => {
                    let menu = CreatePopupMenu();
                    AppendMenuW(menu, MF_STRING, 1, w!("打开翻译"));
                    AppendMenuW(menu, MF_STRING, 2, w!("退出 Pot"));
                    SetForegroundWindow(data.hWnd);
                    let item = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        point.x,
                        point.y,
                        0,
                        data.hWnd,
                        null(),
                    );
                    DestroyMenu(menu);
                    match item {
                        1 => Key::Input,
                        2 => Key::Quit,
                        _ => continue,
                    }
                }
                SNIP => {
                    let h = window();
                    restore = !h.is_null() && IsWindowVisible(h) != 0 && IsIconic(h) == 0;
                    if restore {
                        ShowWindow(h, SW_HIDE);
                    }
                    match snipping::Session::start() {
                        Ok(s) => snip = Some(s),
                        Err(e) => {
                            show(point, cfg.follow);
                            post(Key::Image(Err(e)));
                        }
                    }
                    continue;
                }
                WM_HOTKEY => {
                    let Some((combo, _)) = active.iter().find(|(_, id)| *id == msg.wParam as i32)
                    else {
                        continue;
                    };
                    let action = cfg.action(*combo);
                    // A registered combination is consumed by Windows before it reaches egui.
                    if capturing.load(Ordering::SeqCst) && GetForegroundWindow() == window() {
                        if let Some(slot) = action {
                            post(Key::Captured(cfg.keys[slot].clone()));
                        }
                        continue;
                    }
                    match action {
                        Some(0) => Key::Selection(selected(cfg.copy)),
                        Some(1) => Key::Input,
                        Some(2) => Key::Text(clipboard()),
                        Some(3) => {
                            PostThreadMessageW(GetCurrentThreadId(), SNIP, 0, 0);
                            continue;
                        }
                        _ => continue,
                    }
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    continue;
                }
            };
            if !matches!(action, Key::Quit) {
                show(point, cfg.follow);
            }
            post(action);
        }
        if has_tray {
            Shell_NotifyIconW(NIM_DELETE, &data);
        }
        DestroyWindow(data.hWnd);
    });
    Control(Some(Local {
        join: Some(join),
        thread: ready.recv().unwrap(),
        tx: cmd,
        recording,
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_dpi_edges() {
        for (lo, hi) in [(-1920, 0), (0, 2048), (-1200, -200)] {
            for p in lo..hi {
                for n in [310, 833, 990] {
                    let x = fit(p, lo, hi, n, 15);
                    assert!(x >= lo && x + n <= hi);
                    assert!(p >= x - 15 && p <= x + n + 15);
                }
            }
        }
    }
    #[test]
    #[ignore = "registers temporary Windows hotkeys"]
    fn rebind_and_conflict() {
        let mut cfg = Shortcuts {
            keys: ["F18", "F19", "F20", "F21"].map(|k| format!("Ctrl+Shift+Alt+{k}")),
            ..Default::default()
        };
        let mut active = vec![];
        bind(&mut active, &cfg, false).unwrap();
        cfg.keys.swap(0, 1);
        cfg.keys[2] = "Ctrl+Shift+Alt+F22".into();
        bind(&mut active, &cfg, false).unwrap();
        assert_eq!(active.len(), 4);
        let previous = active.clone();
        let blocked = "Ctrl+Shift+Alt+F23";
        let c = parse(blocked).unwrap();
        unsafe {
            assert_ne!(RegisterHotKey(null_mut(), 100, c.0, c.1), 0);
        }
        cfg.keys[3] = blocked.into();
        assert!(bind(&mut active, &cfg, false).is_err());
        assert_eq!(previous, active);
        unsafe {
            UnregisterHotKey(null_mut(), 100);
            for (_, id) in active {
                UnregisterHotKey(null_mut(), id);
            }
        }
    }
    #[test]
    #[ignore = "requires a Windows desktop with Alt+1 through Alt+3 available"]
    fn windows_alt_numbers() {
        let mut cfg = Shortcuts::default();
        cfg.keys[2] = "Ctrl+Shift+Alt+F21".into();
        cfg.alt_numbers();
        let mut active = Vec::new();
        bind(&mut active, &cfg, false).unwrap();
        for (n, slot) in [(1, 3), (2, 1), (3, 0)] {
            let combo = (MOD_ALT, 0x30 + n);
            assert!(active.iter().any(|(k, _)| *k == combo));
            assert_eq!(cfg.action(combo), Some(slot));
            println!("Alt+{} => {}", n, ACTIONS[slot]);
        }
        for (_, id) in active {
            unsafe {
                UnregisterHotKey(null_mut(), id);
            }
        }
    }
    #[test]
    fn validation() {
        let mut c = Shortcuts::default();
        assert!(c.parse_all().is_ok());
        c.keys[0] = "ALT+ctrl+i".into();
        assert!(c.parse_all().is_err());
        assert!(parse("F8").is_ok());
        assert!(parse("Alt+Space").is_ok());
        assert!(parse("A").is_err());
        assert!(parse("Ctrl+C").is_err());
    }
}

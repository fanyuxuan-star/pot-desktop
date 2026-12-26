#![windows_subsystem = "windows"]
mod app;
mod desktop;
mod mimo;
mod plugins;
mod recorder;
mod snipping;
mod speech;
mod ui;
mod win;
use eframe::egui;
use std::{fs, time::Instant};
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--speech-worker")) {
        speech::worker();
        return;
    }
    let start = Instant::now();
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let failure = root.join("error.log");
    let log = failure.clone();
    std::panic::set_hook(Box::new(move |e| {
        let _ = fs::write(&log, e.to_string());
    }));
    use windows::{
        core::w,
        Win32::{
            Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
            System::Threading::CreateMutexW,
        },
    };
    let _mutex = unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\Pot.Native.Rust.02"));
        if mutex.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            desktop::activate();
            return;
        }
        mutex
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([636., 650.])
        .with_min_inner_size([530., 520.])
        .with_drag_and_drop(true);
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../src-tauri/icons/128x128.png"))
    {
        viewport = viewport.with_icon(icon)
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        desktop::TITLE,
        options,
        Box::new(move |cc| {
            let app = app::App::new(cc.egui_ctx.clone(), root.clone());
            if app.state.shortcuts.follow && app.preview.is_none() {
                desktop::place_initial()
            }
            if std::env::var_os("POT_BENCH").is_some() {
                let once = std::sync::Once::new();
                cc.egui_ctx.on_end_pass(
                    "startup",
                    std::sync::Arc::new(move |_| {
                        once.call_once(|| {
                            let _ = fs::write(
                                root.join("startup.txt"),
                                start.elapsed().as_millis().to_string(),
                            );
                        });
                    }),
                );
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = result {
        let _ = fs::write(failure, e.to_string());
    }
}

#![windows_subsystem = "windows"]
mod app;
mod credentials;
mod desktop;
mod fonts;
mod gdi;
mod mimo;
mod plugins;
mod raster;
mod recorder;
mod resident;
mod snipping;
mod speech;
mod ui;
mod win;
use eframe::egui;
use std::{fs, time::Instant};
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--selection-worker")) {
        resident::selection_worker();
        return;
    }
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
    let worker = std::env::args().any(|s| s == "--ui-worker");
    // Smoke previews never register a tray or global hotkeys.
    let _mutex = if worker || std::env::args().any(|arg| arg == "--smoke") {
        None
    } else {
        Some(unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\Pot.Native.Rust.02"));
            if mutex.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
                desktop::activate();
                return;
            }
            mutex
        })
    };
    if !worker && !std::env::args().any(|s| matches!(s.as_str(), "--smoke" | "--monitor-test")) {
        if let Err(e) = resident::run(&root, start) {
            let _ = fs::write(failure, e.to_string());
        }
        return;
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([636., 650.])
        .with_min_inner_size([530., 520.])
        .with_drag_and_drop(true);
    let logo =
        eframe::icon_data::from_png_bytes(include_bytes!(concat!(env!("OUT_DIR"), "/klang.png")))
            .ok()
            .map(std::sync::Arc::new);
    if let Some(icon) = &logo {
        viewport = viewport.with_icon(icon.clone());
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let make = move |ctx: &egui::Context| {
        let mut app = app::App::new(ctx.clone(), root.clone());
        // Share the already decoded Klang icon with the navigation bar.
        app.logo = logo.map(|icon| {
            ctx.load_texture(
                "klang-logo",
                egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                egui::TextureOptions::LINEAR,
            )
        });
        if app.state.shortcuts.follow && app.preview.is_none() {
            desktop::place_initial()
        }
        if std::env::var_os("POT_BENCH").is_some() {
            let once = std::sync::Once::new();
            ctx.on_end_pass(
                "startup",
                std::sync::Arc::new(move |_| {
                    once.call_once(|| {
                        if worker {
                            let _ = resident::request(&resident::Request::Ready);
                            return;
                        }
                        let _ = fs::write(
                            root.join("startup.txt"),
                            start.elapsed().as_millis().to_string(),
                        );
                    });
                }),
            );
        }
        app
    };
    if std::env::var("POT_RENDERER").as_deref() != Ok("gl") {
        if let Err(e) = gdi::run(options.viewport.with_title(desktop::TITLE), make) {
            let _ = fs::write(failure, e);
        }
        return;
    }
    let result = eframe::run_native(
        desktop::TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(make(&cc.egui_ctx)))),
    );
    if let Err(e) = result {
        let _ = fs::write(failure, e.to_string());
    }
}

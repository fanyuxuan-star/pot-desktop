//! Event-driven Windows presenter. No GL context, swapchain or refresh loop.
use crate::{app::App, raster::Painter};
use eframe::egui::{self, ViewportCommand, ViewportId};
use egui_winit::{
    self as bridge,
    winit::{
        application::ApplicationHandler,
        event::WindowEvent,
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::{Window, WindowId},
    },
};
use std::{mem::size_of, time::Instant};
use windows_sys::Win32::Graphics::Gdi::*;

fn present(window: &Window, pixels: &[u32], width: i32, height: i32) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return;
    };
    let hwnd = native.hwnd.get() as _;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let dc = GetDC(hwnd);
        if !dc.is_null() {
            StretchDIBits(
                dc,
                0,
                0,
                width,
                height,
                0,
                0,
                width,
                height,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ReleaseDC(hwnd, dc);
        }
    }
}
struct View {
    app: App,
    window: Window,
    input: bridge::State,
    painter: Painter,
    first: bool,
    close: bool,
}
impl View {
    fn draw(&mut self, ctx: &egui::Context, events: &ActiveEventLoop) -> Option<Instant> {
        let mut raw = self.input.take_egui_input(&self.window);
        let info = raw.viewports.entry(ViewportId::ROOT).or_default();
        bridge::update_viewport_info(info, ctx, &self.window, self.first);
        if self.close {
            info.events.push(egui::ViewportEvent::Close);
        }
        let mut out = ctx.run(raw, |c| self.app.frame_ui(c));
        self.input
            .handle_platform_output(&self.window, out.platform_output);
        let vp = out.viewport_output.remove(&ViewportId::ROOT)?;
        let mut cancel = false;
        let commands = vp.commands.into_iter().filter(|cmd| {
            match cmd {
                ViewportCommand::Close => self.close = true,
                ViewportCommand::CancelClose => cancel = true,
                _ => return true,
            }
            false
        });
        let mut actions = Default::default();
        let mut info = egui::ViewportInfo::default();
        bridge::process_viewport_commands(ctx, &mut info, commands, &self.window, &mut actions);
        if self.close && !cancel {
            events.exit();
            return None;
        }
        self.close = false;
        let size = self.window.inner_size();
        let (w, h) = (size.width as usize, size.height as usize);
        let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
        self.painter
            .paint(w, h, out.pixels_per_point, out.textures_delta, jobs);
        if w > 0 && h > 0 {
            present(&self.window, &self.painter.pixels, w as i32, h as i32);
            if self.first {
                self.first = false;
                self.window.set_visible(true);
                self.window.focus_window();
                if self.app.worker && std::env::var_os("POT_BENCH").is_some() {
                    let _ = crate::resident::request(&crate::resident::Request::Presented);
                }
                self.window.request_redraw();
            }
            for action in actions {
                if let bridge::ActionRequested::Screenshot(user_data) = action {
                    let pixels = self
                        .painter
                        .pixels
                        .iter()
                        .map(|p| {
                            let [b, g, r, _] = p.to_le_bytes();
                            egui::Color32::from_rgb(r, g, b)
                        })
                        .collect();
                    self.input
                        .egui_input_mut()
                        .events
                        .push(egui::Event::Screenshot {
                            viewport_id: ViewportId::ROOT,
                            user_data,
                            image: std::sync::Arc::new(egui::ColorImage {
                                size: [w, h],
                                pixels,
                            }),
                        });
                    self.window.request_redraw();
                }
            }
        }
        Instant::now().checked_add(vp.repaint_delay)
    }
}
struct Shell<F> {
    builder: egui::ViewportBuilder,
    make: Option<F>,
    ctx: egui::Context,
    view: Option<View>,
    due: Option<Instant>,
    error: Option<String>,
}
impl<F: FnOnce(&egui::Context) -> App> ApplicationHandler<Instant> for Shell<F> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        let Some(make) = self.make.take() else { return };
        let window = match bridge::create_window(&self.ctx, events, &self.builder) {
            Ok(w) => w,
            Err(e) => {
                self.error = Some(e.to_string());
                events.exit();
                return;
            }
        };
        let input = bridge::State::new(
            self.ctx.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );
        let app = make(&self.ctx);
        let mut view = View {
            app,
            window,
            input,
            painter: Painter::default(),
            close: false,
            first: true,
        };
        self.due = view.draw(&self.ctx, events);
        self.view = Some(view);
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(v) = &mut self.view else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                v.close = true;
                self.due = v.draw(&self.ctx, events);
            }
            WindowEvent::RedrawRequested => {
                self.due = v.draw(&self.ctx, events);
            }
            WindowEvent::Destroyed => events.exit(),
            _ => {
                if v.input.on_window_event(&v.window, &event).repaint {
                    v.window.request_redraw();
                }
            }
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, at: Instant) {
        self.due = Some(self.due.map_or(at, |d| d.min(at)));
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(v) = &self.view else { return };
        let flow = match self.due {
            Some(t) if t <= Instant::now() => {
                self.due = None;
                v.window.request_redraw();
                ControlFlow::Wait
            }
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        };
        events.set_control_flow(flow);
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(mut v) = self.view.take() {
            eframe::App::on_exit(&mut v.app, None);
        }
    }
}
pub fn run(
    builder: egui::ViewportBuilder,
    make: impl FnOnce(&egui::Context) -> App,
) -> Result<(), String> {
    let events = EventLoop::<Instant>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    let ctx = egui::Context::default();
    let proxy = events.create_proxy();
    let main = std::thread::current().id();
    ctx.set_request_repaint_callback(move |req| {
        // Repaint requests made inside frame_ui are already in ViewportOutput.
        if std::thread::current().id() != main {
            if let Some(at) = Instant::now().checked_add(req.delay) {
                let _ = proxy.send_event(at);
            }
        }
    });
    let mut shell = Shell {
        builder: builder.with_visible(false),
        ctx,
        make: Some(make),
        view: None,
        due: None,
        error: None,
    };
    events.run_app(&mut shell).map_err(|e| e.to_string())?;
    if let Some(e) = shell.error {
        return Err(e);
    }
    Ok(())
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Desktop shell: a 340×500 borderless window painted entirely on the CPU
//! (tiny-skia → softbuffer). No GPU, no webview.
//!
//! Redraws only while something is actually changing: a state update, a
//! drag, or an animation easing toward its target. Once everything has
//! settled the loop sleeps in `Wait` mode and uses no CPU.
//!
//! The window is opaque and square; Windows 11's DWM rounds its corners
//! (`DWMWA_WINDOW_CORNER_PREFERENCE`), so no alpha has to travel through
//! softbuffer and nothing is composited on the GPU.

mod app;
mod canvas;
mod draw;
mod geo;
mod hit;
mod icons;
mod persist;
mod text;
mod theme;

use app::App;
use geo::Pos;
use std::num::NonZeroU32;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
#[cfg(windows)]
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let (rt, demo) = app::runtime_for_env();
    let mut app = App::new(rt);
    if let Some(d) = demo {
        app.apply_demo(d);
    }
    // Offscreen screenshot: render straight to PNG, no window / event loop.
    // Works headless on Linux and in a desktop session alike.
    if let Ok(path) = std::env::var("HEATER_SHOT") {
        #[cfg(feature = "screenshot")]
        {
            let frames: u32 = std::env::var("HEATER_SHOT_FRAMES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(150);
            let bench: u32 = std::env::var("HEATER_BENCH")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let mut px = Vec::new();
            for _ in 0..frames {
                let (buf, animating) = canvas::render(&mut app, 340, 500, 1.0, 1.0 / 60.0);
                px = buf;
                if !animating {
                    break;
                }
            }
            if bench > 0 {
                // Steady-state frame cost (settled state, full redraw).
                let t0 = std::time::Instant::now();
                for _ in 0..bench {
                    px = canvas::render(&mut app, 340, 500, 1.0, 1.0 / 60.0).0;
                }
                println!(
                    "bench: {} frames, {:.2} ms/frame",
                    bench,
                    t0.elapsed().as_secs_f32() * 1000.0 / bench as f32
                );
            }
            canvas::save_png(&px, 340, 500, std::path::Path::new(&path));
            return Ok(());
        }
        #[cfg(not(feature = "screenshot"))]
        {
            let _ = path;
            log::error!("HEATER_SHOT needs --features screenshot");
            return Ok(());
        }
    }
    let event_loop = EventLoop::new()?;
    let mut handler = Handler {
        window: None,
        surface: None,
        surface_size: (0, 0),
        app,
        shot: std::env::var("HEATER_SHOT")
            .ok()
            // Live screenshot wants the real window; it is read in `redraw`.
            .or_else(|| std::env::var("HEATER_LIVE_SHOT").ok())
            .map(std::path::PathBuf::from),
        shot_frames: 0,
        cursor: PhysicalPosition::new(0.0, 0.0),
        last_tick: std::time::Instant::now(),
        started: std::time::Instant::now(),
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.run_app(&mut handler)?;
    Ok(())
}

struct Handler {
    window: Option<Arc<Window>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    surface_size: (u32, u32),
    app: App,
    shot: Option<std::path::PathBuf>,
    shot_frames: u32,
    cursor: PhysicalPosition<f64>,
    last_tick: std::time::Instant,
    started: std::time::Instant,
}

/// Let DWM round the window corners (Windows 11). No-op elsewhere.
#[cfg(windows)]
fn enable_round_corners(window: &Window) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            attr: u32,
            value: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: i32 = 2;
    if let Ok(h) = window.window_handle() {
        if let RawWindowHandle::Win32(w) = h.as_raw() {
            let v: i32 = DWMWCP_ROUND;
            unsafe {
                DwmSetWindowAttribute(
                    w.hwnd.get() as *mut _,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &v as *const i32 as *const _,
                    4,
                );
            }
        }
    }
}

#[cfg(not(windows))]
fn enable_round_corners(_window: &Window) {}

impl Handler {
    fn scale(&self) -> f32 {
        self.window
            .as_ref()
            .map(|w| w.scale_factor() as f32)
            .unwrap_or(1.0)
    }

    fn pointer(&self) -> Pos {
        let s = self.scale();
        Pos::new(self.cursor.x as f32 / s, self.cursor.y as f32 / s)
    }

    /// Paint one frame and hand it to softbuffer.
    fn redraw(&mut self, el: &ActiveEventLoop) {
        let t0 = std::time::Instant::now();
        let Some(window) = self.window.clone() else {
            return;
        };
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let now = std::time::Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().min(0.1);
        self.last_tick = now;
        let scale = self.scale();
        let (px, animating) = canvas::render(&mut self.app, w, h, scale, dt);
        let _ = t0;
        let Some(surface) = self.surface.as_mut() else {
            return;
        };

        if self.surface_size != (w, h) {
            surface
                .resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap())
                .ok();
            self.surface_size = (w, h);
        }
        if let Ok(mut buf) = surface.buffer_mut() {
            if buf.len() == px.len() {
                buf.copy_from_slice(&px);
                let _ = buf.present();
            }
        }
        self.app.animating = animating;

        // Live screenshot: `HEATER_LIVE_SHOT=<png>` + `HEATER_SHOT_AFTER=<s>`
        // runs the real window (real connection) for that long, then saves
        // the frame and exits. Needs --features screenshot.
        if let Some(path) = &self.shot {
            self.shot_frames += 1;
            let after = std::env::var("HEATER_SHOT_AFTER").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            let due = if after > 0 {
                self.started.elapsed().as_secs() >= after
            } else {
                self.shot_frames >= 150 || (self.shot_frames > 30 && !self.app.animating)
            };
            if due {
                #[cfg(feature = "screenshot")]
                canvas::save_png(&px, w, h, path);
                log::warn!("live shot saved to {} (window {w}x{h} px, scale {scale})", path.display());
                let _ = window.set_visible(false);
                el.exit();
            }
        }
        if self.app.close_requested {
            el.exit();
        }
        if self.app.minimize_requested {
            self.app.minimize_requested = false;
            window.set_minimized(true);
        }
    }
}

impl ApplicationHandler for Handler {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attr = WindowAttributes::default()
            .with_title("热水器遥控")
            .with_inner_size(LogicalSize::new(theme::PANEL_W, theme::PANEL_H))
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(false);
        let window = Arc::new(el.create_window(attr).expect("create window"));
        enable_round_corners(&window);
        let context = softbuffer::Context::new(window.clone()).expect("softbuffer context");
        let surface =
            softbuffer::Surface::new(&context, window.clone()).expect("softbuffer surface");
        self.surface = Some(surface);
        window.set_visible(true);
        window.request_redraw();
        self.window = Some(window);
        // A pending live screenshot must wake the loop at its deadline even
        // with no input and no redraw requests (Wait would sleep forever).
        let after = std::env::var("HEATER_SHOT_AFTER").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        if after > 0 && self.shot.is_some() {
            el.set_control_flow(ControlFlow::WaitUntil(
                self.started + std::time::Duration::from_secs(after),
            ));
        }
    }

    fn window_event(
        &mut self,
        el: &ActiveEventLoop,
        _id: winit::window::WindowId,
        ev: WindowEvent,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => {
                self.redraw(el);
                if self.app.needs_redraw() {
                    window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position;
                if self.app.pointer_moved(self.pointer()) {
                    window.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.app.pointer_left();
                window.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let p = self.pointer();
                match state {
                    ElementState::Pressed => {
                        if !self.app.pointer_down(p) {
                            // Empty area: let the OS drag the window.
                            let _ = window.drag_window();
                        }
                    }
                    ElementState::Released => self.app.pointer_up(p),
                }
                window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 16.0,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if self.app.wheel(dy) {
                    window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.app.key(event) {
                    window.request_redraw();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.app.needs_redraw = true;
                window.request_redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if self.app.needs_redraw() {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        // A pending live screenshot needs a frame at the deadline even if
        // the panel is idle (Wait mode would otherwise never redraw).
        if self.shot.is_some() {
            let after = std::env::var("HEATER_SHOT_AFTER").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            if after > 0 && self.started.elapsed().as_secs() >= after {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
        }
    }
}

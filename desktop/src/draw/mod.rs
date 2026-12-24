//! Drawing: every part of the design, top to bottom. All CPU (tiny-skia).

pub mod bg;
pub mod cards;
pub mod modes;
pub mod power;
pub mod sheets;
pub mod topbar;

use crate::app::{App, View};
use tiny_skia::Pixmap;

/// Paint the whole panel. Logs per-stage timings at debug level.
pub fn panel(px: &mut Pixmap, app: &App, ppp: f32) {
    let t0 = std::time::Instant::now();
    let mut mark = |name: &'static str| {
        log::debug!("draw {:<10} {:>6.2} ms", name, t0.elapsed().as_secs_f32() * 1000.0);
    };
    bg::background(px, app, ppp);
    if app.log_enabled() {
        mark("background");
    }
    if app.view == View::Main {
        bg::ring(px, app, ppp);
        if app.log_enabled() {
            mark("ring");
        }
        bg::ring_text(px, app, ppp);
        if app.log_enabled() {
            mark("ring_text");
        }
        cards::meters(px, app, ppp);
        modes::row(px, app, ppp);
        power::button(px, app, ppp);
        sheets::overlay(px, app, ppp);
    }
    topbar::draw(px, app, ppp);
    if app.view == View::Login {
        sheets::login(px, app, ppp);
    }
    topbar::toast(px, app, ppp);
}

//! Top bar (connection dot + label, gear / minimise / close) and toast.

use super::{fill_circle, round_rect, text_at};
use crate::app::App;
use crate::geo::{Pos, Rect};
use crate::hit::{self, Hit};
use crate::icons;
use crate::text::{self, Anchor, Family};
use crate::theme;
use heater_remote::runtime::Conn;
use tiny_skia::{Color, Pixmap};

pub fn draw(px: &mut Pixmap, app: &App, ppp: f32) {
    // Connection indicator.
    let cy = theme::TOPBAR_H / 2.0;
    let dot = Pos::new(19.5, cy);
    let col = app.a_conn;
    if app.conn() != Conn::Disconnected {
        for (spread, a) in [(3.2f32, 0.10f32), (2.2, 0.18)] {
            fill_circle(px, dot, 3.5 * spread, theme::alpha(col, a), ppp);
        }
    }
    fill_circle(px, dot, 3.5, col, ppp);
    text_at(
        px,
        app.conn().label(),
        12.5,
        Family::Cjk,
        Pos::new(30.0, cy),
        Anchor::Left,
        theme::c(0x93A8BE),
        ppp,
    );

    // Window buttons.
    for (r, h) in hit::topbar_buttons() {
        let hovered = app.hover == Some(h);
        if hovered {
            round_rect(px, r, 8.0, theme::white(18), None, ppp);
        }
        let fg = if hovered {
            theme::c(0xDBE7F2)
        } else {
            theme::c(0x7E90A6)
        };
        let icon = match h {
            Hit::Gear => icons::GEAR,
            Hit::Minimize => icons::MINIMIZE,
            _ => icons::CLOSE,
        };
        let w = if h == Hit::Gear { 1.7 } else { 1.8 };
        icons::draw(
            px,
            icon,
            Rect::from_center(r.center(), 16.0, 16.0),
            fg,
            w,
            ppp,
        );
    }
}

pub fn toast(px: &mut Pixmap, app: &App, ppp: f32) {
    let Some((msg, a)) = app.toast_text() else {
        return;
    };
    if a <= 0.01 {
        return;
    }
    let fonts = crate::canvas::fonts();
    let line = text::shape(fonts, msg, 13.0, Family::Cjk);
    let w = line.advance + 32.0;
    let h = 34.0;
    let rise = (1.0 - a.clamp(0.0, 1.0)) * 8.0;
    let r = Rect::new(
        (theme::PANEL_W - w) / 2.0,
        theme::PANEL_H - 88.0 - h + rise,
        w,
        h,
    );
    // Shadow, then pill.
    round_rect(
        px,
        Rect::new(r.x, r.y + 6.0, r.w, r.h),
        h / 2.0,
        Color::from_rgba8(0, 0, 0, (0.35 * a * 255.0) as u8),
        None,
        ppp,
    );
    round_rect(
        px,
        r,
        h / 2.0,
        theme::alpha(theme::ca(0x18212E, 235), a),
        Some((theme::alpha(theme::white(31), a), 1.0)),
        ppp,
    );
    text::draw_centered(
        px,
        &line,
        r.center(),
        Anchor::Center,
        theme::alpha(theme::c(0xE6EEF6), a),
        ppp,
    );
}

//! Power button: 52px circle, radial face, state-coloured halo.

use super::{circle, fill_circle, grad_paint, stroke_path};
use crate::app::{App, Heat};
use crate::geo::{Pos, Rect};
use crate::icons;
use crate::theme;
use tiny_skia::{Color, Pixmap};

pub fn button(px: &mut Pixmap, app: &App, ppp: f32) {
    let c = Pos::new(theme::PANEL_W / 2.0, theme::POWER_CY);
    let press = app.a_power_press.clamp(0.0, 1.0);
    let r = theme::POWER_R * (1.0 - 0.07 * press);
    let (cx, cy) = (c.x * ppp, c.y * ppp);

    // Halo + drop shadow.
    let (halo_c, halo_a) = match app.heat() {
        Heat::Heating => (theme::c(0xF0AA6E), 0.30),
        Heat::Off => (theme::c(0x6FC3DF), 0.0),
        _ => (theme::c(0x6FC3DF), 0.18),
    };
    if halo_a > 0.0 {
        // Many faint layers: a few strong ones show hard concentric edges.
        for i in 0..10 {
            let t = i as f32 / 10.0;
            let spread = 1.9 - 0.85 * t;
            fill_circle(px, c, r * spread, theme::alpha(halo_c, halo_a * 0.055), ppp);
        }
    }
    for i in 0..8 {
        let t = i as f32 / 8.0;
        let spread = 1.32 - 0.28 * t;
        fill_circle(
            px,
            Pos::new(c.x, c.y + 6.0),
            r * spread,
            Color::from_rgba8(0, 0, 0, 9),
            ppp,
        );
    }

    // Face: radial-gradient(circle at 50% 32%, white .14 → white .03 65%).
    // A vertical linear gradient reads the same at this size.
    let face = grad_paint(
        Pos::new(c.x, c.y - r),
        Pos::new(c.x, c.y + r * 0.6),
        &[(0.0, theme::white(36)), (1.0, theme::white(8))],
        ppp,
    );
    super::fill_path_paint(px, &circle(cx, cy, r * ppp), &face);
    stroke_path(px, &circle(cx, cy, (r - 0.5) * ppp), theme::white(31), ppp);

    let fg = match app.heat() {
        Heat::Heating => theme::c(0xF6D9BD),
        Heat::Off => theme::c(0x5D6D80),
        _ => theme::c(0xDCEEF8),
    };
    icons::draw(
        px,
        icons::POWER,
        Rect::from_center(c, 22.0, 22.0),
        fg,
        1.9,
        ppp,
    );
}

//! 剩余热水 / 新鲜度 cards: icon + label + percent + thin progress bar.

use super::{off_fade, round_rect, round_rect_vgrad, text_at};
use crate::app::App;
use crate::geo::{Pos, Rect};
use crate::icons;
use crate::text::{Anchor, Family};
use crate::theme;
use tiny_skia::{Color, Pixmap};

pub fn meters(px: &mut Pixmap, app: &App, ppp: f32) {
    let state = app.state();
    let water = state.as_ref().map(|s| s.water_remain.min(100)).unwrap_or(0);
    let fresh = state.as_ref().map(|s| s.freshness.min(100)).unwrap_or(0);
    let w = (theme::PANEL_W - theme::METER_PAD * 2.0 - theme::METER_GAP) / 2.0;
    let cards = [
        (
            icons::DROP,
            "剩余热水",
            water,
            theme::c(0x6FC3DF),
            theme::c(0x4A90C4),
            theme::c(0x8FD4EC),
        ),
        (
            icons::LEAF,
            "新鲜度",
            fresh,
            theme::c(0x7FD1C0),
            theme::c(0x4FAE9D),
            theme::c(0x9FE3D2),
        ),
    ];
    for (i, (icon, label, val, icon_c, bar_lo, bar_hi)) in cards.into_iter().enumerate() {
        let r = Rect::new(
            theme::METER_PAD + i as f32 * (w + theme::METER_GAP),
            theme::METER_Y,
            w,
            theme::METER_H,
        );
        round_rect(
            px,
            r,
            theme::RADIUS_CARD,
            off_fade(theme::white(10), app.a_off),
            Some((off_fade(theme::white(15), app.a_off), 1.0)),
            ppp,
        );
        let cy = r.center().y;
        icons::draw(
            px,
            icon,
            Rect::from_center(Pos::new(r.x + 21.5, cy), 19.0, 19.0),
            off_fade(icon_c, app.a_off),
            1.7,
            ppp,
        );
        let tx = r.x + 41.0;
        text_at(
            px,
            label,
            12.0,
            Family::Cjk,
            Pos::new(tx, r.y + 15.5),
            Anchor::Left,
            off_fade(theme::c(0x8FA4BA), app.a_off),
            ppp,
        );
        text_at(
            px,
            &format!("{val}%"),
            15.0,
            Family::Num,
            Pos::new(tx, r.y + 34.0),
            Anchor::Left,
            off_fade(theme::c(0xE6EEF6), app.a_off),
            ppp,
        );
        // Progress bar: 86×3 track, gradient fill by percent.
        let bar = Rect::new(tx, r.y + 45.0, 86.0, 3.0);
        round_rect(
            px,
            bar,
            1.5,
            off_fade(theme::white(23), app.a_off),
            None,
            ppp,
        );
        if val > 0 {
            let fill_w = (86.0 * val as f32 / 100.0).max(3.0);
            let fr = Rect::new(bar.x, bar.y, fill_w, 3.0);
            // Horizontal gradient: reuse the vertical helper rotated by
            // swapping colours is wrong; draw with a left→right gradient.
            let rect = super::px_rect(fr, ppp);
            if let Some(path) = super::rounded_rect_path(rect, 1.5 * ppp) {
                let p = super::grad_paint(
                    Pos::new(fr.x, fr.y),
                    Pos::new(fr.x + 86.0, fr.y),
                    &[
                        (0.0, off_fade(bar_lo, app.a_off)),
                        (1.0, off_fade(bar_hi, app.a_off)),
                    ],
                    ppp,
                );
                super::fill_path_paint(px, &path, &p);
            }
        }
        let _ = round_rect_vgrad; // (kept for sheets; silence unused in this module)
        let _: Color = icon_c;
    }
}

//! The 7-mode row. Selected cell: gradient fill + border + soft shadow,
//! tinted by the heating state. Press scales the cell to 0.94.

use super::{off_fade, round_rect, round_rect_vgrad, text_at_x};
use crate::app::{App, Heat};
use crate::geo::{Pos, Rect};
use crate::hit;
use crate::icons::{self, Icon};
use crate::text::{Anchor, Family};
use crate::theme::{self, ModeId};
use tiny_skia::{Color, Pixmap};

fn icon_for(m: ModeId) -> Icon {
    match m {
        ModeId::Normal => icons::MODE_NORMAL,
        ModeId::Falls => icons::MODE_FALLS,
        ModeId::Fast => icons::MODE_FAST,
        ModeId::Health => icons::MODE_HEALTH,
        ModeId::Eco => icons::MODE_ECO,
        ModeId::Valley => icons::MODE_VALLEY,
        ModeId::Reserve => icons::MODE_RESERVE,
    }
}

pub fn row(px: &mut Pixmap, app: &App, ppp: f32) {
    let rects = hit::mode_rects();
    let heating = app.heat() == Heat::Heating;
    for (i, m) in ModeId::ALL.iter().enumerate() {
        let r0 = rects[i];
        let sel = app.a_mode_sel[i].clamp(0.0, 1.0);
        let press = app.a_mode_press[i].clamp(0.0, 1.0);
        let scale = 1.0 - 0.06 * press;
        let r = Rect::from_center(r0.center(), r0.w * scale, r0.h * scale);
        let hovered = app.hover == Some(hit::Hit::Mode(i)) && app.sheet.is_none();

        if sel > 0.01 {
            // Soft shadow under the selected cell.
            let shadow_c = if heating {
                theme::ca(0xDC8C50, 26)
            } else {
                theme::ca(0x4696C3, 30)
            };
            round_rect(
                px,
                Rect::new(r.x, r.y + 4.0, r.w, r.h),
                theme::RADIUS_MODE,
                off_fade(theme::alpha(shadow_c, sel), app.a_off),
                None,
                ppp,
            );
            let (top, bottom, border) = if heating {
                (
                    theme::ca(0xF0AA6E, 43),
                    theme::ca(0xF0AA6E, 18),
                    theme::ca(0xF0AA6E, 97),
                )
            } else {
                (
                    theme::ca(0x6FC3DF, 41),
                    theme::ca(0x6FC3DF, 18),
                    theme::ca(0x6FC3DF, 89),
                )
            };
            round_rect_vgrad(
                px,
                r,
                theme::RADIUS_MODE,
                off_fade(theme::alpha(top, sel), app.a_off),
                off_fade(theme::alpha(bottom, sel), app.a_off),
                Some((off_fade(theme::alpha(border, sel), app.a_off), 1.0)),
                ppp,
            );
        } else if hovered {
            round_rect(px, r, theme::RADIUS_MODE, theme::white(13), None, ppp);
        }

        let base = theme::c(0x93A8BE);
        let fg = theme::lerp(base, theme::c(0xDCEEF8), sel);
        let fg = if hovered && sel < 0.5 {
            theme::c(0xC4D4E4)
        } else {
            fg
        };
        let fg = off_fade(fg, app.a_off);
        let icon_r = Rect::from_center(
            Pos::new(r.center().x, r.y + 8.0 + 10.5 * scale),
            21.0 * scale,
            21.0 * scale,
        );
        icons::draw(px, icon_for(*m), icon_r, fg, 1.7, ppp);
        text_at_x(
            px,
            m.label(),
            11.5,
            Family::Cjk,
            Pos::new(r.center().x, r.bottom() - 11.0),
            Anchor::Center,
            fg,
            ppp,
            0.82,
        );
        let _: Color = fg;
    }
}

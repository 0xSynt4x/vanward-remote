//! The 7-mode row: icons only, no labels. The mode name lives in a
//! hover tooltip (dark glass pill above the cell); clicking still
//! switches mode and toasts the name, so touch never needs hover.
//! Selected cell: gradient fill + border + soft shadow, tinted by the
//! heating state. Press scales the cell to 0.94, hover brightens and
//! slightly enlarges the icon.

use super::{fill_path_paint, off_fade, paint, round_rect, round_rect_vgrad};
use crate::app::{App, Heat};
use crate::geo::Rect;
use crate::hit;
use crate::icons::{self, Icon};
use crate::text::{self, Anchor, Family};
use crate::theme::{self, ModeId};
use tiny_skia::{Color, PathBuilder, Pixmap};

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
        let hover = app.a_mode_hover[i].clamp(0.0, 1.0);
        let scale = 1.0 - 0.06 * press;
        // Visual cell is shorter than the 56px hit area now that labels are gone.
        let r = Rect::from_center(r0.center(), r0.w * scale, 48.0 * scale);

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
        } else if hover > 0.01 {
            round_rect(
                px,
                r,
                theme::RADIUS_MODE,
                theme::white((15.0 * hover) as u8),
                None,
                ppp,
            );
        }

        let base = theme::c(0x93A8BE);
        let fg = theme::lerp(base, theme::c(0xDCEEF8), sel);
        let fg = theme::lerp(fg, theme::c(0xEAF4FC), hover * (1.0 - sel * 0.5));
        let fg = off_fade(fg, app.a_off);
        // Icon only, centred in the cell; hover grows it a touch.
        let icon_size = 25.0 * scale * (1.0 + 0.10 * hover);
        let icon_r = Rect::from_center(r.center(), icon_size, icon_size);
        icons::draw(px, icon_for(*m), icon_r, fg, 1.7, ppp);
        let _: Color = fg;
    }
}

/// Tooltip pill rect for a cell centre and pill width: centred on the
/// cell, clamped inside the panel, floating above the mode row.
pub fn tooltip_rect(cell_cx: f32, w: f32, a: f32) -> Rect {
    let h = 32.0;
    let x = (cell_cx - w / 2.0).clamp(8.0, theme::PANEL_W - 8.0 - w);
    let rise = (1.0 - a.clamp(0.0, 1.0)) * 6.0;
    Rect::new(x, theme::MODE_Y - h - 9.0 + rise, w, h)
}

/// Dark glass pill above the hovered mode cell: mode name + temperature.
/// Fades in with a slight rise (`app.a_tooltip`), fades out on leave.
pub fn tooltip(px: &mut Pixmap, app: &App, ppp: f32) {
    let Some(i) = app.tooltip_mode else {
        return;
    };
    let a = app.a_tooltip.clamp(0.0, 1.0);
    if a <= 0.01 || app.sheet.is_some() {
        return;
    }
    let label = app.mode_tooltip(i);
    if label.is_empty() {
        return;
    }
    let fonts = crate::canvas::fonts();
    let line = text::shape(fonts, &label, 13.0, Family::Num);
    let w = line.advance + 30.0;
    let cell = hit::mode_rects()[i];
    let r = tooltip_rect(cell.center().x, w, a);
    let radius = r.h / 2.0;

    // Soft shadow, then the glass pill (same recipe as the toast,
    // a shade lighter so it reads as floating above the cards).
    round_rect(
        px,
        Rect::new(r.x, r.y + 6.0, r.w, r.h),
        radius,
        Color::from_rgba8(0, 0, 0, (0.38 * a * 255.0) as u8),
        None,
        ppp,
    );
    round_rect_vgrad(
        px,
        r,
        radius,
        theme::alpha(theme::ca(0x243343, 242), a),
        theme::alpha(theme::ca(0x151E29, 242), a),
        Some((theme::alpha(theme::white(38), a), 1.0)),
        ppp,
    );
    // Caret pointing at the cell, clamped inside the pill's flat span.
    let cx = cell.center().x.clamp(r.x + radius, r.right() - radius);
    let mut pb = PathBuilder::new();
    pb.move_to((cx - 5.0) * ppp, (r.bottom() - 1.0) * ppp);
    pb.line_to((cx + 5.0) * ppp, (r.bottom() - 1.0) * ppp);
    pb.line_to(cx * ppp, (r.bottom() + 4.5) * ppp);
    pb.close();
    if let Some(path) = pb.finish() {
        fill_path_paint(
            px,
            &path,
            &paint(theme::alpha(theme::ca(0x151E29, 242), a)),
        );
    }
    text::draw_centered(
        px,
        &line,
        r.center(),
        Anchor::Center,
        theme::alpha(theme::c(0xEAF2FA), a),
        ppp,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_clamped_inside_panel_at_edges() {
        let rects = hit::mode_rects();
        for i in [0usize, 6] {
            let r = tooltip_rect(rects[i].center().x, 120.0, 1.0);
            assert!(r.x >= 8.0, "left edge: {r:?}");
            assert!(r.right() <= theme::PANEL_W - 8.0, "right edge: {r:?}");
            assert!(r.bottom() < theme::MODE_Y, "above the row: {r:?}");
        }
        // Middle cell stays centred.
        let r = tooltip_rect(rects[3].center().x, 100.0, 1.0);
        assert!((r.center().x - rects[3].center().x).abs() < 0.01);
    }
}

//! Hit testing: which widget is under a point. Pure functions of the app's
//! layout so drawing and input agree by construction.

use crate::app::{App, Sheet, View};
use crate::geo::{Pos, Rect};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    Minimize,
    Gear,
    Ring,
    Power,
    Mode(usize),
    SheetOutside,
    ReserveConfirm,
    SlotTime(usize),
    SlotSwitch(usize),
    ReserveTempSlider,
    TimeCancel,
    TimeOk,
    WheelHour,
    WheelMin,
    Logout,
    Phone,
    Password,
    LoginSubmit,
    /// Inside a sheet but not on a control.
    SheetInside,
}

pub fn topbar_buttons() -> [(Rect, Hit); 3] {
    // Right to left: close, minimise, gear. Each 28×28.
    let cy = theme::TOPBAR_H / 2.0;
    let r = |x: f32| Rect::from_center(Pos::new(x, cy), 28.0, 28.0);
    [(r(theme::PANEL_W - 8.0 - 14.0), Hit::Close), (r(theme::PANEL_W - 8.0 - 28.0 - 14.0), Hit::Minimize), (r(theme::PANEL_W - 8.0 - 56.0 - 14.0), Hit::Gear)]
}

pub fn mode_rects() -> [Rect; 7] {
    let n = 7.0;
    let w = (theme::PANEL_W - theme::MODE_PAD * 2.0 - theme::MODE_GAP * (n - 1.0)) / n;
    std::array::from_fn(|i| {
        Rect::new(
            theme::MODE_PAD + i as f32 * (w + theme::MODE_GAP),
            theme::MODE_Y,
            w,
            theme::MODE_H,
        )
    })
}

pub fn power_rect() -> Rect {
    Rect::from_center(Pos::new(theme::PANEL_W / 2.0, theme::POWER_CY), theme::POWER_R * 2.0, theme::POWER_R * 2.0)
}

/// Unified reservation temperature card (below the 确认 row): label +
/// value on top, gradient slider underneath.
pub fn reserve_temp_row(sheet: Rect) -> Rect {
    Rect::new(sheet.x + 18.0, sheet.y + 48.0, sheet.w - 36.0, 72.0)
}

/// Slider track inside the temperature card.
pub fn reserve_temp_track(row: Rect) -> Rect {
    Rect::new(row.x + 18.0, row.y + 47.0, row.w - 36.0, 5.0)
}

/// Fat hit area around the track so the thumb is easy to grab.
pub fn reserve_temp_slider_hit(row: Rect) -> Rect {
    let t = reserve_temp_track(row);
    Rect::new(t.x - 6.0, t.center().y - 15.0, t.w + 12.0, 30.0)
}

/// Temperature (35..=75) for a pointer x on the track.
pub fn temp_from_slider_x(track: Rect, x: f32) -> u32 {
    let f = ((x - track.x) / track.w).clamp(0.0, 1.0);
    (35.0 + f * 40.0).round().clamp(35.0, 75.0) as u32
}

/// Thumb centre x for a temperature.
pub fn slider_x_from_temp(track: Rect, temp: u32) -> f32 {
    track.x + (temp.clamp(35, 75) - 35) as f32 / 40.0 * track.w
}

/// Where the reservation sheet's three slot rows are.
pub fn slot_rows(sheet: Rect) -> [Rect; 3] {
    // confirm row, unified-temp row, then 44-high rows with 8 gap.
    let y0 = sheet.y + 128.0;
    std::array::from_fn(|k| Rect::new(sheet.x + 18.0, y0 + k as f32 * 52.0, sheet.w - 36.0, 44.0))
}

/// Time button, switch — in that order.
pub fn slot_parts(row: Rect) -> [Rect; 2] {
    let cy = row.center().y;
    let time = Rect::new(row.x + 14.0, cy - 14.0, 92.0, 28.0);
    let sw = Rect::from_center(Pos::new(row.right() - 14.0 - 21.0, cy), 42.0, 24.0);
    [time, sw]
}

pub fn wheel_rects(sheet: Rect) -> (Rect, Rect) {
    let col_w = 74.0;
    let gap = 20.0;
    let total = col_w * 2.0 + gap;
    let x0 = sheet.center().x - total / 2.0;
    let top = sheet.y + 44.0;
    (
        Rect::new(x0, top, col_w, 150.0),
        Rect::new(x0 + col_w + gap, top, col_w, 150.0),
    )
}

pub fn test(app: &App, p: Pos) -> Option<Hit> {
    // Top bar buttons are always on top.
    for (r, h) in topbar_buttons() {
        if r.contains(p) {
            return Some(h);
        }
    }
    if app.view == View::Login {
        let (phone, pwd) = app.login_fields();
        if phone.contains(p) {
            return Some(Hit::Phone);
        }
        if pwd.contains(p) {
            return Some(Hit::Password);
        }
        let b = login_button(pwd);
        if b.contains(p) {
            return Some(Hit::LoginSubmit);
        }
        return None;
    }
    if let Some(sheet) = app.sheet_rect() {
        match app.sheet.as_ref().unwrap() {
            Sheet::Reserve => {
                if sheet.contains(p) {
                    let confirm = Rect::new(sheet.right() - 18.0 - 48.0, sheet.y + 18.0, 48.0, 22.0);
                    if confirm.contains(p) {
                        return Some(Hit::ReserveConfirm);
                    }
                    if reserve_temp_slider_hit(reserve_temp_row(sheet)).contains(p) {
                        return Some(Hit::ReserveTempSlider);
                    }
                    for (k, row) in slot_rows(sheet).iter().enumerate() {
                        if row.contains(p) {
                            for (r, h) in slot_parts(*row)
                                .into_iter()
                                .zip([Hit::SlotTime(k), Hit::SlotSwitch(k)])
                            {
                                if r.contains(p) {
                                    return Some(h);
                                }
                            }
                        }
                    }
                    return Some(Hit::SheetInside);
                }
                return Some(Hit::SheetOutside);
            }
            Sheet::Time { .. } => {
                if sheet.contains(p) {
                    let w = (sheet.w - 36.0 - 10.0) / 2.0;
                    let y = sheet.bottom() - 18.0 - 40.0;
                    let cancel = Rect::new(sheet.x + 18.0, y, w, 40.0);
                    let ok = Rect::new(sheet.x + 18.0 + w + 10.0, y, w, 40.0);
                    if cancel.contains(p) {
                        return Some(Hit::TimeCancel);
                    }
                    if ok.contains(p) {
                        return Some(Hit::TimeOk);
                    }
                    let (h, m) = wheel_rects(sheet);
                    if h.contains(p) {
                        return Some(Hit::WheelHour);
                    }
                    if m.contains(p) {
                        return Some(Hit::WheelMin);
                    }
                    return Some(Hit::SheetInside);
                }
                return Some(Hit::SheetOutside);
            }
            Sheet::Settings => {
                if sheet.contains(p) {
                    let logout = Rect::new(sheet.x + 18.0, sheet.bottom() - 18.0 - 44.0, sheet.w - 36.0, 44.0);
                    if logout.contains(p) {
                        return Some(Hit::Logout);
                    }
                    return Some(Hit::SheetInside);
                }
                return Some(Hit::SheetOutside);
            }
        }
    }
    if power_rect().contains(p) {
        return Some(Hit::Power);
    }
    for (i, r) in mode_rects().iter().enumerate() {
        if r.contains(p) {
            return Some(Hit::Mode(i));
        }
    }
    let ring = app.ring_rect();
    // Only the band around the ring, not the whole box (the centre shows
    // text and must not be a drag target).
    let c = ring.center();
    let d = p.dist(c);
    if (theme::RING_R - 18.0..=theme::RING_R + 18.0).contains(&d) {
        return Some(Hit::Ring);
    }
    None
}

pub fn login_button(pwd: Rect) -> Rect {
    Rect::new(pwd.x, pwd.bottom() + 12.0 + 18.0 + 8.0, pwd.w, 46.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_sheet_geometry_fits() {
        let sheet = Rect::new(10.0, 500.0 - 10.0 - 292.0, 320.0, 292.0);
        let temp = reserve_temp_row(sheet);
        let rows = slot_rows(sheet);
        assert!(temp.bottom() <= rows[0].y, "temp card above slots");
        assert!(rows[2].bottom() <= sheet.bottom() - 10.0, "slots inside sheet");
        let track = reserve_temp_track(temp);
        assert!(track.left() > temp.left() && track.right() < temp.right());
        assert_eq!(temp_from_slider_x(track, track.left() - 50.0), 35);
        assert_eq!(temp_from_slider_x(track, track.right() + 50.0), 75);
        assert_eq!(temp_from_slider_x(track, track.center().x), 55);
        assert!((slider_x_from_temp(track, 55) - track.center().x).abs() < 0.01);
        for row in rows {
            let [time, sw] = slot_parts(row);
            assert!(time.right() < sw.left(), "time and switch do not overlap");
        }
    }
}

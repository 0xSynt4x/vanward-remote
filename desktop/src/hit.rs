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
    SlotDec(usize),
    SlotInc(usize),
    SlotSwitch(usize),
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

/// Where the reservation sheet's three rows are (sheet-relative → absolute).
pub fn slot_rows(sheet: Rect) -> [Rect; 3] {
    // 18 padding + 22 confirm row + 14 gap, then 44-high rows with 8 gap.
    let y0 = sheet.y + 18.0 + 22.0 + 14.0;
    std::array::from_fn(|k| Rect::new(sheet.x + 18.0, y0 + k as f32 * 52.0, sheet.w - 36.0, 44.0))
}

/// Time button, − , + , switch — in that order.
pub fn slot_parts(row: Rect) -> [Rect; 4] {
    let cy = row.center().y;
    let time = Rect::new(row.x + 14.0, cy - 14.0, 72.0, 28.0);
    let tx = time.right() + 12.0;
    let dec = Rect::from_center(Pos::new(tx + 11.0, cy), 22.0, 22.0);
    // value width ~38 at 13px
    let val_w = 38.0;
    let inc = Rect::from_center(Pos::new(tx + 22.0 + 7.0 + val_w + 7.0 + 11.0, cy), 22.0, 22.0);
    let sw = Rect::from_center(Pos::new(row.right() - 14.0 - 21.0, cy), 42.0, 24.0);
    [time, dec, inc, sw]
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
                    for (k, row) in slot_rows(sheet).iter().enumerate() {
                        if row.contains(p) {
                            for (r, h) in slot_parts(*row).into_iter().zip([
                                Hit::SlotTime(k),
                                Hit::SlotDec(k),
                                Hit::SlotInc(k),
                                Hit::SlotSwitch(k),
                            ]) {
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

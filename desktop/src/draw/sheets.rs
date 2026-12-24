//! Bottom sheets (reservation, time picker, settings) and the login page.
//! Sheets rise from the bottom over a dimmed panel; the reservation sheet
//! has no title and no footer — just 确认 top-right and the three slots.

use super::{circle, fill_circle, fill_rect, round_rect, round_rect_vgrad, stroke_path, text_at};
use crate::app::{App, Sheet};
use crate::geo::{Pos, Rect};
use crate::hit::{self, Hit};
use crate::icons;
use crate::text::{Anchor, Family};
use crate::theme;
use heater_runtime::Conn;
use tiny_skia::{Color, Pixmap};

fn sheet_card(px: &mut Pixmap, r: Rect, ppp: f32) {
    // Shadow + gradient card + border.
    round_rect(
        px,
        Rect::new(r.x, r.y + 14.0, r.w, r.h),
        theme::RADIUS_SHEET,
        Color::from_rgba8(0, 0, 0, 110),
        None,
        ppp,
    );
    round_rect_vgrad(
        px,
        r,
        theme::RADIUS_SHEET,
        theme::c(0x1D2736),
        theme::c(0x151E2A),
        Some((theme::white(26), 1.0)),
        ppp,
    );
}

pub fn overlay(px: &mut Pixmap, app: &App, ppp: f32) {
    let Some(sheet) = app.sheet_rect() else {
        return;
    };
    // Dim everything under the sheet (rgba(6,10,15,.55), no blur on CPU).
    let a = (0.55 * app.a_dim.clamp(0.0, 1.0) * 255.0) as u32;
    if a > 0 {
        let inv = 255 - a;
        for px4 in px.data_mut().chunks_exact_mut(4) {
            px4[0] = ((6 * a + px4[0] as u32 * inv) / 255) as u8;
            px4[1] = ((10 * a + px4[1] as u32 * inv) / 255) as u8;
            px4[2] = ((15 * a + px4[2] as u32 * inv) / 255) as u8;
        }
    }
    sheet_card(px, sheet, ppp);
    match app.sheet.as_ref().unwrap() {
        Sheet::Reserve => reserve(px, app, sheet, ppp),
        Sheet::Time { .. } => time_picker(px, app, sheet, ppp),
        Sheet::Settings => settings(px, app, sheet, ppp),
    }
}

fn reserve(px: &mut Pixmap, app: &App, sheet: Rect, ppp: f32) {
    // 确认 top-right, no title.
    let hovered = app.hover == Some(Hit::ReserveConfirm);
    text_at(
        px,
        "确认",
        15.0,
        Family::Cjk,
        Pos::new(sheet.right() - 18.0, sheet.y + 29.0),
        Anchor::Right,
        if hovered {
            theme::c(0xC4ECFA)
        } else {
            theme::c(0x8FD4EC)
        },
        ppp,
    );
    let Some(draft) = app.draft else { return };
    for (k, row) in hit::slot_rows(sheet).into_iter().enumerate() {
        let slot = draft[k];
        let on_t = app.sw_anim[k].clamp(0.0, 1.0);
        if on_t > 0.01 {
            round_rect_vgrad(
                px,
                row,
                theme::RADIUS_CARD,
                theme::alpha(theme::ca(0x6FC3DF, 31), on_t),
                theme::alpha(theme::ca(0x6FC3DF, 13), on_t),
                Some((theme::alpha(theme::ca(0x6FC3DF, 77), on_t), 1.0)),
                ppp,
            );
        }
        if on_t < 0.99 {
            round_rect(
                px,
                row,
                theme::RADIUS_CARD,
                theme::alpha(theme::white(10), 1.0 - on_t),
                Some((theme::alpha(theme::white(15), 1.0 - on_t), 1.0)),
                ppp,
            );
        }
        let [time_r, dec_r, inc_r, sw_r] = hit::slot_parts(row);
        let cy = row.center().y;
        // Time (locked while the slot is on).
        if app.hover == Some(Hit::SlotTime(k)) && !slot.on {
            round_rect(px, time_r, 8.0, theme::white(18), None, ppp);
        }
        text_at(
            px,
            &slot.time.to_string(),
            21.0,
            Family::NumLight,
            Pos::new(time_r.x + 4.0, cy),
            Anchor::Left,
            theme::c(0xEEF4FA),
            ppp,
        );
        // Temperature − value + (dimmed + locked while on).
        let ctl_a = 1.0 - 0.7 * on_t;
        for (r, icon, h) in [
            (dec_r, icons::MINUS, Hit::SlotDec(k)),
            (inc_r, icons::PLUS, Hit::SlotInc(k)),
        ] {
            let hov = app.hover == Some(h) && !slot.on;
            let bg = if hov {
                theme::white(26)
            } else {
                theme::white(10)
            };
            fill_circle(px, r.center(), 11.0, theme::alpha(bg, ctl_a), ppp);
            stroke_path(
                px,
                &circle(r.center().x * ppp, cy * ppp, 10.5 * ppp),
                theme::alpha(theme::white(26), ctl_a),
                ppp,
            );
            icons::draw(
                px,
                icon,
                Rect::from_center(r.center(), 13.0, 13.0),
                theme::alpha(theme::c(0xC9D8E8), ctl_a),
                1.7,
                ppp,
            );
        }
        let val_cx = (dec_r.right() + inc_r.left()) / 2.0;
        text_at(
            px,
            &format!("{}℃", slot.temp),
            13.0,
            Family::Num,
            Pos::new(val_cx, cy),
            Anchor::Center,
            theme::alpha(theme::c(0x9DB2C7), ctl_a),
            ppp,
        );
        // Switch: 42×24 track, 18px knob.
        let track = Rect::from_center(sw_r.center(), 42.0, 24.0);
        let off_c = theme::white(31);
        super::round_rect_hgrad(
            px,
            track,
            12.0,
            theme::lerp(off_c, theme::c(0x4A90C4), on_t),
            theme::lerp(off_c, theme::c(0x6FC3DF), on_t),
            ppp,
        );
        let knob_x = track.x + 3.0 + 9.0 + 18.0 * on_t;
        if on_t > 0.01 {
            fill_circle(
                px,
                Pos::new(knob_x, cy + 2.0),
                9.5,
                Color::from_rgba8(0, 0, 0, (0.30 * on_t * 255.0) as u8),
                ppp,
            );
        }
        let knob_c = theme::lerp(theme::c(0xAEBDD0), Color::WHITE, on_t);
        fill_circle(px, Pos::new(knob_x, cy), 9.0, knob_c, ppp);
    }
}

fn time_picker(px: &mut Pixmap, app: &App, sheet: Rect, ppp: f32) {
    text_at(
        px,
        "预约时间",
        14.5,
        Family::Cjk,
        Pos::new(sheet.x + 18.0, sheet.y + 24.0),
        Anchor::Left,
        theme::c(0xC9D8E8),
        ppp,
    );
    let (hour_r, min_r) = hit::wheel_rects(sheet);
    // Selection band behind the centre row.
    let band = Rect::new(
        hour_r.x - 6.0,
        hour_r.center().y - 19.0,
        min_r.right() - hour_r.x + 12.0,
        38.0,
    );
    round_rect(
        px,
        band,
        10.0,
        theme::white(10),
        Some((theme::white(15), 1.0)),
        ppp,
    );
    draw_wheel(px, hour_r, app.wheel_h, 24, ppp);
    draw_wheel(px, min_r, app.wheel_m, 60, ppp);
    text_at(
        px,
        ":",
        22.0,
        Family::Num,
        Pos::new((hour_r.right() + min_r.left()) / 2.0, hour_r.center().y),
        Anchor::Center,
        theme::c(0x71859C),
        ppp,
    );

    // 取消 / 确定
    let w = (sheet.w - 36.0 - 10.0) / 2.0;
    let y = sheet.bottom() - 18.0 - 40.0;
    let cancel = Rect::new(sheet.x + 18.0, y, w, 40.0);
    let ok = Rect::new(sheet.x + 18.0 + w + 10.0, y, w, 40.0);
    round_rect(
        px,
        cancel,
        12.0,
        theme::white(13),
        Some((theme::white(26), 1.0)),
        ppp,
    );
    text_at(
        px,
        "取消",
        14.5,
        Family::Cjk,
        cancel.center(),
        Anchor::Center,
        theme::c(0xAEBDD0),
        ppp,
    );
    round_rect_vgrad(
        px,
        ok,
        12.0,
        theme::c(0x5798C4),
        theme::c(0x3F7CAB),
        None,
        ppp,
    );
    text_at(
        px,
        "确定",
        14.5,
        Family::Cjk,
        ok.center(),
        Anchor::Center,
        Color::WHITE,
        ppp,
    );
}

/// One scrolling column: rows 38px, centre selected, edges faded (mask).
fn draw_wheel(px: &mut Pixmap, col: Rect, value: f32, count: i32, ppp: f32) {
    let cy = col.center().y;
    let centre = value.round() as i32;
    for d in -3..=3i32 {
        let v = centre + d;
        if v < 0 || v >= count {
            continue;
        }
        let y = cy + (v as f32 - value) * 38.0;
        if y < col.y - 10.0 || y > col.bottom() + 10.0 {
            continue;
        }
        let dist = (v as f32 - value).abs();
        let sel = (1.0 - dist).clamp(0.0, 1.0);
        let fade = (1.0 - (dist - 1.0).max(0.0) / 2.2).clamp(0.0, 1.0);
        let size = 19.0 + 4.0 * sel;
        let col_c = theme::lerp(theme::c(0x5D7189), Color::WHITE, sel);
        text_at(
            px,
            &format!("{v:02}"),
            size,
            Family::NumLight,
            Pos::new(col.center().x, y),
            Anchor::Center,
            theme::alpha(col_c, fade),
            ppp,
        );
    }
}

fn settings(px: &mut Pixmap, app: &App, sheet: Rect, ppp: f32) {
    text_at(
        px,
        "设 备",
        14.5,
        Family::Cjk,
        Pos::new(sheet.x + 18.0, sheet.y + 24.0),
        Anchor::Left,
        theme::c(0xC9D8E8),
        ppp,
    );
    let row = Rect::new(sheet.x + 18.0, sheet.y + 38.0, sheet.w - 36.0, 52.0);
    round_rect(px, row, 12.0, theme::white(10), None, ppp);
    let icon_r = Rect::from_center(Pos::new(row.x + 22.0, row.center().y), 20.0, 20.0);
    icons::draw_path(px, icons::DEVICE_BODY, icon_r, theme::c(0x6FC3DF), 1.7, ppp);
    icons::draw(px, icons::DEVICE, icon_r, theme::c(0x6FC3DF), 1.7, ppp);
    let name = if app.device_name.is_empty() {
        "万和电热水器".to_string()
    } else {
        app.device_name.clone()
    };
    text_at(
        px,
        &name,
        14.0,
        Family::Cjk,
        Pos::new(row.x + 44.0, row.y + 17.0),
        Anchor::Left,
        theme::c(0xE6EEF6),
        ppp,
    );
    let conn = match app.conn() {
        Conn::Connected => "已连接",
        Conn::Connecting => "连接中",
        Conn::Disconnected => "已断开",
    };
    let sub = if app.account.is_empty() {
        conn.to_string()
    } else {
        format!("{} · {}", app.account, conn)
    };
    text_at(
        px,
        &sub,
        12.0,
        Family::Cjk,
        Pos::new(row.x + 44.0, row.y + 36.0),
        Anchor::Left,
        theme::c(0x71859C),
        ppp,
    );

    let logout = Rect::new(
        sheet.x + 18.0,
        sheet.bottom() - 18.0 - 44.0,
        sheet.w - 36.0,
        44.0,
    );
    let hov = app.hover == Some(Hit::Logout);
    round_rect(
        px,
        logout,
        12.0,
        theme::ca(0xE08A8A, if hov { 46 } else { 26 }),
        Some((theme::ca(0xE08A8A, 71), 1.0)),
        ppp,
    );
    text_at(
        px,
        "退出登录",
        14.5,
        Family::Cjk,
        logout.center(),
        Anchor::Center,
        theme::c(0xEDA9A9),
        ppp,
    );
}

// ---- Login ---------------------------------------------------------------------

pub fn login(px: &mut Pixmap, app: &App, ppp: f32) {
    // Logo tile.
    let logo = Rect::from_center(Pos::new(170.0, 64.0 + 29.0), 58.0, 58.0);
    round_rect(
        px,
        Rect::new(logo.x, logo.y + 10.0, logo.w, logo.h),
        18.0,
        Color::from_rgba8(0, 0, 0, 70),
        None,
        ppp,
    );
    round_rect_vgrad(
        px,
        logo,
        18.0,
        theme::ca(0x6FC3DF, 64),
        theme::ca(0x4A90C4, 26),
        Some((theme::ca(0x6FC3DF, 89), 1.0)),
        ppp,
    );
    icons::draw(
        px,
        icons::DROP,
        Rect::from_center(logo.center(), 30.0, 30.0),
        theme::c(0x8FD4EC),
        1.6,
        ppp,
    );

    text_at(
        px,
        "热水器遥控",
        18.5,
        Family::Cjk,
        Pos::new(170.0, 64.0 + 58.0 + 16.0 + 10.0),
        Anchor::Center,
        theme::c(0xEEF4FA),
        ppp,
    );
    text_at(
        px,
        "万和电热水器 · 远程控制",
        12.0,
        Family::Cjk,
        Pos::new(170.0, 64.0 + 58.0 + 16.0 + 20.0 + 12.0),
        Anchor::Center,
        theme::c(0x71859C),
        ppp,
    );

    let (phone_r, pwd_r) = app.login_fields();
    field(
        px,
        app,
        phone_r,
        Hit::Phone,
        &app.phone,
        "手机号",
        false,
        ppp,
    );
    field(
        px,
        app,
        pwd_r,
        Hit::Password,
        &app.password,
        "密码",
        true,
        ppp,
    );

    if !app.login_err.is_empty() {
        text_at(
            px,
            &app.login_err,
            13.0,
            Family::Cjk,
            Pos::new(170.0, pwd_r.bottom() + 16.0),
            Anchor::Center,
            theme::c(0xEDA9A9),
            ppp,
        );
    }

    let btn = hit::login_button(pwd_r);
    round_rect(
        px,
        Rect::new(btn.x, btn.y + 8.0, btn.w, btn.h),
        13.0,
        Color::from_rgba8(0, 0, 0, 80),
        None,
        ppp,
    );
    round_rect_vgrad(
        px,
        btn,
        13.0,
        theme::c(0x5DA0CB),
        theme::c(0x4079A8),
        None,
        ppp,
    );
    let label = if app.logging_in {
        "登录中…"
    } else {
        "登 录"
    };
    text_at(
        px,
        label,
        15.0,
        Family::Cjk,
        btn.center(),
        Anchor::Center,
        Color::WHITE,
        ppp,
    );
}

fn field(
    px: &mut Pixmap,
    app: &App,
    r: Rect,
    hit_id: Hit,
    value: &str,
    placeholder: &str,
    secret: bool,
    ppp: f32,
) {
    let focused = app.focus == Some(hit_id);
    if focused {
        round_rect(px, r.inflate(3.0), 16.0, theme::ca(0x6FC3DF, 31), None, ppp);
    }
    round_rect(
        px,
        r,
        13.0,
        if focused {
            theme::ca(0x6FC3DF, 15)
        } else {
            theme::white(11)
        },
        Some((
            (if focused {
                theme::ca(0x6FC3DF, 140)
            } else {
                theme::white(23)
            }),
            1.0,
        )),
        ppp,
    );
    let icon_r = Rect::from_center(Pos::new(r.x + 22.0, r.center().y), 16.0, 16.0);
    let icon_c = theme::c(0x5D7189);
    if secret {
        icons::draw_path(px, icons::LOCK_BODY, icon_r, icon_c, 1.7, ppp);
        icons::draw(px, icons::LOCK, icon_r, icon_c, 1.7, ppp);
    } else {
        icons::draw_path(px, icons::PHONE_BODY, icon_r, icon_c, 1.7, ppp);
        icons::draw(px, icons::PHONE, icon_r, icon_c, 1.7, ppp);
    }
    let tx = r.x + 40.0;
    if value.is_empty() {
        text_at(
            px,
            placeholder,
            15.0,
            Family::Cjk,
            Pos::new(tx, r.center().y),
            Anchor::Left,
            theme::c(0x54657A),
            ppp,
        );
    } else {
        let shown = if secret {
            "•".repeat(value.chars().count())
        } else {
            value.to_string()
        };
        let w = text_at(
            px,
            &shown,
            14.0,
            Family::Num,
            Pos::new(tx, r.center().y),
            Anchor::Left,
            theme::c(0xEEF4FA),
            ppp,
        );
        if focused {
            fill_rect(
                px,
                Rect::new(tx + w + 2.0, r.center().y - 8.0, 1.5, 16.0),
                theme::c(0x8FD4EC),
                ppp,
            );
        }
    }
}

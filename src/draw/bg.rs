//! Background (vertical gradient + top cool sheen + bottom water glow +
//! ring soft disc) and the temperature ring with its centre text.
//!
//! Everything is composited in sRGB space, exactly like the CSS design:
//! interpolating the base gradient in linear light made the panel visibly
//! darker than the design, and adding the bottom glow in linear light
//! washed it out. The static geometry (base colour, sheen/glow/disc alpha
//! maps) is precomputed once per size; a frame is then one integer
//! composite pass with no `powf`/`sqrt` per pixel.
//!
//! The arc is a single polyline stroked with a linear-gradient shader
//! (bottom-left deep → top-right light, as in the SVG), plus three wider,
//! fainter strokes for the halo — 4 path calls instead of ~550.

use super::{circle, fill_circle, fill_rect, grad_paint, stroke_path, stroke_path_paint};
use crate::app::App;
use crate::canvas::fonts;
use crate::geo::{Pos, Rect};
use crate::icons;
use crate::text::{self, Anchor, Family};
use crate::theme;
use std::cell::RefCell;
use tiny_skia::{Color, PathBuilder, Pixmap};

const TAU: f32 = std::f32::consts::TAU;

// ---- Background --------------------------------------------------------------

struct BgTables {
    w: u32,
    h: u32,
    ppp_bits: u32,
    /// Base gradient colour per pixel (sRGB).
    base: Vec<[u8; 3]>,
    /// Top sheen alpha 0..=255 per pixel.
    sheen: Vec<u8>,
    /// Bottom-glow geometry factor 0..=255 per pixel (× glow alpha).
    glow: Vec<u8>,
    /// Ring soft-disc alpha 0..=255 per pixel.
    disc: Vec<u8>,
}

thread_local! {
    static TABLES: RefCell<Option<BgTables>> = const { RefCell::new(None) };
}

fn base_at(t: f32) -> [u8; 3] {
    // #161e2a 0 → #10151e 55% → #0d1219 100%, interpolated in sRGB (CSS).
    let a = [22.0f32, 30.0, 42.0];
    let b = [16.0f32, 21.0, 30.0];
    let c = [13.0f32, 18.0, 25.0];
    let (from, to, f) = if t < 0.55 {
        (a, b, t / 0.55)
    } else {
        (b, c, (t - 0.55) / 0.45)
    };
    let m = |i: usize| (from[i] + (to[i] - from[i]) * f).round() as u8;
    [m(0), m(1), m(2)]
}

fn build_tables(w: u32, h: u32, ppp: f32) -> BgTables {
    let (pw, ph) = (theme::PANEL_W, theme::PANEL_H);
    let n = (w * h) as usize;
    let mut t = BgTables {
        w,
        h,
        ppp_bits: ppp.to_bits(),
        base: vec![[0; 3]; n],
        sheen: vec![0; n],
        glow: vec![0; n],
        disc: vec![0; n],
    };
    // Sheen: radial-gradient(420px 240px at 50% -60px, rgba(111,195,223,.13), transparent 65%)
    let (sx, sy, srx, sry) = (pw * 0.5, -60.0f32, 420.0f32, 240.0f32);
    // Bottom glow: box left/right -20%, bottom -130, height 210;
    // radial-gradient(50% 100% at 50% 100%, glow, transparent 70%).
    let (gx, gy, grx, gry) = (pw * 0.5, ph + 130.0, pw * 0.7, 210.0f32);
    // Soft disc: SVG radialGradient cx .5 cy .38 r .75 of the 216 ring box,
    // clipped to the r=88 disc; stops .055 → .018 @70% → 0.
    let ring_cy = theme::TOPBAR_H + 2.0 + theme::RING_BOX / 2.0;
    let (dcx, dcy, dr) = (
        pw * 0.5,
        theme::TOPBAR_H + 2.0 + theme::RING_BOX * 0.38,
        theme::RING_BOX * 0.75,
    );
    let mut i = 0;
    for y in 0..h {
        let py = (y as f32 + 0.5) / ppp;
        let base = base_at((py / ph).clamp(0.0, 1.0));
        for x in 0..w {
            let pxx = (x as f32 + 0.5) / ppp;
            t.base[i] = base;
            let r = (((pxx - sx) / srx).powi(2) + ((py - sy) / sry).powi(2)).sqrt();
            t.sheen[i] = if r >= 0.65 {
                0
            } else {
                (0.13 * (1.0 - r / 0.65) * 255.0) as u8
            };
            let er = (((pxx - gx) / grx).powi(2) + ((py - gy) / gry).powi(2)).sqrt();
            t.glow[i] = if er >= 0.70 {
                0
            } else {
                ((1.0 - er / 0.70) * 255.0) as u8
            };
            let dd = (pxx - dcx).hypot(py - dcy);
            let inside = (pxx - pw * 0.5).hypot(py - ring_cy) <= theme::RING_R_DISC;
            t.disc[i] = if !inside {
                0
            } else {
                let f = (dd / dr).clamp(0.0, 1.0);
                let a = if f < 0.7 {
                    0.055 + (0.018 - 0.055) * (f / 0.7)
                } else {
                    0.018 * (1.0 - (f - 0.7) / 0.3)
                };
                (a * 255.0) as u8
            };
            i += 1;
        }
    }
    t
}

/// One composite pass: base + sheen + bottom glow + soft disc, in sRGB.
pub fn background(px: &mut Pixmap, app: &App, ppp: f32) {
    let (w, h) = (px.width(), px.height());
    TABLES.with(|cell| {
        let mut slot = cell.borrow_mut();
        let stale = slot.as_ref().is_none_or(|t| {
            t.w != w || t.h != h || t.ppp_bits != ppp.to_bits()
        });
        if stale {
            *slot = Some(build_tables(w, h, ppp));
        }
        let t = slot.as_ref().unwrap();
        let sheen_c = [111u32, 195, 223];
        let g = app.a_glow_bottom;
        let glow_c = [
            (g.red() * 255.0) as u32,
            (g.green() * 255.0) as u32,
            (g.blue() * 255.0) as u32,
        ];
        let glow_a = (g.alpha() * 255.0) as u32;
        let data = px.data_mut();
        for i in 0..t.base.len() {
            let mut c = [
                t.base[i][0] as u32,
                t.base[i][1] as u32,
                t.base[i][2] as u32,
            ];
            let sa = t.sheen[i] as u32;
            if sa > 0 {
                for k in 0..3 {
                    c[k] = (c[k] * (255 - sa) + sheen_c[k] * sa) / 255;
                }
            }
            let ga = t.glow[i] as u32 * glow_a / 255;
            if ga > 0 {
                for k in 0..3 {
                    c[k] = (c[k] * (255 - ga) + glow_c[k] * ga) / 255;
                }
            }
            let da = if app.view == crate::app::View::Main {
                t.disc[i] as u32
            } else {
                0
            };
            if da > 0 {
                for ch in c.iter_mut() {
                    *ch = (*ch * (255 - da) + 255 * da) / 255;
                }
            }
            let o = i * 4;
            data[o] = c[0] as u8;
            data[o + 1] = c[1] as u8;
            data[o + 2] = c[2] as u8;
            data[o + 3] = 255;
        }
    });
}

// ---- Ring -----------------------------------------------------------------------

/// Point on the ring at `frac` of a full turn, clockwise from 12 o'clock.
pub fn ring_point(c: Pos, r: f32, frac: f32) -> Pos {
    let a = frac * TAU;
    Pos::new(c.x + r * a.sin(), c.y - r * a.cos())
}

pub fn ring(px: &mut Pixmap, app: &App, ppp: f32) {
    let rect = app.ring_rect();
    let c = rect.center();
    let (cx, cy) = (c.x * ppp, c.y * ppp);
    let r = theme::RING_R;
    let dim = 1.0 - app.a_off * 0.75;

    // Hairline at r=84: rgba(255,255,255,.05).
    stroke_path(
        px,
        &circle(cx, cy, theme::RING_R_HAIR * ppp),
        Color::from_rgba8(255, 255, 255, 13),
        ppp,
    );
    // Track: full circle rgba(255,255,255,.06), 3.5 wide.
    stroke_path(
        px,
        &circle(cx, cy, r * ppp),
        Color::from_rgba8(255, 255, 255, 15),
        theme::RING_STROKE * ppp,
    );

    let frac = app.a_arc_frac;
    if frac <= 0.002 {
        return;
    }
    // One polyline for the whole arc; the gradient shader colours it.
    let steps = ((frac * 128.0).ceil() as usize).clamp(2, 128);
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let p = ring_point(c, r, frac * i as f32 / steps as f32);
        if i == 0 {
            pb.move_to(p.x * ppp, p.y * ppp);
        } else {
            pb.line_to(p.x * ppp, p.y * ppp);
        }
    }
    let Some(path) = pb.finish() else { return };

    // Halo (drop-shadow 0 0 6px): wider, fainter strokes of the same path.
    let halo_col = theme::lerp(app.a_arc_lo, app.a_arc_hi, 0.6);
    for (spread, a) in [(5.0f32, 0.16f32), (10.0, 0.06), (17.0, 0.025)] {
        // Halo is soft by definition: no AA needed.
        let mut hp = super::paint(theme::alpha(halo_col, a * dim));
        hp.anti_alias = false;
        stroke_path_paint(px, &path, &hp, (theme::RING_STROKE + spread) * ppp);
    }

    // Arc gradient: bottom-left (deep) → top-right (light), SVG x1=0 y1=1 x2=1 y2=0.
    let mid = theme::lerp(app.a_arc_lo, app.a_arc_hi, 0.55);
    let p = grad_paint(
        Pos::new(c.x - r, c.y + r),
        Pos::new(c.x + r, c.y - r),
        &[
            (0.0, theme::alpha(app.a_arc_lo, dim)),
            (0.55, theme::alpha(mid, dim)),
            (1.0, theme::alpha(app.a_arc_hi, dim)),
        ],
        ppp,
    );
    stroke_path_paint(px, &path, &p, theme::RING_STROKE * ppp);

    // Thumb: white dot at the arc end with a drop shadow. Hidden when the
    // mode's temperature is fixed (and in appointment mode / when off).
    if app.adjustable() {
        let tp = ring_point(c, r, frac);
        let (tx, ty) = (tp.x * ppp, tp.y * ppp);
        let tr = theme::THUMB_R * ppp;
        for (spread, a) in [(2.6f32, 0.08f32), (1.8, 0.14), (1.3, 0.22)] {
            fill_circle(
                px,
                Pos::new(tp.x, tp.y + 1.0),
                theme::THUMB_R * spread,
                Color::from_rgba8(0, 0, 0, (a * 255.0) as u8),
                ppp,
            );
        }
        if app.a_thumb_hot > 0.01 {
            fill_circle(
                px,
                tp,
                theme::THUMB_R * 2.2,
                theme::alpha(app.a_arc_hi, 0.6 * app.a_thumb_hot),
                ppp,
            );
        }
        fill_circle(px, tp, theme::THUMB_R, Color::WHITE, ppp);
        stroke_path(
            px,
            &circle(tx, ty, tr - ppp * 0.5),
            Color::from_rgba8(0, 0, 0, 51),
            ppp,
        );
    }
}

// ---- Centre text ----------------------------------------------------------------

/// Centre stack: state line, caption, big number, hairline rule, target line.
pub fn ring_text(px: &mut Pixmap, app: &App, ppp: f32) {
    let rect = app.ring_rect();
    let c = rect.center();
    let cx = c.x;
    let fonts = fonts();
    // CSS flex column, centred: state 16 + caption 15 + big 70 + rule 14 +
    // target 17 (+1px gaps) = 134; the big number's ink centre sits ~1px
    // below the ring centre.
    let y_state = c.y - 60.0;
    let y_cap = c.y - 40.0;
    let y_big = c.y + 1.0;
    let y_rule = c.y + 44.0;
    let y_target = c.y + 59.5;

    // State line: icon + spaced label, centred as one group.
    let (icon, label, color) = app.state_line();
    let label_line = text::shape(fonts, label, 12.0, Family::Cjk);
    let gap = 5.0;
    let total = 13.0 + gap + label_line.advance;
    let x0 = cx - total / 2.0;
    icons::draw(
        px,
        icon,
        Rect::new(x0, y_state - 6.5, 13.0, 13.0),
        color,
        1.7,
        ppp,
    );
    text::draw_centered(
        px,
        &label_line,
        Pos::new(x0 + 13.0 + gap, y_state),
        Anchor::Left,
        color,
        ppp,
    );

    // Caption: 当前水温 / 设定温度 (spaced by hand, letter-spacing .34em).
    let adjusting = app.a_show_target > 0.5;
    let cap = if adjusting {
        "设 定 温 度"
    } else {
        "当 前 水 温"
    };
    let cap_col = if adjusting {
        Color::from_rgba8(0xF0, 0xB1, 0x83, 255)
    } else {
        Color::from_rgba8(0x7E, 0x90, 0xA6, 255)
    };
    let cap_line = text::shape(fonts, cap, 11.5, Family::Cjk);
    text::draw_centered(
        px,
        &cap_line,
        Pos::new(cx, y_cap),
        Anchor::Center,
        cap_col,
        ppp,
    );

    // Warm halo behind the number while adjusting (text-shadow).
    if app.a_halo > 0.01 {
        for (radius, a) in [(58.0f32, 0.10f32), (42.0, 0.16), (29.0, 0.22)] {
            fill_circle(
                px,
                Pos::new(cx, y_big),
                radius,
                theme::alpha(theme::warm_mid(), a * (app.a_halo / 0.35)),
                ppp,
            );
        }
    }

    // Big number: digits only, ink centred on the ring centre; ℃ hangs off
    // the top-right and is not part of centring.
    let digits = format!("{:.0}", app.a_big_num);
    let big = text::shape(fonts, &digits, 70.0, Family::NumLight);
    text::draw_centered(
        px,
        &big,
        Pos::new(cx, y_big),
        Anchor::Center,
        app.a_big,
        ppp,
    );
    let deg = text::shape(fonts, "℃", 19.5, Family::Cjk);
    let ink_right = cx + big.ink.w / 2.0;
    text::draw_centered(
        px,
        &deg,
        Pos::new(ink_right + 3.0, y_big - 70.0 * 0.36 + 4.0),
        Anchor::Left,
        Color::from_rgba8(0x8F, 0xA4, 0xBA, 255),
        ppp,
    );

    // Hairline rule: transparent → white(.22) → transparent over 34 px.
    const N: usize = 16;
    for i in 0..N {
        let t0 = i as f32 / N as f32;
        let t1 = (i + 1) as f32 / N as f32;
        let a = (1.0 - (2.0 * (t0 + t1) * 0.5 - 1.0).abs()).powi(2) * 0.22;
        let seg = Rect::new(cx - 17.0 + 34.0 * t0, y_rule, 34.0 * (t1 - t0) + 0.5, 1.0);
        fill_rect(
            px,
            seg,
            Color::from_rgba8(255, 255, 255, (a * 255.0) as u8),
            ppp,
        );
    }

    // Target line: coloured segments with a 3 px gap.
    let segs = app.target_line();
    let lines: Vec<_> = segs
        .iter()
        .map(|(s, col, is_num)| {
            let l = text::shape(
                fonts,
                s,
                13.0,
                if *is_num { Family::Num } else { Family::Cjk },
            );
            (l, *col)
        })
        .collect();
    let gap = 3.0;
    let total: f32 = lines.iter().map(|(l, _)| l.advance).sum::<f32>()
        + gap * (lines.len().saturating_sub(1)) as f32;
    let mut x = cx - total / 2.0;
    for (l, col) in &lines {
        text::draw_centered(px, l, Pos::new(x, y_target), Anchor::Left, *col, ppp);
        x += l.advance + gap;
    }
}

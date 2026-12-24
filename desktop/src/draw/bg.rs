//! Background (vertical gradient + top cool sheen + bottom water glow) and
//! the temperature ring (track, gradient arc, halo, hairline, soft disc,
//! thumb) with the centre text.
//!
//! CPU techniques, per the brief:
//! * gradients/glows: computed per pixel in linear light, written straight
//!   into the pixmap (one pass over ~170k pixels)
//! * arc: 128 short stroked segments, colour from the ramp per segment
//! * halo: the same arc stroked again wider and fainter, several passes
//! * soft disc: stacked concentric circles with decreasing alpha

use crate::app::{App, Heat};
use crate::canvas::fonts;
use crate::geo::{Pos, Rect};
use crate::icons;
use crate::text::{self, Anchor, Family};
use crate::theme;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke};

const TAU: f32 = std::f32::consts::TAU;

#[inline]
fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn lin(c: Color) -> [f32; 3] {
    [srgb_to_linear(c.red()), srgb_to_linear(c.green()), srgb_to_linear(c.blue())]
}

// ---- tiny-skia helpers (the crate's own names, see its painter.rs) ---------

fn fill(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    p
}

fn fill_path(px: &mut Pixmap, path: &tiny_skia::Path, color: Color) {
    px.fill_path(path, &fill(color), FillRule::Winding, tiny_skia::Transform::identity(), None);
}

fn circle(cx: f32, cy: f32, r: f32) -> tiny_skia::Path {
    PathBuilder::from_circle(cx, cy, r.max(0.01)).expect("circle")
}

/// Stroke with round caps/joins (the design's `stroke-linecap: round`).
fn stroke_path(px: &mut Pixmap, path: &tiny_skia::Path, color: Color, width: f32) {
    let st = Stroke { width, miter_limit: 4.0, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, dash: None };
    px.stroke_path(path, &fill(color), &st, tiny_skia::Transform::identity(), None);
}

/// Axis-aligned rect in points → pixels.
fn px_rect(r: Rect, ppp: f32) -> tiny_skia::Rect {
    tiny_skia::Rect::from_xywh(r.x * ppp, r.y * ppp, r.w * ppp, r.h * ppp).expect("rect")
}

pub fn fill_rect(px: &mut Pixmap, r: Rect, color: Color, ppp: f32) {
    px.fill_rect(px_rect(r, ppp), &fill(color), tiny_skia::Transform::identity(), None);
}

/// Rounded-rect path (cubic quarter circles, k = 0.5523).
pub fn rounded_rect_path(r: tiny_skia::Rect, radius: f32) -> Option<tiny_skia::Path> {
    let k = 0.552_284_7 * radius;
    let (l, t, r, b) = (r.left(), r.top(), r.right(), r.bottom());
    let mut pb = PathBuilder::new();
    pb.move_to(l + radius, t);
    pb.line_to(r - radius, t);
    pb.cubic_to(r - radius + k, t, r, t + radius - k, r, t + radius);
    pb.line_to(r, b - radius);
    pb.cubic_to(r, b - radius + k, r - radius + k, b, r - radius, b);
    pb.line_to(l + radius, b);
    pb.cubic_to(l + radius - k, b, l, b - radius + k, l, b - radius);
    pb.line_to(l, t + radius);
    pb.cubic_to(l, t + radius - k, l + radius - k, t, l + radius, t);
    pb.close();
    pb.finish()
}

/// Rounded rect with fill and optional 1 px inside stroke.
pub fn round_rect(px: &mut Pixmap, r: Rect, radius: f32, fill_c: Color, stroke_c: Option<(Color, f32)>, ppp: f32) {
    let rect = px_rect(r, ppp);
    let Some(path) = rounded_rect_path(rect, radius * ppp) else { return };
    fill_path(px, &path, fill_c);
    if let Some((col, w)) = stroke_c {
        // Inside stroke: shrink by half the width.
        let inner = rect.inset(w * ppp * 0.5, w * ppp * 0.5).unwrap_or(rect);
        if let Some(p) = rounded_rect_path(inner, (radius - w * 0.5) * ppp) {
            stroke_path(px, &p, col, w * ppp);
        }
    }
}

// ---- Background --------------------------------------------------------------

/// Base gradient stops: `#161e2a` 0 → `#10151e` 55% → `#0d1219` 100%.
fn base_at(t: f32) -> [f32; 3] {
    let a = [0x16u8, 0x1e, 0x2a];
    let b = [0x10u8, 0x15, 0x1e];
    let c = [0x0du8, 0x12, 0x19];
    let (from, to, f) = if t < 0.55 { (a, b, t / 0.55) } else { (b, c, (t - 0.55) / 0.45) };
    let m = |i: usize| srgb_to_linear((from[i] as f32 + (to[i] as f32 - from[i] as f32) * f) / 255.0);
    [m(0), m(1), m(2)]
}

/// One pass over every pixel: base gradient, top sheen, bottom glow, dim.
pub fn background(px: &mut Pixmap, app: &App, ppp: f32) {
    let (w, h) = (px.width() as usize, px.height() as usize);
    let (pw, ph) = (theme::PANEL_W, theme::PANEL_H);
    // Sheen: radial-gradient(420px 240px at 50% -60px, rgba(111,195,223,.13), transparent 65%)
    let (sx, sy, srx, sry) = (pw * 0.5, -60.0f32, 420.0f32, 240.0);
    let sheen = [
        srgb_to_linear(0x6f as f32 / 255.0),
        srgb_to_linear(0xc3 as f32 / 255.0),
        srgb_to_linear(0xdf as f32 / 255.0),
    ];
    // Bottom glow: the CSS box is 140 % wide, 210 tall, anchored 130 px
    // below the bottom edge; gradient stop at 70 % of its radii.
    let (gx, gy, grx, gry) = (pw * 0.5, ph + 130.0, pw * 0.7, 210.0f32);
    let glow = lin(app.a_glow_bottom);
    let glow_a = app.a_glow_bottom.alpha();
    let dim_k = 1.0 - 0.55 * app.a_dim;

    let data = px.data_mut();
    let mut i = 0;
    for y in 0..h {
        let py = y as f32 / ppp;
        let base = base_at((py / ph).clamp(0.0, 1.0));
        let dy = (py - sy) / sry;
        for x in 0..w {
            let pxx = x as f32 / ppp;
            let dx = (pxx - sx) / srx;
            let r = (dx * dx + dy * dy).sqrt();
            let sh = if r >= 0.65 { 0.0 } else { 0.13 * (1.0 - r / 0.65) };
            let ex = (pxx - gx) / grx;
            let ey = (py - gy) / gry;
            let er = (ex * ex + ey * ey).sqrt();
            let g = if er >= 0.70 { 0.0 } else { glow_a * (1.0 - er / 0.70) };
            data[i] = (linear_to_srgb((base[0] + sheen[0] * sh + glow[0] * g) * dim_k) * 255.0).round().clamp(0.0, 255.0) as u8;
            data[i + 1] = (linear_to_srgb((base[1] + sheen[1] * sh + glow[1] * g) * dim_k) * 255.0).round().clamp(0.0, 255.0) as u8;
            data[i + 2] = (linear_to_srgb((base[2] + sheen[2] * sh + glow[2] * g) * dim_k) * 255.0).round().clamp(0.0, 255.0) as u8;
            data[i + 3] = 255;
            i += 4;
        }
    }
}

// ---- Ring -----------------------------------------------------------------------

/// Point on the ring at `frac` of a full turn, clockwise from 12 o'clock.
pub fn ring_point(c: Pos, r: f32, frac: f32) -> Pos {
    let a = frac * TAU;
    Pos::new(c.x + r * a.sin(), c.y - r * a.cos())
}

/// The arc's colour at a point: the design's SVG gradient runs linearly
/// from bottom-left (deep) to top-right (light) across the ring box.
pub fn arc_color(app: &App, c: Pos, r: f32, p: Pos) -> Color {
    let d = ((p.x - c.x) - (p.y - c.y)) / (r * std::f32::consts::SQRT_2);
    theme::lerp(app.a_arc_lo, app.a_arc_hi, (d * 0.5 + 0.5).clamp(0.0, 1.0))
}

pub fn ring(px: &mut Pixmap, app: &App, ppp: f32) {
    let rect = app.ring_rect();
    let c = rect.center();
    let (cx, cy) = (c.x * ppp, c.y * ppp);
    let r = theme::RING_R;
    let dim = 1.0 - app.a_off * 0.75;

    // Soft disc: radial gradient (centre 38 % up, radius 88, falloff .75),
    // stops rgba(255,255,255,.055) → .018 at 70 % → 0.
    let disc_cy = cy - theme::RING_R_DISC * 0.12 * ppp;
    const DISC_LAYERS: usize = 36;
    for i in (1..=DISC_LAYERS).rev() {
        let t = i as f32 / DISC_LAYERS as f32;
        let radius = theme::RING_R_DISC * 0.75 * t * ppp;
        // Alpha of the layer = (curve at t−dt − curve at t): the stacked
        // discs add up to the intended radial profile.
        let curve = |t: f32| if t < 0.7 { 0.055 + (0.018 - 0.055) * (t / 0.7) } else { 0.018 * (1.0 - (t - 0.7) / 0.3) };
        let a = (curve(t - 1.0 / DISC_LAYERS as f32) - curve(t)).max(0.0);
        fill_path(px, &circle(cx, disc_cy, radius), Color::from_rgba8(255, 255, 255, (a * 255.0).round() as u8));
    }

    // Hairline at r=84: rgba(255,255,255,.05).
    stroke_path(px, &circle(cx, cy, theme::RING_R_HAIR * ppp), Color::from_rgba8(255, 255, 255, 13), ppp);

    // Track: full circle rgba(255,255,255,.06), 3.5 wide.
    stroke_path(px, &circle(cx, cy, r * ppp), Color::from_rgba8(255, 255, 255, 15), theme::RING_STROKE * ppp);

    let frac = app.a_arc_frac;
    if frac <= 0.002 {
        return;
    }
    const SEGMENTS: usize = 128;
    // Segment i covers [i/128, (i+1)/128]; keep those that start inside the arc.
    let n = ((frac * SEGMENTS as f32).ceil() as usize).min(SEGMENTS);
    let mut segs: Vec<(Pos, Pos, Color)> = Vec::with_capacity(n);
    for i in 0..n {
        let f0 = i as f32 / SEGMENTS as f32;
        let f1 = ((i + 1) as f32 / SEGMENTS as f32).min(frac);
        if f1 <= f0 {
            continue;
        }
        let mid = ring_point(c, r, (f0 + f1) * 0.5);
        segs.push((ring_point(c, r, f0), ring_point(c, r, f1), arc_color(app, c, r, mid)));
    }

    // Halo (drop-shadow 0 0 6px): the same arc, wider and fainter, 3 passes.
    let halo_col = theme::lerp(app.a_arc_lo, app.a_arc_hi, 0.6);
    for (spread, a) in [(6.0f32, 0.20f32), (12.0, 0.08), (20.0, 0.03)] {
        let mut pb = PathBuilder::new();
        for (p0, p1, _) in &segs {
            pb.move_to(p0.x * ppp, p0.y * ppp);
            pb.line_to(p1.x * ppp, p1.y * ppp);
        }
        if let Some(path) = pb.finish() {
            stroke_path(px, &path, theme::alpha(halo_col, a * dim), (theme::RING_STROKE + spread) * ppp);
        }
    }

    // The arc: 128 segments, each in its ramp colour, 3.5 wide, round caps.
    for (p0, p1, col) in &segs {
        let mut pb = PathBuilder::new();
        pb.move_to(p0.x * ppp, p0.y * ppp);
        pb.line_to(p1.x * ppp, p1.y * ppp);
        if let Some(path) = pb.finish() {
            stroke_path(px, &path, theme::alpha(*col, dim), theme::RING_STROKE * ppp);
        }
    }

    // Thumb: white dot at the arc end with a drop shadow.
    if app.adjustable() {
        let tp = ring_point(c, r, frac);
        let (tx, ty) = (tp.x * ppp, tp.y * ppp);
        let tr = theme::THUMB_R * ppp;
        for (spread, a) in [(2.6f32, 0.08f32), (1.8, 0.14), (1.3, 0.22)] {
            fill_path(px, &circle(tx, ty + ppp, tr * spread), Color::from_rgba8(0, 0, 0, (a * 255.0) as u8));
        }
        if app.a_thumb_hot > 0.01 {
            fill_path(px, &circle(tx, ty, tr * 2.2), theme::alpha(app.a_arc_hi, 0.6 * app.a_thumb_hot));
        }
        fill_path(px, &circle(tx, ty, tr), Color::WHITE);
        stroke_path(px, &circle(tx, ty, tr - ppp * 0.5), Color::from_rgba8(0, 0, 0, 51), ppp);
    }
}

// ---- Centre text ----------------------------------------------------------------

/// Centre stack: state line, caption, big number, hairline rule, target line.
pub fn ring_text(px: &mut Pixmap, app: &App, ppp: f32) {
    let rect = app.ring_rect();
    let cx = rect.center().x;
    let fonts = fonts();
    // Vertical rhythm from the design's CSS: state-line 16, caption 15,
    // big 70, rule (7+1+6), target 17 → 132 total, big centred on the ring.
    let top = rect.center().y - 66.0;
    let y_state = top + 6.0;
    let y_cap = top + 16.0 + 9.5;
    let y_big = top + 31.0 + 35.0;
    let y_rule = top + 31.0 + 70.0 + 7.0;
    let y_target = y_rule + 1.0 + 6.0 + 8.5;

    // State line: icon + spaced label, centred as one group.
    let (icon, label, color) = app.state_line();
    let label_line = text::shape(fonts, label, 11.0, Family::Cjk);
    let gap = 5.0;
    let total = 13.0 + gap + label_line.advance;
    let x0 = cx - total / 2.0;
    icons::draw(px, icon, Rect::new(x0, y_state - 6.5, 13.0, 13.0), color, 1.7, ppp);
    text::draw_centered(px, &label_line, Pos::new(x0 + 13.0 + gap, y_state), Anchor::Left, color, ppp);

    // Caption: 当前水温 / 设定温度 (spaced by hand, letter-spacing .34em).
    let adjusting = app.a_show_target > 0.5;
    let cap = if adjusting { "设 定 温 度" } else { "当 前 水 温" };
    let cap_col = if adjusting { Color::from_rgba8(0xF0, 0xB1, 0x83, 255) } else { Color::from_rgba8(0x5D, 0x71, 0x89, 255) };
    let cap_line = text::shape(fonts, cap, 10.0, Family::Cjk);
    text::draw_centered(px, &cap_line, Pos::new(cx, y_cap), Anchor::Center, cap_col, ppp);

    // Big number: digits only, ink centred on the ring centre; ℃ hangs off
    // the top-right and is not part of centring.
    let digits = format!("{:.0}", app.a_big_num);
    let big = text::shape(fonts, &digits, 70.0, Family::NumLight);
    text::draw_centered(px, &big, Pos::new(cx, y_big), Anchor::Center, app.a_big, ppp);
    // Warm halo behind the number while adjusting.
    if app.a_halo > 0.01 {
        for (spread, a) in [(2.4f32, 0.05f32), (1.7, 0.08), (1.2, 0.12)] {
            fill_path(px, &circle(cx * ppp, y_big * ppp, 70.0 * spread * ppp), theme::alpha(theme::warm_mid(), a * app.a_halo));
        }
    }
    let deg = text::shape(fonts, "℃", 22.0, Family::Cjk);
    let ink_right = cx + big.ink.w / 2.0;
    text::draw_centered(px, &deg, Pos::new(ink_right + 3.0, y_big - 70.0 * 0.36 + 4.0), Anchor::Left, Color::from_rgba8(0x8F, 0xA4, 0xBA, 255), ppp);

    // Hairline rule: transparent → white(.22) → transparent over 34 px.
    const N: usize = 16;
    for i in 0..N {
        let t0 = i as f32 / N as f32;
        let t1 = (i + 1) as f32 / N as f32;
        let a = (1.0 - (2.0 * (t0 + t1) * 0.5 - 1.0).abs()).powi(2) * 0.22;
        let seg = Rect::new(cx - 17.0 + 34.0 * t0, y_rule, 34.0 * (t1 - t0) + 0.5, 1.0);
        fill_rect(px, seg, Color::from_rgba8(255, 255, 255, (a * 255.0) as u8), ppp);
    }

    // Target line: coloured segments with a 3 px gap.
    let segs = app.target_line();
    let lines: Vec<_> = segs
        .iter()
        .map(|(s, col, is_num)| {
            let l = text::shape(fonts, s, 12.0, if *is_num { Family::Num } else { Family::Cjk });
            (l, *col)
        })
        .collect();
    let gap = 3.0;
    let total: f32 = lines.iter().map(|(l, _)| l.advance).sum::<f32>() + gap * (lines.len().saturating_sub(1)) as f32;
    let mut x = cx - total / 2.0;
    for (l, col) in &lines {
        text::draw_centered(px, l, Pos::new(x, y_target), Anchor::Left, *col, ppp);
        x += l.advance + gap;
    }
}

//! The design's SVG icon set (24×24, stroke 1.7, round caps, currentColor)
//! drawn as tiny-skia stroked paths. A small path parser turns `d="…"`
//! into polylines; paths come verbatim from `设计交付包/icons.svg`.

use crate::geo::Rect;
use tiny_skia::{Color, Paint, PathBuilder, Pixmap};

#[derive(Clone, Copy)]
pub struct Icon {
    pub paths: &'static [&'static str],
    /// `(cx, cy, r, opacity)`
    pub circles: &'static [(f32, f32, f32, f32)],
    /// `(d, opacity)` — extra dimmed paths (waves under icons).
    pub dim: &'static [(&'static str, f32)],
}

pub const MODE_NORMAL: Icon = Icon {
    paths: &[],
    circles: &[(12.0, 12.0, 4.2, 1.0), (12.0, 12.0, 8.6, 0.45)],
    dim: &[],
};
pub const MODE_FALLS: Icon = Icon {
    paths: &[
        "M5 4.5h14",
        "M7.5 4.5v7c0 2.2-1.6 3-1.6 5",
        "M12 4.5v8.5c0 2.2-1.6 3-1.6 5",
        "M16.5 4.5v7c0 2.2-1.6 3-1.6 5",
    ],
    circles: &[],
    dim: &[("M4 20.5c2.4-1.4 4.8-1.4 7.2 0s4.8 1.4 7.2 0", 0.55)],
};
pub const MODE_FAST: Icon = Icon {
    paths: &["M13 2.8 5.2 13.4h5L9.4 21.2l7.8-10.6h-5z"],
    circles: &[],
    dim: &[],
};
pub const MODE_HEALTH: Icon = Icon {
    paths: &[
        "M12 20.2S4.6 15.6 4.6 9.9A4.3 4.3 0 0 1 12 7a4.3 4.3 0 0 1 7.4 2.9c0 5.7-7.4 10.3-7.4 10.3z",
        "M6.8 12h3l1.4-2.6 2 4.4 1.3-1.8h2.7",
    ],
    circles: &[],
    dim: &[],
};
pub const MODE_ECO: Icon = Icon {
    paths: &[
        "M5.5 18.5C5.5 10.8 10.3 5.6 19.5 4.6c-.7 9.2-5.5 14-12.5 14",
        "M5.5 18.5c2.4-4.8 5.8-8.2 10.2-10.2",
    ],
    circles: &[],
    dim: &[],
};
pub const MODE_VALLEY: Icon = Icon {
    paths: &["M3.5 18.5 9 8l3.6 5.4L15.4 9l5.1 9.5z"],
    circles: &[],
    dim: &[("M19.7 5.4a1.9 1.9 0 1 1-3.8 0a1.9 1.9 0 1 1 3.8 0", 0.6)],
};
pub const MODE_RESERVE: Icon = Icon {
    paths: &["M12 8.6v3.9l2.7 1.8", "M9.2 3.4h5.6"],
    circles: &[(12.0, 12.5, 7.6, 1.0)],
    dim: &[],
};

pub const STATE_HEATING: Icon = Icon {
    paths: &[
        "M12 3.2c.6 3.4 4.6 5.4 4.6 9.4a4.7 4.7 0 1 1-9.4 0c0-2 1.1-3.5 2.3-5 .3 1.1.9 1.9 1.8 2.4-.2-2.3.1-4.6.7-6.8z",
    ],
    circles: &[],
    dim: &[],
};
pub const STATE_KEEP: Icon = Icon {
    paths: &[
        "M4.5 14.5c2.5-1.6 5-1.6 7.5 0s5 1.6 7.5 0",
        "M9 10.5c0-1.8 1.2-2.2 1.2-4M13.8 10.5c0-1.8 1.2-2.2 1.2-4",
    ],
    circles: &[],
    dim: &[("M4.5 19c2.5-1.6 5-1.6 7.5 0s5 1.6 7.5 0", 0.5)],
};
pub const STATE_STANDBY: Icon = Icon {
    paths: &["M12 4v2.4M12 17.6V20M4 12h2.4M17.6 12H20"],
    circles: &[(12.0, 12.0, 3.4, 1.0)],
    dim: &[],
};

pub const POWER: Icon = Icon {
    paths: &["M12 3v8", "M6.3 6.5a8 8 0 1 0 11.4 0"],
    circles: &[],
    dim: &[],
};
pub const DROP: Icon = Icon {
    paths: &[
        "M12 3.5c3.2 4 5.5 7.1 5.5 10.2a5.5 5.5 0 1 1-11 0C6.5 10.6 8.8 7.5 12 3.5z",
        "M9.5 14.5a2.6 2.6 0 0 0 2.5 2.7",
    ],
    circles: &[],
    dim: &[],
};
pub const LEAF: Icon = Icon {
    paths: &[
        "M5 19C5 11 10 5.5 19.5 4.5c-.6 9.5-5.6 14.5-13 14.5",
        "M5 19c2.5-5 6-8.5 10.5-10.5",
    ],
    circles: &[],
    dim: &[],
};
pub const GEAR: Icon = Icon {
    paths: &[
        "M12 2.8v3M12 18.2v3M2.8 12h3M18.2 12h3M5.5 5.5l2.1 2.1M16.4 16.4l2.1 2.1M18.5 5.5l-2.1 2.1M7.6 16.4l-2.1 2.1",
    ],
    circles: &[(12.0, 12.0, 3.2, 1.0)],
    dim: &[],
};
pub const MINIMIZE: Icon = Icon {
    paths: &["M5 12h14"],
    circles: &[],
    dim: &[],
};
pub const CLOSE: Icon = Icon {
    paths: &["M6 6l12 12M18 6L6 18"],
    circles: &[],
    dim: &[],
};

pub const PHONE: Icon = Icon {
    paths: &["M9.5 7.5h5M9.5 11h5M10.5 18.5h3"],
    circles: &[],
    dim: &[],
};
pub const PHONE_BODY: &str =
    "M9.5 2.5h5a2.5 2.5 0 0 1 2.5 2.5v14a2.5 2.5 0 0 1-2.5 2.5h-5A2.5 2.5 0 0 1 7 19V5a2.5 2.5 0 0 1 2.5-2.5z";
pub const LOCK: Icon = Icon {
    paths: &["M8 10.5V8a4 4 0 0 1 8 0v2.5"],
    circles: &[],
    dim: &[],
};
pub const LOCK_BODY: &str =
    "M7.5 10.5h9A2.5 2.5 0 0 1 19 13v5a2.5 2.5 0 0 1-2.5 2.5h-9A2.5 2.5 0 0 1 5 18v-5a2.5 2.5 0 0 1 2.5-2.5z";
pub const DEVICE: Icon = Icon {
    paths: &["M9.5 7.5h5M9.5 11h5"],
    circles: &[],
    dim: &[],
};
pub const DEVICE_BODY: &str =
    "M9 3h6a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z";

pub const MINUS: Icon = Icon {
    paths: &["M6 12h12"],
    circles: &[],
    dim: &[],
};
pub const PLUS: Icon = Icon {
    paths: &["M12 6v12M6 12h12"],
    circles: &[],
    dim: &[],
};

// ---- Path parser -----------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Cursor {
    x: f32,
    y: f32,
    /// Last cubic control point, for `S`.
    cx: f32,
    cy: f32,
    /// Start of the current sub-path, for `Z`.
    sx: f32,
    sy: f32,
}

thread_local! {
    static FLAT_CACHE: std::cell::RefCell<std::collections::HashMap<String, std::rc::Rc<Vec<Vec<(f32, f32)>>>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Flatten `d` into polylines (24×24 space). Supports the commands the
/// icon set uses: M L H V C S A Z (upper and lower case). Cached.
fn flatten(d: &str) -> std::rc::Rc<Vec<Vec<(f32, f32)>>> {
    if let Some(v) = FLAT_CACHE.with(|c| c.borrow().get(d).cloned()) {
        return v;
    }
    let v = std::rc::Rc::new(flatten_uncached(d));
    FLAT_CACHE.with(|c| c.borrow_mut().insert(d.to_string(), v.clone()));
    v
}

fn flatten_uncached(d: &str) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let mut c = Cursor::default();
    let mut chars = d.chars().peekable();
    let mut cmd = ' ';

    fn skip_ws(it: &mut std::iter::Peekable<std::str::Chars>) {
        while it
            .peek()
            .map_or(false, |ch| ch.is_whitespace() || *ch == ',')
        {
            it.next();
        }
    }
    fn number(it: &mut std::iter::Peekable<std::str::Chars>) -> Option<f32> {
        skip_ws(it);
        let mut s = String::new();
        if matches!(it.peek(), Some('-') | Some('+')) {
            s.push(it.next().unwrap());
        }
        while let Some(&ch) = it.peek() {
            if ch.is_ascii_digit() || ch == '.' || ((ch == 'e' || ch == 'E') && !s.is_empty()) {
                s.push(ch);
                it.next();
            } else if ch == '-' && s.ends_with(['e', 'E']) {
                s.push(ch);
                it.next();
            } else {
                break;
            }
        }
        s.parse::<f32>().ok()
    }

    let push = |cur: &mut Vec<(f32, f32)>, p: (f32, f32)| {
        if cur
            .last()
            .map_or(true, |l| (l.0 - p.0).hypot(l.1 - p.1) > 1e-4)
        {
            cur.push(p);
        }
    };

    loop {
        skip_ws(&mut chars);
        let Some(&ch) = chars.peek() else { break };
        if ch.is_alphabetic() {
            cmd = ch;
            chars.next();
        }
        let rel = cmd.is_lowercase();
        let f = |it: &mut _| number(it);
        match cmd {
            'M' | 'm' => {
                let (x, y) = match (f(&mut chars), f(&mut chars)) {
                    (Some(x), Some(y)) => (x, y),
                    _ => break,
                };
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                c.x = if rel { c.x + x } else { x };
                c.y = if rel { c.y + y } else { y };
                c.sx = c.x;
                c.sy = c.y;
                cur.push((c.x, c.y));
                // After `M` the SVG spec treats further pairs as `L`.
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let (x, y) = match (f(&mut chars), f(&mut chars)) {
                    (Some(x), Some(y)) => (x, y),
                    _ => break,
                };
                c.x = if rel { c.x + x } else { x };
                c.y = if rel { c.y + y } else { y };
                push(&mut cur, (c.x, c.y));
            }
            'H' | 'h' => {
                let Some(x) = f(&mut chars) else { break };
                c.x = if rel { c.x + x } else { x };
                push(&mut cur, (c.x, c.y));
            }
            'V' | 'v' => {
                let Some(y) = f(&mut chars) else { break };
                c.y = if rel { c.y + y } else { y };
                push(&mut cur, (c.x, c.y));
            }
            'C' | 'c' => {
                let (x1, y1, x2, y2, x, y) = match (
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                ) {
                    (Some(a), Some(b), Some(c2), Some(d2), Some(e), Some(g)) => {
                        (a, b, c2, d2, e, g)
                    }
                    _ => break,
                };
                let (p0, p1, p2, p3) = if rel {
                    (
                        (c.x, c.y),
                        (c.x + x1, c.y + y1),
                        (c.x + x2, c.y + y2),
                        (c.x + x, c.y + y),
                    )
                } else {
                    ((c.x, c.y), (x1, y1), (x2, y2), (x, y))
                };
                for p in cubic(p0, p1, p2, p3) {
                    push(&mut cur, p);
                }
                c.cx = if rel { c.x + x2 } else { x2 };
                c.cy = if rel { c.y + y2 } else { y2 };
                c.x = p3.0;
                c.y = p3.1;
            }
            'S' | 's' => {
                let (x2, y2, x, y) =
                    match (f(&mut chars), f(&mut chars), f(&mut chars), f(&mut chars)) {
                        (Some(a), Some(b), Some(e), Some(g)) => (a, b, e, g),
                        _ => break,
                    };
                let p1 = (2.0 * c.x - c.cx, 2.0 * c.y - c.cy);
                let (p2, p3) = if rel {
                    ((c.x + x2, c.y + y2), (c.x + x, c.y + y))
                } else {
                    ((x2, y2), (x, y))
                };
                let p0 = (c.x, c.y);
                for p in cubic(p0, p1, p2, p3) {
                    push(&mut cur, p);
                }
                c.cx = p2.0;
                c.cy = p2.1;
                c.x = p3.0;
                c.y = p3.1;
            }
            'A' | 'a' => {
                // Only circular arcs with zero rotation are needed.
                let (rx, _ry, _rot, large, sweep, x, y) = match (
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                    f(&mut chars),
                ) {
                    (Some(a), Some(b), Some(c2), Some(d2), Some(e), Some(g), Some(h)) => {
                        (a, b, c2, d2, e, g, h)
                    }
                    _ => break,
                };
                let to = if rel { (c.x + x, c.y + y) } else { (x, y) };
                let from = (c.x, c.y);
                for p in arc(from, to, rx, large > 0.5, sweep > 0.5) {
                    push(&mut cur, p);
                }
                c.x = to.0;
                c.y = to.1;
            }
            'Z' | 'z' => {
                if !cur.is_empty() {
                    push(&mut cur, (c.sx, c.sy));
                    c.x = c.sx;
                    c.y = c.sy;
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => break,
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn cubic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)) -> Vec<(f32, f32)> {
    const N: usize = 18;
    (1..=N)
        .map(|i| {
            let t = i as f32 / N as f32;
            let u = 1.0 - t;
            let b = |a: f32, b: f32, c: f32, d: f32| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            (b(p0.0, p1.0, p2.0, p3.0), b(p0.1, p1.1, p2.1, p3.1))
        })
        .collect()
}

/// Centre-parameterised circular arc (SVG `large-arc-flag` / `sweep-flag`,
/// y down).
fn arc(from: (f32, f32), to: (f32, f32), r: f32, large: bool, sweep: bool) -> Vec<(f32, f32)> {
    let d = (to.0 - from.0, to.1 - from.1);
    let dist = d.0.hypot(d.1);
    if dist < 1e-4 {
        return vec![to];
    }
    let r = r.max(dist / 2.0);
    let mid = ((from.0 + to.0) * 0.5, (from.1 + to.1) * 0.5);
    let h = (r * r - (dist * dist) / 4.0).max(0.0).sqrt();
    let n = (-d.1 / dist, d.0 / dist);
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let centre = (mid.0 + n.0 * h * sign, mid.1 + n.1 * h * sign);
    let a0 = (from.1 - centre.1).atan2(from.0 - centre.0);
    let a1 = (to.1 - centre.1).atan2(to.0 - centre.0);
    let mut da = a1 - a0;
    if sweep {
        while da < 0.0 {
            da += std::f32::consts::TAU;
        }
    } else {
        while da > 0.0 {
            da -= std::f32::consts::TAU;
        }
    }
    let steps = (da.abs() / std::f32::consts::TAU * 48.0).ceil().max(2.0) as usize;
    (1..=steps)
        .map(|i| {
            let a = a0 + da * i as f32 / steps as f32;
            (centre.0 + r * a.cos(), centre.1 + r * a.sin())
        })
        .collect()
}

// ---- Drawing ---------------------------------------------------------------

fn polyline_path(pb: &mut PathBuilder, pts: &[(f32, f32)], s: f32, ox: f32, oy: f32) {
    let mut it = pts.iter();
    if let Some(&(x, y)) = it.next() {
        pb.move_to(ox + x * s, oy + y * s);
        for &(x, y) in it {
            pb.line_to(ox + x * s, oy + y * s);
        }
    }
}

fn stroke_paint(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    p
}

fn stroke_of(width: f32) -> tiny_skia::Stroke {
    tiny_skia::Stroke {
        width,
        miter_limit: 4.0,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        dash: None,
    }
}

fn stroke_px(px: &mut Pixmap, path: &tiny_skia::Path, color: Color, width: f32) {
    px.stroke_path(
        path,
        &stroke_paint(color),
        &stroke_of(width),
        tiny_skia::Transform::identity(),
        None,
    );
}

thread_local! {
    /// Icon coverage masks by (icon identity, size, stroke width, ppp):
    /// stroking paths with tiny-skia every frame is slow; tinting a cached
    /// mask is not. Colour is applied at composite time, so animation
    /// colour changes stay free.
    static ICON_MASKS: std::cell::RefCell<std::collections::HashMap<(usize, u32, u32, u32), std::rc::Rc<crate::draw::Mask>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn icon_mask(icon: Icon, rect: Rect, width: f32, ppp: f32) -> std::rc::Rc<crate::draw::Mask> {
    let id = icon.paths.as_ptr() as usize
        ^ (icon.circles.as_ptr() as usize) << 1
        ^ (icon.dim.as_ptr() as usize) << 2;
    let key = (id, rect.w.to_bits(), width.to_bits(), ppp.to_bits());
    if let Some(m) = ICON_MASKS.with(|c| c.borrow().get(&key).cloned()) {
        return m;
    }
    let w = (rect.w * ppp).ceil().max(1.0) as u32;
    let h = (rect.h * ppp).ceil().max(1.0) as u32;
    let mut cov = vec![0u8; (w * h) as usize];
    if let Some(mut tmp) = Pixmap::new(w, h) {
        draw_uncached(
            &mut tmp,
            icon,
            Rect::new(0.0, 0.0, rect.w, rect.h),
            Color::WHITE,
            width,
            ppp,
        );
        for (i, px4) in tmp.data().chunks_exact(4).enumerate() {
            cov[i] = px4[3];
        }
    }
    let m = std::rc::Rc::new(crate::draw::Mask {
        w: w as usize,
        h: h as usize,
        cov,
    });
    ICON_MASKS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.insert(key, m.clone());
    });
    m
}

/// Draw `icon` inside `rect` (points) at `ppp` with `color`; `width` is the
/// stroke in the 24-unit space (1.7 per the design, 1.9 for the power icon).
pub fn draw(px: &mut Pixmap, icon: Icon, rect: Rect, color: Color, width: f32, ppp: f32) {
    let m = icon_mask(icon, rect, width, ppp);
    crate::draw::blend_mask_solid(px, rect.x, rect.y, &m, ppp, color);
}

fn draw_uncached(px: &mut Pixmap, icon: Icon, rect: Rect, color: Color, width: f32, ppp: f32) {
    let s = rect.w / 24.0 * ppp;
    let (ox, oy) = (rect.x * ppp, rect.y * ppp);
    let mut pb = PathBuilder::new();
    for d in icon.paths {
        for poly in flatten(d).iter() {
            polyline_path(&mut pb, poly, s, ox, oy);
        }
    }
    for (d, op) in icon.dim {
        for poly in flatten(d).iter() {
            let mut sub = PathBuilder::new();
            polyline_path(&mut sub, poly, s, ox, oy);
            if let Some(p) = sub.finish() {
                stroke_px(px, &p, crate::theme::alpha(color, *op), width * s);
            }
        }
    }
    if let Some(p) = pb.finish() {
        stroke_px(px, &p, color, width * s);
    }
    for (cx, cy, r, op) in icon.circles {
        let path = tiny_skia::PathBuilder::from_circle(ox + cx * s, oy + cy * s, r * s)
            .expect("icon circle");
        stroke_px(px, &path, crate::theme::alpha(color, *op), width * s);
    }
}

/// Draw one bare path `d` (for rounded bodies next to glyph icons).
pub fn draw_path(px: &mut Pixmap, d: &str, rect: Rect, color: Color, width: f32, ppp: f32) {
    let s = rect.w / 24.0 * ppp;
    let (ox, oy) = (rect.x * ppp, rect.y * ppp);
    let mut pb = PathBuilder::new();
    for poly in flatten(d).iter() {
        polyline_path(&mut pb, poly, s, ox, oy);
    }
    if let Some(p) = pb.finish() {
        stroke_px(px, &p, color, width * s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bbox(d: &str) -> (f32, f32, f32, f32) {
        let mut m = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for poly in flatten(d).iter() {
            for p in poly {
                m.0 = m.0.min(p.0);
                m.1 = m.1.min(p.1);
                m.2 = m.2.max(p.0);
                m.3 = m.3.max(p.1);
            }
        }
        m
    }

    #[test]
    fn bolt_closes_at_its_start() {
        let b = bbox("M13 2.8 5.2 13.4h5L9.4 21.2l7.8-10.6h-5z");
        assert!((b.0 - 5.2).abs() < 1e-3 && (b.1 - 2.8).abs() < 1e-3 && (b.3 - 21.2).abs() < 1e-3);
    }

    #[test]
    fn power_arc_spans_the_ring() {
        let b = bbox("M6.3 6.5a8 8 0 1 0 11.4 0");
        assert!(
            b.3 > 19.5 && b.3 < 20.5 && (b.0 - 4.0).abs() < 0.1 && (b.2 - 20.0).abs() < 0.1,
            "{b:?}"
        );
    }

    #[test]
    fn smooth_curve_peaks_at_three_quarters() {
        // c2.4-1.4 … rises 1.4 → peak at 20.5 − 1.4 × 0.75 = 19.45; `s` mirrors to 21.55.
        let b = bbox("M4 20.5c2.4-1.4 4.8-1.4 7.2 0s4.8 1.4 7.2 0");
        assert!(
            (b.1 - 19.45).abs() < 0.02 && (b.3 - 21.55).abs() < 0.02,
            "{b:?}"
        );
    }

    #[test]
    fn valley_moon_is_a_full_circle() {
        let b = bbox("M19.7 5.4a1.9 1.9 0 1 1-3.8 0a1.9 1.9 0 1 1 3.8 0");
        assert!(
            (b.0 - 15.9).abs() < 0.05 && (b.2 - 19.7).abs() < 0.05,
            "{b:?}"
        );
        assert!(
            (b.1 - 3.5).abs() < 0.05 && (b.3 - 7.3).abs() < 0.05,
            "{b:?}"
        );
    }
}

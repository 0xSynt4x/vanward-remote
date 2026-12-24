//! Drawing: every part of the design, top to bottom. All CPU (tiny-skia).

pub mod bg;
pub mod cards;
pub mod modes;
pub mod power;
pub mod sheets;
pub mod topbar;

use crate::app::{App, View};
use crate::geo::{Pos, Rect};
use crate::text::{self, Anchor, Family};
use crate::theme;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, SpreadMode,
    Stroke, Transform,
};

pub fn paint(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    p
}

pub fn fill_path_paint(px: &mut Pixmap, path: &tiny_skia::Path, p: &Paint) {
    px.fill_path(path, p, FillRule::Winding, Transform::identity(), None);
}

pub fn stroke_path(px: &mut Pixmap, path: &tiny_skia::Path, color: Color, width: f32) {
    let st = Stroke {
        width,
        miter_limit: 4.0,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        dash: None,
    };
    px.stroke_path(path, &paint(color), &st, Transform::identity(), None);
}

pub fn stroke_path_paint(px: &mut Pixmap, path: &tiny_skia::Path, p: &Paint, width: f32) {
    let st = Stroke {
        width,
        miter_limit: 4.0,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        dash: None,
    };
    px.stroke_path(path, p, &st, Transform::identity(), None);
}

pub fn circle(cx: f32, cy: f32, r: f32) -> tiny_skia::Path {
    PathBuilder::from_circle(cx, cy, r.max(0.01)).expect("circle")
}

pub fn px_rect(r: Rect, ppp: f32) -> tiny_skia::Rect {
    tiny_skia::Rect::from_xywh(r.x * ppp, r.y * ppp, r.w * ppp, r.h * ppp).expect("rect")
}

pub fn fill_rect(px: &mut Pixmap, r: Rect, color: Color, ppp: f32) {
    px.fill_rect(px_rect(r, ppp), &paint(color), Transform::identity(), None);
}

/// Rounded-rect path (cubic quarter circles, k = 0.5523).
pub fn rounded_rect_path(r: tiny_skia::Rect, radius: f32) -> Option<tiny_skia::Path> {
    let radius = radius.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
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
/// Fill goes through a cached coverage mask (tiny-skia AA rasterisation of
/// large shapes every frame is the panel's biggest cost); the thin stroke
/// still uses tiny-skia.
pub fn round_rect(
    px: &mut Pixmap,
    r: Rect,
    radius: f32,
    fill_c: Color,
    stroke_c: Option<(Color, f32)>,
    ppp: f32,
) {
    let m = round_mask(r, radius, ppp);
    blend_mask_solid(px, r.x, r.y, &m, ppp, fill_c);
    stroke_inside(px, r, radius, stroke_c, ppp);
}

fn stroke_inside(px: &mut Pixmap, r: Rect, radius: f32, stroke_c: Option<(Color, f32)>, ppp: f32) {
    let Some((col, w)) = stroke_c else { return };
    let key = (
        r.w.to_bits(),
        r.h.to_bits(),
        radius.to_bits(),
        w.to_bits(),
        ppp.to_bits(),
    );
    let m = BORDER_MASKS.with(|cell| {
        if let Some(m) = cell.borrow().get(&key).cloned() {
            return m;
        }
        let mw = (r.w * ppp).ceil().max(1.0) as u32;
        let mh = (r.h * ppp).ceil().max(1.0) as u32;
        let mut cov = vec![0u8; (mw * mh) as usize];
        if let Some(mut tmp) = Pixmap::new(mw, mh) {
            let rect = tiny_skia::Rect::from_xywh(0.0, 0.0, r.w * ppp, r.h * ppp).unwrap();
            let inner = rect.inset(w * ppp * 0.5, w * ppp * 0.5).unwrap_or(rect);
            if let Some(path) = rounded_rect_path(inner, (radius - w * 0.5).max(0.0) * ppp) {
                let st = Stroke {
                    width: w * ppp,
                    miter_limit: 4.0,
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    dash: None,
                };
                tmp.stroke_path(
                    &path,
                    &paint(Color::WHITE),
                    &st,
                    Transform::identity(),
                    None,
                );
                for (i, px4) in tmp.data().chunks_exact(4).enumerate() {
                    cov[i] = px4[3];
                }
            }
        }
        let m = std::rc::Rc::new(Mask {
            w: mw as usize,
            h: mh as usize,
            cov,
        });
        let mut c = cell.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.insert(key, m.clone());
        m
    });
    blend_mask_solid(px, r.x, r.y, &m, ppp, col);
}

// ---- Coverage-mask cache -----------------------------------------------------
// Shapes whose geometry repeats every frame (cards, mode cells, sheet,
// switch track…) are rasterised once into an alpha mask; a frame then
// composites the mask with integer blending.

pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub cov: Vec<u8>,
}

thread_local! {
    static MASKS: std::cell::RefCell<std::collections::HashMap<(u32, u32, u32, u32), std::rc::Rc<Mask>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Coverage mask for a rounded rect of `r` (points) at `ppp`.
pub fn round_mask(r: Rect, radius: f32, ppp: f32) -> std::rc::Rc<Mask> {
    let key = (
        r.w.to_bits(),
        r.h.to_bits(),
        radius.to_bits(),
        ppp.to_bits(),
    );
    if let Some(m) = MASKS.with(|c| c.borrow().get(&key).cloned()) {
        return m;
    }
    let w = (r.w * ppp).ceil().max(1.0) as u32;
    let h = (r.h * ppp).ceil().max(1.0) as u32;
    let mut cov = vec![0u8; (w * h) as usize];
    if let Some(mut tmp) = Pixmap::new(w, h) {
        let rect = tiny_skia::Rect::from_xywh(0.0, 0.0, r.w * ppp, r.h * ppp).unwrap();
        if let Some(path) = rounded_rect_path(rect, radius * ppp) {
            tmp.fill_path(
                &path,
                &paint(Color::WHITE),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            for (i, px4) in tmp.data().chunks_exact(4).enumerate() {
                cov[i] = px4[3];
            }
        }
    }
    let m = std::rc::Rc::new(Mask {
        w: w as usize,
        h: h as usize,
        cov,
    });
    MASKS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.insert(key, m.clone());
    });
    m
}

/// Blend `mask` at panel position (x, y) points, colour per (fx, fy) in 0..1.
pub fn blend_mask(
    px: &mut Pixmap,
    x: f32,
    y: f32,
    mask: &Mask,
    ppp: f32,
    color: &dyn Fn(f32, f32) -> Color,
) {
    let (pw, ph) = (px.width() as i32, px.height() as i32);
    let ox = (x * ppp).round() as i32;
    let oy = (y * ppp).round() as i32;
    let data = px.data_mut();
    for row in 0..mask.h {
        let yy = oy + row as i32;
        if yy < 0 || yy >= ph {
            continue;
        }
        let fy = if mask.h > 1 {
            row as f32 / (mask.h - 1) as f32
        } else {
            0.0
        };
        for col in 0..mask.w {
            let cov = mask.cov[row * mask.w + col];
            if cov == 0 {
                continue;
            }
            let xx = ox + col as i32;
            if xx < 0 || xx >= pw {
                continue;
            }
            let fx = if mask.w > 1 {
                col as f32 / (mask.w - 1) as f32
            } else {
                0.0
            };
            let c = color(fx, fy);
            let a = cov as f32 / 255.0 * c.alpha();
            if a <= 0.0 {
                continue;
            }
            let i = (yy as usize * pw as usize + xx as usize) * 4;
            let inv = 1.0 - a;
            data[i] = (c.red() * 255.0 * a + data[i] as f32 * inv) as u8;
            data[i + 1] = (c.green() * 255.0 * a + data[i + 1] as f32 * inv) as u8;
            data[i + 2] = (c.blue() * 255.0 * a + data[i + 2] as f32 * inv) as u8;
            data[i + 3] = 255;
        }
    }
}

fn composite_mask(
    px: &mut Pixmap,
    r: Rect,
    radius: f32,
    ppp: f32,
    color: &dyn Fn(f32, f32) -> Color,
) {
    let m = round_mask(r, radius, ppp);
    blend_mask(px, r.x, r.y, &m, ppp, color);
}

/// Integer blend of a mask in one solid colour (the common case).
pub fn blend_mask_solid(px: &mut Pixmap, x: f32, y: f32, mask: &Mask, ppp: f32, color: Color) {
    let alpha = (color.alpha() * 255.0) as u32;
    if alpha == 0 {
        return;
    }
    let src = [
        (color.red() * 255.0) as u32,
        (color.green() * 255.0) as u32,
        (color.blue() * 255.0) as u32,
    ];
    let (pw, ph) = (px.width() as i32, px.height() as i32);
    let ox = (x * ppp).round() as i32;
    let oy = (y * ppp).round() as i32;
    let data = px.data_mut();
    for row in 0..mask.h {
        let yy = oy + row as i32;
        if yy < 0 || yy >= ph {
            continue;
        }
        let row_off = row * mask.w;
        let out_off = yy as usize * pw as usize * 4;
        for col in 0..mask.w {
            let cov = mask.cov[row_off + col] as u32;
            if cov == 0 {
                continue;
            }
            let xx = ox + col as i32;
            if xx < 0 || xx >= pw {
                continue;
            }
            let a = cov * alpha / 255;
            let inv = 255 - a;
            let i = out_off + xx as usize * 4;
            data[i] = ((src[0] * a + data[i] as u32 * inv) / 255) as u8;
            data[i + 1] = ((src[1] * a + data[i + 1] as u32 * inv) / 255) as u8;
            data[i + 2] = ((src[2] * a + data[i + 2] as u32 * inv) / 255) as u8;
            data[i + 3] = 255;
        }
    }
}

/// Vertical-gradient blend: one solid colour per row.
pub fn blend_mask_vgrad(
    px: &mut Pixmap,
    x: f32,
    y: f32,
    mask: &Mask,
    ppp: f32,
    top: Color,
    bottom: Color,
) {
    // Split into row bands via the solid path would re-scan; do it inline.
    let (pw, ph) = (px.width() as i32, px.height() as i32);
    let ox = (x * ppp).round() as i32;
    let oy = (y * ppp).round() as i32;
    let data = px.data_mut();
    for row in 0..mask.h {
        let yy = oy + row as i32;
        if yy < 0 || yy >= ph {
            continue;
        }
        let fy = if mask.h > 1 {
            row as f32 / (mask.h - 1) as f32
        } else {
            0.0
        };
        let c = theme::lerp(top, bottom, fy);
        let alpha = (c.alpha() * 255.0) as u32;
        if alpha == 0 {
            continue;
        }
        let src = [
            (c.red() * 255.0) as u32,
            (c.green() * 255.0) as u32,
            (c.blue() * 255.0) as u32,
        ];
        let row_off = row * mask.w;
        let out_off = yy as usize * pw as usize * 4;
        for col in 0..mask.w {
            let cov = mask.cov[row_off + col] as u32;
            if cov == 0 {
                continue;
            }
            let xx = ox + col as i32;
            if xx < 0 || xx >= pw {
                continue;
            }
            let a = cov * alpha / 255;
            let inv = 255 - a;
            let i = out_off + xx as usize * 4;
            data[i] = ((src[0] * a + data[i] as u32 * inv) / 255) as u8;
            data[i + 1] = ((src[1] * a + data[i + 1] as u32 * inv) / 255) as u8;
            data[i + 2] = ((src[2] * a + data[i + 2] as u32 * inv) / 255) as u8;
            data[i + 3] = 255;
        }
    }
}

thread_local! {
    static CIRCLE_MASKS: std::cell::RefCell<std::collections::HashMap<(u32, u32), std::rc::Rc<Mask>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static BORDER_MASKS: std::cell::RefCell<std::collections::HashMap<(u32, u32, u32, u32, u32), std::rc::Rc<Mask>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Filled circle via cached mask.
pub fn fill_circle(px: &mut Pixmap, c: Pos, r: f32, color: Color, ppp: f32) {
    // Quantise radius to 1/4 px so animation sizes share masks.
    let rq = (r * 4.0).round() / 4.0;
    let key = (rq.to_bits(), ppp.to_bits());
    let m = CIRCLE_MASKS.with(|cell| {
        if let Some(m) = cell.borrow().get(&key).cloned() {
            return m;
        }
        let d = (rq * 2.0 * ppp).ceil().max(1.0) as u32;
        let mut cov = vec![0u8; (d * d) as usize];
        if let Some(mut tmp) = Pixmap::new(d, d) {
            let path = circle(rq * ppp, rq * ppp, rq * ppp);
            tmp.fill_path(
                &path,
                &paint(Color::WHITE),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            for (i, px4) in tmp.data().chunks_exact(4).enumerate() {
                cov[i] = px4[3];
            }
        }
        let m = std::rc::Rc::new(Mask {
            w: d as usize,
            h: d as usize,
            cov,
        });
        let mut c = cell.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.insert(key, m.clone());
        m
    });
    blend_mask_solid(px, c.x - rq, c.y - rq, &m, ppp, color);
}

/// Linear-gradient paint between two points (panel points).
pub fn grad_paint(from: Pos, to: Pos, stops: &[(f32, Color)], ppp: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    let stops: Vec<GradientStop> = stops
        .iter()
        .map(|(o, c)| GradientStop::new(*o, *c))
        .collect();
    if let Some(shader) = LinearGradient::new(
        Point::from_xy(from.x * ppp, from.y * ppp),
        Point::from_xy(to.x * ppp, to.y * ppp),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        p.shader = shader;
    }
    p
}

/// Rounded rect filled with a vertical gradient + optional inside stroke.
pub fn round_rect_vgrad(
    px: &mut Pixmap,
    r: Rect,
    radius: f32,
    top: Color,
    bottom: Color,
    stroke_c: Option<(Color, f32)>,
    ppp: f32,
) {
    let m = round_mask(r, radius, ppp);
    blend_mask_vgrad(px, r.x, r.y, &m, ppp, top, bottom);
    stroke_inside(px, r, radius, stroke_c, ppp);
}

/// Rounded rect filled with a horizontal gradient.
pub fn round_rect_hgrad(
    px: &mut Pixmap,
    r: Rect,
    radius: f32,
    left: Color,
    right: Color,
    ppp: f32,
) {
    composite_mask(px, r, radius, ppp, &|fx, _| theme::lerp(left, right, fx));
}

/// Shape + draw one line of text, ink-anchored at `pos`.
pub fn text_at(
    px: &mut Pixmap,
    s: &str,
    size: f32,
    family: Family,
    pos: Pos,
    anchor: Anchor,
    color: Color,
    ppp: f32,
) -> f32 {
    let line = text::shape(crate::canvas::fonts(), s, size, family);
    let w = line.advance;
    text::draw_centered(px, &line, pos, anchor, color, ppp);
    w
}

/// `text_at` with horizontally condensed CJK (mode row labels).
#[allow(clippy::too_many_arguments)]
pub fn text_at_x(
    px: &mut Pixmap,
    s: &str,
    size: f32,
    family: Family,
    pos: Pos,
    anchor: Anchor,
    color: Color,
    ppp: f32,
    x_factor: f32,
) -> f32 {
    let line = text::shape_x(crate::canvas::fonts(), s, size, family, x_factor);
    let w = line.advance;
    text::draw_centered(px, &line, pos, anchor, color, ppp);
    w
}

/// Colour as it should look when the heater is off: desaturated and faded
/// (CSS `opacity:.38; filter:saturate(.4)` on meters/modes).
pub fn off_fade(color: Color, a_off: f32) -> Color {
    if a_off <= 0.001 {
        return color;
    }
    let gray = 0.35 * color.red() + 0.45 * color.green() + 0.20 * color.blue();
    let desat = Color::from_rgba(
        color.red() + (gray - color.red()) * 0.6 * a_off,
        color.green() + (gray - color.green()) * 0.6 * a_off,
        color.blue() + (gray - color.blue()) * 0.6 * a_off,
        color.alpha(),
    )
    .unwrap_or(color);
    theme::alpha(desat, 1.0 - 0.62 * a_off)
}

/// Paint the whole panel. Logs per-stage timings at debug level.
pub fn panel(px: &mut Pixmap, app: &App, ppp: f32) {
    let t0 = std::time::Instant::now();
    let mut last = t0;
    let mut mark = |name: &'static str| {
        if app.log_enabled() {
            log::debug!(
                "draw {:<10} {:>6.2} ms",
                name,
                last.elapsed().as_secs_f32() * 1000.0
            );
        }
        last = std::time::Instant::now();
    };
    bg::background(px, app, ppp);
    mark("background");
    if app.view == View::Main {
        bg::ring(px, app, ppp);
        mark("ring");
        bg::ring_text(px, app, ppp);
        mark("ring_text");
        cards::meters(px, app, ppp);
        modes::row(px, app, ppp);
        power::button(px, app, ppp);
        mark("cards+modes");
        topbar::draw(px, app, ppp);
        sheets::overlay(px, app, ppp);
        mark("sheets");
    } else {
        sheets::login(px, app, ppp);
        topbar::draw(px, app, ppp);
        mark("login");
    }
    topbar::toast(px, app, ppp);
}

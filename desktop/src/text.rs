//! Text: embedded fonts (Inter for numerals, Noto Sans SC for Chinese)
//! rasterised with ab_glyph and composited onto the tiny-skia pixmap.
//!
//! Layout is manual: a line is laid out glyph by glyph, each character
//! taking its font from its code point (ASCII → Inter, the rest → CJK),
//! with kerning. The ink box is kept so callers can centre on the *ink*
//! (the big number must be centred on the ring, bearings excluded).

use crate::geo::{Pos, Rect};
use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use tiny_skia::Color;

const CJK_BYTES: &[u8] = include_bytes!("../../assets/cjk.ttf");
const NUM_LIGHT_BYTES: &[u8] = include_bytes!("../../assets/num-light.ttf");
const NUM_BYTES: &[u8] = include_bytes!("../../assets/num.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// Inter Light 300 — the big temperature number.
    NumLight,
    /// Inter Regular 400 — smaller numbers, Latin.
    Num,
    /// Noto Sans SC 400 — Chinese; also the fallback for anything Inter
    /// lacks (℃, ↑, ↓, …).
    Cjk,
}

/// The design's Chinese is 10–12 px, which reads too small on the real
/// 340 px-wide panel (user feedback, twice). CJK is scaled up well past
/// the design size for legibility; call-site sizes were raised too.
/// Numerals keep their own factor — the user said digits are fine.
const CJK_SIZE_FACTOR: f32 = 1.24;
/// Inter's strokes are thinner than the design's Segoe UI at small sizes;
/// scale the Latin/numeral face up too so it reads the same weight.
const NUM_SIZE_FACTOR: f32 = 1.15;

impl Family {
    fn pick(c: char, primary: Family) -> Family {
        match primary {
            Family::Cjk => Family::Cjk,
            Family::NumLight | Family::Num if c.is_ascii() => primary,
            _ => Family::Cjk,
        }
    }
}

pub struct Fonts {
    cjk: FontArc,
    num_light: FontArc,
    num: FontArc,
}

impl Fonts {
    pub fn load() -> Result<Fonts, String> {
        Ok(Fonts {
            cjk: FontArc::try_from_slice(CJK_BYTES).map_err(|e| format!("cjk: {e}"))?,
            num_light: FontArc::try_from_slice(NUM_LIGHT_BYTES)
                .map_err(|e| format!("num-light: {e}"))?,
            num: FontArc::try_from_slice(NUM_BYTES).map_err(|e| format!("num: {e}"))?,
        })
    }

    fn get(&self, f: Family) -> &FontArc {
        match f {
            Family::NumLight => &self.num_light,
            Family::Num => &self.num,
            Family::Cjk => &self.cjk,
        }
    }
}

/// One positioned glyph.
struct Placed {
    font: Family,
    glyph: ab_glyph::Glyph,
}

/// One line of text, shaped into positioned glyphs.
pub struct Line {
    glyphs: Vec<Placed>,
    /// Ink box in line-local coordinates: origin = pen start at the
    /// baseline, y up negative.
    pub ink: Rect,
    /// Advance width of the whole line.
    pub advance: f32,
}

thread_local! {
    /// Shaped lines by (text, size, family): the panel redraws the same
    /// labels every animation frame, and shaping walks outline bounds.
    static LINE_CACHE: std::cell::RefCell<std::collections::HashMap<(String, u32, Family, u32), std::rc::Rc<Line>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Rasterised glyph coverage by (family, glyph, scale, sub-pixel offset).
    static GLYPH_CACHE: std::cell::RefCell<std::collections::HashMap<(Family, u16, u32, i32, i32), std::rc::Rc<GlyphBitmap>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

struct GlyphBitmap {
    /// Offset of the bitmap's top-left from the integer pen position.
    dx: i32,
    dy: i32,
    w: usize,
    cov: Vec<u8>,
}

/// Shape `text` at `size` px. `primary` picks the Latin face. Cached.
pub fn shape(fonts: &Fonts, text: &str, size: f32, primary: Family) -> std::rc::Rc<Line> {
    shape_x(fonts, text, size, primary, 1.0)
}

/// Like `shape`, but CJK glyphs are horizontally condensed by `x_factor`
/// (advance and outline). For the 4-character mode label in a 43 px cell:
/// full-width glyphs at a legible height cannot fit otherwise.
pub fn shape_x(
    fonts: &Fonts,
    text: &str,
    size: f32,
    primary: Family,
    x_factor: f32,
) -> std::rc::Rc<Line> {
    let key = (text.to_string(), size.to_bits(), primary, x_factor.to_bits());
    if let Some(l) = LINE_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return l;
    }
    let line = std::rc::Rc::new(shape_uncached(fonts, text, size, primary, x_factor));
    LINE_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 512 {
            c.clear();
        }
        c.insert(key, line.clone());
    });
    line
}

fn shape_uncached(fonts: &Fonts, text: &str, size: f32, primary: Family, x_factor: f32) -> Line {
    let scale = PxScale { x: size, y: size };
    let mut glyphs = Vec::new();
    let mut x = 0.0f32;
    let mut ink: Option<(f32, f32, f32, f32)> = None; // l, t, r, b
    let mut prev: Option<(Family, ab_glyph::GlyphId)> = None;
    for c in text.chars() {
        let fam = Family::pick(c, primary);
        let font = fonts.get(fam);
        let factor = match fam {
            Family::Cjk => CJK_SIZE_FACTOR,
            Family::Num => NUM_SIZE_FACTOR,
            Family::NumLight => 1.0,
        };
        let xf = if fam == Family::Cjk { x_factor } else { 1.0 };
        let glyph_scale = ab_glyph::PxScale {
            x: scale.x * factor * xf,
            y: scale.y * factor,
        };
        let sf = font.as_scaled(glyph_scale);
        let id = sf.glyph_id(c);
        if let Some((pf, pid)) = &prev {
            if *pf == fam {
                x += sf.kern(*pid, id);
            }
        }
        let g = ab_glyph::Glyph {
            id,
            scale: glyph_scale,
            position: ab_glyph::point(x, 0.0),
        };
        if let Some(og) = sf.outline_glyph(g.clone()) {
            let b = og.px_bounds();
            ink = Some(match ink {
                None => (b.min.x, b.min.y, b.max.x, b.max.y),
                Some(i) => (
                    i.0.min(b.min.x),
                    i.1.min(b.min.y),
                    i.2.max(b.max.x),
                    i.3.max(b.max.y),
                ),
            });
        }
        glyphs.push(Placed {
            font: fam,
            glyph: g,
        });
        x += sf.h_advance(id);
        prev = Some((fam, id));
    }
    let (l, t, r, b) = ink.unwrap_or((0.0, 0.0, 0.0, 0.0));
    Line {
        glyphs,
        ink: Rect::new(l, t, r - l, b - t),
        advance: x,
    }
}

pub enum Anchor {
    Left,
    Center,
    Right,
}

/// Draw `line` so that its **ink box** is horizontally anchored at `p.x`
/// (Left/Center/Right of the ink) and vertically centred on `p.y`.
pub fn draw_centered(
    px: &mut tiny_skia::Pixmap,
    line: &Line,
    p: Pos,
    anchor: Anchor,
    color: Color,
    ppp: f32,
) {
    let w = line.ink.w;
    let ink_left = match anchor {
        Anchor::Left => p.x,
        Anchor::Center => p.x - w / 2.0,
        Anchor::Right => p.x - w,
    };
    // Pen x so that ink starts at ink_left; baseline so ink is centred on p.y.
    let pen_x = ink_left - line.ink.x;
    let baseline_y = p.y - line.ink.y - line.ink.h / 2.0;
    draw(px, line, pen_x, baseline_y, color, ppp);
}

/// Draw at an explicit pen origin / baseline (points).
pub fn draw(
    px: &mut tiny_skia::Pixmap,
    line: &Line,
    pen_x: f32,
    baseline_y: f32,
    color: Color,
    ppp: f32,
) {
    let fonts = crate::canvas::fonts();
    let a = color.alpha();
    let (cr, cg, cb) = (
        color.red() * 255.0,
        color.green() * 255.0,
        color.blue() * 255.0,
    );
    let w = px.width() as i32;
    let h = px.height() as i32;
    let data = px.data_mut();
    for g in &line.glyphs {
        let gx = pen_x * ppp + g.glyph.position.x * ppp;
        let gy = baseline_y * ppp;
        // Quantise the sub-pixel offset to 1/8 px for the coverage cache.
        let ix = gx.floor() as i32;
        let iy = gy.floor() as i32;
        let qx = ((gx - ix as f32) * 8.0).round() as i32;
        let qy = ((gy - iy as f32) * 8.0).round() as i32;
        let scale = ab_glyph::PxScale {
            x: g.glyph.scale.x * ppp,
            y: g.glyph.scale.y * ppp,
        };
        let key = (g.font, g.glyph.id.0, scale.x.to_bits(), qx, qy);
        let bmp = GLYPH_CACHE.with(|c| {
            if let Some(b) = c.borrow().get(&key).cloned() {
                return Some(b);
            }
            let sf = fonts.get(g.font).as_scaled(scale);
            let gl = ab_glyph::Glyph {
                id: g.glyph.id,
                scale,
                position: ab_glyph::point(qx as f32 / 8.0, qy as f32 / 8.0),
            };
            let og = sf.outline_glyph(gl)?;
            let b = og.px_bounds();
            let bw = (b.max.x - b.min.x).ceil().max(0.0) as usize;
            let bh = (b.max.y - b.min.y).ceil().max(0.0) as usize;
            let mut cov = vec![0u8; bw * bh];
            og.draw(|x, y, c| {
                if (x as usize) < bw && (y as usize) < bh {
                    cov[y as usize * bw + x as usize] = (c * 255.0) as u8;
                }
            });
            let bmp = std::rc::Rc::new(GlyphBitmap {
                dx: b.min.x.floor() as i32,
                dy: b.min.y.floor() as i32,
                w: bw,
                cov,
            });
            let mut c = c.borrow_mut();
            if c.len() > 2048 {
                c.clear();
            }
            c.insert(key, bmp.clone());
            Some(bmp)
        });
        let Some(bmp) = bmp else { continue };
        if bmp.w == 0 {
            continue;
        }
        let bh = bmp.cov.len() / bmp.w;
        for row in 0..bh {
            let y = iy + bmp.dy + row as i32;
            if y < 0 || y >= h {
                continue;
            }
            for col in 0..bmp.w {
                let cov = bmp.cov[row * bmp.w + col] as f32 / 255.0 * a;
                if cov <= 0.0 {
                    continue;
                }
                let x = ix + bmp.dx + col as i32;
                if x < 0 || x >= w {
                    continue;
                }
                let i = (y as usize * w as usize + x as usize) * 4;
                let inv = 1.0 - cov;
                data[i] = (cr * cov + data[i] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                data[i + 1] = (cg * cov + data[i + 1] as f32 * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                data[i + 2] = (cb * cov + data[i + 2] as f32 * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                data[i + 3] = (a * cov * 255.0 + data[i + 3] as f32 * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }
}

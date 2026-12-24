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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Inter Light 300 — the big temperature number.
    NumLight,
    /// Inter Regular 400 — smaller numbers, Latin.
    Num,
    /// Noto Sans SC 400 — Chinese; also the fallback for anything Inter
    /// lacks (℃, ↑, ↓, …).
    Cjk,
}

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
            num_light: FontArc::try_from_slice(NUM_LIGHT_BYTES).map_err(|e| format!("num-light: {e}"))?,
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
    pub font_size: f32,
}

/// Shape `text` at `size` px. `primary` picks the Latin face.
pub fn shape(fonts: &Fonts, text: &str, size: f32, primary: Family) -> Line {
    let scale = PxScale { x: size, y: size };
    let mut glyphs = Vec::new();
    let mut x = 0.0f32;
    let mut ink: Option<(f32, f32, f32, f32)> = None; // l, t, r, b
    let mut prev: Option<(Family, ab_glyph::GlyphId)> = None;
    for c in text.chars() {
        let fam = Family::pick(c, primary);
        let font = fonts.get(fam);
        let sf = font.as_scaled(scale);
        let id = sf.glyph_id(c);
        if let Some((pf, pid)) = &prev {
            if *pf == fam {
                x += sf.kern(*pid, id);
            }
        }
        let g = ab_glyph::Glyph { id, scale, position: ab_glyph::point(x, 0.0) };
        if let Some(og) = sf.outline_glyph(g.clone()) {
            let b = og.px_bounds();
            ink = Some(match ink {
                None => (b.min.x, b.min.y, b.max.x, b.max.y),
                Some(i) => (i.0.min(b.min.x), i.1.min(b.min.y), i.2.max(b.max.x), i.3.max(b.max.y)),
            });
        }
        glyphs.push(Placed { font: fam, glyph: g });
        x += sf.h_advance(id);
        prev = Some((fam, id));
    }
    let (l, t, r, b) = ink.unwrap_or((0.0, 0.0, 0.0, 0.0));
    Line { glyphs, ink: Rect::new(l, t, r - l, b - t), advance: x, font_size: size }
}

pub enum Anchor {
    Left,
    Center,
    Right,
}

/// Draw `line` so that its **ink box** is horizontally anchored at `p.x`
/// (Left/Center/Right of the ink) and vertically centred on `p.y`.
pub fn draw_centered(px: &mut tiny_skia::Pixmap, line: &Line, p: Pos, anchor: Anchor, color: Color, ppp: f32) {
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
pub fn draw(px: &mut tiny_skia::Pixmap, line: &Line, pen_x: f32, baseline_y: f32, color: Color, ppp: f32) {
    let fonts = crate::canvas::fonts();
    let a = color.alpha();
    // tiny-skia stores premultiplied RGBA; a glyph is colour×coverage.
    let (pr, pg, pb) = (color.red() * a, color.green() * a, color.blue() * a);
    let w = px.width() as i32;
    let h = px.height() as i32;
    let data = px.data_mut();
    for g in &line.glyphs {
        let sf = fonts.get(g.font).as_scaled(g.glyph.scale);
        let mut gl = g.glyph.clone();
        gl.position.x = pen_x * ppp + g.glyph.position.x * ppp;
        gl.position.y = baseline_y * ppp;
        let Some(og) = sf.outline_glyph(gl) else { continue };
        let b = og.px_bounds();
        let bx = b.min.x.floor() as i32;
        let by = b.min.y.floor() as i32;
        og.draw(|gx, gy, cov| {
            let cov = cov * a;
            if cov <= 0.0 {
                return;
            }
            let (x, y) = (bx + gx as i32, by + gy as i32);
            if x < 0 || y < 0 || x >= w || y >= h {
                return;
            }
            let i = (y as usize * w as usize + x as usize) * 4;
            let inv = 1.0 - cov;
            data[i] = (pr * cov * 255.0 + data[i] as f32 * inv).round().clamp(0.0, 255.0) as u8;
            data[i + 1] = (pg * cov * 255.0 + data[i + 1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
            data[i + 2] = (pb * cov * 255.0 + data[i + 2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
            data[i + 3] = (a * cov * 255.0 + data[i + 3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
        });
    }
}

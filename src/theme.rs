//! Design tokens: every colour, size and font in 设计说明.md, in one place.

use tiny_skia::Color;

// ---- Palette ---------------------------------------------------------------

/// `#rrggbb` → opaque colour.
pub fn c(hex: u32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}
pub fn ca(hex: u32, a: u8) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, a)
}
pub fn white(a: u8) -> Color {
    Color::from_rgba8(255, 255, 255, a)
}

pub fn text_main() -> Color {
    c(0xEEF3F8)
}
#[allow(dead_code)] // design token, kept for parity with 设计说明
pub fn text_sub() -> Color {
    c(0x93A3B5)
}
#[allow(dead_code)] // design token, kept for parity with 设计说明
pub fn text_faint() -> Color {
    c(0x5D6D80)
}
pub fn text_disabled() -> Color {
    c(0x54657A)
}

pub fn cool_hi() -> Color {
    c(0x6FC3DF)
}
pub fn cool_lo() -> Color {
    c(0x4A90C4)
}
pub fn warm_hi() -> Color {
    c(0xF6D3A1)
}
pub fn warm_mid() -> Color {
    c(0xF2B879)
}
pub fn warm_lo() -> Color {
    c(0xE08A5A)
}
pub fn keep_hi() -> Color {
    c(0x9FE3D2)
}
pub fn keep_lo() -> Color {
    c(0x4FAE9D)
}
pub fn danger() -> Color {
    c(0xE08A8A)
}
#[allow(dead_code)] // design token, kept for parity with 设计说明
pub fn link() -> Color {
    c(0x8FD4EC)
}
pub fn online() -> Color {
    c(0x7FD1A8)
}
pub fn connecting() -> Color {
    c(0xF2C879)
}

// ---- Geometry (points) -----------------------------------------------------

pub const PANEL_W: f32 = 340.0;
pub const PANEL_H: f32 = 500.0;
#[allow(dead_code)] // design token, kept for parity with 设计说明
pub const RADIUS_PANEL: f32 = 18.0;

/// Ring box: 216×216, 2 px under the top bar.
pub const RING_BOX: f32 = 216.0;
pub const RING_R: f32 = 96.0;
pub const RING_R_HAIR: f32 = 84.0;
pub const RING_R_DISC: f32 = 88.0;
pub const RING_STROKE: f32 = 3.5;
pub const THUMB_R: f32 = 5.5;
pub const TOPBAR_H: f32 = 38.0;

pub const METER_PAD: f32 = 18.0;
pub const METER_GAP: f32 = 10.0;
pub const METER_H: f32 = 58.0;
/// Top of the meter row: 12 px under the ring box (CSS `.meters` padding).
pub const METER_Y: f32 = TOPBAR_H + 2.0 + RING_BOX + 12.0;

pub const MODE_PAD: f32 = 14.0;
pub const MODE_GAP: f32 = 5.0;
pub const MODE_H: f32 = 56.0;
/// 14 px under the meter row.
pub const MODE_Y: f32 = METER_Y + METER_H + 14.0;

pub const POWER_R: f32 = 26.0;
/// Bottom 20 px.
pub const POWER_CY: f32 = PANEL_H - 20.0 - POWER_R;

pub const RADIUS_CARD: f32 = 14.0;
pub const RADIUS_MODE: f32 = 12.0;
pub const RADIUS_SHEET: f32 = 16.0;

// ---- Modes (row order) -------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeId {
    Normal,
    Falls,
    Fast,
    Health,
    Eco,
    Valley,
    Reserve,
}

impl ModeId {
    pub const ALL: [ModeId; 7] = [
        ModeId::Normal,
        ModeId::Falls,
        ModeId::Fast,
        ModeId::Health,
        ModeId::Eco,
        ModeId::Valley,
        ModeId::Reserve,
    ];

    pub fn code(self) -> u32 {
        match self {
            ModeId::Normal => 1,
            ModeId::Falls => 12,
            ModeId::Fast => 3,
            ModeId::Health => 10,
            ModeId::Eco => 32,
            ModeId::Valley => 4,
            ModeId::Reserve => 256,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ModeId::Normal => "普通",
            ModeId::Falls => "瀑布洗",
            ModeId::Fast => "速热洗",
            ModeId::Health => "健康浴",
            ModeId::Eco => "省电浴",
            ModeId::Valley => "峰谷节能",
            ModeId::Reserve => "预约",
        }
    }

    /// Temperature written when entering the mode.
    pub fn temp(self) -> u32 {
        match self {
            ModeId::Normal | ModeId::Fast | ModeId::Valley => 42,
            ModeId::Falls | ModeId::Health => 80,
            ModeId::Eco => 45,
            ModeId::Reserve => 75,
        }
    }

    /// Fixed-temperature modes cannot be adjusted.
    pub fn adjustable(self) -> bool {
        matches!(self, ModeId::Normal | ModeId::Fast | ModeId::Valley)
    }

    pub fn from_code(code: u32) -> Option<ModeId> {
        Self::ALL.iter().copied().find(|m| m.code() == code)
    }

    /// Column index in the row.
    #[allow(dead_code)] // design token, kept for parity with 设计说明
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }
}

// ---- Colour maths -----------------------------------------------------------

/// Temperature → colour. The colour *is* the temperature: 5℃ cold blue
/// → 30 cyan → 45 teal-green → 55 warm yellow → 68 orange → 85 soft red.
pub fn temp_color(t: f32) -> Color {
    const STOPS: [(f32, [u8; 3]); 6] = [
        (5.0, [127, 196, 232]),
        (30.0, [111, 205, 205]),
        (45.0, [168, 216, 178]),
        (55.0, [242, 205, 145]),
        (68.0, [242, 168, 110]),
        (85.0, [239, 138, 110]),
    ];
    let idx = if t <= STOPS[0].0 {
        0
    } else if t >= STOPS[5].0 {
        4
    } else {
        STOPS.windows(2).position(|w| t <= w[1].0).unwrap_or(4)
    };
    let (t0, a) = STOPS[idx];
    let (t1, b) = STOPS[idx + 1];
    let f = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
    let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * f).round() as u8;
    Color::from_rgba8(m(0), m(1), m(2), 255)
}

/// Scale a colour's alpha (stays straight alpha).
pub fn alpha(color: Color, a: f32) -> Color {
    Color::from_rgba(
        color.red(),
        color.green(),
        color.blue(),
        color.alpha() * a.clamp(0.0, 1.0),
    )
    .unwrap_or(Color::TRANSPARENT)
}

/// Linear interpolation in sRGB space (what CSS transitions do).
pub fn lerp(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let f = |x: f32, y: f32| x + (y - x) * t;
    Color::from_rgba(
        f(a.red(), b.red()),
        f(a.green(), b.green()),
        f(a.blue(), b.blue()),
        f(a.alpha(), b.alpha()),
    )
    .unwrap_or(a)
}

/// Frame-rate independent exponential ease (≈ CSS `transition: .45s`).
pub fn approach(cur: f32, target: f32, dt: f32) -> f32 {
    let k = 1.0 - (-dt * 7.0).exp();
    cur + (target - cur) * k
}

pub fn approach_color(cur: Color, target: Color, dt: f32) -> Color {
    lerp(cur, target, 1.0 - (-dt * 7.0).exp())
}

/// Has `cur` settled on `target` within a visible epsilon?
pub fn settled(cur: f32, target: f32) -> bool {
    (cur - target).abs() < 0.002
}

pub fn color_settled(cur: Color, target: Color) -> bool {
    (cur.red() - target.red()).abs() < 0.002
        && (cur.green() - target.green()).abs() < 0.002
        && (cur.blue() - target.blue()).abs() < 0.002
        && (cur.alpha() - target.alpha()).abs() < 0.002
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_color_hits_the_stops() {
        assert_eq!(temp_color(5.0), Color::from_rgba8(127, 196, 232, 255));
        assert_eq!(temp_color(85.0), Color::from_rgba8(239, 138, 110, 255));
        assert_eq!(temp_color(55.0), Color::from_rgba8(242, 205, 145, 255));
        assert_eq!(temp_color(90.0), Color::from_rgba8(239, 138, 110, 255));
        assert_eq!(temp_color(0.0), Color::from_rgba8(127, 196, 232, 255));
    }

    #[test]
    fn temp_color_midpoints_are_linear() {
        // 35℃ is 1/3 of the way 30→45: 111+57/3=130, 205+11/3≈209, 205-27/3=196
        assert_eq!(temp_color(35.0), Color::from_rgba8(130, 209, 196, 255));
    }

    #[test]
    fn lerp_half_is_midpoint() {
        let m = lerp(Color::WHITE, Color::BLACK, 0.5);
        assert!((m.red() - 0.5).abs() < 1e-4);
    }
}

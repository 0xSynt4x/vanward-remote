//! Frame assembly: a tiny-skia pixmap → the `u32` buffer softbuffer wants.
//!
//! The window itself is opaque and square; Windows 11's DWM rounds the
//! corners for us (`DWMWA_WINDOW_CORNER_PREFERENCE`), so no alpha channel
//! needs to travel through softbuffer and nothing is composited on the GPU.

use crate::app::App;
use crate::draw;
use crate::text::Fonts;
use std::sync::OnceLock;
use tiny_skia::Pixmap;

static FONTS: OnceLock<Fonts> = OnceLock::new();

pub fn fonts() -> &'static Fonts {
    FONTS.get_or_init(|| match Fonts::load() {
        Ok(f) => f,
        Err(e) => panic!("embedded fonts: {e}"),
    })
}

thread_local! {
    /// Reused frame pixmap: allocating 340×500×4 every frame is waste.
    static PIXMAP: std::cell::RefCell<Option<Pixmap>> = const { std::cell::RefCell::new(None) };
}

/// Paint the panel. Returns the pixel buffer (packed as softbuffer wants on
/// Windows: `0x00RRGGBB`) and whether any animation is still running.
pub fn render(app: &mut App, w: u32, h: u32, ppp: f32, dt: f32) -> (Vec<u32>, bool) {
    let animating = app.tick(dt);
    let out = PIXMAP.with(|cell| {
        let mut slot = cell.borrow_mut();
        let stale = slot
            .as_ref()
            .is_none_or(|p| p.width() != w || p.height() != h);
        if stale {
            *slot = Pixmap::new(w, h);
        }
        match slot.as_mut() {
            Some(px) => {
                draw::panel(px, app, ppp);
                pack(px)
            }
            None => vec![0; (w * h) as usize],
        }
    });
    app.needs_redraw = false;
    (out, animating)
}

/// tiny-skia stores premultiplied RGBA bytes; softbuffer on Windows wants
/// `0x00RRGGBB` little-endian (i.e. B, G, R, 0 in memory).
fn pack(px: &Pixmap) -> Vec<u32> {
    let src = px.data();
    let mut out = Vec::with_capacity(src.len() / 4);
    for p in src.as_chunks::<4>().0 {
        // The window is opaque, so alpha is always 255: no un-premultiply.
        out.push((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32);
    }
    out
}

/// Save the frame as PNG (feature `screenshot`).
#[cfg(feature = "screenshot")]
pub fn save_png(buf: &[u32], w: u32, h: u32, path: &std::path::Path) {
    let mut rgba = Vec::with_capacity(buf.len() * 4);
    for p in buf {
        rgba.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]);
    }
    match image::save_buffer_with_format(
        path,
        &rgba,
        w,
        h,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    ) {
        Ok(()) => log::info!("screenshot saved to {}", path.display()),
        Err(e) => log::error!("screenshot: {e}"),
    }
}

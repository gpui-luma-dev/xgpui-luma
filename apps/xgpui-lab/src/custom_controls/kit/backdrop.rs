//! The page backdrop: a dot grid over a dithered oval glow in the upper part of the page, from the
//! look's gray scale.
use std::sync::Arc;

use gpui::{Bounds, Corners, Hsla, Pixels, RenderImage, Window, fill, point, px, size};
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_look_radix::{Look, ScaleFamily};

/// The page's colors: its base gray, the glow's center and the dots. Gray step 1 is almost white in
/// light mode and washes the glow out, so light mode takes darker steps.
pub(crate) struct Backdrop {
    base: Hsla,
    glow: Hsla,
    dot: Hsla,
}

impl Backdrop {
    pub(crate) fn for_look(look: &Look) -> Self {
        let (base, glow, dot) = match look.mode() {
            ThemeMode::Light => (3, 5, 8),
            _ => (1, 4, 6),
        };
        let gray = |step| look.resolve_step(ScaleFamily::Gray, step).hsla();
        Self { base: gray(base), glow: gray(glow), dot: gray(dot) }
    }

    /// The page's plain background color, under the glow.
    pub(crate) fn base(&self) -> Hsla {
        self.base
    }

    /// The painter for `LabScreen::backdrop`.
    pub(crate) fn painter(self) -> impl FnOnce(Bounds<Pixels>, &mut Window) {
        paint(self.base, self.glow, self.dot)
    }
}

/// Gap between the dots of the page's grid, and a dot's radius, in pixels.
const DOT_GAP: f32 = 22.;
const DOT_RADIUS: f32 = 1.;

/// The glow image, kept until the page's size or colors change: it is one pixel per device pixel.
type GlowCache = Option<((u32, u32, [u32; 6]), Arc<RenderImage>)>;

thread_local! {
    static GLOW: std::cell::RefCell<GlowCache> = const { std::cell::RefCell::new(None) };
}

/// A pseudo-random value in 0..1 for a pixel, for dithering.
fn noise(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B);
    n ^= n >> 15;
    n = n.wrapping_mul(0x2C1B_3C6D);
    n ^= n >> 12;
    n = n.wrapping_mul(0x297A_2D39);
    n ^= n >> 15;
    (n >> 8) as f32 / (1u32 << 24) as f32
}

/// The oval glow as an image, `base` at its edge and `glow` at its center, in the upper part of
/// the page. gpui has no radial brush, and drawing it as rings leaves visible bands (an 8-bit
/// channel has only a few dozen levels between these two colors), so each pixel is dithered:
/// rounded up or down at random, in proportion to where it falls between two levels.
fn glow_image(width: u32, height: u32, base: Hsla, glow: Hsla) -> Arc<RenderImage> {
    let (base, glow) = (gpui::Rgba::from(base), gpui::Rgba::from(glow));
    let (center_x, center_y) = (width as f32 * 0.5, height as f32 * 0.12);
    let (radius_x, radius_y) = (width as f32 * 0.6, height as f32 * 0.5);
    let mut pixels = image::RgbaImage::new(width, height);
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        let (dx, dy) = ((x as f32 - center_x) / radius_x, (y as f32 - center_y) / radius_y);
        let t = (1. - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        let dither = noise(x, y);
        let channel = |from: f32, to: f32| ((from + (to - from) * t) * 255. + dither).floor().clamp(0., 255.) as u8;
        // GPUI RenderImage expects BGRA channel order.
        *pixel = image::Rgba([channel(base.b, glow.b), channel(base.g, glow.g), channel(base.r, glow.r), 255]);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

/// Paints the backdrop: an oval glow in the upper part of the page, fading from `glow` at its
/// center into `base`, under a grid of small dots.
fn paint(base: Hsla, glow: Hsla, dot: Hsla) -> impl FnOnce(Bounds<Pixels>, &mut Window) {
    move |bounds, window| {
        let (x, y) = (bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
        let scale = window.scale_factor();
        let (pixel_width, pixel_height) = ((width * scale).round() as u32, (height * scale).round() as u32);
        if pixel_width > 0 && pixel_height > 0 {
            let key = (pixel_width, pixel_height, [base.h, base.s, base.l, glow.h, glow.s, glow.l].map(f32::to_bits));
            let image = GLOW.with(|cache| {
                let mut cache = cache.borrow_mut();
                match &*cache {
                    Some((cached, image)) if *cached == key => image.clone(),
                    _ => {
                        let image = glow_image(pixel_width, pixel_height, base, glow);
                        *cache = Some((key, image.clone()));
                        image
                    }
                }
            });
            let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
        }
        let color = dot.opacity(0.35);
        let (columns, rows) = ((width / DOT_GAP) as usize + 1, (height / DOT_GAP) as usize + 1);
        for row in 0..rows {
            for column in 0..columns {
                let at =
                    point(px(x + DOT_GAP / 2. + column as f32 * DOT_GAP), px(y + DOT_GAP / 2. + row as f32 * DOT_GAP));
                let mut dot = fill(
                    Bounds::new(
                        at - point(px(DOT_RADIUS), px(DOT_RADIUS)),
                        size(px(DOT_RADIUS * 2.), px(DOT_RADIUS * 2.)),
                    ),
                    color,
                );
                dot.corner_radii = Corners::all(px(DOT_RADIUS));
                window.paint_quad(dot);
            }
        }
    }
}

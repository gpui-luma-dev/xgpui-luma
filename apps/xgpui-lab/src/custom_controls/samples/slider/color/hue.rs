//! The Color design's track: a hue rainbow, painted through the SDK's `DomainTrackRenderer` hook.
//!
//! The themed slider template already draws a domain track under its handle, so this design needs
//! nothing beyond the renderer: the rung is "domain track".
use gpui::{Bounds, Hsla, Pixels, Window, fill, hsla, linear_color_stop, linear_gradient, point, px, size};
use xgpui_luma::controls::slider::{DomainTrackRenderer, SliderOrientation};

/// The color at a hue in degrees (0..360), at a fixed saturation and lightness.
pub(crate) fn at(hue: f32) -> Hsla {
    hsla(hue.rem_euclid(360.) / 360., 0.85, 0.55, 1.)
}

/// `#RRGGBB` for a color.
pub(crate) fn hex(color: Hsla) -> String {
    let rgb = gpui::Rgba::from(color);
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02X}{:02X}{:02X}", byte(rgb.r), byte(rgb.g), byte(rgb.b))
}

pub(crate) struct HueTrack;

impl DomainTrackRenderer for HueTrack {
    fn paint(&self, bounds: Bounds<Pixels>, _: SliderOrientation, reversed: bool, window: &mut Window) {
        // One two-stop gradient per strip: a gradient quad takes at most two stops.
        const STRIPS: usize = 36;
        let width = bounds.size.width.as_f32() / STRIPS as f32;
        for strip in 0..STRIPS {
            let (a, b) = (strip as f32 / STRIPS as f32, (strip + 1) as f32 / STRIPS as f32);
            let (a, b) = if reversed { (1. - a, 1. - b) } else { (a, b) };
            let origin = point(bounds.origin.x + px(strip as f32 * width), bounds.origin.y);
            // A hair of overlap hides the seams between strips.
            let strip_bounds = Bounds { origin, size: size(px(width + 0.75), bounds.size.height) };
            window.paint_quad(fill(
                strip_bounds,
                linear_gradient(90., linear_color_stop(at(a * 360.), 0.), linear_color_stop(at(b * 360.), 1.)),
            ));
        }
    }

    fn get_color_at_position(&self, position: f32) -> Option<Hsla> {
        Some(at(position.clamp(0., 1.) * 360.))
    }
}

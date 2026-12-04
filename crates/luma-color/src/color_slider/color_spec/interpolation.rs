use gpui::{Hsla, Rgba};
use xgpui_luma::color::gpui_bridge;

pub fn interpolate_rgb(start: Hsla, end: Hsla, t: f32) -> Hsla {
    let start_rgba = gpui_bridge::preview_rgba(start);
    let end_rgba = gpui_bridge::preview_rgba(end);

    let r = start_rgba.r + (end_rgba.r - start_rgba.r) * t;
    let g = start_rgba.g + (end_rgba.g - start_rgba.g) * t;
    let b = start_rgba.b + (end_rgba.b - start_rgba.b) * t;
    let a = start_rgba.a + (end_rgba.a - start_rgba.a) * t;

    gpui_bridge::preview_hsla(Rgba { r, g, b, a })
}

pub fn interpolate_hsl(start: Hsla, end: Hsla, t: f32) -> Hsla {
    // Hue interpolation needs to handle the wrap-around
    let mut h1 = start.h;
    let mut h2 = end.h;

    let dh = h2 - h1;
    if dh > 0.5 {
        h1 += 1.0;
    } else if dh < -0.5 {
        h2 += 1.0;
    }

    let h = (h1 + (h2 - h1) * t) % 1.0;
    let s = start.s + (end.s - start.s) * t;
    let l = start.l + (end.l - start.l) * t;
    let a = start.a + (end.a - start.a) * t;

    gpui::hsla(h, s, l, a)
}

/// Interpolate prepared sRGB previews through D65 CIELAB.
pub fn interpolate_lab(start: Hsla, end: Hsla, t: f32) -> Hsla {
    let start_rgb = gpui_bridge::preview_rgba(start);
    let end_rgb = gpui_bridge::preview_rgba(end);

    let (l1, a1, b1) = super::rgb_to_lab(start_rgb);
    let (l2, a2, b2) = super::rgb_to_lab(end_rgb);

    let l = l1 + (l2 - l1) * t;
    let a = a1 + (a2 - a1) * t;
    let b = b1 + (b2 - b1) * t;
    let alpha = start_rgb.a + (end_rgb.a - start_rgb.a) * t;

    gpui_bridge::preview_hsla(super::lab_to_rgb(l, a, b, alpha))
}

/// Interpolate source colors in an explicitly selected space, before preview mapping,
/// with `xgpui-color`'s gradient math (encoded sRGB output). Alpha is straight.
/// This is a UI gradient operation.
pub fn interpolate_source(
    start: xgpui_luma::color::ColorValue,
    end: xgpui_luma::color::ColorValue,
    t: f32,
    space: super::super::types::ColorInterpolation,
) -> anyhow::Result<xgpui_luma::color::ColorValue> {
    use xgpui_color::{ColorInterpolation, HueInterpolation, LinearGradient, RgbSpace, WhitePoint};
    use xgpui_luma::color::ColorValue;
    use super::super::types::ColorInterpolation as Space;
    start.validate()?;
    end.validate()?;
    anyhow::ensure!(t.is_finite() && (0.0..=1.0).contains(&t), "gradient position must be in 0..=1");
    if t == 0.0 {
        return Ok(start);
    }
    if t == 1.0 {
        return Ok(end);
    }
    let interpolation = match space {
        Space::Rgb => ColorInterpolation::EncodedRgb,
        Space::Hsl => ColorInterpolation::Hsl(HueInterpolation::Shorter),
        // Matches the D65 Lab channels of the slider's Lab specification.
        Space::Lab => ColorInterpolation::Lab(WhitePoint::D65),
    };
    let colors = [start.to_linear_rgba(RgbSpace::Srgb)?, end.to_linear_rgba(RgbSpace::Srgb)?];
    let sample = LinearGradient::new([0.0, 0.0], [1.0, 0.0], colors, RgbSpace::Srgb, interpolation)
        .and_then(|gradient| gradient.sample_at(t.into()))?;
    let result = ColorValue::from_encoded(sample.rgb().encode()?, sample.alpha() as f32)?;
    result.validate()?;
    Ok(result)
}

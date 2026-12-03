//! f32 encoded-RGB views of source colors, for lab code that paints or formats channels.

use xgpui_color::{GamutMapping, RgbSpace};
use xgpui_luma::color::ColorValue;

/// Unclamped encoded `[r, g, b, alpha]` in `space`.
pub(crate) fn encoded_rgba(color: ColorValue, space: RgbSpace) -> anyhow::Result<[f32; 4]> {
    let (rgb, alpha) = color.to_encoded(space)?;
    let [r, g, b] = rgb.components().map(|v| v as f32);
    Ok([r, g, b, alpha])
}

/// Encoded `[r, g, b, alpha]` in `space`, bounded by `policy`.
pub(crate) fn mapped_rgba(color: ColorValue, space: RgbSpace, policy: GamutMapping) -> anyhow::Result<[f32; 4]> {
    let linear = color.map_gamut(space, policy)?;
    let [r, g, b] = linear.rgb().encode()?.components().map(|v| v as f32);
    Ok([r, g, b, linear.alpha() as f32])
}

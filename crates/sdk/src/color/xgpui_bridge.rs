//! Explicit boundary between [`ColorValue`] and `xgpui-color` (f64, unclamped).
//!
//! These conversions use `xgpui-color` math only and never gamut-map: extended
//! RGB and out-of-range chroma pass through. Alpha is carried unchanged. f64
//! results are narrowed to f32 and rejected if they no longer fit.

use anyhow::{Context, Result, ensure};
use xgpui_color::{ColorError, EncodedRgb, LinearRgb, LinearRgba, Oklab, Oklch, RgbSpace};

use super::ColorValue;

impl ColorValue {
    /// Linear RGB in `space`, without clipping. Oklch sources are converted
    /// through Oklab; RGB sources are decoded in their own space first.
    pub fn to_linear_rgba(self, space: RgbSpace) -> Result<LinearRgba> {
        self.validate()?;
        let (_, [x, y, z, alpha]) = self.components();
        let components = [x, y, z].map(f64::from);
        let convert = || -> std::result::Result<LinearRgba, ColorError> {
            let linear = match self {
                Self::Srgb(_) => EncodedRgb::new(RgbSpace::Srgb, components)?.decode()?,
                Self::LinearSrgb(_) => LinearRgb::new(RgbSpace::Srgb, components)?,
                Self::DisplayP3(_) => EncodedRgb::new(RgbSpace::DisplayP3, components)?.decode()?,
                Self::Oklch(_) => Oklch::new(x.into(), y.into(), z.into())?.to_oklab()?.to_linear(space)?,
            };
            LinearRgba::new(linear.convert(space)?, alpha.into())
        };
        convert().context("xgpui-color conversion to linear RGB")
    }

    /// Oklch plus straight alpha, which `xgpui_color::Oklch` does not carry.
    /// Hue is normalized to 0..360 and is zero when chroma is exactly zero.
    pub fn to_oklch(self) -> Result<(Oklch, f32)> {
        self.validate()?;
        let (_, [l, c, h, alpha]) = self.components();
        let color = match self {
            Self::Oklch(_) => Oklch::new(l.into(), c.into(), h.into()),
            _ => self.to_linear_rgba(RgbSpace::Srgb)?.rgb().to_oklab().and_then(Oklab::to_oklch),
        }
        .context("xgpui-color conversion to Oklch")?;
        Ok((color, alpha))
    }

    /// Import linear RGB without clipping. Display P3 becomes [`ColorValue::DisplayP3`]
    /// (encoded); sRGB and spaces `ColorValue` cannot hold (Rec. 2020, Adobe RGB,
    /// ProPhoto RGB, …) become extended-range [`ColorValue::LinearSrgb`].
    pub fn from_linear_rgba(color: LinearRgba) -> Result<Self> {
        let rgb = color.rgb();
        let components = match rgb.space() {
            RgbSpace::DisplayP3 => rgb.encode().map(EncodedRgb::components),
            _ => rgb.convert(RgbSpace::Srgb).map(LinearRgb::components),
        }
        .context("xgpui-color conversion from linear RGB")?;
        let [r, g, b] = narrow(components)?;
        let alpha = color.alpha() as f32;
        let value = match rgb.space() {
            RgbSpace::DisplayP3 => Self::display_p3(r, g, b, alpha),
            _ => Self::linear_srgb(r, g, b, alpha),
        };
        value.validate()?;
        Ok(value)
    }

    /// Import Oklch with straight alpha, keeping xgpui's normalized hue.
    pub fn from_oklch(color: Oklch, alpha: f32) -> Result<Self> {
        let [l, c, h] = narrow(color.components())?;
        let value = Self::oklch(l, c, h, alpha);
        value.validate()?;
        Ok(value)
    }
}

/// Narrow f64 channels to f32, rejecting values that overflow to infinity.
fn narrow(components: [f64; 3]) -> Result<[f32; 3]> {
    let narrowed = components.map(|v| v as f32);
    ensure!(narrowed.iter().all(|v| v.is_finite()), "color component overflows f32");
    Ok(narrowed)
}

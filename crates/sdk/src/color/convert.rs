//! Conversions between [`ColorValue`] and `xgpui-color` (f64, unclamped unless mapped).
//!
//! All math is `xgpui-color`'s. Alpha is carried unchanged and returned beside
//! types that do not hold it. f64 results are narrowed to f32 and rejected if
//! they no longer fit.

use anyhow::{Context, Result, ensure};
use xgpui_color::{ColorError, EncodedRgb, GamutMapping, LinearRgb, LinearRgba, Oklab, Oklch, RgbSpace};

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

    /// Encoded RGB in `space` plus straight alpha, without clipping. A source
    /// already encoded in `space` is returned with its exact components.
    pub fn to_encoded(self, space: RgbSpace) -> Result<(EncodedRgb, f32)> {
        self.validate()?;
        let alpha = self.alpha();
        let exact = match (self, space) {
            (Self::Srgb([r, g, b, _]), RgbSpace::Srgb) | (Self::DisplayP3([r, g, b, _]), RgbSpace::DisplayP3) => {
                Some([r, g, b].map(f64::from))
            }
            _ => None,
        };
        let encoded = match exact {
            Some(components) => EncodedRgb::new(space, components),
            None => self.to_linear_rgba(space)?.rgb().encode(),
        }
        .context("xgpui-color conversion to encoded RGB")?;
        ensure!(encoded.components().iter().all(|v| (*v as f32).is_finite()), "color component overflows f32");
        Ok((encoded, alpha))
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

    /// True when every channel lies in the closed RGB cube of `space`.
    pub fn is_in_gamut(self, space: RgbSpace) -> Result<bool> {
        Ok(self.to_linear_rgba(space)?.rgb().is_in_gamut())
    }

    /// Bounded linear RGB in `space`, mapped by `policy`. The source is unchanged;
    /// already in-gamut colors are returned unmapped. Encode with `.rgb().encode()`.
    pub fn map_gamut(self, space: RgbSpace, policy: GamutMapping) -> Result<LinearRgba> {
        self.to_linear_rgba(space)?.map_gamut(space, policy).context("xgpui-color gamut mapping")
    }

    /// Import encoded RGB without clipping. sRGB and Display P3 keep their encoded
    /// components; spaces `ColorValue` cannot hold (Rec. 2020, Adobe RGB, …) become
    /// extended-range [`ColorValue::LinearSrgb`].
    pub fn from_encoded(color: EncodedRgb, alpha: f32) -> Result<Self> {
        let value = match color.space() {
            RgbSpace::Srgb | RgbSpace::DisplayP3 => {
                let [r, g, b] = narrow(color.components())?;
                match color.space() {
                    RgbSpace::Srgb => Self::srgb(r, g, b, alpha),
                    _ => Self::display_p3(r, g, b, alpha),
                }
            }
            _ => {
                let linear = color.decode().and_then(|rgb| LinearRgba::new(rgb, alpha.into()));
                return Self::from_linear_rgba(linear.context("xgpui-color conversion from encoded RGB")?);
            }
        };
        value.validate()?;
        Ok(value)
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
pub(super) fn narrow(components: [f64; 3]) -> Result<[f32; 3]> {
    let narrowed = components.map(|v| v as f32);
    ensure!(narrowed.iter().all(|v| v.is_finite()), "color component overflows f32");
    Ok(narrowed)
}

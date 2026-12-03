//! Colors for the Radix generator, with conversions from `xgpui-color` in f64
//! until source storage. Lab mixing uses D50; OKLab/OKLCH use D65.
//!
//! Only the generator's Color.js behavior that `xgpui-color` doesn't define
//! stays here: a missing (NaN) hue for achromatic colors, and the APCA
//! contrast choice in [`Color::text_color`]. See LICENSES.txt for attribution.
use anyhow::Context;
use xgpui_color::{EncodedRgb, Lab, LinearRgb, Oklab, RgbSpace, WhitePoint};
use xgpui_luma::color::ColorValue;

type Triple = [f64; 3];

#[derive(Clone, Copy, Debug)]
pub(super) struct Color {
    pub l: f64,
    pub c: f64,
    /// NaN denotes an achromatic color, as in Color.js.
    pub h: f64,
}

impl Color {
    pub fn from_source(source: ColorValue) -> anyhow::Result<Self> {
        let color = match source {
            ColorValue::Oklch([l, c, h, _]) => {
                source.validate()?;
                Self { l: l.into(), c: c.into(), h: h.into() }
            }
            _ => Self::from_linear(source.to_linear_rgba(RgbSpace::Srgb)?.rgb())?,
        };
        color.source().validate()?;
        Ok(color)
    }

    /// Derived colors use Oklch; internal missing achromatic hue resolves to zero.
    pub fn source(self) -> ColorValue {
        ColorValue::oklch(self.l as f32, self.c as f32, if self.h.is_nan() { 0.0 } else { self.h as f32 }, 1.0)
    }

    /// Encoded Display P3 coordinates, as the reference catalog stores them.
    pub fn from_p3(rgb: Triple) -> Self {
        let linear = EncodedRgb::new(RgbSpace::DisplayP3, rgb).and_then(EncodedRgb::decode);
        // Catalog constants are finite; a failure would surface as NaN, which
        // `reference_seeds_and_extremes_stay_finite` rejects.
        let nan = Self { l: f64::NAN, c: f64::NAN, h: f64::NAN };
        linear.map_err(anyhow::Error::from).and_then(Self::from_linear).unwrap_or(nan)
    }

    fn from_linear(rgb: LinearRgb) -> anyhow::Result<Self> {
        let [l, a, b] = rgb.to_oklab().context("xgpui-color conversion to Oklab")?.components();
        Ok(Self {
            l,
            c: a.hypot(b),
            // Color.js marks a near-neutral hue as missing.
            h: if a.abs() < 0.0002 && b.abs() < 0.0002 {
                f64::NAN
            } else {
                b.atan2(a).to_degrees().rem_euclid(360.0)
            },
        })
    }

    fn oklab(self) -> Triple {
        // Color.js resolves missing coordinates to zero before space conversion.
        let hue = if self.h.is_nan() { 0.0 } else { self.h.to_radians() };
        [self.l, self.c * hue.cos(), self.c * hue.sin()]
    }

    fn linear(self) -> Option<LinearRgb> {
        Oklab::new(self.oklab()).and_then(|lab| lab.to_linear(RgbSpace::Srgb)).ok()
    }

    /// Unclamped encoded sRGB; non-finite colors give NaN channels.
    pub fn rgb(self) -> Triple {
        self.linear().and_then(|rgb| rgb.encode().ok()).map_or([f64::NAN; 3], EncodedRgb::components)
    }

    /// deltaEOK.
    pub fn distance(self, other: Self) -> f64 {
        self.oklab().iter().zip(other.oklab()).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt()
    }

    fn lab(self) -> Option<Triple> {
        self.linear().and_then(|rgb| rgb.to_lab(WhitePoint::D50).ok()).map(Lab::components)
    }

    /// Color.mix in Color.js defaults to CIE Lab (D50), not OKLCH.
    pub fn mix(self, other: Self, ratio: f64) -> Self {
        let (Some(a), Some(b)) = (self.lab(), other.lab()) else {
            return self;
        };
        let mixed = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * ratio);
        Lab::new(WhitePoint::D50, mixed)
            .and_then(|lab| lab.to_linear(RgbSpace::Srgb))
            .map_err(anyhow::Error::from)
            .and_then(Self::from_linear)
            .unwrap_or(self)
    }

    /// Foreground for a solid accent, chosen by APCA contrast against white.
    pub fn text_color(self) -> Self {
        // Preserve upstream's white.contrastAPCA(source) call order (white background).
        let rgb = self.rgb();
        let y = rgb
            .iter()
            .zip([0.2126729, 0.7151522, 0.0721750])
            .map(|(v, w)| v.signum() * v.abs().powf(2.4) * w)
            .sum::<f64>();
        let y = if y >= 0.022 { y } else { y + (0.022 - y).powf(1.414) };
        let white_y: f64 = 0.2126729 + 0.7151522 + 0.0721750;
        let contrast = if (white_y - y).abs() < 0.0005 {
            0.0
        } else if white_y > y {
            (white_y.powf(0.56) - y.powf(0.57)) * 1.14
        } else {
            (white_y.powf(0.65) - y.powf(0.62)) * 1.14
        };
        let contrast = if contrast.abs() < 0.1 {
            0.0
        } else {
            (contrast - contrast.signum() * 0.027) * 100.0
        };
        if contrast.abs() < 40.0 {
            Self { l: 0.25, c: (0.08 * self.c).max(0.04), h: self.h }
        } else {
            Self { l: 1.0, c: 0.0, h: f64::NAN }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklch_round_trip_keeps_hue_and_marks_neutrals_missing() {
        let color = Color::from_source(ColorValue::srgb(0.2, 0.5, 0.8, 1.0)).unwrap();
        let back = Color::from_source(color.source()).unwrap();
        assert!((color.h - back.h).abs() < 1e-4 && color.c > 0.1);
        assert!(Color::from_source(ColorValue::srgb(0.5, 0.5, 0.5, 1.0)).unwrap().h.is_nan());
        let [r, g, b] = color.rgb();
        assert!((r - 0.2).abs() < 1e-6 && (g - 0.5).abs() < 1e-6 && (b - 0.8).abs() < 1e-6);
    }

    #[test]
    fn lab_mix_endpoints_and_midpoint() {
        let red = Color::from_source(ColorValue::srgb(1.0, 0.0, 0.0, 1.0)).unwrap();
        let blue = Color::from_source(ColorValue::srgb(0.0, 0.0, 1.0, 1.0)).unwrap();
        assert!(red.mix(blue, 0.0).distance(red) < 1e-9);
        assert!(red.mix(blue, 1.0).distance(blue) < 1e-9);
        let mid = red.mix(blue, 0.5);
        assert!(mid.distance(red) > 0.1 && mid.distance(blue) > 0.1);
    }
}

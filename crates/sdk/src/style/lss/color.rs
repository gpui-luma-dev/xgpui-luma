//! Colors (CSS Color Level 4): stored as OKLCH, mixed in OKLab, written out as gamut-mapped sRGB.
//! Conversions and gamut mapping come from `xgpui-color`.

use std::f32::consts::PI;

use xgpui_color::{EncodedRgb, GamutMapping, Hsl, LinearRgb, Oklab, RgbSpace as XRgbSpace};

/// An OKLCH color with alpha. Values are not clamped, so wide-gamut colors keep their value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Lightness, 0 to 1.
    pub l: f32,
    /// Chroma, 0 to about 0.4.
    pub c: f32,
    /// Hue in degrees, 0 to 360.
    pub h: f32,
    /// Alpha, 0 to 1.
    pub alpha: f32,
}

/// The predefined RGB spaces of `color()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RgbSpace {
    Srgb,
    SrgbLinear,
    DisplayP3,
    A98Rgb,
    ProphotoRgb,
    Rec2020,
}

impl RgbSpace {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "srgb" => Self::Srgb,
            "srgb_linear" => Self::SrgbLinear,
            "display_p3" => Self::DisplayP3,
            "a98_rgb" => Self::A98Rgb,
            "prophoto_rgb" => Self::ProphotoRgb,
            "rec2020" => Self::Rec2020,
            _ => return None,
        })
    }
}

impl RgbSpace {
    /// The `xgpui-color` space holding these channels, and whether they are encoded.
    fn xgpui(self) -> (xgpui_color::RgbSpace, bool) {
        use xgpui_color::RgbSpace as X;
        match self {
            Self::Srgb => (X::Srgb, true),
            Self::SrgbLinear => (X::Srgb, false),
            Self::DisplayP3 => (X::DisplayP3, true),
            Self::A98Rgb => (X::AdobeRgb1998, true),
            Self::ProphotoRgb => (X::ProPhotoRgb, true),
            Self::Rec2020 => (X::Rec2020, true),
        }
    }
}

/// Linear sRGB of OKLab, or NaN channels when a component is not finite.
fn oklab_to_linear_srgb(lab: [f64; 3]) -> Option<LinearRgb> {
    Oklab::new(lab).and_then(|lab| lab.to_linear(XRgbSpace::Srgb)).ok()
}

impl Color {
    pub const TRANSPARENT: Color = Color { l: 0.0, c: 0.0, h: 0.0, alpha: 0.0 };
    pub const BLACK: Color = Color { l: 0.0, c: 0.0, h: 0.0, alpha: 1.0 };
    pub const WHITE: Color = Color { l: 1.0, c: 0.0, h: 0.0, alpha: 1.0 };

    pub fn oklch(l: f32, c: f32, h: f32, alpha: f32) -> Self {
        Self { l, c, h: h.rem_euclid(360.0), alpha }
    }

    pub fn oklab(l: f32, a: f32, b: f32, alpha: f32) -> Self {
        let c = (a * a + b * b).sqrt();
        let h = if c < 1e-6 { 0.0 } else { b.atan2(a) * 180.0 / PI };
        Self::oklch(l, c, h, alpha)
    }

    /// Gamma-encoded sRGB, components 0 to 1.
    pub fn srgb(r: f32, g: f32, b: f32, alpha: f32) -> Self {
        Self::rgb(RgbSpace::Srgb, r, g, b, alpha)
    }

    /// `color(<space> r g b / alpha)`.
    pub fn rgb(space: RgbSpace, r: f32, g: f32, b: f32, alpha: f32) -> Self {
        let v = [r as f64, g as f64, b as f64];
        let (xgpui_space, encoded) = space.xgpui();
        let linear = if space == RgbSpace::Rec2020 {
            // CSS Color 4 decodes `rec2020` with the display-referred BT.1886 curve
            // (gamma 2.4); xgpui-color's Rec2020 uses the BT.2020 camera curve.
            LinearRgb::new(xgpui_space, v.map(|c| c.abs().powf(2.4).copysign(c)))
        } else if encoded {
            EncodedRgb::new(xgpui_space, v).and_then(EncodedRgb::decode)
        } else {
            LinearRgb::new(xgpui_space, v)
        };
        let [l, a, b] = linear.and_then(LinearRgb::to_oklab).map_or([f64::NAN; 3], Oklab::components);
        Self::oklab(l as f32, a as f32, b as f32, alpha)
    }

    /// `hsla(h, s, l, a)` with hue in degrees and saturation and lightness 0 to 1 (sRGB).
    /// Negative saturation is clamped to 0, as CSS Color 4 does.
    pub fn hsla(h: f32, s: f32, l: f32, alpha: f32) -> Self {
        let rgb = Hsl::new(XRgbSpace::Srgb, h.into(), s.max(0.0).into(), l.into()).and_then(Hsl::to_rgb);
        let [r, g, b] = rgb.map_or([f32::NAN; 3], |rgb| rgb.components().map(|v| v as f32));
        Self::srgb(r, g, b, alpha)
    }

    /// `#rrggbb` or `#rrggbbaa`.
    pub fn parse_hex(hex: &str) -> Option<Self> {
        let hex = hex.strip_prefix('#')?;
        let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok().map(|v| v as f32 / 255.0);
        let alpha = if hex.len() == 8 { byte(6)? } else { 1.0 };
        if hex.len() != 6 && hex.len() != 8 {
            return None;
        }
        Some(Self::srgb(byte(0)?, byte(2)?, byte(4)?, alpha))
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }

    pub fn to_oklab(self) -> [f32; 3] {
        let h = self.h * PI / 180.0;
        [self.l, self.c * h.cos(), self.c * h.sin()]
    }

    fn linear_srgb(self) -> Option<LinearRgb> {
        let [l, a, b] = self.to_oklab();
        oklab_to_linear_srgb([l as f64, a as f64, b as f64])
    }

    /// Gamma-encoded sRGB without gamut mapping (components may fall outside 0 to 1).
    pub fn to_srgb_unclamped(self) -> [f32; 4] {
        let encoded = self.linear_srgb().and_then(|rgb| rgb.encode().ok());
        let [r, g, b] = encoded.map_or([f32::NAN; 3], |rgb| rgb.components().map(|v| v as f32));
        [r, g, b, self.alpha]
    }

    pub fn in_srgb_gamut(self) -> bool {
        const EPS: f32 = 1e-4;
        self.to_srgb_unclamped()[..3].iter().all(|c| (-EPS..=1.0 + EPS).contains(c))
    }

    /// sRGB for display, gamut-mapped with the CSS Color 4 algorithm (`xgpui-color`'s
    /// CSS local MINDE). Colors within 1e-4 of the sRGB cube are clipped.
    pub fn to_srgb(self) -> [f32; 4] {
        if self.l >= 1.0 {
            return [1.0, 1.0, 1.0, self.alpha];
        }
        if self.l <= 0.0 {
            return [0.0, 0.0, 0.0, self.alpha];
        }
        let clip = |[r, g, b, a]: [f32; 4]| [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), a];
        if self.in_srgb_gamut() {
            return clip(self.to_srgb_unclamped());
        }
        let mapped = self
            .linear_srgb()
            .and_then(|rgb| rgb.map_gamut(XRgbSpace::Srgb, GamutMapping::CssLocalMinde).ok())
            .and_then(|rgb| rgb.encode().ok());
        let [r, g, b] = mapped.map_or([0.0; 3], |rgb| rgb.components().map(|v| v as f32));
        clip([r, g, b, self.alpha])
    }

    /// HSLA for gpui (hue 0 to 1), from the gamut-mapped sRGB value. Uses the SDK's GPUI
    /// boundary ([`crate::color::gpui_bridge::preview_hsla`]), so `.lss` colors match
    /// source colors previewed through the bridge exactly.
    pub fn to_hsla(self) -> [f32; 4] {
        let [r, g, b, a] = self.to_srgb();
        let hsla = crate::color::gpui_bridge::preview_hsla(gpui::Rgba { r, g, b, a });
        [hsla.h, hsla.s, hsla.l, hsla.a]
    }

    /// Mix in OKLab (the CSS default for `color-mix`). `t = 0` is `self`, `t = 1` is `other`.
    pub fn mix(self, other: Color, t: f32) -> Color {
        let [l1, a1, b1] = self.to_oklab();
        let [l2, a2, b2] = other.to_oklab();
        let lerp = |x: f32, y: f32| x + (y - x) * t;
        let mut c = Color::oklab(lerp(l1, l2), lerp(a1, a2), lerp(b1, b2), lerp(self.alpha, other.alpha));
        // Keep the chromatic side's hue when mixing with an achromatic color.
        if self.c < 1e-6 && other.c >= 1e-6 {
            c.h = other.h;
        } else if other.c < 1e-6 && self.c >= 1e-6 {
            c.h = self.h;
        }
        c
    }

    /// True when the two colors are within `tolerance` in OKLab and alpha.
    pub fn approx_eq(self, other: Color, tolerance: f32) -> bool {
        let [l1, a1, b1] = self.to_oklab();
        let [l2, a2, b2] = other.to_oklab();
        (l1 - l2).abs() <= tolerance
            && (a1 - a2).abs() <= tolerance
            && (b1 - b2).abs() <= tolerance
            && (self.alpha - other.alpha).abs() <= tolerance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_red_matches_the_css_reference() {
        let red = Color::srgb(1.0, 0.0, 0.0, 1.0);
        assert!((red.l - 0.627_955_4).abs() < 1e-4, "{red:?}");
        assert!((red.c - 0.257_683_3).abs() < 1e-4, "{red:?}");
        assert!((red.h - 29.233_885).abs() < 1e-2, "{red:?}");
    }

    #[test]
    fn the_same_color_in_five_spaces_is_one_color() {
        // CSS Color 4 example: one color written in five predefined spaces.
        let srgb = Color::rgb(RgbSpace::Srgb, 0.41587, 0.503670, 0.36664, 1.0);
        for (space, rgb) in [
            (RgbSpace::DisplayP3, [0.43313, 0.50108, 0.37950]),
            (RgbSpace::A98Rgb, [0.44091, 0.49971, 0.37408]),
            (RgbSpace::ProphotoRgb, [0.36589, 0.41717, 0.31333]),
            (RgbSpace::Rec2020, [0.47428, 0.52316, 0.41425]),
        ] {
            let other = Color::rgb(space, rgb[0], rgb[1], rgb[2], 1.0);
            assert!(srgb.approx_eq(other, 2e-3), "{space:?}: {srgb:?} vs {other:?}");
        }
    }

    #[test]
    fn hex_round_trips_through_oklch() {
        let c = Color::parse_hex("#1e293b").expect("hex");
        let [r, g, b, a] = c.to_srgb();
        assert!((r - 30.0 / 255.0).abs() < 1e-3 && (g - 41.0 / 255.0).abs() < 1e-3 && (b - 59.0 / 255.0).abs() < 1e-3);
        assert_eq!(a, 1.0);
    }

    #[test]
    fn wide_gamut_colors_are_gamut_mapped_into_srgb() {
        let p3_red = Color::rgb(RgbSpace::DisplayP3, 1.0, 0.0, 0.0, 1.0);
        assert!(!p3_red.in_srgb_gamut());
        let [r, g, b, _] = p3_red.to_srgb();
        for v in [r, g, b] {
            assert!((0.0..=1.0).contains(&v));
        }
        assert!(r > 0.9, "still red: {r}");
    }

    #[test]
    fn hsla_matches_srgb() {
        let c = Color::hsla(0.0, 1.0, 0.5, 1.0);
        assert!(c.approx_eq(Color::srgb(1.0, 0.0, 0.0, 1.0), 1e-4));
    }
}

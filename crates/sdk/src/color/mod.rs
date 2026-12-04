//! Source colors, with all color math from `xgpui-color`. Mapping and GPUI conversion
//! produce separate previews.
//!
//! RGB components may be outside 0..=1; hue is in degrees. Source values are never
//! clamped or converted in place. Alpha must be finite and in 0..=1 for rendering
//! and persistence. Equality compares the tagged source, not perceptual equivalence.

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub mod gpui_bridge;
mod convert;
mod css;
mod lss;

/// Source color retained independently of display/backend capabilities.
///
/// Each variant holds its components with alpha last: encoded or linear
/// `[red, green, blue, alpha]`, or Oklch `[lightness, chroma, hue_degrees, alpha]`.
/// Conversions return `xgpui-color` types; see [`ColorValue::to_encoded`].
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(try_from = "StoredColor")]
pub enum ColorValue {
    /// Encoded sRGB.
    Srgb([f32; 4]),
    /// Linear-light sRGB.
    LinearSrgb([f32; 4]),
    /// Encoded Display P3 (D65 white point, sRGB transfer function).
    DisplayP3([f32; 4]),
    /// Oklch, hue in degrees.
    Oklch([f32; 4]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SourceSpace {
    Srgb,
    LinearSrgb,
    DisplayP3,
    Oklch,
}

/// Stable storage: a space tag plus unmodified f32 components (alpha last).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredColor {
    space: SourceSpace,
    components: [f32; 4],
}

impl ColorValue {
    /// Derive a UI color by shifting Oklch lightness into 0..=1, without gamut mapping.
    /// Oklch sources keep their authored chroma and hue; other sources are converted
    /// to Oklch first. The original source remains unchanged; this is not an image
    /// editing operation.
    pub fn adjust_ui_lightness(self, delta: f32) -> Result<Self> {
        ensure!(delta.is_finite(), "lightness delta must be finite");
        let [l, c, h, alpha] = match self {
            Self::Oklch(components) => {
                self.validate()?;
                components
            }
            _ => {
                let (oklch, alpha) = self.to_oklch()?;
                let [l, c, h] = convert::narrow(oklch.components())?;
                [l, c, h, alpha]
            }
        };
        let color = Self::oklch((l + delta).clamp(0.0, 1.0), c, h, alpha);
        color.validate()?;
        Ok(color)
    }

    pub fn srgb(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self::Srgb([red, green, blue, alpha])
    }

    pub fn linear_srgb(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self::LinearSrgb([red, green, blue, alpha])
    }

    pub fn display_p3(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self::DisplayP3([red, green, blue, alpha])
    }

    /// Hue is in degrees; no source lightness/chroma clipping is performed.
    pub fn oklch(lightness: f32, chroma: f32, hue_degrees: f32, alpha: f32) -> Self {
        Self::Oklch([lightness, chroma, hue_degrees, alpha])
    }

    pub fn alpha(self) -> f32 {
        self.components().1[3]
    }

    /// Replace alpha, rather than multiply opacity. Invalid alpha is rejected.
    pub fn with_alpha(self, alpha: f32) -> Result<Self> {
        let (space, mut components) = self.components();
        components[3] = alpha;
        Self::try_from(StoredColor { space, components })
    }

    /// Source channels may be extended range, but must be finite. Chroma is nonnegative.
    pub fn validate(self) -> Result<()> {
        let (space, components) = self.components();
        ensure!(components.iter().all(|value| value.is_finite()), "color components must be finite");
        ensure!((0.0..=1.0).contains(&components[3]), "color alpha must be in 0..=1");
        ensure!(space != SourceSpace::Oklch || components[1] >= 0.0, "Oklch chroma must be nonnegative");
        Ok(())
    }

    fn components(self) -> (SourceSpace, [f32; 4]) {
        match self {
            Self::Srgb(c) => (SourceSpace::Srgb, c),
            Self::LinearSrgb(c) => (SourceSpace::LinearSrgb, c),
            Self::DisplayP3(c) => (SourceSpace::DisplayP3, c),
            Self::Oklch(c) => (SourceSpace::Oklch, c),
        }
    }
}

impl From<ColorValue> for StoredColor {
    fn from(color: ColorValue) -> Self {
        let (space, components) = color.components();
        Self { space, components }
    }
}

impl Serialize for ColorValue {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        StoredColor::from(*self).serialize(serializer)
    }
}

impl TryFrom<StoredColor> for ColorValue {
    type Error = anyhow::Error;

    fn try_from(stored: StoredColor) -> Result<Self> {
        let components = stored.components;
        let color = match stored.space {
            SourceSpace::Srgb => Self::Srgb(components),
            SourceSpace::LinearSrgb => Self::LinearSrgb(components),
            SourceSpace::DisplayP3 => Self::DisplayP3(components),
            SourceSpace::Oklch => Self::Oklch(components),
        };
        color.validate()?;
        Ok(color)
    }
}

#[cfg(test)]
mod tests;

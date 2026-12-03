//! Conversion boundary for the current GPUI backend (encoded sRGB, straight alpha).
//! P3 source values remain in `ColorValue`; these functions only produce previews.

use std::collections::HashMap;
use anyhow::Result;
use gpui::{App, Global};
use xgpui_color::{GamutMapping, RgbSpace};
use super::{ColorValue, SourceSpace, convert::narrow};

/// Import existing backend colors at integrations that have not yet migrated.
pub fn from_rgba(color: gpui::Rgba) -> ColorValue {
    ColorValue::srgb(color.r, color.g, color.b, color.a)
}

/// GPUI hue fractions are converted by its sRGB conversion at this boundary.
pub fn from_hsla(color: gpui::Hsla) -> ColorValue {
    from_rgba(preview_rgba(color))
}

/// Bounded encoded sRGB preview. In-gamut sRGB sources keep their exact components.
pub fn to_rgba(color: ColorValue, policy: GamutMapping) -> Result<gpui::Rgba> {
    let (encoded, a) = color.to_encoded(RgbSpace::Srgb)?;
    let components = if encoded.components().iter().all(|v| (0.0..=1.0).contains(v)) {
        encoded.components()
    } else {
        color.map_gamut(RgbSpace::Srgb, policy)?.rgb().encode()?.components()
    };
    let [r, g, b] = narrow(components)?;
    Ok(gpui::Rgba { r, g, b, a })
}

pub fn to_hsla(color: ColorValue, policy: GamutMapping) -> Result<gpui::Hsla> {
    Ok(preview_hsla(to_rgba(color, policy)?))
}

/// Convert an already prepared GPUI preview for raster output or preview interpolation.
/// This performs no source-space conversion or gamut mapping. Alpha remains straight.
pub fn preview_rgba(color: gpui::Hsla) -> gpui::Rgba {
    color.to_rgb()
}

/// Convert an already prepared RGB preview to the backend's HSL representation.
/// GPUI's f32 conversion can put saturation a few ULPs above one, even
/// from bounded RGB. Bound only this final representation, never source data.
pub fn preview_hsla(rgb: gpui::Rgba) -> gpui::Hsla {
    let mut color: gpui::Hsla = rgb.into();
    color.s = color.s.clamp(0.0, 1.0);
    color
}

/// Exact source identity. The mapping policy is not part of the key: each source
/// keeps a short list of previews, one per policy, found by `==`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CacheKey {
    space: SourceSpace,
    components: [u32; 4],
}

const CACHE_CAPACITY: usize = 256;

/// Bounded cache for this fixed sRGB backend. Source and mapping changes invalidate
/// entries by identity. A future P3/profile-aware backend must include its output
/// configuration in the key rather than reuse this sRGB cache.
#[derive(Default)]
pub struct SrgbRenderCache {
    entries: HashMap<CacheKey, Vec<(GamutMapping, gpui::Rgba)>>,
    /// Previews held across all sources, bounded by `CACHE_CAPACITY`.
    previews: usize,
}

impl Global for SrgbRenderCache {}

impl SrgbRenderCache {
    pub fn resolve(&mut self, color: ColorValue, policy: GamutMapping) -> Result<gpui::Rgba> {
        color.validate()?;
        let (space, components) = color.components();
        let key = CacheKey { space, components: components.map(f32::to_bits) };
        let cached = self.entries.get(&key).and_then(|previews| previews.iter().find(|(p, _)| *p == policy));
        if let Some((_, value)) = cached {
            return Ok(*value);
        }
        let value = to_rgba(color, policy)?;
        if self.previews >= CACHE_CAPACITY {
            self.clear();
        }
        self.entries.entry(key).or_default().push((policy, value));
        self.previews += 1;
        Ok(value)
    }

    /// Cached sRGB preview with GPUI's HSL rounding bounded at this boundary.
    pub fn resolve_hsla(&mut self, color: ColorValue, policy: GamutMapping) -> Result<gpui::Hsla> {
        self.resolve(color, policy).map(preview_hsla)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.previews = 0;
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.previews
    }
}

/// Resolve once per source/policy, sharing the bounded cache across UI elements.
pub fn cached_rgba(color: ColorValue, policy: GamutMapping, cx: &mut App) -> Result<gpui::Rgba> {
    cx.default_global::<SrgbRenderCache>().resolve(color, policy)
}

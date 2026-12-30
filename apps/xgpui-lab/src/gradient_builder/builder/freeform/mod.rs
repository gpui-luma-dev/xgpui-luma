//! Freeform tab: unstructured color points blended as a radial color field.
//!
//! | Concern | Where |
//! | --- | --- |
//! | State | `GradientBuilder::{points, point_ids, background}` (shared with Mesh, swapped on tab change), `point_spreads`, `point_transforms`, `freeform_*` fields in `builder.rs` |
//! | Default points, add/remove/shuffle, spread animation | [`actions`] |
//! | Point list + per-point settings in the inspector | `builder/mesh_stops.rs` (shared with Mesh) |
//! | Inspector and P3 switch | `builder/freeform_page.rs` |
//! | On-canvas rotate/stretch handle | [`handles`] |
//! | Point dragging on the canvas | `builder/actions.rs` (shared with Mesh) |
//! | Surface selection | [`GradientBuilder::freeform_surface`] (called from `builder/view.rs`) |
//! | CPU raster + field model | `paint/freeform.rs` (`rasterize_freeform_preview`, `build_color_field`) |
//! | GPU field (wgpu interop / native Metal) | [`gpu_field`] → `color_field/` |
//! | P3 presentation of the CPU raster | `builder/raster_p3.rs` |
//!
//! Colors stay source `ColorValue`s until `gradient_builder/encode.rs` encodes
//! them for the active output (sRGB, or Display P3 when the P3 path is on).

use super::*;
use gpui::AnyElement;

mod actions;
pub(super) mod gpu_field;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod interop;
pub(super) mod handles;

pub(super) use actions::{animated_spread, default_points};

impl GradientBuilder {
    /// Freeform canvas surface: the GPU field when selected, else the P3
    /// presentation of the CPU raster. `None` shows the CPU raster as sRGB.
    pub(super) fn freeform_surface(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let freeform_p3_active = self.freeform_p3_active();
        if self.freeform_renderer.is_gpu() {
            let field = self.freeform_gpu_field(freeform_p3_active);
            Some(self.freeform_gpu_cache.element(field, freeform_p3_active, self.freeform_renderer, cx))
        } else if freeform_p3_active {
            self.cached_preview_image().map(|image| self.raster_p3_cache.element(image))
        } else {
            None
        }
    }

    pub(super) fn freeform_gpu_field(&self, wide: bool) -> super::super::color_field::ColorField {
        let output = OutputSpace::wide(wide);
        super::super::paint::build_color_field(
            &encode_points(&self.render_points(), output),
            encode(self.render_background(), output),
            self.frame_spread(),
            self.freeform_hsl,
            &self.field_shape(&self.frame_transforms()),
        )
    }
}

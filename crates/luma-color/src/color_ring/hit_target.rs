use gpui::{Bounds, Pixels, Point};

use xgpui_luma::controls::slider::RadialHitTarget;

use super::common::{pointer_hits_active_target, position_to_theta, ring_geometry};
use std::sync::Arc;

use super::domain_renderer::ColorRingDomainRenderer;

/// Hits the ring's band and thumb, with the geometry the ring last drew with (its renderer's context).
pub struct ColorRingHitTarget {
    renderer: Arc<ColorRingDomainRenderer>,
}

impl ColorRingHitTarget {
    pub fn new(renderer: Arc<ColorRingDomainRenderer>) -> Self {
        Self { renderer }
    }
}

impl RadialHitTarget for ColorRingHitTarget {
    fn accepts_pointer(
        &self,
        bounds: Bounds<Pixels>,
        pointer: Point<Pixels>,
        thumb_position: f32,
        reversed: bool,
    ) -> bool {
        let context = self.renderer.context();
        let Some(geometry) = ring_geometry(bounds, context.ring_thickness_px()) else {
            return false;
        };
        let thumb_position = if reversed { 1.0 - thumb_position } else { thumb_position };
        let theta = position_to_theta(thumb_position, context.rotation_turns());
        pointer_hits_active_target(pointer, geometry, theta, context.thumb_size_px(), context.allow_inner_target)
    }
}

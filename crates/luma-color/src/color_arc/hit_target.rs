use gpui::{Bounds, Pixels, Point};

use xgpui_luma::controls::slider::RadialHitTarget;

use super::common::{arc_geometry, pointer_hits_arc_target, position_to_turn};
use std::sync::Arc;

use super::domain_renderer::ColorArcDomainRenderer;

/// Hits the arc's band and thumb, with the geometry the arc last drew with (its renderer's context).
pub struct ColorArcHitTarget {
    renderer: Arc<ColorArcDomainRenderer>,
}

impl ColorArcHitTarget {
    pub fn new(renderer: Arc<ColorArcDomainRenderer>) -> Self {
        Self { renderer }
    }
}

impl RadialHitTarget for ColorArcHitTarget {
    fn accepts_pointer(
        &self,
        bounds: Bounds<Pixels>,
        pointer: Point<Pixels>,
        thumb_position: f32,
        reversed: bool,
    ) -> bool {
        let context = self.renderer.context();
        let Some(geometry) = arc_geometry(bounds, context.arc_thickness_px()) else {
            return false;
        };
        let thumb_position = if reversed { 1.0 - thumb_position } else { thumb_position };
        let thumb_turn = position_to_turn(thumb_position, context.start_turns(), context.sweep_turns());
        let thumb_size = context.thumb_size_px();
        pointer_hits_arc_target(pointer, geometry, context.start_turns(), context.sweep_turns(), thumb_turn, thumb_size)
    }
}

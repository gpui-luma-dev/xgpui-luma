//! The graph's pan and zoom, kept in canvas-local pixels so the view survives the canvas moving or
//! resizing. Wheel and pinch zoom at the pointer; two-finger scroll and drags pan.
use gpui::{Bounds, Pixels, Point};
use xgpui_luma::interaction::surface::Navigation;
use xgpui_curve::geom::{Affine, Point as KPoint};

/// Smallest and largest zoom a [`Camera`] allows.
pub(super) const ZOOM_RANGE: (f64, f64) = (0.25, 32.);

pub(super) fn kp(p: Point<Pixels>) -> KPoint {
    KPoint::new(f64::from(f32::from(p.x)), f64::from(f32::from(p.y)))
}

/// A canvas camera: pan and zoom applied on top of a panel's base transform.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Camera {
    camera: xgpui_canvas::Camera2D,
}

impl Camera {
    pub(super) fn navigate(&mut self, bounds: Bounds<Pixels>, request: Navigation) -> bool {
        let before = (self.camera.center(), self.camera.zoom());
        match request {
            Navigation::Pan(delta) => self.pan_by(delta.x.as_f32().into(), delta.y.as_f32().into()),
            Navigation::Zoom { anchor, factor } => self.zoom_at(bounds, anchor, factor),
        }
        before != (self.camera.center(), self.camera.zoom())
    }

    /// Current zoom factor.
    pub(super) fn zoom(&self) -> f64 {
        self.camera.zoom()
    }

    /// Whether the view differs from the default.
    #[cfg(test)]
    pub(super) fn is_moved(&self) -> bool {
        self.camera.zoom() != 1. || self.camera.center() != xgpui_canvas::Point::default()
    }

    /// The camera as a window-space transform for a canvas at `bounds`.
    pub(super) fn around(&self, bounds: Bounds<Pixels>) -> Affine {
        let o = kp(bounds.origin).to_vec2();
        let transform = Affine::new(
            self.camera
                .world_to_screen_affine(xgpui_canvas::Point::default())
                .expect("curve camera retains representable affine coefficients"),
        );
        Affine::translate(o) * transform * Affine::translate(-o)
    }

    /// Zoom by `factor` keeping the window point `at` fixed.
    pub(super) fn zoom_at(&mut self, bounds: Bounds<Pixels>, at: Point<Pixels>, factor: f64) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let local = kp(at) - kp(bounds.origin);
        let mut next = self.camera;
        next.zoom_at_with_limits(
            xgpui_canvas::Point::new(local.x, local.y),
            xgpui_canvas::Point::default(),
            factor,
            ZOOM_RANGE.0,
            ZOOM_RANGE.1,
        );
        if next.world_to_screen_affine(xgpui_canvas::Point::default()).is_some() {
            self.camera = next;
        }
    }

    /// Move the content by a window-space delta.
    pub(super) fn pan_by(&mut self, dx: f64, dy: f64) {
        let mut next = self.camera;
        next.pan_by(xgpui_canvas::Point::new(dx, dy));
        if next.world_to_screen_affine(xgpui_canvas::Point::default()).is_some() {
            self.camera = next;
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(40.), px(30.)), size(px(800.), px(500.)))
    }

    #[::core::prelude::v1::test]
    fn zoom_keeps_the_anchor_fixed_and_clamps() {
        let b = bounds();
        let mut camera = Camera::default();
        let anchor = point(px(300.), px(200.));
        let before = camera.around(b).inverse() * kp(anchor);
        camera.zoom_at(b, anchor, 2.5);
        assert!((camera.zoom() - 2.5).abs() < 1e-12);
        // The content point under the pointer stays under the pointer.
        assert!((camera.around(b) * before - kp(anchor)).hypot() < 1e-9);
        camera.zoom_at(b, anchor, 1000.);
        assert!((camera.zoom() - ZOOM_RANGE.1).abs() < 1e-9);
        camera.zoom_at(b, anchor, 1e-9);
        assert!((camera.zoom() - ZOOM_RANGE.0).abs() < 1e-9);
        camera.zoom_at(b, anchor, f64::NAN);
        assert!((camera.zoom() - ZOOM_RANGE.0).abs() < 1e-9);
    }

    #[::core::prelude::v1::test]
    fn pan_moves_content_and_survives_the_canvas_moving() {
        let b = bounds();
        let mut camera = Camera::default();
        assert!(!camera.is_moved());
        camera.pan_by(25., -10.);
        camera.zoom_at(b, point(px(100.), px(100.)), 2.);
        let p = KPoint::new(10., 20.);
        let at = camera.around(b) * (p + kp(b.origin).to_vec2());
        // Move the canvas: the content moves with it.
        let moved = Bounds::new(point(px(140.), px(80.)), b.size);
        let at_moved = camera.around(moved) * (p + kp(moved.origin).to_vec2());
        assert!(((at_moved - at) - xgpui_curve::geom::Vec2::new(100., 50.)).hypot() < 1e-9);
        camera.reset();
        assert!(!camera.is_moved());
    }
}

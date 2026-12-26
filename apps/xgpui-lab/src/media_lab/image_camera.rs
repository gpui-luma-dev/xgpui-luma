//! Camera shared by the retained photo and the tiled image. The center is in source pixels.
use gpui::{Pixels, Point};
use xgpui_luma::interaction::surface::Navigation;

pub(crate) struct ImageCamera {
    pub center: [f64; 2],
    /// Zero requests automatic fit on resize.
    pub zoom: f64,
}

impl ImageCamera {
    pub fn navigate(&mut self, request: Navigation, midpoint: Point<Pixels>, fit: f64, limits: (f64, f64)) {
        let scale = if self.zoom == 0. { fit } else { self.zoom };
        if scale <= 0. {
            return;
        }
        let (delta, multiplier) = match request {
            Navigation::Pan(delta) => (delta, -1. / scale),
            Navigation::Zoom { anchor, factor } => {
                self.zoom = (scale * factor).clamp(limits.0, limits.1);
                (anchor - midpoint, 1. / scale - 1. / self.zoom)
            }
        };
        self.center[0] += f64::from(delta.x.as_f32()) * multiplier;
        self.center[1] += f64::from(delta.y.as_f32()) * multiplier;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    #[test]
    fn image_camera_preserves_the_anchor_at_fit_and_zoom_limits() {
        let midpoint = point(px(210.), px(190.));
        let anchor = midpoint + point(px(32.), px(-64.));
        let mut camera = ImageCamera { center: [200., 400.], zoom: 0. };
        let mut apply = |motion| {
            camera.navigate(motion, midpoint, 0.5, (0.25, 2.));
            (camera.center, camera.zoom)
        };
        assert_eq!(apply(Navigation::Zoom { anchor, factor: 8. }), ([248., 304.], 2.));
        assert_eq!(apply(Navigation::Zoom { anchor, factor: 0.25 }), ([200., 400.], 0.5));
        assert_eq!(apply(Navigation::Pan(point(px(3.), px(-5.)))), ([194., 410.], 0.5));
    }
}

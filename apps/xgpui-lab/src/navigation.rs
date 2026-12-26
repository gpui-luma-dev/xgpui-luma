//! Shared navigation for Lab surfaces. Editing stays with the active tool.
use gpui::{App, Context, Div, MouseButton, PinchEvent, Pixels, Point, ScrollEvent, Stateful, Window, prelude::*, px};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Motion {
    Pan(Point<Pixels>),
    Zoom(Point<Pixels>, f64),
}

pub(crate) fn wheel_factor(dy: Pixels) -> f64 {
    (f64::from(dy.as_f32()) * 0.005).clamp(-1., 1.).exp()
}

fn scroll(event: &ScrollEvent) -> Motion {
    let delta = event.delta.pixel_delta(px(24.));
    // Precision is the backend's best hint. Modified scrolling always zooms.
    if event.delta.precise() && !event.modifiers.control && !event.modifiers.platform {
        Motion::Pan(delta)
    } else {
        Motion::Zoom(event.position, wheel_factor(delta.y))
    }
}

/// Returning false lets an enclosing page scroll, e.g. a photo already at fit.
pub(crate) fn bind<V: 'static>(
    surface: Stateful<Div>,
    cx: &Context<V>,
    apply: impl Fn(&mut V, Motion, &mut Context<V>) -> bool + Clone + 'static,
) -> Stateful<Div> {
    let wheel = apply.clone();
    surface
        .on_scroll(cx.listener(move |view, event: &ScrollEvent, _, cx| {
            if wheel(view, scroll(event), cx) {
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .on_pinch(cx.listener(move |view, event: &PinchEvent, _, cx| {
            if apply(view, Motion::Zoom(event.position, (1. + f64::from(event.delta)).max(0.01)), cx) {
                cx.stop_propagation();
                cx.notify();
            }
        }))
}

pub(crate) fn space_down(window: &Window, cx: &App) -> bool {
    window.root::<crate::app::XgpuiLabApp>().flatten().is_some_and(|app| app.read(cx).space_down)
}

pub(crate) fn pan_button(button: MouseButton) -> bool {
    matches!(button, MouseButton::Left | MouseButton::Middle)
}

/// Image and tile cameras store the source coordinate at the viewport center.
pub(crate) fn navigate_image(
    motion: Motion,
    center: &mut [f64; 2],
    zoom: &mut f64,
    fit: f64,
    midpoint: Point<Pixels>,
    limits: (f64, f64),
) {
    let scale = if *zoom == 0. { fit } else { *zoom };
    if scale <= 0. {
        return;
    }
    let (delta, multiplier) = match motion {
        Motion::Pan(delta) => (delta, -1. / scale),
        Motion::Zoom(at, factor) => {
            *zoom = (scale * factor).clamp(limits.0, limits.1);
            (at - midpoint, 1. / scale - 1. / *zoom)
        }
    };
    center[0] += f64::from(delta.x.as_f32()) * multiplier;
    center[1] += f64::from(delta.y.as_f32()) * multiplier;
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, ScrollDelta, point};

    #[test]
    fn scroll_preserves_both_pan_axes_and_zooms_at_the_pointer() {
        let position = point(px(54.), px(11.));
        let delta = point(px(-9.), px(24.));
        let pixels = ScrollDelta::Pixels(delta);
        let zoom = Motion::Zoom(position, 0.12_f64.exp());
        for (delta, control, platform, expected) in [
            (pixels, false, false, Motion::Pan(delta)),
            (pixels, true, false, zoom),
            (pixels, false, true, zoom),
            (ScrollDelta::Lines(point(0., 1.)), false, false, zoom),
        ] {
            let event = ScrollEvent {
                position,
                delta,
                modifiers: Modifiers { control, platform, ..Default::default() },
                ..Default::default()
            };
            assert_eq!(scroll(&event), expected);
        }
    }

    #[test]
    fn image_camera_preserves_the_anchor_at_fit_and_zoom_limits() {
        let midpoint = point(px(210.), px(190.));
        let cursor = midpoint + point(px(32.), px(-64.));
        let mut center = [200., 400.];
        let mut zoom = 0.;
        let mut apply = |motion| {
            navigate_image(motion, &mut center, &mut zoom, 0.5, midpoint, (0.25, 2.));
            (center, zoom)
        };
        assert_eq!(apply(Motion::Zoom(cursor, 8.)), ([248., 304.], 2.));
        assert_eq!(apply(Motion::Zoom(cursor, 0.25)), ([200., 400.], 0.5));
        assert_eq!(apply(Motion::Pan(point(px(3.), px(-5.)))), ([194., 410.], 0.5));
    }
}

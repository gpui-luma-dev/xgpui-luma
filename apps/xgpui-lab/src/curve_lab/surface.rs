//! A canvas surface that edits with the left button and navigates with everything else, for the
//! curve pages whose hero is an editor.
//!
//! * A left press calls `down`. If it returns `false` (nothing was hit), the drag pans instead of
//!   calling `drag`.
//! * A middle or right drag always pans.
//! * A mouse wheel zooms at the pointer and a trackpad two-finger scroll pans; a pinch, or Ctrl or
//!   ⌘ with any scroll, zooms at the pointer.
use gpui::{
    Context, Div, ElementId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point,
    ScrollEvent, Stateful, div, prelude::*, px,
};

use super::{
    camera::{Camera, kp},
    draw::Area,
};

pub(super) fn editable<V: 'static>(
    id: impl Into<ElementId>,
    cx: &mut Context<V>,
    area: &Area,
    view: fn(&mut V) -> &mut Camera,
    down: impl Fn(&mut V, Point<Pixels>, usize) -> bool + 'static,
    drag: impl Fn(&mut V, Point<Pixels>) + 'static,
    up: impl Fn(&mut V) + 'static,
) -> Stateful<Div> {
    let start_pan = move |this: &mut V, at: Point<Pixels>| view(this).pan_from = Some(kp(at));
    let end_pan = move |this: &mut V| view(this).pan_from = None;
    let (scroll_area, pinch_area) = (area.clone(), area.clone());
    div()
        .id(id.into())
        .relative()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                if !down(this, event.position, event.click_count) {
                    start_pan(this, event.position);
                }
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |this, event: &MouseDownEvent, _, _| start_pan(this, event.position)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _, _| start_pan(this, event.position)),
        )
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            let camera = view(this);
            if let Some(from) = camera.pan_from {
                if event.pressed_button.is_none() {
                    camera.pan_from = None;
                    return;
                }
                let to = kp(event.position);
                camera.pan_by(to.x - from.x, to.y - from.y);
                camera.pan_from = Some(to);
                cx.notify();
            } else if event.pressed_button == Some(MouseButton::Left) {
                drag(this, event.position);
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseUpEvent, _, cx| {
                end_pan(this);
                up(this);
                cx.notify();
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseUpEvent, _, cx| {
                end_pan(this);
                cx.notify();
            }),
        )
        .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _: &MouseUpEvent, _, _| end_pan(this)))
        .on_mouse_up(MouseButton::Right, cx.listener(move |this, _: &MouseUpEvent, _, _| end_pan(this)))
        .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
            let delta = event.delta.pixel_delta(px(24.));
            let (dx, dy) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
            let camera = view(this);
            if event.modifiers.control || event.modifiers.platform || !event.delta.precise() {
                camera.zoom_at(scroll_area.get(), event.position, (dy * 0.01).clamp(-1., 1.).exp());
            } else {
                camera.pan_by(dx, dy);
            }
            cx.stop_propagation();
            cx.notify();
        }))
        .on_pinch(cx.listener(move |this, event: &PinchEvent, _, cx| {
            view(this).zoom_at(pinch_area.get(), event.position, (1. + f64::from(event.delta)).max(0.01));
            cx.stop_propagation();
            cx.notify();
        }))
}

//! Shared pan and zoom for curve editors and the Zeta plot.
//!
//! * A left press calls `down`. If it returns `false` (nothing was hit), the drag pans instead of
//!   calling `drag`.
//! * Middle drag or Space + left drag always pans.
//! * A mouse wheel zooms at the pointer and a trackpad two-finger scroll pans; a pinch, or Ctrl or
//!   ⌘ with any scroll, zooms at the pointer.
use gpui::{
    Context, Div, ElementId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Stateful, div,
    prelude::*,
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
    let area = area.clone();
    div()
        .id(id.into())
        .relative()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if crate::navigation::space_down(window, cx) || !down(this, event.position, event.click_count) {
                    start_pan(this, event.position);
                }
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |this, event: &MouseDownEvent, _, _| start_pan(this, event.position)),
        )
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            let camera = view(this);
            if let Some(from) = camera.pan_from {
                if !event.pressed_button.is_some_and(crate::navigation::pan_button) {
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
                if view(this).pan_from.take().is_none() {
                    up(this);
                }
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
        .on_mouse_up_out(MouseButton::Middle, cx.listener(move |this, _: &MouseUpEvent, _, _| end_pan(this)))
        .map(|surface| {
            crate::navigation::bind(surface, cx, move |this, motion, _| {
                let camera = view(this);
                match motion {
                    crate::navigation::Motion::Pan(delta) => {
                        camera.pan_by(delta.x.as_f32().into(), delta.y.as_f32().into())
                    }
                    crate::navigation::Motion::Zoom(at, factor) => camera.zoom_at(area.get(), at, factor),
                }
                true
            })
        })
}

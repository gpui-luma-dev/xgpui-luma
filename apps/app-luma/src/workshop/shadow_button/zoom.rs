//! Stage navigation is independent of the edited style and its exports.
use super::*;
use xgpui_luma::infra::ElementExt;
use super::super::surface_page::{ZOOM_RANGE, ZOOM_STEP, ZOOM_SLIDER_WIDTH, WHEEL_ZOOM_RATE, zoom_label};
use crate::app::workspace;
use gpui::{
    Bounds, Div, Pixels, Point, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollEvent, PinchEvent,
    point,
};
use std::{cell::Cell, rc::Rc};

type Measurement = Rc<Cell<Option<Bounds<Pixels>>>>;
pub(super) struct StageZoom {
    pub scale: f32,
    pub slider: slider::Slider,
    pan: Point<Pixels>,
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
    viewport: Measurement,
    buttons: [Measurement; 2],
}

impl StageZoom {
    pub fn new(look: &Look, cx: &mut Context<ShadowButtonSample>) -> Self {
        let slider = slider::new("workshop-shadow-zoom")
            .template(look.slider_template())
            .motion_defaults(look.motion_defaults().slider)
            .aria_label(language::text(msg_wsc_zoom_name))
            .range(ZOOM_RANGE)
            .step(ZOOM_STEP)
            .value(ZOOM_RANGE.start)
            .on_value_changed(cx, |this: &mut ShadowButtonSample, _, value, cx| this.set_zoom(value, cx))
            .spawn(cx);
        Self {
            scale: 1.,
            slider,
            pan: Point::default(),
            drag: None,
            viewport: Default::default(),
            buttons: Default::default(),
        }
    }

    pub fn toolbar(&self) -> Div {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(language::label(msg_wsc_zoom))
            .child(div().w(px(ZOOM_SLIDER_WIDTH)).px_2().child(self.slider.clone()))
            .child(div().w(px(48.)).child(zoom_label(self.scale)))
    }

    pub fn offset(&self) -> (f32, f32) {
        (self.pan.x.into(), self.pan.y.into())
    }

    pub fn slot(&self, button: &Demo, index: usize) -> Div {
        let slot = self.viewport.clone();
        let measured = self.buttons[index].clone();
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .w_full()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .on_prepaint(move |bounds, _, _| slot.set(Some(bounds)))
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .left(self.pan.x)
                    .top(self.pan.y)
                    .on_prepaint(move |bounds, _, _| measured.set(Some(bounds)))
                    .child(button.clone()),
            )
    }
    fn limit(&self, pan: Point<Pixels>, factor: f32) -> Point<Pixels> {
        let (Some(slot), Some(button)) = (self.viewport.get(), self.buttons[0].get()) else {
            return pan;
        };
        let bound = |n: Pixels, available: Pixels, actual: Pixels| {
            let limit = (f32::from(available) - f32::from(actual) * factor).abs() / 2.;
            px(f32::from(n).clamp(-limit, limit))
        };
        point(bound(pan.x, slot.size.width, button.size.width), bound(pan.y, slot.size.height, button.size.height))
    }
}

impl ShadowButtonSample {
    fn set_zoom(&mut self, value: f32, cx: &mut Context<Self>) {
        let value = value.clamp(ZOOM_RANGE.start, ZOOM_RANGE.end);
        if self.zoom.scale == value {
            return;
        }
        self.zoom.pan = self.zoom.limit(self.zoom.pan, value / self.zoom.scale);
        self.zoom.scale = value;
        cx.notify();
    }
    pub(in crate::workshop) fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom.scale * factor, cx);
        let value = self.zoom.scale;
        self.zoom.slider.update(cx, |s, cx| s.set_value(value, cx));
    }
    pub(in crate::workshop) fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.zoom.pan = Point::default();
        self.zoom.drag = None;
        self.zoom_by(0., cx);
        cx.notify();
    }
    fn pan_to(&mut self, pan: Point<Pixels>, cx: &mut Context<Self>) {
        self.zoom.pan = self.zoom.limit(pan, 1.);
        cx.notify();
    }

    pub(super) fn navigable(stage: Div, cx: &Context<Self>) -> Div {
        stage
            .overflow_hidden()
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let mut delta = event.delta.pixel_delta(px(24.));
                if event.modifiers.secondary(cx) {
                    this.zoom_by((f32::from(delta.y) * WHEEL_ZOOM_RATE).clamp(-1., 1.).exp(), cx);
                } else {
                    if event.modifiers.shift && delta.x == px(0.) {
                        delta = point(delta.y, px(0.));
                    }
                    this.pan_to(this.zoom.pan + delta, cx);
                }
                cx.stop_propagation();
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom_by((1. + event.delta).max(0.01), cx);
                cx.stop_propagation();
            }))
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                let over_button = this
                    .zoom
                    .buttons
                    .iter()
                    .take(if this.comparison == Comparison::Off { 1 } else { 2 })
                    .any(|b| b.get().is_some_and(|bounds| bounds.contains(&event.position)));
                if workspace::starts_pan(event.button, cx) || (event.button == MouseButton::Left && !over_button) {
                    this.zoom.drag = Some((event.position, this.zoom.pan));
                    cx.stop_propagation();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button.is_none() {
                    this.zoom.drag = None;
                } else if let Some((start, pan)) = this.zoom.drag {
                    this.pan_to(pan + (event.position - start), cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| this.zoom.drag = None))
            .on_mouse_up(MouseButton::Middle, cx.listener(|this, _: &MouseUpEvent, _, _| this.zoom.drag = None))
    }
}

//! Wheel models composition exposition — one wheel with a switchable color model.

use std::sync::Arc;

use gpui::{Context, Entity, Render, Subscription, Window, prelude::*};
use xgpui_luma_color::color_field::ColorFieldEvent;
use xgpui_luma::controls::slider::SliderEvent;
use xgpui_luma_look_radix::Look;

use super::color_compositions::wheel_models::WheelModelsDemo;
use super::color_exposition_common::{format_color_field_event, format_slider_event};
use super::event_stream::ControlEventStream;
use super::template::{color_caption, composition_screen, control_hero};

pub struct ColorWheelModelsControlExposition {
    look: Arc<Look>,
    state: Entity<WheelModelsDemo>,
    event_stream: Entity<ControlEventStream>,
    _subscriptions: Vec<Subscription>,
}

impl ColorWheelModelsControlExposition {
    pub fn new(cx: &mut Context<Self>, look: Arc<Look>) -> Self {
        xgpui_luma::theme::observe_theme_revision(cx, |this, cx| this.sync_look(this.look.clone(), cx)).detach();

        let state = cx.new(|cx| WheelModelsDemo::new(look.clone(), cx));

        let event_stream = cx.new(|cx| {
            ControlEventStream::new(
                cx,
                look.clone(),
                "controls-color-wheel-models-event-log",
                "Edit the wheel or value; ColorFieldEvent and SliderEvent variants appear below.",
            )
        });

        let subscriptions = wire_wheel_models_events(&state, &event_stream, cx);

        Self { look, state, event_stream, _subscriptions: subscriptions }
    }

    pub fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        self.look = look.clone();
        self.state.update(cx, |demo, cx| demo.sync_look(look, cx));
        self.event_stream.update(cx, |stream, cx| stream.sync_look(self.look.clone(), cx));
        cx.notify();
    }
}

impl Render for ColorWheelModelsControlExposition {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let color = self.state.read(cx).color();
        composition_screen("color-wheel-models", &self.look, "Wheel Models", "The same hue and saturation wheel drawn by different color models. Switch the model to compare Oklch, kept inside sRGB, with HSV and HSL.", &self.event_stream, cx)
            .hero(control_hero(&self.look, WheelModelsDemo::card_width(), self.state.clone()))
            .caption(color_caption(color))
    }
}

fn wire_wheel_models_events(
    state: &Entity<WheelModelsDemo>,
    event_stream: &Entity<ControlEventStream>,
    cx: &mut Context<ColorWheelModelsControlExposition>,
) -> Vec<Subscription> {
    let slider_v = state.read(cx).slider_v();
    let wheel = state.read(cx).wheel();
    let event_stream = event_stream.clone();

    vec![
        cx.subscribe(&slider_v, {
            let event_stream = event_stream.clone();
            move |_, _, event: &SliderEvent, cx| {
                if let Some(line) = format_slider_event("Value", event) {
                    event_stream.update(cx, |stream, cx| stream.append_line(&line, cx));
                }
            }
        }),
        cx.subscribe(&wheel, move |_, _, event: &ColorFieldEvent, cx| {
            if let Some(line) = format_color_field_event(event) {
                event_stream.update(cx, |stream, cx| stream.append_line(&line, cx));
            }
        }),
    ]
}

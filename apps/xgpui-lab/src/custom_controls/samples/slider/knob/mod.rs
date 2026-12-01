//! The Knob sample.

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma::controls::slider::ThemedAngularDialTemplate;
use xgpui_luma_look_radix::{self as radix, Look};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::theme::ColorVizLookExt;

/// The Knob design's room temperature, in degrees: above it the thermostat is heating.
const ROOM_TEMPERATURE: f32 = 21.;

/// Knob: a 270 degree dial. Builder options only (`.angular`, `.template`); the dial template is
/// the SDK's, themed by the Radix look.
fn body(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let theme = radix::slider_theme_for(look, radix::SliderVariant::Surface, radix::SliderSize::Three);
    let slider = xgpui_luma::controls::slider::new("custom-controls-knob")
        .angular(-1.25 * std::f32::consts::PI, 0.25 * std::f32::consts::PI)
        .template(Arc::new(ThemedAngularDialTemplate::new(theme)))
        .range(10.0..30.0)
        .step(0.5)
        .value(24.0)
        .on_value_changed(cx, move |this: &mut Gallery, _, _, cx| this.activate_index(index, cx))
        .spawn(cx);
    Box::new(move |look, cx| {
        let chrome = look.chrome();
        let degrees = slider.read(cx).value();
        let mode = if degrees > ROOM_TEMPERATURE {
            "HEATING"
        } else if degrees < ROOM_TEMPERATURE {
            "COOLING"
        } else {
            "HOLDING"
        };
        // The readout sits inside the dial: the dial's box is the container, the text is centered over it.
        // The dial's box is 200 square, but its arc (a 270 degree sweep open at the bottom) only
        // fills about 150 of that height; negative margins give the card back the empty margin.
        let dial = div().relative().mt(px(-14.)).mb(px(-34.)).child(slider.clone()).child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .child(div().text_size(px(22.)).text_color(chrome.body_text).child(format!("{degrees:.1}°")))
                .child(div().text_size(px(FIELD_VALUE)).text_color(chrome.muted_text).child(mode)),
        );
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .w_full()
            .child(sample_header(look, "Thermostat", "Target temperature"))
            .child(dial)
            .into_any_element()
    })
}

/// The sample the page lists.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample { name: "Knob", rung: Rung::Builder, size: CardSize::STANDARD, body: body(look, index, cx) }
}

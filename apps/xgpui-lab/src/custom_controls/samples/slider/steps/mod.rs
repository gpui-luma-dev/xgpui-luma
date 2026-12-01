//! The Steps sample.
mod template;

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma_look_radix::{Look, ScaleFamily};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::theme::ColorVizLookExt;

/// The Steps design's stops.
const SIZES: [&str; 5] = ["XS", "S", "M", "L", "XL"];

/// Steps: five snapped stops on a square-ended track with a diamond thumb. Builder options
/// (`.step`) do the snapping; the shapes need a full template (`template.rs`).
fn body(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let chrome = look.chrome();
    let accent = look.resolve_step(ScaleFamily::Color, 9).hsla();
    let slider = xgpui_luma::controls::slider::new("custom-controls-steps")
        .template(template::StepsTemplate::new(template::StepsTemplate {
            track: chrome.border,
            fill: accent,
            thumb: hsla(0., 0., 0.97, 1.),
            rim: chrome.border,
            tick: chrome.muted_text,
            label: chrome.muted_text,
            label_active: chrome.body_text,
            labels: &SIZES,
            size: FIELD_VALUE,
        }))
        .range(0.0..100.0)
        .step(25.0)
        .value(50.0)
        .on_value_changed(cx, move |this: &mut Gallery, _, _, cx| this.activate_index(index, cx))
        .spawn(cx);
    Box::new(move |look, cx| {
        let chrome = look.chrome();
        let selected = ((slider.read(cx).value() / 25.).round() as usize).min(SIZES.len() - 1);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .w_full()
            .child(sample_header(look, "T-shirt size", "Five stops"))
            .child(div().text_size(px(READOUT)).text_color(chrome.body_text).child(SIZES[selected]))
            .child(div().w_full().child(slider.clone()))
            .into_any_element()
    })
}

/// The sample the page lists.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample { name: "Steps", rung: Rung::Template, size: CardSize::STANDARD, body: body(look, index, cx) }
}

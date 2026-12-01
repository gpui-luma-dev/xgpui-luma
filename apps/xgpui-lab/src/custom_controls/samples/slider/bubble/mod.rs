//! The Value bubble sample.

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma_look_radix::{self as radix, Look};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::theme::ColorVizLookExt;

/// Value bubble: a readout above the handle while it is pressed. A template modifier over the
/// themed template, with a brightness preview that follows the value.
fn body(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let chrome = look.chrome();
    let (bubble_bg, bubble_fg) = (chrome.body_text, chrome.content_background);
    let slider = radix::Slider::new("custom-controls-bubble")
        .look(look)
        .range(0.0..100.0)
        .step(1.0)
        .value(60.0)
        .on_value_changed(cx, move |this: &mut Gallery, _, _, cx| this.activate_index(index, cx))
        .with_template_modifier(move |root, model| {
            let Some(thumb) = model.thumbs.first() else { return root };
            let position = thumb.position.clamp(0., 1.);
            let value = model.range.value_at(position);
            // The same half-thumb inset as the themed template, so the bubble sits over the handle.
            root.when(model.state.pressed, |root| {
                root.child(
                    div().absolute().left(px(0.)).right(px(0.)).top(px(-30.)).child(
                        div()
                            .absolute()
                            .left(relative(position))
                            .ml(px(-18.))
                            .w(px(36.))
                            .h(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .bg(bubble_bg)
                            .text_color(bubble_fg)
                            .text_size(px(FIELD_VALUE))
                            .child(format!("{value:.0}")),
                    ),
                )
            })
        })
        .spawn(cx);
    Box::new(move |look, cx| {
        let chrome = look.chrome();
        let value = slider.read(cx).value();
        let shade = 0.08 + 0.84 * (value / 100.);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .w_full()
            .child(sample_header(look, "Brightness", "Press to see the value"))
            .child(
                div()
                    .w_full()
                    .h(px(56.))
                    .rounded_lg()
                    .bg(hsla(0., 0., shade, 1.))
                    .border_1()
                    .border_color(chrome.border),
            )
            .child(div().w_full().px_1().pt_4().child(slider.clone()))
            .into_any_element()
    })
}

/// The sample the page lists.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample { name: "Value bubble", rung: Rung::Modifier, size: CardSize::STANDARD, body: body(look, index, cx) }
}

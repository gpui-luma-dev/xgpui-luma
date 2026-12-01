//! The Emoji sample.
mod template;

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma_look_radix::Look;

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::theme::ColorVizLookExt;

/// Emoji: a rating whose handle is a face. A full template (`template.rs`).
fn body(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let chrome = look.chrome();
    let slider = xgpui_luma::controls::slider::new("custom-controls-emoji")
        .template(template::EmojiTemplate::new(chrome.content_background, chrome.border))
        .range(0.0..100.0)
        .step(1.0)
        .value(80.0)
        .on_value_changed(cx, move |this: &mut Gallery, _, _, cx| this.activate_index(index, cx))
        .spawn(cx);
    Box::new(move |look, cx| {
        let chrome = look.chrome();
        let position = slider.read(cx).value() / 100.;
        let (_, word) = template::FACES[template::face_index(position)];
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .w_full()
            .child(sample_header(look, "How was it?", "Slide to rate"))
            .child(div().text_size(px(READOUT)).text_color(template::mood(position)).child(word))
            .child(div().w_full().child(slider.clone()))
            .text_color(chrome.body_text)
            .into_any_element()
    })
}

/// The sample the page lists.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample { name: "Emoji", rung: Rung::Template, size: CardSize::STANDARD, body: body(look, index, cx) }
}

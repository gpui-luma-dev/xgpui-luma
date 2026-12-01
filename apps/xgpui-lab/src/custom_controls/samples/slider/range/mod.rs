//! The Range sample.
mod template;

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma::controls::slider::SliderThumbPolicy;
use xgpui_luma_look_radix::{Look, ScaleFamily};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::screen::TextRole;
use crate::theme::ColorVizLookExt;

/// The Range design's highest price, in dollars.
const PRICE_MAX: f32 = 500.;

/// Range: a price filter, two handles over a histogram. A full template with a domain track
/// (`template.rs`).
fn body(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let chrome = look.chrome();
    let accent = look.resolve_step(ScaleFamily::Color, 9).hsla();
    let selection = template::Selection::default();
    selection.set(0.2, 0.8);
    let slider = xgpui_luma::controls::slider::new("custom-controls-range")
        .thumb_policy(SliderThumbPolicy {
            min_count: 2,
            max_count: 2,
            min_distance: 0.04,
            allow_insert: false,
            allow_remove: false,
            allow_overlap: false,
        })
        .template(template::RangeTemplate::new(chrome.body_text, chrome.border, chrome.border))
        .domain_track(Arc::new(template::Histogram {
            selection: selection.clone(),
            inside: accent,
            outside: chrome.muted_text.opacity(0.3),
        }))
        .range(0.0..PRICE_MAX)
        .step(5.0)
        .thumb_values([(PRICE_MAX * 0.2, None), (PRICE_MAX * 0.8, None)])
        .on_value_changed(cx, move |this: &mut Gallery, _, _, cx| this.activate_index(index, cx))
        .spawn(cx);
    Box::new(move |look, cx| {
        let chrome = look.chrome();
        let mut positions: Vec<f32> = slider.read(cx).thumbs().iter().map(|thumb| thumb.position).collect();
        positions.sort_by(f32::total_cmp);
        let (low, high) = (positions.first().copied().unwrap_or(0.2), positions.last().copied().unwrap_or(0.8));
        selection.set(low, high);
        let results: u32 = template::counts()
            .iter()
            .enumerate()
            .filter(|(i, _)| (low..=high).contains(&((*i as f32 + 0.5) / template::BARS as f32)))
            .map(|(_, count)| count)
            .sum();
        let field = |name: &'static str, price: f32| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .h(px(30.))
                .justify_center()
                .px(px(8.))
                .rounded(px(6.))
                .bg(chrome.app_background)
                .border_1()
                .border_color(chrome.border)
                .child(card_text(look, TextRole::Label, FIELD_LABEL, FontWeight::NORMAL, name))
                .child(card_text(look, TextRole::Name, FIELD_VALUE, FontWeight::SEMIBOLD, format!("${price:.0}")))
        };
        div()
            .flex()
            .flex_col()
            .justify_between()
            .size_full()
            .text_color(chrome.body_text)
            .child(div().flex().flex_col().child(sample_header(look, "Price range", format!("{results} results"))))
            // The slider is the star: it takes the space left over and sits in the middle of it.
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().w(px(162.)).child(slider.clone())),
            )
            .child(div().flex().gap(px(8.)).child(field("Min", low * PRICE_MAX)).child(field("Max", high * PRICE_MAX)))
            .into_any_element()
    })
}

/// The sample the page lists.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample { name: "Range", rung: Rung::Template, size: CardSize::STANDARD, body: body(look, index, cx) }
}

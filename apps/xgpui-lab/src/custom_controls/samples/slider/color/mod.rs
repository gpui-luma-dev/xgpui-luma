//! The Color sample.
mod hue;

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma_look_radix::{self as radix, Look};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::screen::TextRole;
use crate::theme::ColorVizLookExt;

/// Color: a hue rainbow track with a swatch. A domain track (`hue.rs`) under the themed template.
fn body(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let slider = xgpui_luma::controls::slider::new("custom-controls-color")
        .domain()
        .domain_track(Arc::new(hue::HueTrack))
        .template(radix::slider_template_for(look, radix::SliderVariant::Surface, radix::SliderSize::Three))
        .range(0.0..360.0)
        .step(1.0)
        .value(210.0)
        .on_value_changed(cx, move |this: &mut Gallery, _, _, cx| this.activate_index(index, cx))
        .spawn(cx);
    Box::new(move |look, cx| {
        let chrome = look.chrome();
        let degrees = slider.read(cx).value();
        let color = hue::at(degrees);
        let shades = [0.25, 0.4, 0.55, 0.7, 0.85].map(|lightness| {
            let mut shade = color;
            shade.l = lightness;
            div().size(px(22.)).rounded_md().bg(shade).border_1().border_color(chrome.border)
        });
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .w_full()
            .child(sample_header(look, "Accent color", "Drag across the hue"))
            .child(div().size(px(66.)).rounded_full().bg(color).border_1().border_color(chrome.border))
            .child(card_text(
                look,
                TextRole::Value,
                FIELD_VALUE,
                FontWeight::NORMAL,
                format!("{} · {degrees:.0}°", hue::hex(color)),
            ))
            .child(div().w_full().px_1().child(slider.clone()))
            .child(div().flex().gap_2().children(shades))
            .into_any_element()
    })
}

/// The sample the page lists.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample { name: "Color", rung: Rung::DomainTrack, size: CardSize::STANDARD, body: body(look, index, cx) }
}

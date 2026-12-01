//! The Vertical sample.
mod template;

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{prelude::*, *};
use lucide_svg_static::Icon;
use xgpui_luma::controls::slider::SliderControl;
use xgpui_luma_look_radix::{self as radix, Look, ScaleFamily};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::screen::TextRole;
use crate::theme::ColorVizLookExt;

/// The pill's colors from the look: a white-ish fill over a dark track in dark mode, the reverse in
/// light mode, with the icon in whichever of the two it sits on.
fn pill_style(look: &Look, icon: Icon) -> template::PillStyle {
    let chrome = look.chrome();
    template::PillStyle {
        track: look.resolve_step(ScaleFamily::Gray, 4).hsla(),
        fill: chrome.body_text,
        on_fill: chrome.content_background,
        on_track: chrome.muted_text,
        icon,
    }
}

/// The Vertical design's panel: each pill with its value below.
fn vertical_pills(look: &Look, pills: &[Pill]) -> AnyElement {
    let row = div().flex().gap_4().justify_center().children(pills.iter().map(|(_, value, slider)| {
        div().flex().flex_col().items_center().gap_1().child(slider.clone()).child(card_text(
            look,
            TextRole::Value,
            FIELD_VALUE,
            FontWeight::NORMAL,
            format!("{:.0}%", value.get()),
        ))
    }));
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .w_full()
        .child(sample_header(look, "Quick controls", "Brightness and volume"))
        .child(row)
        .into_any_element()
}

/// One pill of the Vertical design: its name, its last value and its control.
type Pill = (&'static str, Rc<Cell<f32>>, Entity<SliderControl>);

/// Vertical: two pill sliders, each filling from the bottom. A full template (`template.rs`).
fn body(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let pills: Vec<Pill> = [("Brightness", Icon::Sun, 60.), ("Volume", Icon::Volume2, 50.)]
        .into_iter()
        .map(|(name, icon, start)| {
            let value = Rc::new(Cell::new(start));
            let tracked = value.clone();
            let slider = xgpui_luma::controls::slider::new(format!("custom-controls-vertical-{name}"))
                .vertical()
                .fill()
                .template(template::PillTemplate::new(
                    radix::slider_template(look, radix::SliderVariant::Surface),
                    pill_style(look, icon),
                ))
                .range(0.0..100.0)
                .step(1.0)
                .value(f64::from(start))
                .on_value_changed(cx, move |this: &mut Gallery, _, v, cx| {
                    this.activate_index(index, cx);
                    tracked.set(v);
                    cx.notify();
                })
                .spawn(cx);
            (name, value, slider)
        })
        .collect();
    Box::new(move |look, _| vertical_pills(look, &pills))
}

/// The sample the page lists.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample { name: "Vertical", rung: Rung::Template, size: CardSize::STANDARD, body: body(look, index, cx) }
}

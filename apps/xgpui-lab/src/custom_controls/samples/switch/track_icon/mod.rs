//! The Track icon sample: a sun or moon in the switch's track (issue #311).
//!
//! The icon is the whole of the track's content. The switch sizes its track to the larger of the
//! on and off content, so the track grows to fit it and nothing here knows the track's length.

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma::controls::button::ButtonContentContext;
use xgpui_luma::controls::switch::{Switch, SwitchData};
use xgpui_luma_look_radix::{self as radix, Look, SwitchSize};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::screen::TextRole;

/// Which way a switch's thumb travels.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Travel {
    Horizontal,
    Vertical,
}

/// A sun when off and a moon when on, with room around it. The track grows to fit it.
fn track_icon(model: &ButtonContentContext<SwitchData>, _: &mut App) -> AnyElement {
    let icon = if model.data.checked {
        lucide_svg_static::Icon::MoonStar
    } else {
        lucide_svg_static::Icon::Sun
    };
    div()
        .p(px(3.))
        .child(svg().size(px(model.icon_size() * 0.7)).path(icon.asset_path()).text_color(model.foreground()))
        .into_any_element()
}

fn switch(
    id: String,
    size: SwitchSize,
    travel: Travel,
    on: bool,
    look: &Arc<Look>,
    index: usize,
    cx: &mut Context<Gallery>,
) -> Switch {
    let mut builder = radix::Switch::new(id)
        .look(look.as_ref())
        .size(size)
        .checked(on)
        .on_value_changed(cx, move |this: &mut Gallery, _, cx| this.activate_index(index, cx));
    if travel == Travel::Vertical {
        builder = builder.vertical();
    }
    let switch = builder.spawn(cx);
    switch.update(cx, |switch, cx| switch.set_switch_track_content(track_icon, cx));
    switch
}

fn body(name: &'static str, size: SwitchSize, look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Body {
    let make = |travel: Travel, on: bool, cx: &mut Context<Gallery>| {
        let axis = if travel == Travel::Horizontal { "h" } else { "v" };
        switch(format!("custom-controls-{name}-{axis}-{on}"), size, travel, on, look, index, cx)
    };
    let horizontal = (make(Travel::Horizontal, false, cx), make(Travel::Horizontal, true, cx));
    let vertical = (make(Travel::Vertical, false, cx), make(Travel::Vertical, true, cx));
    Box::new(move |look, _| {
        let label = |text: &'static str| card_text(look, TextRole::Caption, FIELD_LABEL, FontWeight::NORMAL, text);
        let group = |title: &'static str, pair: &(Switch, Switch)| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(label(title))
                .child(div().flex().items_center().gap_3().child(pair.0.clone()).child(pair.1.clone()))
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .w_full()
            .child(sample_header(look, "Light / dark", "The track grows to fit"))
            .child(group("Horizontal: off, on", &horizontal))
            .child(group("Vertical: off, on", &vertical))
            .into_any_element()
    })
}

/// The sample the page lists, at Radix size 3: the size where the problem can be seen.
pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    Sample {
        name: "Track icon",
        rung: Rung::Builder,
        size: CardSize::STANDARD,
        body: body("track-icon", SwitchSize::Three, look, index, cx),
    }
}

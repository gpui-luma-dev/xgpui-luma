//! Corner radii: the Radix radius options on one switch, from square to a pill (#311).

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma_look_radix::{self as radix, Look, Radius, SwitchSize};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};
use crate::screen::TextRole;

pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    let switches = [
        ("none", Radius::None),
        ("small", Radius::Small),
        ("medium", Radius::Medium),
        ("large", Radius::Large),
        ("full", Radius::Full),
    ]
    .map(|(name, radius)| {
        let switch = radix::Switch::new(format!("custom-controls-radii-{name}"))
            .look(look)
            .size(SwitchSize::Three)
            .radius(radius)
            .checked(name != "none" && name != "large")
            .on_value_changed(cx, move |this: &mut Gallery, _, cx| this.activate_index(index, cx))
            .spawn(cx);
        (name, switch)
    });
    let body: Body = Box::new(move |look, _| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .w_full()
            .child(sample_header(look, "Radius", "Radix radius options"))
            .child(div().flex().items_start().gap_4().children(switches.clone().map(|(name, switch)| {
                div().flex().flex_col().items_center().gap_2().child(switch).child(card_text(
                    look,
                    TextRole::Caption,
                    FIELD_LABEL,
                    FontWeight::NORMAL,
                    name,
                ))
            })))
            .into_any_element()
    });
    Sample { name: "Radii", rung: Rung::Builder, size: CardSize::WIDE, body }
}

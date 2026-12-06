//! Text labels in the track: words of different widths, so the track has to size to the longer (#311).

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma_look_radix::{self as radix, Look, SwitchSize};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};

pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    // (off label, on label): the second pair's labels differ in width.
    let rows = [("OFF", "ON"), ("DAY", "NIGHT")].map(|(off, on)| {
        [false, true].map(|checked| {
            let switch = radix::Switch::new(format!("custom-controls-labels-{off}-{checked}"))
                .look(look)
                .size(SwitchSize::Three)
                .checked(checked)
                .on_value_changed(cx, move |this: &mut Gallery, _, cx| this.activate_index(index, cx))
                .spawn(cx);
            switch.update(cx, |switch, cx| {
                switch.set_switch_track_content(
                    move |model, _| {
                        div()
                            .px(px(5.))
                            .whitespace_nowrap()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(model.foreground())
                            .child(if model.data.checked { on } else { off })
                            .into_any_element()
                    },
                    cx,
                );
            });
            switch
        })
    });
    let body: Body = Box::new(move |look, _| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .w_full()
            .child(sample_header(look, "Words in the track", "It grows to the longer word"))
            .children(rows.clone().map(|row| div().flex().items_center().gap_4().children(row)))
            .into_any_element()
    });
    Sample { name: "Labels", rung: Rung::Builder, size: CardSize::STANDARD, body }
}

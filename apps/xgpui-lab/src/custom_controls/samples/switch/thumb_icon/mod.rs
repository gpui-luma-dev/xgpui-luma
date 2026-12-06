//! Content in the thumb: an icon rides the thumb while the track stays empty (#311).
//!
//! The icon is a fixed dark gray: the thumb is white in both modes, but a thumb's content takes the
//! label's color, which is light in dark mode and would vanish.

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma_look_radix::{self as radix, Look, SwitchSize};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{Body, CardSize, Gallery, Rung, Sample};

pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    // Horizontal, then vertical; each off and on.
    let rows = [false, true].map(|vertical| {
        [false, true].map(|checked| {
            let switch = radix::Switch::new(format!("custom-controls-thumb-{vertical}-{checked}"))
                .look(look)
                .size(SwitchSize::Three)
                .checked(checked)
                .on_value_changed(cx, move |this: &mut Gallery, _, cx| this.activate_index(index, cx));
            let switch = if vertical { switch.vertical() } else { switch }.spawn(cx);
            switch.update(cx, |switch, cx| {
                switch.set_switch_thumb_content(
                    |model, _| {
                        let icon = if model.data.checked {
                            lucide_svg_static::Icon::Moon
                        } else {
                            lucide_svg_static::Icon::Sun
                        };
                        svg().size(px(model.icon_size() * 0.65)).path(icon.asset_path()).text_color(gpui::rgb(0x1c2024))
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
            .child(sample_header(look, "Icon in the thumb", "Track left empty"))
            .children(rows.clone().map(|row| div().flex().items_center().gap_4().children(row)))
            .into_any_element()
    });
    Sample { name: "Thumb icon", rung: Rung::Builder, size: CardSize::STANDARD, body }
}

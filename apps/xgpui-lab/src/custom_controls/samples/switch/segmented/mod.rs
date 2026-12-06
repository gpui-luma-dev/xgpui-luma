//! Segmented: a switch that is only words, "Hotels" and "Apartments" (#311).
//!
//! The thumb is invisible and as wide as a word box (a thumb is a square of `thumb_size`, clipped by
//! the track), and carries a rounded white pill with the current word; the track shows the other
//! word. The pill is the thumb's content, so it slides with the thumb.

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma::controls::button::ButtonTemplate;
use xgpui_luma::controls::switch::{self, StyledSwitchTemplate, SwitchData};
use xgpui_luma::style::lss::Source;
use xgpui_luma_look_radix::Look;

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{CardSize, Gallery, Rung, Sample};

/// The accent track and its white words; the thumb has no fill of its own.
const SEGMENTED: &str = "
switch {
  track_radius = 18
  part track { background := radix.role.primary  border := radix.role.primary }
  part thumb { background := transparent  border := transparent }
  part label { foreground := white  :checked { foreground = white } }
}";

pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    let sheet = look
        .style_theme()
        .stylesheet()
        .with_source("app", Source::new("segmented-switch.lss", SEGMENTED))
        .expect("segmented-switch.lss compiles");
    let follow = look.clone();
    let template: Arc<dyn ButtonTemplate<SwitchData>> = Arc::new(StyledSwitchTemplate::live(Arc::new(move || {
        follow.style_theme().with_stylesheet(&sheet).expect("segmented-switch.lss binds")
    })));
    let switches = [false, true].map(|on| {
        switch::new(format!("custom-controls-segmented-{on}"))
            .without_label()
            .with_data(on)
            .template(template.clone())
            .fixed_geometry(224., 36., 112.)
            // The pill: the current word, dark on white (the pill is white in both modes).
            .thumb_content(|model, _| {
                div()
                    .w(px(104.))
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(white())
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0x1c2024))
                    .child(if model.data.checked { "Apartments" } else { "Hotels" })
            })
            // The other word, in the track's text color, in a box as wide as the thumb.
            .track_content(|model, _| {
                div()
                    .w(px(112.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .text_color(model.foreground())
                    .child(if model.data.checked { "Hotels" } else { "Apartments" })
            })
            .on_value_changed(cx, move |this: &mut Gallery, _, cx| this.activate_index(index, cx))
            .spawn(cx)
    });
    Sample {
        name: "Segmented",
        rung: Rung::Template,
        size: CardSize::WIDE,
        body: Box::new(move |look, _| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_4()
                .w_full()
                .child(sample_header(look, "Hotels / Apartments", "Words only"))
                .child(div().flex().flex_col().items_center().gap_4().children(switches.clone()))
                .into_any_element()
        }),
    }
}

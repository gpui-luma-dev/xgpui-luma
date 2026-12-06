//! Flat toggle: a switch recolored by state from a few lines of `.lss`, with no SDK change (#311).
//!
//! Light: a light track, a dark thumb and a dark icon. Dark: the reverse. The colors are declared
//! once per state in `FLAT`, layered over the look's own `.lss`, and a `StyledSwitchTemplate` bound
//! to that sheet draws the switch.

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma::controls::button::ButtonTemplate;
use xgpui_luma::controls::switch::{StyledSwitchTemplate, SwitchData};
use xgpui_luma::style::lss::Source;
use xgpui_luma_look_radix::{self as radix, Look, SwitchSize};

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{CardSize, Gallery, Rung, Sample};

/// The track, thumb and icon colors in each state. `label.foreground` is the track content's color.
const FLAT: &str = "
switch {
  part track {
    background := gray[3]
    border     := gray[3]
    :checked   { background = gray[12]  border = gray[12] }
  }
  part thumb {
    background := gray[12]
    border     := gray[12]
    :checked   { background = gray[1]  border = gray[1] }
  }
  part label {
    foreground := gray[12]
    :checked   { foreground = gray[1] }
  }
}";

pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    let sheet = look
        .style_theme()
        .stylesheet()
        .with_source("app", Source::new("flat-switch.lss", FLAT))
        .expect("flat-switch.lss compiles");
    let follow = look.clone();
    let template: Arc<dyn ButtonTemplate<SwitchData>> = Arc::new(
        StyledSwitchTemplate::live(Arc::new(move || {
            follow.style_theme().with_stylesheet(&sheet).expect("flat-switch.lss binds")
        }))
        .attr("size", "3"),
    );
    let switches = [false, true].map(|on| {
        let switch = radix::Switch::new(format!("custom-controls-flat-{on}"))
            .look(look)
            .size(SwitchSize::Three)
            .checked(on)
            .on_value_changed(cx, move |this: &mut Gallery, _, cx| this.activate_index(index, cx))
            .spawn(cx);
        switch.update(cx, |switch, cx| {
            switch.set_template(template.clone(), cx);
            switch.set_switch_track_content(
                |model, _| {
                    let icon = if model.data.checked {
                        lucide_svg_static::Icon::Moon
                    } else {
                        lucide_svg_static::Icon::Sun
                    };
                    div()
                        .p(px(3.))
                        .child(svg().size(px(14.)).path(icon.asset_path()).text_color(model.foreground()))
                        .into_any_element()
                },
                cx,
            );
        });
        switch
    });
    Sample {
        name: "Flat toggle",
        rung: Rung::Template,
        size: CardSize::STANDARD,
        body: Box::new(move |look, _| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_4()
                .w_full()
                .child(sample_header(look, "Light / dark", "Colors swap by state"))
                .child(div().flex().items_center().gap_4().children(switches.clone()))
                .into_any_element()
        }),
    }
}

//! Outline: a switch whose track has no fill, only a white outline, over a colored backdrop (#311).
//!
//! The track's fill is transparent, so the backdrop shows through it; the thumb is white with a check
//! when on and a cross when off, and the whole switch fades when off. All of it is `.lss` and two
//! icons.

use std::sync::Arc;

use gpui::{prelude::*, *};
use xgpui_luma::controls::button::ButtonTemplate;
use xgpui_luma::controls::switch::{self, StyledSwitchTemplate, SwitchData};
use xgpui_luma::style::lss::Source;
use xgpui_luma_look_radix::Look;

use crate::custom_controls::kit::type_scale::*;
use crate::custom_controls::kit::{CardSize, Gallery, Rung, Sample};

/// A transparent track with a white 2px outline (the thumb is sized to fit inside it: 24 less two
/// borders less two paddings is 16) and no shadow (a shadow would show through the fill),
/// a white thumb, and the switch faded unless on.
const OUTLINE: &str = "
switch {
  border_width  = 2
  track_width   = 44
  track_height  = 24
  track_padding = 2
  thumb_size    = 16
  part root  { opacity = 0.55  :checked { opacity = 1 } }
  part track { background := transparent  border := white  shadow := []  :checked { shadow = [] } }
  part thumb { background := white  border := white }
}";

/// The backdrop the outline sits on, and the ink of the icons on the white thumb.
const PURPLE: u32 = 0x7c3aed;

pub(crate) fn sample(look: &Arc<Look>, index: usize, cx: &mut Context<Gallery>) -> Sample {
    let sheet = look
        .style_theme()
        .stylesheet()
        .with_source("app", Source::new("outline-switch.lss", OUTLINE))
        .expect("outline-switch.lss compiles");
    let follow = look.clone();
    let template: Arc<dyn ButtonTemplate<SwitchData>> = Arc::new(StyledSwitchTemplate::live(Arc::new(move || {
        follow.style_theme().with_stylesheet(&sheet).expect("outline-switch.lss binds")
    })));
    let switches = [true, false].map(|on| {
        switch::new(format!("custom-controls-outline-{on}"))
            .without_label()
            .with_data(on)
            .template(template.clone())
            .thumb_content(|model, _| {
                let icon = if model.data.checked {
                    lucide_svg_static::Icon::Check
                } else {
                    lucide_svg_static::Icon::X
                };
                svg().size(px(model.icon_size() * 0.6)).path(icon.asset_path()).text_color(rgb(PURPLE))
            })
            .on_value_changed(cx, move |this: &mut Gallery, _, cx| this.activate_index(index, cx))
            .spawn(cx)
    });
    Sample {
        name: "Outline",
        rung: Rung::Template,
        size: CardSize::STANDARD,
        body: Box::new(move |look, _| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_4()
                .w_full()
                .child(sample_header(look, "Transparent track", "Backdrop shows through"))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_5()
                        .p_5()
                        .rounded_2xl()
                        .bg(rgb(PURPLE))
                        .children(switches.clone()),
                )
                .into_any_element()
        }),
    }
}

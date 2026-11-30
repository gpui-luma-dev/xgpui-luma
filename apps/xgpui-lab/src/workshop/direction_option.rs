//! A "Reading direction" option for design surface pages whose control draws a label beside its face
//! (checkbox, radio, switch). It sets the app's layout direction, which the label adorner reads, so the
//! whole lab mirrors while it is on: leave it on Left to right when you are done.

use std::sync::Arc;

use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::infra::popup_placement::{LayoutDirection, layout_direction, set_layout_direction};

use super::surface_page::ControlSide;
use crate::theme::Look;

const LTR: &str = "ltr";
const RTL: &str = "rtl";

/// The picker, with the app's current direction selected. Choosing an item sets the app's layout direction
/// and redraws every window.
pub(super) fn direction_picker(
    look: &Arc<Look>,
    id: &'static str,
    cx: &mut gpui::Context<ControlSide>,
) -> ControlGroup<ControlGroupItem> {
    let current = if layout_direction(cx) == LayoutDirection::RightToLeft {
        RTL
    } else {
        LTR
    };
    let group = xgpui_luma_look_radix::control_group_builder(look.as_ref(), id, xgpui_luma_look_radix::RadixSize::One)
        .horizontal()
        .single_required()
        .items([ControlGroupItem::new(LTR).label("Left to right"), ControlGroupItem::new(RTL).label("Right to left")])
        .selected_ids([current])
        .spawn(cx);
    cx.subscribe(&group, |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
        if let ControlGroupEvent::Change { selected_ids, .. } = event
            && let Some(id) = selected_ids.first()
        {
            let direction = if id.as_ref() == RTL {
                LayoutDirection::RightToLeft
            } else {
                LayoutDirection::LeftToRight
            };
            set_layout_direction(direction, cx);
            cx.refresh_windows();
        }
    })
    .detach();
    group
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workshop::checkbox_surface::CheckboxSurface;
    use crate::workshop::radio_button_surface::RadioButtonSurface;
    use crate::workshop::switch_surface::SwitchSurface;
    use crate::workshop::tests_support::open_surface;

    /// Each page shows the option, and choosing Right to left sets the app's layout direction (and back).
    #[test]
    fn the_checkbox_radio_and_switch_pages_offer_the_reading_direction() {
        for id in ["checkbox", "radio-button", "switch"] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            assert!(cx.debug_bounds("workshop-surface-options").is_some(), "{id}: the options panel is shown");
            let side = cx.update(|_, cx| page.read(cx).side());
            let picker = cx.update(|_, cx| match id {
                "checkbox" => side.read(cx).control_as::<CheckboxSurface>().expect("a checkbox").direction(),
                "radio-button" => side.read(cx).control_as::<RadioButtonSurface>().expect("a radio").direction(),
                _ => side.read(cx).control_as::<SwitchSurface>().expect("a switch").direction(),
            });
            for (item, direction) in [(RTL, LayoutDirection::RightToLeft), (LTR, LayoutDirection::LeftToRight)] {
                picker.update(cx, |_, cx| {
                    cx.emit(ControlGroupEvent::Change {
                        changed_id: item.into(),
                        selected: true,
                        selected_ids: vec![item.into()],
                    })
                });
                cx.run_until_parked();
                assert_eq!(cx.update(|_, cx| layout_direction(cx)), direction, "{id}: {item}");
            }
        }
    }
}

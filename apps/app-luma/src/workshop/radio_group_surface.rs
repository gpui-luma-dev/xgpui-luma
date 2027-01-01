//! The SDK radio group on the design surface page (issue #383). Its rows are radio buttons, so the page
//! shows the radio's `.lss` (`radio`); the group's own `radio_group.lss` only lays the rows out and has
//! no states. Design pins the first row. Matrix cells show the middle row selected for `:selected`.

use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::control_group::ControlGroupItemState;
use xgpui_luma::controls::radio_button::{StyledRadioButtonTemplate, default_radio_button_template};
use xgpui_luma::controls::radio_group::{
    self, RadioGroup, RadioGroupEvent, RadioGroupLayout, RadioGroupItem, RadioGroupTemplate,
    radio_group_buttons_template_with,
};
use xgpui_luma::prelude::Label;
use super::choice_labels::{messages::*};
use super::group_surface::StillGroup;
use crate::lab_controls::{Choice, labels};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

const SELECTED: &str = "weekly";

fn items(content: usize) -> [RadioGroupItem; 3] {
    [
        ("daily", msg_daily(), msg_daily_description()),
        ("weekly", msg_weekly(), msg_weekly_description()),
        ("quarterly", msg_quarterly(), msg_quarterly_description()),
    ]
    .map(|(id, title, description)| {
        let item = RadioGroupItem::new(id);
        match content {
            0 => item.aria_label(title),
            1 => item.label(title),
            _ => item.label(Label::new(title).description(description)),
        }
    })
}

pub(super) struct RadioGroupSurface {
    group: RadioGroup<RadioGroupItem>,
    orientation: Choice,
    content: Choice,
    position: Choice,
}

impl RadioGroupSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let group = radio_group::new("workshop-sdk-radio-group")
            .aria_label(msg_frequency())
            .items(items(1))
            .selected(SELECTED)
            .spawn(cx);
        let inner = group.read(cx).inner_group();
        let target = inner.clone();
        let orientation = Choice::new(
            "radio-group-orientation",
            crate::language::messages::msg_wss_orientation(),
            look,
            labels(&["Vertical", "Horizontal"]),
            0,
            cx,
            move |_, index, cx| {
                let layout = if index == 0 {
                    RadioGroupLayout::Vertical
                } else {
                    RadioGroupLayout::Horizontal
                };
                target.update(cx, |group, cx| group.set_layout(layout, cx));
                cx.notify();
            },
        );
        let position = super::group_surface::position_choice(
            "radio-group-position",
            crate::language::messages::msg_wss_label_position(),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("label_position", value, cx);
            },
        );
        let placement = position.selector.clone();
        let content = Choice::new(
            "radio-group-content",
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["No label", "Label", "Label + description"]),
            1,
            cx,
            move |_, index, cx| {
                placement.update(cx, |selector, cx| selector.set_enabled(index != 0, cx));
                inner.update(cx, |group, cx| group.set_items(items(index), cx));
                cx.notify();
            },
        );
        super::group_surface::localize_options(
            &orientation,
            &[crate::language::messages::msg_wss_vertical, crate::language::messages::msg_wss_horizontal],
            cx,
        );
        super::group_surface::localize_options(
            &content,
            &[
                crate::language::messages::msg_wss_no_label,
                crate::language::messages::msg_wss_label,
                crate::language::messages::msg_wss_label_description,
            ],
            cx,
        );
        Box::new(Self { group, orientation, content, position })
    }

    /// The SDK radio group, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn group(&self) -> RadioGroup<RadioGroupItem> {
        self.group.clone()
    }
}

fn group_template(theme: &Theme) -> RadioGroupTemplate<RadioGroupItem> {
    let binding = StyleBinding::new("radio_group", ThemeSource::Fixed(theme.clone()));
    radio_group_buttons_template_with(binding, Arc::new(StyledRadioButtonTemplate::new(theme.clone())))
}

impl SurfaceControl for RadioGroupSurface {
    fn title(&self) -> &'static str {
        "Radio Group"
    }

    /// The group's own `radio_group.lss` lays the rows out (the gaps between them).
    fn composed(&self) -> &'static [&'static str] {
        &["radio_group"]
    }

    fn options(&self) -> Option<AnyElement> {
        Some(div().flex().flex_wrap().gap(px(10.)).child(self.orientation.clone()).into_any_element())
    }

    fn design_options(&self) -> Option<AnyElement> {
        Some(
            super::surface_control::options_column()
                .child(self.content.clone())
                .child(self.position.clone())
                .into_any_element(),
        )
    }

    fn view(&self) -> AnyView {
        self.group.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let template = group_template(&theme);
        let inner = self.group.read(cx).inner_group();
        inner.update(cx, |group, cx| group.set_template(template, cx));
        // Design mode pins the picked states on the first row only; the others draw at rest (#397).
        let first = pinned.map(|states| states.first_item_override(SharedString::from("daily")));
        self.group.update(cx, |group, cx| group.set_item_state_override(first, cx));
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.group.update(cx, |group, cx| group.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        default_radio_button_template().style_states()
    }

    /// `RadioGroupBuilder` has no way to make its rows invalid.
    fn unreachable_states(&self) -> &'static [&'static str] {
        &["invalid"]
    }

    /// Whether a row is selected.
    fn lasting_states(&self, cx: &App) -> Vec<(&'static str, bool)> {
        vec![("selected", self.group.read(cx).selected_id(cx).is_some())]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.group, move |side: &mut ControlSide, _, event: &RadioGroupEvent, cx| {
            let state = match event {
                RadioGroupEvent::SelectionChanged { item_id: value, .. } => Some(("selected", value.is_some())),
                RadioGroupEvent::FocusChanged { focused } => Some(("focused", *focused)),
                RadioGroupEvent::ItemHoverChanged { hovered, .. } => Some(("hover", *hovered)),
                RadioGroupEvent::ItemPressedChanged { pressed, .. } => Some(("pressed", *pressed)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    /// The rows in `states`, the middle one selected when `:selected` is.
    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let live = self.group.read(cx).inner_group();
        let selected = states.has("selected").then(|| SharedString::from(SELECTED)).into_iter().collect();
        StillGroup {
            id,
            states,
            disabled_item: false,
            live: &live,
            item_template: None,
            template: group_template(theme),
        }
        .draw_with_state(
            selected,
            |_, selected, _| ControlGroupItemState {
                selected,
                disabled: states.has("disabled"),
                pressed: states.has("pressed"),
                hovered: states.has("hover"),
                active: states.has("focused"),
                focus_visible: states.has("focused"),
            },
            window,
            cx,
        )
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Focusable, TestAppContext};

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn equal_columns_fit_the_widest_title_and_skip_disabled_radios() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "radio-group");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (group, orientation) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<RadioGroupSurface>().unwrap();
            (surface.group(), surface.orientation.clone())
        });
        let inner = cx.update(|_, cx| group.read(cx).inner_group());
        inner.update(cx, |group, cx| {
            group.set_items(
                [
                    RadioGroupItem::new("daily").label("Day"),
                    RadioGroupItem::new("weekly").label("Full weekly summary").enabled(false),
                    RadioGroupItem::new("quarterly").label("Qtr"),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        let weekly = "workshop-sdk-radio-group-weekly-label";
        let natural = cx.debug_bounds(weekly).unwrap().size.height;
        cx.update(|_, cx| orientation.select(1, cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds(weekly).unwrap().size.height, natural);
        let [a, b, c] = [
            "workshop-sdk-radio-group-daily-indicator",
            "workshop-sdk-radio-group-weekly-indicator",
            "workshop-sdk-radio-group-quarterly-indicator",
        ]
        .map(|id| cx.debug_bounds(id).unwrap().left());
        assert!(f32::from((c - b) - (b - a)).abs() <= 1.);
        cx.update(|window, cx| group.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("home right space");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("quarterly")));
    }

    #[test]
    fn radio_group_mirrors_the_row_independently_of_label_placement() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "radio-group");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (group, orientation, content, position) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<RadioGroupSurface>().unwrap();
            (surface.group(), surface.orientation.clone(), surface.content.clone(), surface.position.clone())
        });
        let daily = "workshop-sdk-radio-group-daily-indicator";
        let weekly = "workshop-sdk-radio-group-weekly-indicator";
        let label = "workshop-sdk-radio-group-daily-label";
        let description = "workshop-sdk-radio-group-daily-description";
        let bounds = |cx: &mut gpui::VisualTestContext, id: &'static str| {
            cx.debug_bounds(id).unwrap_or_else(|| panic!("missing {id}"))
        };
        assert!(bounds(cx, daily).top() < bounds(cx, weekly).top());
        assert!(bounds(cx, daily).left() < bounds(cx, label).left());
        cx.update(|_, cx| orientation.select(1, cx));
        cx.run_until_parked();
        assert!(bounds(cx, daily).left() < bounds(cx, weekly).left());
        cx.update(|window, cx| group.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("home");
        cx.run_until_parked();
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert!(bounds(cx, daily).left() > bounds(cx, weekly).left());
        assert!(bounds(cx, daily).left() > bounds(cx, label).left());
        cx.update(|window, cx| {
            assert!(group.read(cx).focus_handle(cx).is_focused(window));
            assert_eq!(group.read(cx).active_id(cx).as_deref(), Some("daily"));
            assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("weekly"));
        });
        for (key, expected) in [("left", "weekly"), ("right", "daily"), ("end", "quarterly"), ("home", "daily")] {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(group.read(cx).active_id(cx).as_deref(), Some(expected)));
        }
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("daily")));

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        cx.update(|_, cx| content.select(2, cx));
        cx.run_until_parked();
        assert!(bounds(cx, description).top() > bounds(cx, label).top());
        cx.update(|_, cx| position.select(3, cx));
        cx.run_until_parked();
        assert!(bounds(cx, daily).left() < bounds(cx, label).left(), "fixed right");
        assert!(bounds(cx, daily).left() > bounds(cx, weekly).left(), "still RTL");
        cx.update(|_, cx| content.select(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds(label).is_none());
        assert!(cx.debug_bounds(description).is_none());
        cx.update(|_, cx| assert!(!position.selector.read(cx).is_enabled()));
        cx.update(|_, cx| content.select(1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds(label).is_some());
        assert!(cx.debug_bounds(description).is_none());
        cx.update(|_, cx| orientation.select(0, cx));
        cx.run_until_parked();
        assert!(bounds(cx, daily).top() < bounds(cx, weekly).top());
        assert_eq!(bounds(cx, label).right(), bounds(cx, "workshop-sdk-radio-group-weekly-label").right());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        cx.run_until_parked();
        cx.update(|window, cx| group.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("home down");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(group.read(cx).active_id(cx).as_deref(), Some("weekly"));
            assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("daily"));
        });
    }

    #[test]
    fn the_radio_group_page_selects_and_pins_its_row_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "radio-group");
        let side = cx.update(|_, cx| page.read(cx).side());
        // Its own radio_group.lss (the rows' layout) is offered beside radio.lss.
        assert!(cx.debug_bounds("workshop-surface-stylesheets").is_some(), "a tab per composed stylesheet");
        let group = cx.update(|_, cx| side.read(cx).control_as::<RadioGroupSurface>().expect("a radio group").group());
        assert!(cx.update(|_, cx| side.read(cx).state_on("selected")), "a row starts selected");

        cx.update(|window, cx| group.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("end space");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("quarterly")));
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Change"), "selection is logged: {text}");

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("pressed", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("pressed") && pinned.has("selected"), "{pinned:?}");

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw the rows");
    }
}

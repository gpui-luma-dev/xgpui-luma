//! The Toggle Group workspace uses the SDK Icon Group preset with text or icon faces.
//! Design shows group states. Test exercises hover, press and selection on individual items.
//! The frame is `control_group.lss`; the faces are `toggle.lss`, in its own inspector.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, SharedString, Subscription, Window, div, prelude::*};
use xgpui_luma::controls::button::{ButtonTemplate, StyledButtonTemplate};
use xgpui_luma::controls::control_group::{
    self, ControlGroup, ControlGroupEvent, ControlGroupItem, ControlGroupItemLike, ControlGroupItemState,
    ControlGroupItemTemplate, ControlGroupLayout, ControlGroupTemplate, ControlSelectionMode, StyledControlGroupTheme,
    ThemedControlGroupTemplate, animated_toggle_button_item_template, resolve_control_group,
};
use xgpui_luma::controls::icon_group;
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::controls::toggle::{ToggleData, default_toggle_template};
use xgpui_luma::style::PartRead;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::MetricTokens;

use super::choice_labels::{messages::*};
use crate::lab_controls::{Choice, labels};
use super::group_surface::{self, AlignmentContent, StillGroup};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The middle item starts selected.
const SELECTED: &str = "center";

/// How the group is set up (not `.lss` states), and what the page last bound it to.
#[derive(Clone)]
struct Setup {
    icons: bool,
    details: bool,
    disabled_item: bool,
    theme: Option<Theme>,
    pinned: Option<StateSet>,
}

impl Setup {
    fn items(&self) -> [ControlGroupItem; 3] {
        let content = if self.icons {
            AlignmentContent::Icons
        } else if self.details {
            AlignmentContent::LabelWithDescription
        } else {
            AlignmentContent::Label
        };
        group_surface::alignment_items(content, self.disabled_item)
    }

    /// The SDK toggle face from `theme` (the SDK's own until the page binds one), with a label or an icon.
    fn item_template(&self, theme: Option<&Theme>) -> ControlGroupItemTemplate<ControlGroupItem> {
        let face: Arc<dyn ButtonTemplate<ToggleData>> = match theme.cloned() {
            Some(theme) => Arc::new(StyledButtonTemplate::<ToggleData>::live(Arc::new(move || theme.clone()))),
            None => default_toggle_template(),
        };
        if self.icons {
            return animated_toggle_button_item_template(face, false, group_surface::alignment_icon);
        }
        let labeled = control_group::labeled_toggle_button_item_template::<ControlGroupItem>(face);
        Arc::new(move |item, window, cx| {
            let id = item.item.id().clone();
            div()
                .debug_selector(move || format!("group-item-{id}"))
                .child(labeled(item, window, cx))
                .into_any_element()
        })
    }
}

/// The SDK control group frame from `theme`'s `control_group.lss`. `drawn_enabled` draws it enabled or disabled
/// whatever the group is: Design stops input while showing either.
fn frame_template(theme: &Theme, drawn_enabled: Option<bool>) -> ControlGroupTemplate<ControlGroupItem> {
    let binding = StyleBinding::new("control_group", ThemeSource::Fixed(theme.clone()));
    let rows = theme.clone();
    let group_theme = Arc::new(StyledControlGroupTheme::new(
        binding.clone(),
        StyledButtonTemplate::live(Arc::new(move || rows.clone())),
        Arc::new(MetricTokens::default),
    ));
    let frame = ThemedControlGroupTemplate::new(group_theme).with_modifier(move |root, model| {
        let style = resolve_control_group(&binding, drawn_enabled.unwrap_or(model.enabled));
        root.bg(style.root().color("background")).border_color(style.root().color("border"))
    });
    Arc::new(move |model, handlers, window, cx| frame.render(model, handlers, window, cx))
}

/// Put the setup on the live group.
fn apply(setup: &Setup, group: &ControlGroup<ControlGroupItem>, cx: &mut App) {
    let active = group_surface::active_item(group, cx);
    let drawn_enabled = setup.pinned.as_ref().map(|states| !states.has("disabled"));
    let item_template = setup.item_template(setup.theme.as_ref());
    let state_override = setup.pinned.clone().map(|states| {
        let disabled_item = setup.disabled_item;
        Arc::new(move |id: &SharedString, live: ControlGroupItemState| {
            group_surface::item_state(&states, id, disabled_item, live.selected, *id == active)
        }) as _
    });
    group.update(cx, |group, cx| {
        if let Some(theme) = &setup.theme {
            group.set_template(frame_template(theme, drawn_enabled), cx);
        }
        group.set_item_template(Some(item_template), cx);
        group.set_item_state_override(state_override, cx);
    });
}

pub(super) struct ToggleGroupSurface {
    group: ControlGroup<ControlGroupItem>,
    setup: Rc<RefCell<Setup>>,
    /// Single · Multiple, Horizontal · Vertical, Text · Icons.
    pickers: [ControlGroup<ControlGroupItem>; 3],
    disabled_item: Switch,
    details: Choice,
}

impl ToggleGroupSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let setup = Rc::new(RefCell::new(Setup {
            details: false,
            icons: false,
            disabled_item: false,
            theme: None,
            pinned: None,
        }));
        let initial = setup.borrow().clone();
        let group = icon_group::new("workshop-sdk-toggle-group")
            .horizontal()
            .item_template(initial.item_template(None))
            .aria_label(msg_alignment())
            .items(initial.items())
            .multiple()
            .independent_toggles(true)
            .selected_ids([SELECTED])
            .spawn(cx);
        // Only content and availability changes replace the group's items.
        let change = {
            let (setup, group) = (setup.clone(), group.clone());
            Rc::new(move |edit: &dyn Fn(&mut Setup), cx: &mut App| {
                edit(&mut setup.borrow_mut());
                let setup = setup.borrow().clone();
                group.update(cx, |group, cx| group.set_items(setup.items(), cx));
                apply(&setup, &group, cx);
            })
        };
        let mode = {
            let group = group.clone();
            group_surface::picker(
                look,
                "workshop-surface-toggle-group-mode",
                &[
                    ("single", crate::language::messages::msg_wss_single),
                    ("multiple", crate::language::messages::msg_wss_multiple),
                ],
                "multiple",
                cx,
                move |id, cx| {
                    let mode = if id == "single" {
                        ControlSelectionMode::SingleAllowNone
                    } else {
                        ControlSelectionMode::Multiple
                    };
                    group.update(cx, |group, cx| group.set_selection_mode(mode, cx));
                },
            )
        };
        let layout = {
            let group = group.clone();
            group_surface::picker(
                look,
                "workshop-surface-toggle-group-layout",
                &[
                    ("horizontal", crate::language::messages::msg_wss_horizontal),
                    ("vertical", crate::language::messages::msg_wss_vertical),
                ],
                "horizontal",
                cx,
                move |id, cx| {
                    let vertical = id == "vertical";
                    let layout = if vertical {
                        ControlGroupLayout::Vertical
                    } else {
                        ControlGroupLayout::Horizontal
                    };
                    group.update(cx, |group, cx| group.set_layout(layout, cx));
                },
            )
        };
        let content = {
            let change = change.clone();
            group_surface::picker(
                look,
                "workshop-surface-toggle-group-content",
                &[
                    ("text", crate::language::messages::msg_wss_text),
                    ("icons", crate::language::messages::msg_wss_icons),
                ],
                "text",
                cx,
                move |id, cx| {
                    let icons = id == "icons";
                    change(&|setup| setup.icons = icons, cx);
                },
            )
        };
        let details = {
            let change = change.clone();
            Choice::new(
                "toggle-group-details",
                crate::language::messages::msg_wss_content(),
                look,
                labels(&["Label", "Label + description"]),
                0,
                cx,
                move |_, index, cx| {
                    change(&|setup| setup.details = index == 1, cx);
                    cx.notify();
                },
            )
        };
        let disabled_item = group_surface::disabled_item_switch(
            look,
            "workshop-surface-toggle-group-disabled-item",
            cx,
            move |on, cx| change(&|setup| setup.disabled_item = on, cx),
        );
        super::group_surface::localize_options(
            &details,
            &[crate::language::messages::msg_wss_label, crate::language::messages::msg_wss_label_description],
            cx,
        );
        Box::new(Self { group, setup, pickers: [mode, layout, content], disabled_item, details })
    }

    /// The live group, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn group(&self) -> ControlGroup<ControlGroupItem> {
        self.group.clone()
    }
}

impl SurfaceControl for ToggleGroupSurface {
    fn title(&self) -> &'static str {
        "Toggle Group"
    }

    /// The item faces are the toggle's.
    fn composed(&self) -> &'static [&'static str] {
        &["toggle"]
    }

    fn view(&self) -> AnyView {
        self.group.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let setup = {
            let mut setup = self.setup.borrow_mut();
            setup.theme = Some(theme);
            setup.pinned = pinned.cloned();
            setup.clone()
        };
        apply(&setup, &self.group, cx);
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.group.update(cx, |group, cx| group.set_enabled(enabled, cx));
    }

    /// The group's own states: disabled, and keyboard focus.
    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled", "focused"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.group, move |side: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            // Item hover, press and selection are logged; only focus is the group's.
            let state = match event {
                ControlGroupEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    /// The whole group in `states`, set up and selected as the live one is.
    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let setup = self.setup.borrow().clone();
        StillGroup {
            id,
            states,
            disabled_item: setup.disabled_item,
            live: &self.group,
            item_template: Some(setup.item_template(Some(theme))),
            template: frame_template(theme, None),
        }
        .draw(window, cx)
    }

    fn options(&self) -> Option<AnyElement> {
        Some(group_surface::options_column(
            &self.pickers,
            "workshop-surface-toggle-group-disabled-item",
            &self.disabled_item,
        ))
    }

    fn design_options(&self) -> Option<AnyElement> {
        (!self.setup.borrow().icons).then(|| self.details.clone().into_any_element())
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

    fn click(cx: &mut gpui::VisualTestContext, id: &'static str) {
        let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is drawn")).center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
    }

    #[test]
    fn descriptions_fit_the_horizontal_group_in_both_languages() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "toggle-group");
        let side = cx.update(|_, cx| page.read(cx).side());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        let details = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ToggleGroupSurface>().unwrap();
            surface.details.clone()
        });
        cx.update(|_, cx| details.select(1, cx));
        for locale in [0, 1] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            let [left, center, right] = ["group-item-left", "group-item-center", "group-item-right"]
                .map(|id| cx.debug_bounds(id).unwrap().size);
            assert_eq!(left.height, center.height, "{locale}: {left:?}, {center:?}");
            assert_eq!(right.height, center.height, "{locale}: {right:?}, {center:?}");
        }
    }

    #[test]
    fn language_changes_mirror_the_row_and_preserve_focus_and_selection() {
        for icons in [false, true] {
            check_group_navigation(icons);
        }
    }

    fn check_group_navigation(icons: bool) {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "toggle-group");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (group, details) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ToggleGroupSurface>().unwrap();
            (surface.group(), surface.details.clone())
        });
        let text_option = "workshop-surface-toggle-group-content-text";
        let icon_option = "workshop-surface-toggle-group-content-icons";
        assert!(cx.debug_bounds(text_option).unwrap().bottom() <= cx.debug_bounds(icon_option).unwrap().top());
        if icons {
            click(cx, icon_option);
            cx.update(|_, cx| assert_eq!(group.read(cx).items()[0].accessible_name(cx).as_deref(), Some("Left")));
        }
        let left = "group-item-left";
        let right = "group-item-right";
        let active = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| group.read(cx).active_id().unwrap().clone());
        let focus = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| group.read(cx).focus_handle(cx).focus(window, cx));
            cx.run_until_parked();
        };
        assert!(cx.debug_bounds(left).unwrap().left() < cx.debug_bounds(right).unwrap().left());
        focus(cx);
        cx.simulate_keystrokes("home right right");
        cx.run_until_parked();
        assert_eq!(active(cx), "right");
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds(left).unwrap().left() > cx.debug_bounds(right).unwrap().left());
        assert!(cx.debug_bounds(text_option).unwrap().bottom() <= cx.debug_bounds(icon_option).unwrap().top());
        cx.update(|window, cx| {
            if icons {
                let item = &group.read(cx).items()[0];
                assert_eq!(item.accessible_name(cx).as_deref(), Some("يسار"));
                assert!(item.resolve_label(cx).title.is_empty());
            }
            assert!(group.read(cx).focus_handle(cx).is_focused(window));
            assert_eq!(group.read(cx).selected_id().unwrap(), SELECTED);
        });
        for (key, expected) in
            [("right", "center"), ("right", "left"), ("left", "center"), ("end", "right"), ("home", "left")]
        {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            assert_eq!(active(cx), expected, "{key}");
        }
        click(cx, "workshop-surface-toggle-group-disabled-item");
        focus(cx);
        cx.simulate_keystrokes("home right");
        cx.run_until_parked();
        assert_eq!(active(cx), "center", "wrap past the disabled item");
        click(cx, "workshop-surface-toggle-group-layout-vertical");
        focus(cx);
        cx.simulate_keystrokes("home down");
        cx.run_until_parked();
        assert_eq!(active(cx), "center");
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        assert_eq!(active(cx), "left");
        if icons {
            cx.simulate_keystrokes("space");
            cx.run_until_parked();
            cx.update(|_, cx| assert!(group.read(cx).selected_ids().iter().any(|id| id == "left")));
            return;
        }
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        let title = cx.debug_bounds(left).unwrap();
        cx.update(|_, cx| details.select(1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds(left).unwrap().size.height > title.size.height);
        assert_eq!(cx.debug_bounds(left).unwrap().right(), cx.debug_bounds(right).unwrap().right());
    }

    #[test]
    fn the_toggle_group_page_shows_the_groups_states_and_options() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "toggle-group");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.debug_bounds("workshop-surface-stylesheets").is_some(), "a tab per composed stylesheet");
        let group =
            cx.update(|_, cx| side.read(cx).control_as::<ToggleGroupSurface>().expect("a toggle group").group());

        // The matrix is the group's states only.
        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        assert_eq!(columns, ["—", ":disabled"]);
        assert_eq!(rows.len(), 2, "unfocused and focused: {rows:?}");

        // Multiple: a second item turns on; item states stay out of the page's.
        cx.update(|window, cx| group.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("end space");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_ids().len(), 2));
        assert!(cx.update(|_, cx| side.read(cx).state_on("focused")));

        // A vertical picker's faces fill its frame, whatever their labels' lengths.
        let [single, multiple] = ["single", "multiple"].map(|id| {
            let selector = format!("workshop-surface-toggle-group-mode-{id}");
            cx.debug_bounds(Box::leak(selector.into_boxed_str())).expect("a mode option")
        });
        assert_eq!((single.left(), single.size.width), (multiple.left(), multiple.size.width));

        // Options: single keeps one on, vertical stacks, icons replace labels, one item can be disabled.
        click(cx, "workshop-surface-toggle-group-mode-single");
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_ids().len(), 1, "single keeps one on"));
        click(cx, "workshop-surface-toggle-group-layout-vertical");
        let top = cx.debug_bounds("group-item-left").unwrap();
        assert!(cx.debug_bounds("group-item-center").unwrap().top() >= top.bottom(), "stacked");
        click(cx, "workshop-surface-toggle-group-content-icons");
        click(cx, "workshop-surface-toggle-group-disabled-item");
        let before = cx.update(|_, cx| group.read(cx).selected_ids().to_vec());
        click(cx, "group-item-right");
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_ids(), before, "a disabled item ignores the click"));

        // Design draws the group's states and leaves the selection alone.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("disabled"), "{pinned:?}");
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_ids(), before));

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-1-1").is_some(), "matrix cells draw the group");
    }
}

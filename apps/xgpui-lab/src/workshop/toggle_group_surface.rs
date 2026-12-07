//! The SDK toggle group on the design surface page (issue #409): the SDK control group with SDK toggle faces
//! (there is no separate SDK toggle group type). The page is about the group: its states are the group's own
//! (`disabled`, keyboard focus), while hover, press and selection belong to the items and are tried live in Test.
//! The frame is `control_group.lss`; the faces are `toggle.lss`, in its own inspector.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, SharedString, Subscription, Window, prelude::*};
use xgpui_luma::controls::button::{ButtonTemplate, StyledButtonTemplate};
use xgpui_luma::controls::control_group::{
    self, ControlGroup, ControlGroupEvent, ControlGroupItem, ControlGroupItemState, ControlGroupItemTemplate,
    ControlGroupLayout, ControlGroupTemplate, ControlSelectionMode, StyledControlGroupTheme,
    ThemedControlGroupTemplate, animated_toggle_button_item_template, resolve_control_group,
};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::controls::toggle::{ToggleData, default_toggle_template};
use xgpui_luma::style::PartRead;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::MetricTokens;

use super::group_surface::{self, StillGroup};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The middle item starts selected.
const SELECTED: &str = "center";

/// How the group is set up (not `.lss` states), and what the page last bound it to.
#[derive(Clone)]
struct Setup {
    icons: bool,
    vertical: bool,
    disabled_item: bool,
    theme: Option<Theme>,
    pinned: Option<StateSet>,
}

impl Setup {
    /// The SDK toggle face from `theme` (the SDK's own until the page binds one), with a label or an icon.
    fn item_template(&self, theme: Option<&Theme>) -> ControlGroupItemTemplate<ControlGroupItem> {
        let face: Arc<dyn ButtonTemplate<ToggleData>> = match theme.cloned() {
            Some(theme) => Arc::new(StyledButtonTemplate::<ToggleData>::live(Arc::new(move || theme.clone()))),
            None => default_toggle_template(),
        };
        let icons = self.icons;
        animated_toggle_button_item_template(face, false, move |item: &ControlGroupItem| {
            group_surface::content(item, icons)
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
}

impl ToggleGroupSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let setup = Rc::new(RefCell::new(Setup {
            icons: false,
            vertical: false,
            disabled_item: false,
            theme: None,
            pinned: None,
        }));
        let initial = setup.borrow().clone();
        let group = control_group::new("workshop-sdk-toggle-group")
            .horizontal()
            .item_template(initial.item_template(None))
            .items(group_surface::items(initial.disabled_item))
            .multiple()
            .independent_toggles(true)
            .selected_ids([SELECTED])
            .spawn(cx);
        // A change to the setup, put on the live group.
        let change = {
            let (setup, group) = (setup.clone(), group.clone());
            Rc::new(move |edit: &dyn Fn(&mut Setup), cx: &mut App| {
                edit(&mut setup.borrow_mut());
                let setup = setup.borrow().clone();
                group.update(cx, |group, cx| group.set_items(group_surface::items(setup.disabled_item), cx));
                apply(&setup, &group, cx);
            })
        };
        let mode = {
            let group = group.clone();
            group_surface::picker(
                look,
                "workshop-surface-toggle-group-mode",
                &[("single", "Single"), ("multiple", "Multiple")],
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
            let (group, change) = (group.clone(), change.clone());
            group_surface::picker(
                look,
                "workshop-surface-toggle-group-layout",
                &[("horizontal", "Horizontal"), ("vertical", "Vertical")],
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
                    change(&|setup| setup.vertical = vertical, cx);
                },
            )
        };
        let content = {
            let change = change.clone();
            group_surface::picker(
                look,
                "workshop-surface-toggle-group-content",
                &[("text", "Text"), ("icons", "Icons")],
                "text",
                cx,
                move |id, cx| {
                    let icons = id == "icons";
                    change(&|setup| setup.icons = icons, cx);
                },
            )
        };
        let disabled_item = group_surface::disabled_item_switch(
            look,
            "workshop-surface-toggle-group-disabled-item",
            cx,
            move |on, cx| change(&|setup| setup.disabled_item = on, cx),
        );
        Box::new(Self { group, setup, pickers: [mode, layout, content], disabled_item })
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
            layout: if setup.vertical {
                ControlGroupLayout::Vertical
            } else {
                ControlGroupLayout::Horizontal
            },
            live: &self.group,
            item_template: setup.item_template(Some(theme)),
            template: frame_template(theme, None),
        }
        .draw(window, cx)
    }

    fn options(&self) -> Option<AnyElement> {
        Some(group_surface::options_row(
            &self.pickers,
            "workshop-surface-toggle-group-disabled-item",
            &self.disabled_item,
        ))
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
    fn the_toggle_group_page_shows_the_groups_states_and_options() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "toggle-group");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.debug_bounds("workshop-surface-stylesheets").is_some(), "a tab per composed stylesheet");
        let group =
            cx.update(|_, cx| side.read(cx).control_as::<ToggleGroupSurface>().expect("a toggle group").group());
        let click = |cx: &mut gpui::VisualTestContext, id: &'static str| {
            let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is drawn")).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
        };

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

//! The SDK toggle group on the design surface page (issue #409): the SDK control group with SDK toggle faces
//! (there is no separate SDK toggle group type). The page is about the group: its states are the group's own
//! (`disabled`, keyboard focus), while hover, press and selection belong to the items and are tried live in Test.
//! The frame is `control_group.lss`; the faces are `toggle.lss`, in its own inspector.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use lucide_svg_static::Icon;
use xgpui_luma::controls::button::{ButtonTemplate, StyledButtonTemplate};
use xgpui_luma::controls::control_group::{
    self, ControlFocusState, ControlGroup, ControlGroupEvent, ControlGroupItem, ControlGroupItemLike,
    ControlGroupItemRenderModel, ControlGroupItemState, ControlGroupItemTemplate, ControlGroupLayout,
    ControlGroupRenderModel, ControlGroupTemplate, ControlGroupTemplateHandlers, ControlSelectionMode,
    StyledControlGroupTheme, ThemedControlGroupTemplate, animated_toggle_button_item_template, resolve_control_group,
};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::controls::toggle::{ToggleData, default_toggle_template};
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::style::PartRead;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::MetricTokens;
use xgpui_luma_look_radix::RadixSize;

use super::state_icons::icon_in_text_color;
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The items, with ascenders and descenders; the middle one starts selected.
const ITEMS: [(&str, &str); 3] = [("left", "Left"), ("center", "Center"), ("right", "Right")];
const SELECTED: &str = "center";
/// The item the "Disabled item" option disables.
const DISABLED_ITEM: &str = "right";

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
    /// The items as the options have them.
    fn items(&self) -> [ControlGroupItem; 3] {
        ITEMS.map(|(id, label)| {
            ControlGroupItem::new(id).label(label).enabled(!(self.disabled_item && id == DISABLED_ITEM))
        })
    }

    /// The SDK toggle face from `theme` (the SDK's own until the page binds one), with a label or an icon.
    fn item_template(&self, theme: Option<&Theme>) -> ControlGroupItemTemplate<ControlGroupItem> {
        let face: Arc<dyn ButtonTemplate<ToggleData>> = match theme.cloned() {
            Some(theme) => Arc::new(StyledButtonTemplate::<ToggleData>::live(Arc::new(move || theme.clone()))),
            None => default_toggle_template(),
        };
        let icons = self.icons;
        animated_toggle_button_item_template(face, false, move |item: &ControlGroupItem| {
            let id = item.id().clone();
            let content = if icons {
                icon_in_text_color(match id.as_ref() {
                    "left" => Icon::TextAlignStart,
                    "center" => Icon::TextAlignCenter,
                    _ => Icon::TextAlignEnd,
                })
            } else {
                div().child(ControlGroupItemLike::label(item).clone()).into_any_element()
            };
            div().debug_selector(move || format!("toggle-group-item-{id}")).child(content).into_any_element()
        })
    }

    /// An item under the group's `states`: the whole group's disabled or focus (the ring is on the active item),
    /// never hover or press, and the selection as it is.
    fn item_state(&self, states: &StateSet, id: &str, selected: bool, active: bool) -> ControlGroupItemState {
        let disabled = states.has("disabled") || (self.disabled_item && id == DISABLED_ITEM);
        let focused = active && !disabled && states.has("focused");
        ControlGroupItemState { disabled, selected, active: focused, focus_visible: focused, ..Default::default() }
    }
}

/// The item the group's focus is on: its active one, else the first that is on, else the first.
fn active_item(
    group: &Entity<xgpui_luma::controls::control_group::ControlGroupControl<ControlGroupItem>>,
    cx: &App,
) -> SharedString {
    let group = group.read(cx);
    group.active_id().or_else(|| group.selected_id()).cloned().unwrap_or_else(|| ITEMS[0].0.into())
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
    let active = active_item(group, cx);
    let drawn_enabled = setup.pinned.as_ref().map(|states| !states.has("disabled"));
    let item_template = setup.item_template(setup.theme.as_ref());
    let state_override = setup.pinned.clone().map(|states| {
        let setup = setup.clone();
        Arc::new(move |id: &SharedString, live: ControlGroupItemState| {
            setup.item_state(&states, id, live.selected, *id == active)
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

/// Callbacks for a group drawn with no live control behind it (a matrix cell).
fn still_handlers(count: usize) -> ControlGroupTemplateHandlers {
    ControlGroupTemplateHandlers {
        item_bounds: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_hovers: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_mouse_downs: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_mouse_ups: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_mouse_up_outs: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_clicks: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
    }
}

pub(super) struct ToggleGroupSurface {
    group: ControlGroup<ControlGroupItem>,
    setup: Rc<RefCell<Setup>>,
    /// Single · Multiple, Horizontal · Vertical, Text · Icons.
    pickers: [ControlGroup<ControlGroupItem>; 3],
    disabled_item: Switch,
}

/// An option: a small one-of toggle group of `choices` (id, label), starting at `selected`, calling `pick`.
fn picker(
    look: &Look,
    id: &'static str,
    choices: &[(&'static str, &'static str)],
    selected: &'static str,
    cx: &mut Context<ControlSide>,
    pick: impl Fn(&str, &mut App) + 'static,
) -> ControlGroup<ControlGroupItem> {
    let picker = crate::lab_controls::toggle_group(look, id, RadixSize::One)
        .horizontal()
        .single_required()
        .items(choices.iter().map(|(id, label)| ControlGroupItem::new(*id).label(*label)))
        .selected_ids([selected])
        .spawn(cx);
    cx.subscribe(&picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
        if let ControlGroupEvent::Change { changed_id, .. } = event {
            pick(changed_id, cx);
            // The matrix draws from the setup too.
            cx.notify();
        }
    })
    .detach();
    picker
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
            .items(initial.items())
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
                group.update(cx, |group, cx| group.set_items(setup.items(), cx));
                apply(&setup, &group, cx);
            })
        };
        let mode = {
            let group = group.clone();
            picker(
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
            picker(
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
            picker(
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
        let disabled_item = xgpui_luma_look_radix::Switch::new("workshop-surface-toggle-group-disabled-item")
            .look(look.as_ref())
            .size(xgpui_luma_look_radix::SwitchSize::One)
            .label("Disabled item")
            .checked(false)
            .on_value_changed(cx, move |_: &mut ControlSide, on, cx| {
                change(&|setup| setup.disabled_item = on, cx);
                cx.notify();
            })
            .spawn(cx);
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
        let item_template = setup.item_template(Some(theme));
        let selected = self.group.read(cx).selected_ids().to_vec();
        let active = active_item(&self.group, cx);
        let layout = if setup.vertical {
            ControlGroupLayout::Vertical
        } else {
            ControlGroupLayout::Horizontal
        };
        let stylesheet = Default::default();
        let records = setup.items();
        let enabled = !states.has("disabled");
        let focused = enabled && states.has("focused");
        let items = records
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let item_id = item.id();
                let state = setup.item_state(states, item_id, selected.contains(item_id), *item_id == active);
                ControlGroupItemRenderModel {
                    group_id: &id,
                    stylesheet: &stylesheet,
                    layout,
                    item,
                    index,
                    sibling_count: records.len(),
                    selected: state.selected,
                    selection_progress: if state.selected { 1. } else { 0. },
                    active: state.active,
                    enabled: !state.disabled,
                    state,
                    selection_mode: ControlSelectionMode::Multiple,
                    foreground: None,
                }
            })
            .collect();
        let model = ControlGroupRenderModel {
            id: &id,
            stylesheet: &stylesheet,
            items,
            selected_ids: &selected,
            active_id: Some(&active),
            selection_mode: ControlSelectionMode::Multiple,
            state_mode: control_group::ControlGroupStateMode::Unmanaged,
            enabled,
            layout,
            scroll_handle: None,
            focus: ControlFocusState { focused, focus_visible: focused },
            focus_strategy: control_group::ControlGroupFocusStrategy::ActiveDescendant,
            item_template: Some(&item_template),
            item_element_template: None,
        };
        frame_template(theme, None)(&model, still_handlers(records.len()), window, cx).into_any_element()
    }

    fn options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .children(self.pickers.clone())
                .child(
                    div()
                        .debug_selector(|| "workshop-surface-toggle-group-disabled-item".into())
                        .child(self.disabled_item.clone()),
                )
                .into_any_element(),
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
        let top = cx.debug_bounds("toggle-group-item-left").unwrap();
        assert!(cx.debug_bounds("toggle-group-item-center").unwrap().top() >= top.bottom(), "stacked");
        click(cx, "workshop-surface-toggle-group-content-icons");
        click(cx, "workshop-surface-toggle-group-disabled-item");
        let before = cx.update(|_, cx| group.read(cx).selected_ids().to_vec());
        click(cx, "toggle-group-item-right");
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

//! The SDK segmented control on the design surface page (issue #409): an SDK radio group drawn by
//! `segmented_template` from `segmented.lss`. Like the other group pages it shows the group's states (`disabled`,
//! keyboard focus); the file's `:hover`, `:pressed` and `:selected` rules belong to single segments and are tried
//! live in Test. The template draws a row only, so there is no vertical option.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, SharedString, Subscription, Window};
use xgpui_luma::controls::control_group::{
    ControlGroup, ControlGroupItem, ControlGroupItemRenderModel, ControlGroupItemState, ControlGroupItemTemplate,
    ControlGroupLayout, ControlGroupTemplate, make_control_group_item_template,
};
use xgpui_luma::controls::radio_group::{self, RadioGroup, RadioGroupEvent};
use xgpui_luma::controls::segmented::{StyledSegmented, segmented_template};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::group_surface::{self, StillGroup};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

const SELECTED: &str = "center";

/// How the group is set up (not `.lss` states), and what the page last bound it to.
#[derive(Clone, Default)]
struct Setup {
    icons: bool,
    disabled_item: bool,
    theme: Option<Theme>,
    pinned: Option<StateSet>,
}

impl Setup {
    /// A segment's content; the template draws the segment around it.
    fn item_template(&self) -> ControlGroupItemTemplate<ControlGroupItem> {
        let icons = self.icons;
        make_control_group_item_template(move |item: &ControlGroupItemRenderModel<'_, ControlGroupItem>, _, _| {
            group_surface::content(item.item, icons)
        })
    }
}

/// The segmented template from `theme`'s `segmented.lss`.
fn track_template(theme: &Theme) -> ControlGroupTemplate<ControlGroupItem> {
    segmented_template(StyledSegmented::new(StyleBinding::new("segmented", ThemeSource::Fixed(theme.clone()))))
}

/// Put the setup on the live group.
fn apply(setup: &Setup, group: &ControlGroup<ControlGroupItem>, cx: &mut App) {
    let active = group_surface::active_item(group, cx);
    let state_override = setup.pinned.clone().map(|states| {
        let disabled_item = setup.disabled_item;
        Arc::new(move |id: &SharedString, live: ControlGroupItemState| {
            group_surface::item_state(&states, id, disabled_item, live.selected, *id == active)
        }) as _
    });
    group.update(cx, |group, cx| {
        if let Some(theme) = &setup.theme {
            group.set_template(track_template(theme), cx);
        }
        group.set_item_template(Some(setup.item_template()), cx);
        group.set_item_state_override(state_override, cx);
    });
}

pub(super) struct SegmentedSurface {
    group: RadioGroup<ControlGroupItem>,
    setup: Rc<RefCell<Setup>>,
    /// Text · Icons.
    pickers: [ControlGroup<ControlGroupItem>; 1],
    disabled_item: Switch,
}

impl SegmentedSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let setup = Rc::new(RefCell::new(Setup::default()));
        let group = radio_group::horizontal("workshop-sdk-segmented")
            .single_required()
            .items(group_surface::items(false))
            .selected(SELECTED)
            .template(segmented_template(StyledSegmented::sdk()))
            .item_template(setup.borrow().item_template())
            .spawn(cx);
        let inner = group.read(cx).inner_group();
        // A change to the setup, put on the live group.
        let change = {
            let (setup, inner) = (setup.clone(), inner);
            Rc::new(move |edit: &dyn Fn(&mut Setup), cx: &mut App| {
                edit(&mut setup.borrow_mut());
                let setup = setup.borrow().clone();
                inner.update(cx, |group, cx| group.set_items(group_surface::items(setup.disabled_item), cx));
                apply(&setup, &inner, cx);
            })
        };
        let content = {
            let change = change.clone();
            group_surface::picker(
                look,
                "workshop-surface-segmented-content",
                &[("text", "Text"), ("icons", "Icons")],
                "text",
                cx,
                move |id, cx| {
                    let icons = id == "icons";
                    change(&|setup| setup.icons = icons, cx);
                },
            )
        };
        let disabled_item =
            group_surface::disabled_item_switch(look, "workshop-surface-segmented-disabled-item", cx, move |on, cx| {
                change(&|setup| setup.disabled_item = on, cx)
            });
        Box::new(Self { group, setup, pickers: [content], disabled_item })
    }

    /// The live group, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn group(&self) -> RadioGroup<ControlGroupItem> {
        self.group.clone()
    }
}

impl SurfaceControl for SegmentedSurface {
    fn title(&self) -> &'static str {
        "Segmented"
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
        let inner = self.group.read(cx).inner_group();
        apply(&setup, &inner, cx);
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.group.update(cx, |group, cx| group.set_enabled(enabled, cx));
    }

    /// The group's own states: disabled, and keyboard focus.
    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled", "focused"]
    }

    fn item_states(&self) -> &'static [&'static str] {
        &["hover", "pressed", "selected"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.group, move |side: &mut ControlSide, _, event: &RadioGroupEvent, cx| {
            // Item hover, press and selection are logged; only focus is the group's.
            let state = match event {
                RadioGroupEvent::FocusChanged { focused } => Some(("focused", *focused)),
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
        let live = self.group.read(cx).inner_group();
        StillGroup {
            id,
            states,
            disabled_item: setup.disabled_item,
            layout: ControlGroupLayout::Horizontal,
            live: &live,
            item_template: setup.item_template(),
            template: track_template(theme),
        }
        .draw(window, cx)
    }

    fn options(&self) -> Option<AnyElement> {
        Some(group_surface::options_row(
            &self.pickers,
            "workshop-surface-segmented-disabled-item",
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
    fn the_segmented_page_shows_the_groups_states_and_options() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "segmented");
        let side = cx.update(|_, cx| page.read(cx).side());
        let group = cx.update(|_, cx| side.read(cx).control_as::<SegmentedSurface>().expect("segmented").group());
        let click = |cx: &mut gpui::VisualTestContext, id: &'static str| {
            let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is drawn")).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
        };

        // The matrix is the group's states only, though the file also styles single segments.
        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        assert_eq!(columns, ["—", ":disabled"]);
        assert_eq!(rows.len(), 2, "unfocused and focused: {rows:?}");

        click(cx, "group-item-left");
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("left")));
        cx.update(|window, cx| group.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| side.read(cx).state_on("focused")));

        click(cx, "workshop-surface-segmented-content-icons");
        click(cx, "workshop-surface-segmented-disabled-item");
        click(cx, "group-item-right");
        cx.update(|_, cx| {
            assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("left"), "a disabled item ignores the click");
        });

        // Design draws the group's states and leaves the selection alone.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("disabled"), "{pinned:?}");
        cx.update(|_, cx| assert_eq!(group.read(cx).selected_id(cx).as_deref(), Some("left")));

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-1-1").is_some(), "matrix cells draw the group");
    }
}

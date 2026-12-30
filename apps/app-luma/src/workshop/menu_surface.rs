//! SDK menus on the design surface page (issue #383). Floating Menu draws the menu panel every SDK menu
//! draws, open and inline, from `floating_menu.lss`. Context Menu (`context_menu.lss`) is the area a context
//! menu opens from, and Popup Menu (`popup_menu.lss`, which extends `button`) is its trigger; both take a
//! theme, so Design pins their picked states, and the menus they open keep the SDK's floating-menu look.
//! Each State matrix cell is a panel, target or trigger in that cell's states.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::context_menu::{
    ContextMenu, ContextMenuBuilder, ContextMenuEvent, ContextMenuTheme, StyledContextMenuTheme,
    ThemedContextMenuTemplate,
};
use xgpui_luma::controls::floating_menu::{
    FloatingMenuActivateResult, FloatingMenuHoverHandler, FloatingMenuRenderModel, FloatingMenuState,
    FloatingMenuStepDirection, FloatingMenuTemplateHandlers, MenuInteraction, ThemedFloatingMenuTemplate,
    default_floating_menu_template, floating_menu_source,
};
use xgpui_luma::focus::EscapeFocus;
use xgpui_luma::infra::icon::DisclosureIcons;
use xgpui_luma::infra::label::ReadingDirection;
use xgpui_luma::key_handling::{
    ActivateControl, CloseSubmenu, ControlKeyProfile, OpenSubmenu, SelectFirstItem, SelectLastItem, SelectNextItem,
    SelectPreviousItem,
};
use xgpui_luma::infra::menu_item::MenuItem;
use xgpui_luma::infra::state::MenuPath;
use xgpui_luma::motion::overlay_presence::OverlayPresence;
use xgpui_luma::controls::popup_menu::{PopupMenu, PopupMenuBuilder, PopupMenuEvent, ThemedPopupMenuTemplate};
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::theme::MetricTokens;

use super::choice_labels::{messages, POSITIONS};
use super::selection_surface::popup_menu_theme;
use crate::lab_controls::{Choice, labels};
use xgpui_luma::prelude::Label;
use xgpui_luma::style::lss::ControlId;
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// Matrix cells, made with the theme last bound and cleared when the page binds again.
#[derive(Default)]
struct Cells(RefCell<HashMap<SharedString, AnyView>>);

impl Cells {
    fn get(&self, id: &SharedString, make: impl FnOnce() -> AnyView) -> AnyView {
        self.0.borrow_mut().entry(id.clone()).or_insert_with(make).clone()
    }

    fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

// --- Floating Menu -----------------------------------------------------------------------------------------
//
// The menu panel every SDK menu draws (context menus, popup menus, selector popups) from `floating_menu.lss`,
// drawn open, inline on the stage. Rows hover live in Test mode; Design pins `:hover` on the first row or `:disabled` on every row.

enum MenuPanelEvent {
    Hover { item: SharedString, hovered: bool },
    Select { item_id: SharedString, label: SharedString },
}

fn panel_model<'a>(
    id: &'a SharedString,
    theme: &Theme,
    items: &'a mut [MenuItem],
    icons: &'a DisclosureIcons,
    cx: &App,
) -> FloatingMenuRenderModel<'a> {
    MenuItem::resolve_labels(items, cx);
    FloatingMenuRenderModel {
        id,
        items,
        open_submenu: None,
        active_path: None,
        highlight: None,
        submenu_presence: OverlayPresence::new(true, false),
        style: StyleBinding::new("floating_menu", ThemeSource::Fixed(theme.clone()))
            .reading_direction(ReadingDirection::of(cx)),
        disclosure_icons: icons,
        submenu_transition: None,
    }
}

/// Design and the matrix show only the picked row states, without live input.
fn preview_panel(
    id: &SharedString,
    theme: &Theme,
    mut items: Vec<MenuItem>,
    states: Option<&StateSet>,
    cx: &App,
) -> AnyElement {
    if states.is_some_and(|states| states.has("disabled")) {
        items = items.into_iter().map(|item| item.enabled(false)).collect();
    }
    let icons = DisclosureIcons::default();
    let mut model = panel_model(id, theme, &mut items, &icons, cx);
    model.active_path = states.is_some_and(|states| states.has("hover")).then_some(MenuPath::Root(0));
    let handlers = FloatingMenuTemplateHandlers {
        item_hovers: Vec::new(),
        submenu_hovers: Vec::new(),
        controlled_hover: true,
        item_clicks: Vec::new(),
    };
    default_floating_menu_template().render(&model, handlers).into_any_element()
}

struct MenuPanel {
    id: SharedString,
    theme: Option<Theme>,
    pinned: Option<StateSet>,
    enabled: bool,
    items: Vec<MenuItem>,
    state: FloatingMenuState,
    root_scroll: gpui::ScrollHandle,
    submenu_scroll: gpui::ScrollHandle,
    reveal_active: bool,
    focus: gpui::FocusHandle,
    blur: Option<Subscription>,
}

impl gpui::EventEmitter<MenuPanelEvent> for MenuPanel {}

impl MenuPanel {
    fn interactive(&self) -> bool {
        self.enabled && self.pinned.is_none()
    }

    fn reveal(&mut self, cx: &mut Context<Self>) {
        self.reveal_active = true;
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        if self.state.active_path().is_some() {
            self.state.clear();
            cx.notify();
        }
    }

    fn select(&mut self, item_id: SharedString, label: SharedString, cx: &mut Context<Self>) {
        self.clear(cx);
        cx.emit(MenuPanelEvent::Select { item_id, label });
    }

    fn hover_handler(path: MenuPath, item: &MenuItem, cx: &Context<Self>) -> FloatingMenuHoverHandler {
        let item = item.id().clone();
        Box::new(cx.listener(move |panel, hovered: &bool, _, cx| {
            if !panel.interactive() {
                return;
            }
            let row = match path {
                MenuPath::Root(index) => panel.items.get(index),
                MenuPath::Submenu { parent, child } if panel.state.open_submenu() == Some(parent) => {
                    panel.items.get(parent).and_then(|branch| branch.submenu_items().get(child))
                }
                _ => None,
            };
            if !row.is_some_and(|row| row.id() == &item && row.is_enabled()) {
                return;
            }
            cx.emit(MenuPanelEvent::Hover { item: item.clone(), hovered: *hovered });
            if *hovered {
                let previous = panel.state.open_submenu();
                let changed = match path {
                    MenuPath::Root(index) => panel.state.hover_root_item(&panel.items, index),
                    MenuPath::Submenu { parent, child } => panel.state.hover_submenu_item(&panel.items, parent, child),
                };
                if changed {
                    if previous != panel.state.open_submenu() {
                        panel.submenu_scroll.set_offset(Default::default());
                    }
                    cx.notify();
                }
            } else if panel.state.active_path() == Some(path) && panel.state.open_submenu().is_none() {
                panel.clear(cx);
            }
        }))
    }

    fn handlers(&self, cx: &Context<Self>) -> FloatingMenuTemplateHandlers {
        let item_hovers = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| Self::hover_handler(MenuPath::Root(index), item, cx))
            .collect();
        let submenu_hovers = self
            .items
            .iter()
            .enumerate()
            .map(|(parent, item)| {
                item.submenu_items()
                    .iter()
                    .enumerate()
                    .map(|(child, item)| Self::hover_handler(MenuPath::Submenu { parent, child }, item, cx))
                    .collect()
            })
            .collect();
        let item_clicks = self
            .state
            .item_click_targets(&self.items)
            .map(|(parent, id)| {
                Box::new(cx.listener(move |panel, _: &gpui::ClickEvent, _, cx| {
                    if panel.interactive()
                        && let Some(item) = panel.state.leaf_by_id(&panel.items, parent.as_ref(), &id)
                    {
                        panel.select(item.id().clone(), item.label_text().clone(), cx);
                    }
                })) as _
            })
            .collect();
        FloatingMenuTemplateHandlers { item_hovers, submenu_hovers, controlled_hover: true, item_clicks }
    }

    fn close_submenu(&mut self, cx: &mut Context<Self>) {
        if self.state.close_active_submenu() {
            self.reveal(cx);
        } else {
            cx.propagate();
        }
    }

    fn live_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let theme = self.theme.as_ref()?;
        self.blur.get_or_insert_with(|| cx.on_blur(&self.focus, window, |panel, _, cx| panel.clear(cx)));
        let max_height = px(280. * theme.length_scale());
        let owner = cx.weak_entity();
        let interaction = MenuInteraction::new(
            messages::msg_save_page_menu(),
            &self.root_scroll,
            &self.submenu_scroll,
            move |id, expand, window, cx| {
                let _ = owner.update(cx, |panel, cx| {
                    if panel.interactive() && panel.state.set_submenu_expanded(&panel.items, id, expand) {
                        panel.focus.focus(window, cx);
                        panel.reveal(cx);
                    }
                });
            },
            cx,
        )
        .reveal_active(std::mem::take(&mut self.reveal_active));
        let handlers = self.handlers(cx);
        let icons = DisclosureIcons::default();
        let mut model = panel_model(&self.id, theme, &mut self.items, &icons, cx);
        model.open_submenu = self.state.open_submenu();
        model.active_path = self.state.active_path();
        let outside = cx.listener(|panel, _, _, cx| panel.clear(cx));
        let panel = ThemedFloatingMenuTemplate::new()
            .render_interactive_panes(
                &model,
                handlers,
                Some(Box::new(outside)),
                Some(&interaction),
                window.viewport_size().height,
            )
            .max_h(max_height)
            .overflow_y_scroll()
            .track_focus(&self.focus)
            .key_context(ControlKeyProfile::Menu.menu_context(cx))
            .on_action(cx.listener(|panel, _: &SelectPreviousItem, _, cx| {
                panel.state.step(&panel.items, FloatingMenuStepDirection::Previous);
                panel.reveal(cx);
            }))
            .on_action(cx.listener(|panel, _: &SelectNextItem, _, cx| {
                panel.state.step(&panel.items, FloatingMenuStepDirection::Next);
                panel.reveal(cx);
            }))
            .on_action(cx.listener(|panel, _: &SelectFirstItem, _, cx| {
                panel.state.move_to_boundary(&panel.items, true);
                panel.reveal(cx);
            }))
            .on_action(cx.listener(|panel, _: &SelectLastItem, _, cx| {
                panel.state.move_to_boundary(&panel.items, false);
                panel.reveal(cx);
            }))
            .on_action(cx.listener(|panel, _: &OpenSubmenu, _, cx| {
                panel.state.open_active_submenu(&panel.items);
                panel.reveal(cx);
            }))
            .on_action(cx.listener(|panel, _: &CloseSubmenu, _, cx| panel.close_submenu(cx)))
            .on_action(cx.listener(|panel, _: &EscapeFocus, _, cx| panel.close_submenu(cx)))
            .on_action(cx.listener(|panel, _: &ActivateControl, _, cx| match panel.state.activate(&panel.items) {
                FloatingMenuActivateResult::Select { item_id, label } => panel.select(item_id, label, cx),
                FloatingMenuActivateResult::OpenedSubmenu => panel.reveal(cx),
                FloatingMenuActivateResult::None => {}
            }));
        Some(panel)
    }
}

impl Render for MenuPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.interactive() {
            if let Some(panel) = self.live_panel(window, cx) {
                return panel.into_any_element();
            }
        } else if let Some(theme) = &self.theme {
            return preview_panel(&self.id, theme, self.items.clone(), self.pinned.as_ref(), cx);
        }
        div().into_any_element()
    }
}

pub(super) struct FloatingMenuSurface {
    panel: Entity<MenuPanel>,
    options: MenuOptions,
}

impl FloatingMenuSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let panel = cx.new(|cx| MenuPanel {
            id: "workshop-sdk-floating-menu".into(),
            theme: None,
            pinned: None,
            enabled: true,
            items: menu_items(true).into(),
            state: FloatingMenuState::default(),
            root_scroll: gpui::ScrollHandle::new(),
            submenu_scroll: gpui::ScrollHandle::new(),
            reveal_active: false,
            focus: cx.focus_handle().tab_stop(true),
            blur: None,
        });
        let target = panel.clone();
        let options = MenuOptions::new("floating-menu", look, cx, move |items, cx| {
            target.update(cx, |panel, cx| {
                panel.items = items.into();
                panel.state.clear();
                cx.notify();
            });
        });
        Box::new(Self { panel, options })
    }
}

impl SurfaceControl for FloatingMenuSurface {
    fn title(&self) -> &'static str {
        "Floating Menu"
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(None)
    }

    fn view(&self) -> AnyView {
        self.panel.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.panel.update(cx, |panel, cx| {
            panel.theme = Some(theme);
            panel.pinned = pinned.cloned();
            cx.notify();
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.panel.update(cx, |panel, cx| {
            panel.enabled = enabled;
            panel.state.clear();
            cx.notify();
        });
    }

    fn template_states(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.panel, move |side: &mut ControlSide, _, event: &MenuPanelEvent, cx| {
            let (line, state) = match event {
                MenuPanelEvent::Hover { item, hovered } => {
                    (format!("Hover {{ item: {item}, hovered: {hovered} }}"), Some(("hover", *hovered)))
                }
                MenuPanelEvent::Select { item_id, label } => {
                    (format!("Select {{ item_id: {item_id}, label: {label} }}"), None)
                }
            };
            on_event(side, SurfaceEvent { line, state }, cx);
        })
    }

    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        preview_panel(&id, theme, menu_items(self.options.descriptions(cx)).into(), Some(states), cx)
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub(super) fn menu_items(descriptions: bool) -> [MenuItem; 5] {
    use lucide_svg_static::Icon;
    let label = |title, details| {
        let label = Label::new(title);
        if descriptions {
            label.description(details)
        } else {
            label
        }
    };
    [
        MenuItem::new("duplicate")
            .icon(Icon::Copy)
            .label(label(messages::msg_duplicate_page(), messages::msg_duplicate_page_description())),
        MenuItem::new("export")
            .icon(Icon::Download)
            .label(label(messages::msg_export(), messages::msg_export_description()))
            .submenu([
                MenuItem::new("pdf")
                    .icon(Icon::FileText)
                    .label(label(messages::msg_export_pdf(), messages::msg_export_pdf_description())),
                MenuItem::new("png")
                    .icon(Icon::Image)
                    .label(label(messages::msg_export_png(), messages::msg_export_png_description())),
            ]),
        MenuItem::separator("separator"),
        MenuItem::new("legacy").label(messages::msg_legacy_layout()).enabled(false),
        MenuItem::new("copy")
            .icon(Icon::Paintbrush)
            .label(label(messages::msg_copy_styling(), messages::msg_copy_styling_description())),
    ]
}

pub(super) struct MenuOptions {
    content: Choice,
    icon: Choice,
    arrow: Choice,
}

impl MenuOptions {
    pub(super) fn new(
        id: &str,
        look: &Look,
        cx: &mut Context<ControlSide>,
        set_items: impl Fn([MenuItem; 5], &mut Context<ControlSide>) + 'static,
    ) -> Self {
        let content = Choice::new(
            format!("{id}-content"),
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["Label only", "Label + description"]),
            1,
            cx,
            move |side, index, cx| {
                set_items(menu_items(index == 1), cx);
                side.bind_control(cx);
                cx.notify();
            },
        );
        let icon = Choice::new(
            format!("{id}-icon"),
            crate::language::messages::msg_wss_item_icon_position(),
            look,
            labels(&POSITIONS),
            1,
            cx,
            |side, index, cx| {
                side.set_control_root_property(
                    ControlId::new("floating_menu"),
                    "item_icon_position",
                    POSITIONS[index],
                    cx,
                );
            },
        );
        let arrow = super::group_surface::position_choice(
            format!("{id}-arrow"),
            crate::language::messages::msg_wss_submenu_arrow(),
            look,
            cx,
            |side, value, cx| {
                side.set_control_root_property(ControlId::new("floating_menu"), "submenu_arrow_position", value, cx);
            },
        );
        super::group_surface::localize_options(
            &content,
            &[crate::language::messages::msg_wss_label_only, crate::language::messages::msg_wss_label_description],
            cx,
        );
        Self { content, icon, arrow }
    }

    pub(super) fn descriptions(&self, cx: &App) -> bool {
        self.content.selector.read(cx).selected_id().is_some_and(|id| id.as_ref() == "1")
    }

    pub(super) fn design_options(&self, chevron: Option<Choice>) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .flex_col()
                .gap_2()
                .child(div().flex().flex_wrap().items_center().gap_3().child(self.content.clone()).children(chevron))
                .child(
                    div().flex().flex_wrap().items_center().gap_3().child(self.icon.clone()).child(self.arrow.clone()),
                )
                .into_any_element(),
        )
    }
}

// --- Context Menu ------------------------------------------------------------------------------------------

struct PinnedContextMenuTheme {
    base: StyledContextMenuTheme,
    pinned: Option<StateSet>,
}

impl ContextMenuTheme for PinnedContextMenuTheme {
    /// The base style with the pinned states set in its key (#433), so Design mode draws them however the
    /// pointer moves.
    fn style(&self) -> StyleBinding {
        let base = self.base.style();
        let Some(pinned) = &self.pinned else {
            return base;
        };
        ["hover", "pressed", "focused", "disabled", "invalid"]
            .into_iter()
            .fold(base, |binding, name| binding.state(name, pinned.has(name)))
    }

    fn menu(&self) -> StyleBinding {
        self.base.menu()
    }

    fn metrics(&self) -> MetricTokens {
        self.base.metrics()
    }
}

fn context_template(theme: Theme, pinned: Option<StateSet>) -> Arc<ThemedContextMenuTemplate> {
    let menu = floating_menu_source(ThemeSource::Fixed(theme.clone()));
    let base = StyledContextMenuTheme::new(ThemeSource::Fixed(theme), menu);
    Arc::new(ThemedContextMenuTemplate::new(Arc::new(PinnedContextMenuTheme { base, pinned })))
}

fn context_menu(id: impl Into<SharedString>, descriptions: bool) -> ContextMenuBuilder {
    ContextMenuBuilder::new(id).label(messages::msg_context_target()).items(menu_items(descriptions))
}

pub(super) struct ContextMenuSurface {
    menu: Entity<ContextMenu>,
    cells: Cells,
    options: MenuOptions,
}

impl ContextMenuSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let menu = context_menu("workshop-sdk-context-menu", true).spawn(cx);
        let target = menu.clone();
        let options = MenuOptions::new("context-menu", look, cx, move |items, cx| {
            target.update(cx, |menu, cx| menu.set_items(items, cx));
        });
        Box::new(Self { menu, cells: Cells::default(), options })
    }

    /// The SDK context menu, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn menu(&self) -> Entity<ContextMenu> {
        self.menu.clone()
    }
}

impl SurfaceControl for ContextMenuSurface {
    fn title(&self) -> &'static str {
        "Context Menu"
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(None)
    }

    fn view(&self) -> AnyView {
        self.menu.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let template = context_template(theme, pinned.cloned());
        self.menu.update(cx, |menu, cx| menu.set_template(template, cx));
        self.cells.clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.menu.update(cx, |menu, cx| menu.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["focused"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.menu, move |side: &mut ControlSide, _, event: &ContextMenuEvent, cx| {
            let state = match event {
                ContextMenuEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                ContextMenuEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            context_menu(id.clone(), self.options.descriptions(cx))
                .template(context_template(theme.clone(), Some(states.clone())))
                .spawn(cx)
                .into()
        });
        div().w(px(240.)).child(cell).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// --- Popup Menu --------------------------------------------------------------------------------------------

pub(super) fn popup_template(theme: Theme, pinned: Option<StateSet>) -> Arc<ThemedPopupMenuTemplate> {
    Arc::new(ThemedPopupMenuTemplate::new(popup_menu_theme(theme, pinned)))
}

fn popup_menu(id: impl Into<SharedString>, descriptions: bool) -> PopupMenuBuilder {
    PopupMenuBuilder::new(id).label(messages::msg_display_options()).items(menu_items(descriptions))
}

pub(super) struct PopupMenuSurface {
    menu: Entity<PopupMenu>,
    cells: Cells,
    options: MenuOptions,
    chevron: Choice,
}

impl PopupMenuSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let menu = popup_menu("workshop-sdk-popup-menu", true).spawn(cx);
        let target = menu.clone();
        let options = MenuOptions::new("popup-menu", look, cx, move |items, cx| {
            target.update(cx, |menu, cx| menu.set_items(items, cx));
        });
        let chevron = super::group_surface::position_choice(
            "popup-menu-chevron",
            crate::language::messages::msg_wss_chevron_position(),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("chevron_position", value, cx);
            },
        );
        Box::new(Self { menu, cells: Cells::default(), options, chevron })
    }

    /// The SDK popup menu, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn menu(&self) -> Entity<PopupMenu> {
        self.menu.clone()
    }
}

impl SurfaceControl for PopupMenuSurface {
    fn title(&self) -> &'static str {
        "Popup Menu"
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(Some(self.chevron.clone()))
    }

    fn view(&self) -> AnyView {
        self.menu.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let template = popup_template(theme, pinned.cloned());
        self.menu.update(cx, |menu, cx| menu.set_template(template, cx));
        self.cells.clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.menu.update(cx, |menu, cx| menu.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["focused"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.menu, move |side: &mut ControlSide, _, event: &PopupMenuEvent, cx| {
            let state = match event {
                PopupMenuEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                PopupMenuEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            popup_menu(id.clone(), self.options.descriptions(cx))
                .template(popup_template(theme.clone(), Some(states.clone())))
                .spawn(cx)
                .into()
        });
        div().child(cell).into_any_element()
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
    fn the_menu_pages_open_select_a_submenu_item_and_pin_their_states() {
        for (id, open_keys) in [("context-menu", "shift-f10"), ("popup-menu", "space")] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            cx.update(|window, cx| {
                let side = side.read(cx);
                let focus = if let Some(surface) = side.control_as::<ContextMenuSurface>() {
                    surface.menu().read(cx).focus_handle(cx)
                } else {
                    side.control_as::<PopupMenuSurface>().expect("a menu").menu().read(cx).focus_handle(cx)
                };
                focus.focus(window, cx);
            });
            cx.run_until_parked();
            cx.simulate_keystrokes(open_keys);
            cx.run_until_parked();
            cx.simulate_keystrokes("home down right enter");
            cx.run_until_parked();
            let text = cx.update(|_, cx| side.read(cx).events_text(cx));
            assert!(text.contains("pdf"), "{id} selects from the submenu: {text}");

            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            side.update(cx, |side, cx| side.choose_interaction("hover", cx));
            cx.run_until_parked();
            let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
            assert!(pinned.has("hover"), "{id}: {pinned:?}");

            side.update(cx, |side, cx| side.show_matrix(cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "{id}'s matrix draws");
        }
    }

    #[test]
    fn context_menu_follows_the_pointer_or_target_as_the_language_changes() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "context-menu");
        let side = cx.update(|_, cx| page.read(cx).side());
        let menu = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ContextMenuSurface>().unwrap();
            surface.menu()
        });
        for (key, start_rtl) in [(None, false), (Some("shift-f10"), false), (Some("menu"), true), (None, true)] {
            cx.update(|_, cx| crate::language::set_language(usize::from(start_rtl), cx));
            cx.run_until_parked();
            let pointer = cx.debug_bounds("workshop-sdk-context-menu-target").unwrap().center();
            if let Some(key) = key {
                cx.update(|window, cx| menu.read(cx).focus_handle(cx).focus(window, cx));
                cx.run_until_parked();
                cx.simulate_keystrokes(key);
            } else {
                cx.simulate_mouse_down(pointer, gpui::MouseButton::Right, Default::default());
                cx.simulate_mouse_up(pointer, gpui::MouseButton::Right, Default::default());
            }
            cx.run_until_parked();
            for rtl in [start_rtl, !start_rtl] {
                if rtl != start_rtl {
                    cx.update(|_, cx| crate::language::set_language(usize::from(rtl), cx));
                    cx.run_until_parked();
                    cx.update(|window, cx| window.simulate_next_frame(cx));
                    cx.run_until_parked();
                }
                let target = cx.debug_bounds("workshop-sdk-context-menu-target").unwrap();
                let panel = cx.debug_bounds("workshop-sdk-context-menu-panel").expect("context menu opens");
                let start = |bounds: gpui::Bounds<gpui::Pixels>| if rtl { bounds.right() } else { bounds.left() };
                let title = cx.debug_bounds("workshop-sdk-context-menu-label").unwrap();
                assert!((start(title) - start(target)).abs() < px(20.), "{title:?} {target:?}");
                let anchor = if key.is_some() {
                    gpui::point(start(target), target.bottom())
                } else {
                    pointer
                };
                assert!((start(panel) - anchor.x).abs() < px(2.), "key={key:?} rtl={rtl} {panel:?} {anchor:?}");
                assert!((panel.top() - anchor.y).abs() < px(2.), "key={key:?} rtl={rtl} {panel:?} {anchor:?}");
                assert!(cx.debug_bounds("export-description-0").is_some());
            }
            let (open, title) = if start_rtl {
                ("right", "PDF")
            } else {
                ("left", "مستند PDF")
            };
            cx.simulate_keystrokes("home down");
            cx.simulate_keystrokes(open);
            cx.run_until_parked();
            assert!(cx.debug_bounds("menu-row-pdf").is_some());
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            assert!(cx.debug_bounds("menu-row-pdf").is_none());
            assert!(cx.debug_bounds("menu-row-export").is_some());
            cx.simulate_keystrokes(open);
            cx.run_until_parked();
            let png = cx.debug_bounds("menu-row-png").unwrap();
            cx.simulate_mouse_move(png.center(), None, Default::default());
            cx.run_until_parked();
            cx.simulate_keystrokes("up enter");
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-sdk-context-menu-panel").is_none());
            let events = cx.update(|_, cx| side.read(cx).events_text(cx));
            assert!(events.contains(title), "{events}");
        }
    }

    #[test]
    fn popup_menu_mirrors_the_open_submenu_and_selects_the_translated_leaf() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "popup-menu");
        let side = cx.update(|_, cx| page.read(cx).side());
        cx.update(|window, cx| {
            let surface = side.read(cx).control_as::<PopupMenuSurface>().unwrap();
            surface.menu.read(cx).focus_handle(cx).focus(window, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("space home down right");
        cx.run_until_parked();
        for (locale, rtl) in [(0, false), (1, true)] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            let trigger = cx.debug_bounds("workshop-surface-control").unwrap();
            let chevron = cx.debug_bounds("workshop-sdk-popup-menu-chevron").unwrap();
            assert_eq!(chevron.center().x < trigger.center().x, rtl);
            let export = cx.debug_bounds("menu-row-export").unwrap();
            let icon = cx.debug_bounds("menu-icon-export").unwrap();
            let arrow = cx.debug_bounds("menu-arrow-export").unwrap();
            assert_eq!(icon.left() > arrow.left(), rtl);
            let pdf = cx.debug_bounds("menu-row-pdf").unwrap();
            assert_eq!(pdf.center().x < export.center().x, rtl);
            assert!((pdf.top() - export.top()).abs() < px(12.), "{pdf:?} {export:?}");
            assert!(cx.debug_bounds("pdf-description-0").is_some());
            let legacy = cx.debug_bounds("menu-row-legacy").unwrap();
            assert!(legacy.size.height < export.size.height);
        }
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
        assert!(cx.debug_bounds("menu-row-export").is_some());
        cx.simulate_keystrokes("left");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_some());
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
        cx.simulate_keystrokes("left down enter");
        cx.run_until_parked();
        let events = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(events.contains("png") && events.contains("صورة PNG"), "{events}");
        assert!(!events.contains("احفظ"), "{events}");

        // Hover and click across the two deferred panels in RTL.
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        let export = cx.debug_bounds("menu-row-export").unwrap();
        cx.simulate_mouse_move(export.center(), None, Default::default());
        cx.run_until_parked();
        let details = cx.debug_bounds("pdf-description-0").unwrap();
        cx.simulate_click(details.center(), Default::default());
        cx.run_until_parked();
        let events = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(events.contains("مستند PDF"), "{events}");
    }

    #[test]
    fn menu_design_options_move_adornments_without_changing_navigation() {
        use crate::workshop::selection_surface::SplitButtonSurface;
        for (id, keys) in [
            ("context-menu", "shift-f10 home down right"),
            ("popup-menu", "space home down right"),
            ("split-button", "down home down right"),
        ] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
            let (focus, content, chevron, icon, arrow) = cx.update(|_, cx| {
                let side = side.read(cx);
                let (focus, options, chevron) = if let Some(surface) = side.control_as::<ContextMenuSurface>() {
                    (surface.menu.read(cx).focus_handle(cx), &surface.options, None)
                } else if let Some(surface) = side.control_as::<SplitButtonSurface>() {
                    (surface.button().read(cx).focus_handle(cx), &surface.options, Some(surface.chevron.clone()))
                } else {
                    let surface = side.control_as::<PopupMenuSurface>().unwrap();
                    (surface.menu.read(cx).focus_handle(cx), &surface.options, Some(surface.chevron.clone()))
                };
                (focus, options.content.clone(), chevron, options.icon.clone(), options.arrow.clone())
            });
            cx.update(|_, cx| {
                content.select(0, cx);
                if let Some(chevron) = &chevron {
                    chevron.select(2, cx);
                }
                icon.select(3, cx);
                arrow.select(2, cx);
            });
            cx.run_until_parked();
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
            let trigger = cx.debug_bounds("workshop-surface-control").unwrap();
            if chevron.is_some() {
                let selector = if id == "split-button" {
                    "workshop-sdk-split-button/disclosure"
                } else {
                    "workshop-sdk-popup-menu-chevron"
                };
                let chevron = cx.debug_bounds(selector).unwrap();
                assert!(chevron.center().x < trigger.center().x);
            }
            cx.update(|window, cx| focus.focus(window, cx));
            cx.run_until_parked();
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            let arrow = cx.debug_bounds("menu-arrow-export").unwrap();
            let icon = cx.debug_bounds("menu-icon-export").unwrap();
            assert!(arrow.left() < icon.left());
            assert!(cx.debug_bounds("export-description-0").is_none());
            let pdf = cx.debug_bounds("menu-row-pdf").unwrap();
            assert!(pdf.left() > icon.left());
            cx.simulate_click(pdf.center(), Default::default());
            cx.run_until_parked();
            let events = cx.update(|_, cx| side.read(cx).events_text(cx));
            assert!(events.contains("pdf") && events.contains("PDF"), "{events}");

            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            assert!(cx.debug_bounds("menu-row-pdf").is_some());
            cx.simulate_click(trigger.origin - gpui::point(px(12.), px(12.)), Default::default());
            cx.run_until_parked();
            let events = cx.update(|_, cx| side.read(cx).events_text(cx));
            assert!(events.contains("Dismiss"), "{events}");
        }
    }

    #[test]
    fn floating_menu_ignores_closed_children_and_activates_reordered_commands_by_id() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "floating-menu");
        let side = cx.update(|_, app| page.read(app).side());
        let panel = cx.update(|_, app| {
            let surface = side.read(app).control_as::<FloatingMenuSurface>().unwrap();
            surface.panel.clone()
        });
        let (hover, child, command) = panel.update(cx, |panel, cx| {
            panel.state.hover_root_item(&panel.items, 1);
            let mut handlers = panel.handlers(cx);
            panel.state.close_active_submenu();
            (handlers.submenu_hovers[1].remove(0), handlers.item_clicks.remove(1), handlers.item_clicks.remove(0))
        });
        cx.update(|window, app| {
            hover(&true, window, app);
            child(&gpui::ClickEvent::Keyboard(Default::default()), window, app);
            assert_eq!(panel.read(app).state.active_path(), Some(MenuPath::Root(1)));
            assert!(panel.read(app).state.open_submenu().is_none());
            crate::language::set_language(1, app);
        });
        panel.update(cx, |panel, cx| {
            panel.items.swap(0, 4);
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, app| command(&gpui::ClickEvent::Keyboard(Default::default()), window, app));
        cx.run_until_parked();
        let events = cx.update(|_, app| side.read(app).events_text(app));
        assert!(events.contains("item_id: duplicate, label: تكرار الصفحة"), "{events}");
        assert!(!events.contains("item_id: pdf"), "{events}");
    }

    #[test]
    fn floating_menu_reveals_keyboard_targets_in_each_scroll_pane() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "floating-menu");
        let panel = cx.update(|_, app| {
            page.read(app).side().read(app).control_as::<FloatingMenuSurface>().unwrap().panel.clone()
        });
        panel.update_in(cx, |panel, window, cx| {
            let rows = |prefix: &'static str| {
                (0..100).map(move |i| {
                    MenuItem::new(format!("{prefix}-{i}")).label(Label::new("Item").description("Details"))
                })
            };
            let branch = MenuItem::new("more").label("More").submenu(rows("child"));
            panel.items = rows("root").chain([branch]).collect();
            panel.focus.focus(window, cx);
            cx.notify();
        });
        cx.run_until_parked();
        for (keys, id, child) in [
            ("end", "menu-row-more", false),
            ("right end", "menu-row-child-99", true),
            ("home", "menu-row-child-0", true),
            ("escape", "menu-row-more", false),
            ("home", "menu-row-root-0", false),
        ] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            let row = cx.debug_bounds(id).unwrap();
            let pane = cx.update(|_, app| {
                let panel = panel.read(app);
                if child {
                    panel.submenu_scroll.bounds()
                } else {
                    panel.root_scroll.bounds()
                }
            });
            assert!(
                row.top() >= pane.top() - px(1.) && row.bottom() <= pane.bottom() + px(1.),
                "{keys}: {row:?} in {pane:?}"
            );
        }
    }

    #[test]
    fn floating_menu_opens_export_and_selects_a_leaf_by_pointer() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "floating-menu");
        let side = cx.update(|_, cx| page.read(cx).side());
        let export = cx.debug_bounds("menu-row-export").unwrap();
        cx.simulate_mouse_move(export.center(), None, Default::default());
        cx.run_until_parked();
        let pdf = cx.debug_bounds("menu-row-pdf").expect("hovering Export opens the submenu");
        assert!(pdf.left() > export.left());
        cx.simulate_mouse_move(pdf.center(), None, Default::default());
        cx.run_until_parked();
        cx.simulate_click(pdf.center(), Default::default());
        cx.run_until_parked();
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("pdf") && text.contains("PDF"), "{text}");
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
        assert!(cx.debug_bounds("menu-row-export").is_some());
    }

    #[test]
    fn floating_menu_changes_language_while_open_and_tracks_directional_keys() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "floating-menu");
        let side = cx.update(|_, cx| page.read(cx).side());
        let panel = cx.update(|_, app| {
            let surface = side.read(app).control_as::<FloatingMenuSurface>().unwrap();
            surface.panel.clone()
        });
        let export = cx.debug_bounds("menu-row-export").unwrap();
        cx.simulate_click(export.center(), Default::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("home down right");
        cx.run_until_parked();
        for (locale, rtl) in [(0, false), (1, true)] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            panel.update_in(cx, |panel, window, cx| {
                use gpui::{Element, Role, accesskit::Node};
                let root = panel.live_panel(window, cx).unwrap();
                assert_eq!(root.a11y_role(), Some(Role::Menu));
                let mut node = Node::new(Role::Menu);
                root.write_a11y_info(&mut node);
                assert_eq!(
                    node.label(),
                    Some(if rtl {
                        "إجراءات الصفحة"
                    } else {
                        "Page actions"
                    })
                );
            });
            let export = cx.debug_bounds("menu-row-export").unwrap();
            let pdf = cx.debug_bounds("menu-row-pdf").unwrap();
            let arrow = cx.debug_bounds("menu-arrow-export").unwrap();
            let icon = cx.debug_bounds("menu-icon-export").unwrap();
            assert_eq!(pdf.center().x < export.center().x, rtl);
            assert_eq!(icon.left() > arrow.left(), rtl);
            assert!(cx.debug_bounds("pdf-description-0").is_some());
        }
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
        cx.simulate_keystrokes("left down enter");
        cx.run_until_parked();
        let events = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(events.contains("item_id: png, label: صورة PNG"), "{events}");
        assert!(cx.debug_bounds("menu-row-pdf").is_none());

        cx.simulate_keystrokes("home down left");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_some());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
        cx.simulate_keystrokes("left");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_some());
        let panel = cx.debug_bounds("workshop-surface-control").unwrap();
        cx.simulate_click(panel.origin - gpui::point(px(12.), px(12.)), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
    }

    #[test]
    fn the_floating_menu_page_draws_the_open_panel_and_pins_row_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "floating-menu");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<FloatingMenuSurface>().is_some()), "the panel page");

        // Test: hovering a row is logged and followed by the key; choosing one is logged.
        let row =
            cx.debug_bounds("workshop-surface-control").expect("the panel").origin + gpui::point(px(24.), px(16.));
        cx.simulate_mouse_move(row, None, gpui::Modifiers::none());
        cx.run_until_parked();
        cx.simulate_click(row, gpui::Modifiers::none());
        cx.run_until_parked();
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Hover { item: duplicate, hovered: true }"), "{text}");
        assert!(text.contains("Select { item_id: duplicate, label: Duplicate page }"), "{text}");

        // Changing modes dismisses a live submenu. Previews only draw the pinned states.
        let export = cx.debug_bounds("menu-row-export").unwrap();
        cx.simulate_mouse_move(export.center(), None, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_some());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
        let (content, icon, arrow) = cx.update(|_, cx| {
            let options = &side.read(cx).control_as::<FloatingMenuSurface>().unwrap().options;
            (options.content.clone(), options.icon.clone(), options.arrow.clone())
        });
        cx.update(|_, cx| {
            content.select(0, cx);
            icon.select(2, cx);
            arrow.select(3, cx);
            crate::language::set_language(1, cx);
        });
        side.update(cx, |side, cx| side.choose_interaction("hover", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("hover"), "{pinned:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "the matrix draws panels");
        assert!(cx.debug_bounds("export-description-0").is_none());
        let icon = cx.debug_bounds("menu-icon-export").unwrap();
        let arrow = cx.debug_bounds("menu-arrow-export").unwrap();
        assert!(icon.left() < arrow.left(), "fixed positions in Arabic");
        cx.simulate_mouse_move(arrow.center(), None, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-pdf").is_none());
    }
}

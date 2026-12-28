use crate::infra::focus_report::ReportsFocus as _;
use std::rc::Rc;

use gpui::{
    Bounds, ClickEvent, Context, FocusHandle, FocusOutEvent, KeyUpEvent, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, SharedString, Window,
};

use super::super::{
    NavNode, NavNodeKind, SidebarPanelEngineRenderModel, SidebarPanelTemplateHandlers, RenderedNavNode,
    RenderedRailSubmenu,
};
use super::nodes::collapsed_rail_node_visible;
use super::{NavigationFocusTarget, SidebarPanelEngine, SidebarPanelEngineEvent};
use crate::focus::EscapeFocus;
use crate::infra::menu_item::MenuItem;
use crate::controls::floating_menu::{FloatingMenuActivateResult, FloatingMenuStepDirection};
use crate::infra::menu_navigation::MenuNavigator;
use crate::key_handling::{
    ActivateControl, CloseSubmenu, OpenSubmenu, SelectFirstItem, SelectLastItem, SelectNextItem, SelectPreviousItem,
};

pub(super) struct CachedSidebarHandlers {
    collapsed: bool,
    signature: Vec<(SharedString, bool)>,
    handlers: SidebarPanelTemplateHandlers,
}

fn clone_row_handlers(handlers: &SidebarPanelTemplateHandlers) -> SidebarPanelTemplateHandlers {
    SidebarPanelTemplateHandlers {
        row_bounds: handlers.row_bounds.clone(),
        row_hovers: handlers.row_hovers.clone(),
        row_mouse_downs: handlers.row_mouse_downs.clone(),
        row_mouse_ups: handlers.row_mouse_ups.clone(),
        row_mouse_up_outs: handlers.row_mouse_up_outs.clone(),
        row_clicks: handlers.row_clicks.clone(),
        children_height_reports: handlers.children_height_reports.clone(),
        // A struct update from Default constructs and drops seven unused Rc
        // containers, even though every row field above is supplied explicitly.
        rail_submenu_mouse_down_out: None,
        rail_submenu_context: None,
        rail_submenu_item_hovers: Vec::new(),
        rail_submenu_child_hovers: Vec::new(),
        rail_submenu_item_clicks: Vec::new(),
        rail_interaction: None,
        rail_submenu_bounds: None,
    }
}

impl SidebarPanelEngine {
    pub(super) fn template_handlers(
        &mut self,
        model: &SidebarPanelEngineRenderModel,
        cx: &mut Context<Self>,
    ) -> SidebarPanelTemplateHandlers {
        let regions: &[&[RenderedNavNode]] = if model.collapsed {
            &[&model.rail_nodes, &model.rail_footer_nodes]
        } else {
            &[&model.header_nodes, &model.nodes, &model.footer_nodes]
        };
        let mut cache = self.row_handlers.borrow_mut();
        let cached = cache
            .as_ref()
            .filter(|cached| cached.collapsed == model.collapsed && signature_matches(regions, &cached.signature));
        let mut handlers = if let Some(cached) = cached {
            clone_row_handlers(&cached.handlers)
        } else {
            let mut signature = Vec::new();
            for region in regions {
                handler_signature(region, &mut signature);
            }
            let row_count = signature.len();
            let branch_count = signature.iter().filter(|(_, branch)| *branch).count();
            let mut handlers = SidebarPanelTemplateHandlers {
                row_bounds: Rc::new(Vec::with_capacity(row_count)),
                row_hovers: Rc::new(Vec::with_capacity(row_count)),
                row_mouse_downs: Rc::new(Vec::with_capacity(row_count)),
                row_mouse_ups: Rc::new(Vec::with_capacity(row_count)),
                row_mouse_up_outs: Rc::new(Vec::with_capacity(row_count)),
                row_clicks: Rc::new(Vec::with_capacity(row_count)),
                children_height_reports: Rc::new(std::collections::HashMap::with_capacity(if model.collapsed {
                    0
                } else {
                    branch_count
                })),
                rail_submenu_mouse_down_out: None,
                rail_submenu_context: None,
                rail_submenu_item_hovers: Vec::new(),
                rail_submenu_child_hovers: Vec::new(),
                rail_submenu_item_clicks: Vec::new(),
                rail_interaction: None,
                rail_submenu_bounds: None,
            };

            let interaction = if model.collapsed {
                SidebarNodeInteraction::Rail
            } else {
                SidebarNodeInteraction::Default
            };
            for region in regions {
                push_template_handlers(region, &mut handlers, cx, interaction);
            }
            *cache = Some(CachedSidebarHandlers {
                collapsed: model.collapsed,
                signature,
                handlers: clone_row_handlers(&handlers),
            });
            handlers
        };
        drop(cache);

        if model.collapsed
            && let Some(rail_submenu) = &model.rail_submenu
        {
            handlers.rail_submenu_bounds = Some(Rc::new(cx.listener(|this, bounds: &Bounds<Pixels>, _window, cx| {
                if this.rail_submenu_content_size != Some(bounds.size) {
                    this.rail_submenu_content_size = Some(bounds.size);
                    cx.notify();
                }
            })));
            let parent_node_id = rail_submenu.parent_node_id.clone();
            if self.model.enabled && rail_submenu.presence.is_logical_open() {
                let owner = cx.weak_entity();
                let parent = parent_node_id.clone();
                handlers.rail_interaction = Some(
                    crate::controls::floating_menu::MenuInteraction::new(
                        SharedString::default(),
                        &self.rail_scroll,
                        &self.child_scroll,
                        move |id, expand, _, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                if this.model.enabled
                                    && this.open_rail_submenu.as_ref() == Some(&parent)
                                    && let Some(menu) = this.rendered_rail_submenu(cx)
                                    && this.rail_menu.set_submenu_expanded(&menu.items, id, expand)
                                {
                                    this.reveal_rail_item = true;
                                    cx.notify();
                                }
                            });
                        },
                        cx,
                    )
                    .reveal_active(std::mem::take(&mut self.reveal_rail_item)),
                );
                let owner = cx.weak_entity();
                let parent = parent_node_id.clone();
                if let Some(interaction) = &mut handlers.rail_interaction {
                    interaction.context = Some(Rc::new(move |id, position, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            if this.model.enabled
                                && this.open_rail_submenu.as_ref() == Some(&parent)
                                && let Some(menu) = this.rendered_rail_submenu(cx)
                                && menu
                                    .items
                                    .iter()
                                    .flat_map(|item| std::iter::once(item).chain(item.submenu_items()))
                                    .any(|item| item.id() == id && item.is_enabled())
                            {
                                cx.emit(SidebarPanelEngineEvent::ItemContextRequested {
                                    node_id: id.clone(),
                                    position,
                                });
                            }
                        });
                    }));
                }
            }
            handlers.rail_submenu_mouse_down_out = Some(Rc::new(cx.listener(Self::handle_rail_submenu_mouse_down_out)));
            let context_parent = parent_node_id.clone();
            handlers.rail_submenu_context = Some(Rc::new(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.request_rail_submenu_context(&context_parent, event.position, cx);
            })));
            handlers.rail_submenu_item_hovers = (0..rail_submenu.items.len())
                .map(|index| {
                    let parent_node_id = parent_node_id.clone();
                    Box::new(cx.listener(move |this, hovered, _window, cx| {
                        this.handle_rail_submenu_item_hover(parent_node_id.clone(), index, *hovered, cx);
                    })) as _
                })
                .collect();
            handlers.rail_submenu_child_hovers = rail_submenu
                .items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    (0..item.submenu_items().len())
                        .map(|child| {
                            Box::new(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered
                                    && let Some(menu) = &this.rail_submenu_content
                                    && this.rail_menu.hover_submenu_item(&menu.items, index, child)
                                {
                                    cx.notify();
                                }
                            })) as _
                        })
                        .collect()
                })
                .collect();
            handlers.rail_submenu_item_clicks = self
                .rail_submenu_click_node_ids(&parent_node_id)
                .into_iter()
                .map(|node_id| {
                    let parent = parent_node_id.clone();
                    Box::new(cx.listener(move |this, _, _window, cx| {
                        this.handle_rail_submenu_item_click(&parent, node_id.clone(), cx);
                    })) as _
                })
                .collect();
        }

        handlers
    }

    pub(super) fn close_rail_submenu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.open_rail_submenu.is_none()
            && !self.rail_submenu_lifecycle.is_open()
            && !self.rail_submenu_lifecycle.presence().is_animating()
        {
            return false;
        }

        self.reveal_rail_item = false;
        self.open_rail_submenu = None;
        self.rail_menu.clear();
        self.rail_submenu_lifecycle.close();
        cx.emit(SidebarPanelEngineEvent::RailSubmenuOpenChanged { node_id: None });
        true
    }

    pub(super) fn set_open_rail_submenu(&mut self, node_id: SharedString, cx: &mut Context<Self>) {
        if self.open_rail_submenu.as_ref() == Some(&node_id) {
            self.close_rail_submenu(cx);
        } else {
            self.rail_scroll.set_offset(Default::default());
            self.child_scroll.set_offset(Default::default());
            self.open_rail_submenu = Some(node_id.clone());
            self.rail_menu.clear();
            self.rail_submenu_lifecycle.open();
            cx.emit(SidebarPanelEngineEvent::RailSubmenuOpenChanged { node_id: Some(node_id) });
        }
    }

    pub(super) fn rendered_rail_submenu(&self, cx: &gpui::App) -> Option<RenderedRailSubmenu> {
        let parent_node_id = self.open_rail_submenu.as_ref()?;
        let parent = self.find_rail_node(parent_node_id)?;
        if !parent.has_children() || !collapsed_rail_node_visible(parent) {
            return None;
        }

        let parent_bounds = *self.rail_node_bounds.get(parent_node_id)?;
        let items = rail_items(parent, cx);

        Some(RenderedRailSubmenu {
            id: format!("{}-rail-submenu-{}", self.model.id, parent_node_id).into(),
            parent_node_id: parent_node_id.clone(),
            parent_bounds,
            items,
            open_submenu: self.rail_menu.open_submenu(),
            active_path: self.rail_menu.active_path(),
            presence: self.rail_submenu_lifecycle.presence(),
            content_size: self.rail_submenu_content_size,
        })
    }

    pub(super) fn rail_submenu_click_node_ids(&self, parent_node_id: &SharedString) -> Vec<SharedString> {
        let Some(parent) = self.find_rail_node(parent_node_id) else {
            return Vec::new();
        };

        nav_menu_click_node_ids(&parent.children, self.rail_menu.open_submenu())
    }

    pub(super) fn handle_node_hover(&mut self, node_id: SharedString, hovered: bool, cx: &mut Context<Self>) {
        if !self.can_interact_with_default_node(&node_id) {
            return;
        }

        if hovered {
            if self.hovered_node.as_ref() != Some(&node_id) {
                self.set_hovered_node(Some(node_id), cx);
                cx.notify();
            }
        } else if self.hovered_node.as_ref() == Some(&node_id) {
            self.set_hovered_node(None, cx);
            if self.pressed_node.as_ref() == Some(&node_id) {
                self.set_pressed_node(None, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn handle_node_mouse_down(
        &mut self,
        node_id: SharedString,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Right && self.can_interact_with_default_node(&node_id) {
            let position = event.position;
            cx.emit(SidebarPanelEngineEvent::ItemContextRequested { node_id: node_id.clone(), position });
        }
        if event.button == MouseButton::Left && self.can_interact_with_default_node(&node_id) {
            if let Some(focus_handle) = self.row_focus_handles.get(&node_id) {
                focus_handle.focus(window, cx);
            }
            // The mouse takes over from a held key.
            self.release_key(cx);
            self.set_pressed_node(Some(node_id), cx);
            cx.notify();
        }
    }

    pub(super) fn handle_node_mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pressed_node.is_some() {
            self.set_pressed_node(None, cx);
            cx.notify();
        }
    }

    pub(super) fn handle_node_click(
        &mut self,
        node_id: SharedString,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_interact_with_default_node(&node_id) {
            return;
        }
        if event.is_keyboard()
            && let Some(handle) = self.row_focus_handles.get(&node_id)
        {
            handle.focus(window, cx);
        }

        if self.find_node(&node_id).is_some_and(|node| node.has_children()) {
            self.toggle_node_expanded(node_id, cx);
        } else {
            self.activate_node(node_id, cx);
        }
    }

    pub(super) fn handle_rail_node_hover(&mut self, node_id: SharedString, hovered: bool, cx: &mut Context<Self>) {
        if !self.can_interact_with_rail_node(&node_id) {
            return;
        }

        if hovered {
            if self.hovered_node.as_ref() != Some(&node_id) {
                self.set_hovered_node(Some(node_id), cx);
                cx.notify();
            }
        } else if self.hovered_node.as_ref() == Some(&node_id) {
            self.set_hovered_node(None, cx);
            if self.pressed_node.as_ref() == Some(&node_id) {
                self.set_pressed_node(None, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn handle_rail_node_mouse_down(
        &mut self,
        node_id: SharedString,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Right && self.can_interact_with_rail_node(&node_id) {
            let position = event.position;
            cx.emit(SidebarPanelEngineEvent::ItemContextRequested { node_id: node_id.clone(), position });
        }
        if event.button == MouseButton::Left && self.can_interact_with_rail_node(&node_id) {
            if let Some(focus_handle) = self.rail_focus_handles.get(&node_id) {
                focus_handle.focus(window, cx);
            }
            self.set_pressed_node(Some(node_id), cx);
            cx.notify();
        }
    }

    pub(super) fn handle_rail_node_click(
        &mut self,
        node_id: SharedString,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_interact_with_rail_node(&node_id) {
            return;
        }
        if event.is_keyboard()
            && let Some(handle) = self.rail_focus_handles.get(&node_id)
        {
            handle.focus(window, cx);
        }

        if self.find_rail_node(&node_id).is_some_and(|node| !node.has_children()) {
            self.close_rail_submenu(cx);
            self.activate_node(node_id, cx);
        } else {
            self.set_open_rail_submenu(node_id, cx);
            cx.notify();
        }
    }

    pub(super) fn handle_rail_node_bounds(
        &mut self,
        node_id: SharedString,
        bounds: &Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.rail_node_bounds.insert(node_id.clone(), *bounds);
        if self.open_rail_submenu.as_ref() == Some(&node_id) {
            self.rail_submenu_lifecycle.set_trigger_bounds(*bounds);
        }
    }

    pub(super) fn handle_rail_submenu_mouse_down_out(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model.rail_dismiss.click_outside
            && self.rail_submenu_lifecycle.dismiss_from_outside_click(event.position)
        {
            self.close_rail_submenu(cx);
            cx.notify();
        }
    }

    pub(super) fn handle_escape_focus(&mut self, _: &EscapeFocus, window: &mut Window, cx: &mut Context<Self>) {
        if cx.stop_active_drag(window) {
            cx.stop_propagation();
        } else if self.open_rail_submenu.is_some() && self.model.rail_dismiss.escape {
            self.close_rail_level(cx);
        } else {
            cx.propagate();
        }
    }

    /// Route the request to the active item in the open menu.
    pub(super) fn rail_context_key(&mut self, event: &gpui::KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        use crate::infra::state::MenuPath;
        if !self.model.enabled || !crate::key_handling::context_key(event) {
            return;
        }
        let Some(parent) = self.open_rail_submenu.clone() else {
            return;
        };
        let (scroll, index) = match self.rail_menu.active_path() {
            Some(MenuPath::Root(index)) => (&self.rail_scroll, index),
            Some(MenuPath::Submenu { child, .. }) => (&self.child_scroll, child),
            None => return,
        };
        if let Some(bounds) = scroll.bounds_for_item(index) {
            self.request_rail_submenu_context(&parent, bounds.center(), cx);
            cx.stop_propagation();
        }
    }

    fn request_rail_submenu_context(
        &mut self,
        parent_node_id: &SharedString,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &self.rail_submenu_content else { return };
        if &menu.parent_node_id != parent_node_id {
            return;
        }
        if let Some(item) = MenuNavigator::new(&menu.items)
            .active_item(self.rail_menu.active_path())
            .filter(|item| item.is_enabled())
        {
            let node_id = item.id().clone();
            cx.emit(SidebarPanelEngineEvent::ItemContextRequested { node_id, position });
        }
    }

    pub(super) fn handle_rail_submenu_item_hover(
        &mut self,
        parent_node_id: SharedString,
        index: usize,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        if !hovered || self.open_rail_submenu.as_ref() != Some(&parent_node_id) {
            return;
        }

        if let Some(menu) = &self.rail_submenu_content
            && self.rail_menu.hover_root_item(&menu.items, index)
        {
            cx.notify();
        }
    }

    pub(super) fn handle_rail_submenu_item_click(
        &mut self,
        parent: &SharedString,
        node_id: SharedString,
        cx: &mut Context<Self>,
    ) {
        if !self.model.enabled
            || self.open_rail_submenu.as_ref() != Some(parent)
            || !self.rail_submenu_click_node_ids(parent).contains(&node_id)
        {
            return;
        }
        self.close_rail_submenu(cx);
        self.activate_node(node_id, cx);
        cx.notify();
    }

    pub(super) fn activate_node(&mut self, node_id: SharedString, cx: &mut Context<Self>) {
        let Some(node) = self.find_node(&node_id) else {
            return;
        };
        if !node.enabled || node.kind != NavNodeKind::Item || node.has_children() {
            return;
        }

        if self.model.selected_id.as_ref() != Some(&node_id) {
            self.model.selected_id = Some(node_id.clone());
            cx.notify();
        }

        cx.emit(SidebarPanelEngineEvent::Activate { node_id });
    }

    /// Press `pressed_node` (or none), reporting the row released first and then the one pressed.
    pub(super) fn set_pressed_node(&mut self, pressed_node: Option<SharedString>, cx: &mut Context<Self>) {
        if self.pressed_node == pressed_node {
            return;
        }
        if let Some(node_id) = self.pressed_node.take() {
            cx.emit(SidebarPanelEngineEvent::ItemPressedChanged {
                node_id,
                pressed: false,
                key: self.key_held.clone(),
            });
        }
        if let Some(node_id) = pressed_node {
            cx.emit(SidebarPanelEngineEvent::ItemPressedChanged {
                node_id: node_id.clone(),
                pressed: true,
                key: self.key_held.clone(),
            });
            self.pressed_node = Some(node_id);
        }
    }

    pub(super) fn set_hovered_node(&mut self, hovered_node: Option<SharedString>, cx: &mut Context<Self>) {
        if self.hovered_node == hovered_node {
            return;
        }

        if let Some(node_id) = self.hovered_node.take() {
            cx.emit(SidebarPanelEngineEvent::ItemHoverChanged { node_id, hovered: false });
        }

        if let Some(node_id) = hovered_node {
            cx.emit(SidebarPanelEngineEvent::ItemHoverChanged { node_id: node_id.clone(), hovered: true });
            self.hovered_node = Some(node_id);
        }
    }

    pub(super) fn clear_hovered_node(&mut self, cx: &mut Context<Self>) {
        self.set_hovered_node(None, cx);
    }

    pub(super) fn focused_target(&self, window: &Window) -> Option<NavigationFocusTarget> {
        self.visible_focus_nodes
            .iter()
            .find_map(|(target, focus_handle)| focus_handle.is_focused(window).then(|| target.clone()))
    }

    fn open_rail_from_keyboard(&mut self, id: SharedString, cx: &mut Context<Self>) {
        if !self.can_interact_with_rail_node(&id) {
            return;
        }
        if self.open_rail_submenu.as_ref() != Some(&id) {
            if !self.find_rail_node(&id).is_some_and(NavNode::has_children) {
                return;
            }
            self.set_open_rail_submenu(id, cx);
        }
        if let Some(menu) = self.rendered_rail_submenu(cx) {
            self.reveal_rail_item = true;
            if self.rail_menu.active_path().is_none() {
                self.rail_menu.move_to_boundary(&menu.items, true);
            } else {
                self.rail_menu.open_active_submenu(&menu.items);
            }
        }
        cx.notify();
    }

    fn close_rail_level(&mut self, cx: &mut Context<Self>) {
        if !self.rail_menu.close_active_submenu() {
            self.close_rail_submenu(cx);
        }
        cx.notify();
    }

    pub(super) fn move_focus(&mut self, window: &mut Window, cx: &mut Context<Self>, direction: FocusDirection) {
        if let Some(menu) = self.rendered_rail_submenu(cx) {
            self.reveal_rail_item = true;
            match direction {
                FocusDirection::Previous => self.rail_menu.step(&menu.items, FloatingMenuStepDirection::Previous),
                FocusDirection::Next => self.rail_menu.step(&menu.items, FloatingMenuStepDirection::Next),
                FocusDirection::First => self.rail_menu.move_to_boundary(&menu.items, true),
                FocusDirection::Last => self.rail_menu.move_to_boundary(&menu.items, false),
            };
            cx.notify();
            return;
        }
        let Some((target, next_focus_handle)) = next_focus_target(&self.visible_focus_nodes, window, direction) else {
            return;
        };

        next_focus_handle.focus(window, cx);
        self.activate_node(target, cx);
    }

    pub(super) fn handle_select_previous_item(
        &mut self,
        _: &SelectPreviousItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(window, cx, FocusDirection::Previous);
    }

    pub(super) fn handle_select_next_item(&mut self, _: &SelectNextItem, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(window, cx, FocusDirection::Next);
    }

    pub(super) fn handle_select_first_item(
        &mut self,
        _: &SelectFirstItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(window, cx, FocusDirection::First);
    }

    pub(super) fn handle_select_last_item(&mut self, _: &SelectLastItem, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(window, cx, FocusDirection::Last);
    }

    pub(super) fn handle_open_submenu(&mut self, _: &OpenSubmenu, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node_id) = self.focused_target(window) else {
            return;
        };

        if self.model.collapsed {
            self.open_rail_from_keyboard(node_id, cx);
        } else if let Some(node) = self.find_node(&node_id) {
            if node.expanded {
                if let Some(child) = node.children.iter().find(|child| child.visible && child.enabled)
                    && let Some(handle) = self.row_focus_handles.get(&child.id)
                {
                    handle.focus(window, cx);
                }
            } else {
                self.change_node_expanded(node_id, true, cx);
            }
        }
    }

    pub(super) fn handle_close_submenu(&mut self, _: &CloseSubmenu, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        if self.model.collapsed {
            if self.open_rail_submenu.is_some() {
                self.close_rail_level(cx);
            }
            return;
        }

        let Some(node_id) = self.focused_target(window) else {
            return;
        };

        if self.find_node(&node_id).is_some_and(|node| node.expanded && node.has_children()) {
            self.change_node_expanded(node_id, false, cx);
        } else if let Some(parent) = self.parent_of(&node_id)
            && let Some(handle) = self.row_focus_handles.get(&parent.id)
        {
            handle.focus(window, cx);
        }
    }

    /// Any key: the activating one is not known here.
    pub(super) fn handle_key_up(&mut self, _: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.release_key(cx);
    }

    fn release_key(&mut self, cx: &mut Context<Self>) {
        if self.key_held.is_some() {
            self.set_pressed_node(None, cx);
            self.key_held = None;
            cx.notify();
        }
    }

    pub(super) fn handle_activate_control(
        &mut self,
        activate: &ActivateControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.model.enabled {
            return;
        }

        let Some(node_id) = self.focused_target(window) else {
            return;
        };

        // Nothing changes while the key repeats, or while the mouse already holds the row.
        if self.pressed_node.as_ref() != Some(&node_id) && self.can_interact_with_default_node(&node_id) {
            self.key_held = Some(activate.key.clone());
            self.set_pressed_node(Some(node_id.clone()), cx);
        }

        if self.model.collapsed {
            if self.find_rail_node(&node_id).is_some_and(|node| !node.has_children()) {
                self.close_rail_submenu(cx);
                self.activate_node(node_id, cx);
            } else if let Some(menu) = self.rendered_rail_submenu(cx)
                && menu.parent_node_id == node_id
                && self.rail_menu.active_path().is_some()
            {
                self.reveal_rail_item = true;
                if let FloatingMenuActivateResult::Select { item_id, .. } = self.rail_menu.activate(&menu.items) {
                    self.close_rail_submenu(cx);
                    self.activate_node(item_id, cx);
                }
                cx.notify();
            } else {
                self.open_rail_from_keyboard(node_id, cx);
            }
        } else if self.find_node(&node_id).is_some_and(|node| node.has_children()) {
            self.toggle_node_expanded(node_id, cx);
        } else {
            self.activate_node(node_id, cx);
        }
    }

    pub(super) fn sync_focus_subscriptions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.visible_focus_nodes == self.focus_subscription_keys {
            return;
        }

        self.focus_subscriptions.clear();
        self.focus_subscription_keys = self.visible_focus_nodes.clone();

        for (target, focus_handle) in self.focus_subscription_keys.clone() {
            self.focus_subscriptions.push(cx.on_focus_in(&focus_handle, window, {
                let node_id = target.clone();
                move |this, _window, cx| {
                    if this.open_rail_submenu.as_ref().is_some_and(|parent| parent != &node_id) {
                        this.close_rail_submenu(cx);
                        cx.notify();
                    }
                    // Reveal the actual row after layout. Translated labels and descriptions can wrap.
                    if !this.model.collapsed {
                        this.reveal_row = Some(node_id.clone());
                        cx.notify();
                    }
                    let focus_changed = this.emit_focus_changed(true, cx);
                    cx.emit(SidebarPanelEngineEvent::ItemFocused { node_id: node_id.clone() });
                    if focus_changed {
                        cx.notify();
                    }
                }
            }));
            self.focus_subscriptions.push(cx.on_focus_out(
                &focus_handle,
                window,
                move |this, _: FocusOutEvent, window, cx| {
                    this.release_key(cx);
                    if !this.any_focus_target_focused(window) && this.emit_focus_changed(false, cx) {
                        cx.notify();
                    }
                    if !this.any_focus_target_focused(window)
                        && this.model.rail_dismiss.focus_loss
                        && this.open_rail_submenu.is_some()
                    {
                        this.close_rail_submenu(cx);
                        cx.notify();
                    }
                },
            ));
        }
    }

    pub(super) fn any_focus_target_focused(&self, window: &Window) -> bool {
        self.focus_subscription_keys.iter().any(|(_, focus_handle)| focus_handle.is_focused(window))
    }
}

fn rail_items(parent: &NavNode, cx: &gpui::App) -> Vec<MenuItem> {
    let mut items: Vec<_> = parent.children.iter().filter(|node| node.visible).map(nav_node_to_menu_item).collect();
    MenuItem::resolve_labels(&mut items, cx);
    items
}

fn nav_node_to_menu_item(node: &NavNode) -> MenuItem {
    let mut item = MenuItem::new(node.id.clone()).enabled(node.enabled);
    if let Some(label) = &node.label {
        item = item.label(label.clone());
    }

    if let Some(icon) = node.icon {
        item = item.icon(icon);
    }

    let submenu = node.children.iter().filter(|child| child.visible).map(nav_node_to_menu_item).collect::<Vec<_>>();
    if !submenu.is_empty() {
        item = item.submenu(submenu);
    }

    item
}

pub(super) fn nav_menu_click_node_ids(nodes: &[NavNode], open_submenu: Option<usize>) -> Vec<SharedString> {
    let visible_nodes = nodes.iter().filter(|node| node.visible);
    let mut ids = Vec::new();

    for (index, node) in visible_nodes.enumerate() {
        if !node.enabled {
            continue;
        }

        if !node.has_children() {
            ids.push(node.id.clone());
        } else if open_submenu == Some(index) {
            ids.extend(
                node.children
                    .iter()
                    .filter(|child| child.visible && child.enabled && !child.has_children())
                    .map(|child| child.id.clone()),
            );
        }
    }

    ids
}

#[derive(Clone, Copy)]
pub(super) enum SidebarNodeInteraction {
    Default,
    Rail,
}

pub(super) fn push_template_handlers(
    nodes: &[RenderedNavNode],
    handlers: &mut SidebarPanelTemplateHandlers,
    cx: &mut Context<SidebarPanelEngine>,
    interaction: SidebarNodeInteraction,
) {
    for node in nodes {
        let hover_id = node.id.clone();
        match interaction {
            SidebarNodeInteraction::Default => {
                Rc::make_mut(&mut handlers.row_hovers).push(Rc::new(cx.listener(move |this, hovered, _window, cx| {
                    this.handle_node_hover(hover_id.clone(), *hovered, cx);
                })));
            }
            SidebarNodeInteraction::Rail => {
                Rc::make_mut(&mut handlers.row_hovers).push(Rc::new(cx.listener(move |this, hovered, _window, cx| {
                    this.handle_rail_node_hover(hover_id.clone(), *hovered, cx);
                })));
            }
        }

        let bounds_id = node.id.clone();
        Rc::make_mut(&mut handlers.row_bounds).push(Rc::new(cx.listener(
            move |this, bounds: &Bounds<Pixels>, window, cx| match interaction {
                SidebarNodeInteraction::Rail => this.handle_rail_node_bounds(bounds_id.clone(), bounds, window, cx),
                SidebarNodeInteraction::Default if this.reveal_row.as_ref() == Some(&bounds_id) => {
                    this.reveal_row = None;
                    if super::nodes::find_node_in_nodes(&this.model.nodes, &bounds_id).is_some() {
                        let scroll = &this.main_scroll;
                        let viewport = scroll.drag_scroll_handle().bounds();
                        let top = bounds.top() - viewport.top() + scroll.vertical_offset();
                        // Keep the heading visible even if the branch is taller than the viewport.
                        scroll.ensure_vertical_bounds_visible(
                            top,
                            top + bounds.size.height.min(viewport.size.height),
                            cx,
                        );
                    }
                }
                SidebarNodeInteraction::Default => {}
            },
        )));

        let mouse_down_id = node.id.clone();
        match interaction {
            SidebarNodeInteraction::Default => {
                Rc::make_mut(&mut handlers.row_mouse_downs).push(Rc::new(cx.listener(
                    move |this, event, window, cx| {
                        this.handle_node_mouse_down(mouse_down_id.clone(), event, window, cx);
                    },
                )));
            }
            SidebarNodeInteraction::Rail => {
                Rc::make_mut(&mut handlers.row_mouse_downs).push(Rc::new(cx.listener(
                    move |this, event, window, cx| {
                        this.handle_rail_node_mouse_down(mouse_down_id.clone(), event, window, cx);
                    },
                )));
            }
        }

        Rc::make_mut(&mut handlers.row_mouse_ups).push(Rc::new(cx.listener(SidebarPanelEngine::handle_node_mouse_up)));
        Rc::make_mut(&mut handlers.row_mouse_up_outs)
            .push(Rc::new(cx.listener(SidebarPanelEngine::handle_node_mouse_up)));

        let click_id = node.id.clone();
        match interaction {
            SidebarNodeInteraction::Default => {
                Rc::make_mut(&mut handlers.row_clicks).push(Rc::new(cx.listener(move |this, event, window, cx| {
                    this.handle_node_click(click_id.clone(), event, window, cx);
                })));
            }
            SidebarNodeInteraction::Rail => {
                Rc::make_mut(&mut handlers.row_clicks).push(Rc::new(cx.listener(move |this, event, window, cx| {
                    this.handle_rail_node_click(click_id.clone(), event, window, cx);
                })));
            }
        }

        if matches!(interaction, SidebarNodeInteraction::Default) && node.has_children {
            let node_id = node.id.clone();
            Rc::make_mut(&mut handlers.children_height_reports).insert(
                node_id.clone(),
                Rc::new(cx.listener(move |this, height, _window, cx| {
                    this.set_branch_height(node_id.clone(), *height, cx);
                })),
            );
        }

        push_template_handlers(&node.children, handlers, cx, interaction);
    }
}

// Compare the rendered preorder directly so cache hits do not allocate a signature.
// Inspecting the projection also catches children disappearing after a collapse animation.
fn signature_matches(regions: &[&[RenderedNavNode]], signature: &[(SharedString, bool)]) -> bool {
    fn matches(nodes: &[RenderedNavNode], signature: &[(SharedString, bool)], index: &mut usize) -> bool {
        for node in nodes {
            if !signature.get(*index).is_some_and(|(id, branch)| *id == node.id && *branch == node.has_children) {
                return false;
            }
            *index += 1;
            if !matches(&node.children, signature, index) {
                return false;
            }
        }
        true
    }
    let mut index = 0;
    regions.iter().all(|nodes| matches(nodes, signature, &mut index)) && index == signature.len()
}

// Match the preorder used by handler construction, including rendered children.
fn handler_signature(nodes: &[RenderedNavNode], signature: &mut Vec<(SharedString, bool)>) {
    for node in nodes {
        signature.push((node.id.clone(), node.has_children));
        handler_signature(&node.children, signature);
    }
}

#[derive(Clone, Copy)]
pub(super) enum FocusDirection {
    Previous,
    Next,
    First,
    Last,
}

pub(super) fn next_focus_target(
    focus_nodes: &[(NavigationFocusTarget, FocusHandle)],
    window: &Window,
    direction: FocusDirection,
) -> Option<(NavigationFocusTarget, FocusHandle)> {
    if focus_nodes.is_empty() {
        return None;
    }

    match direction {
        FocusDirection::First => focus_nodes.first().cloned(),
        FocusDirection::Last => focus_nodes.last().cloned(),
        FocusDirection::Previous | FocusDirection::Next => {
            let current_index = focus_nodes.iter().position(|(_, focus_handle)| focus_handle.is_focused(window));
            let next_index = match (current_index, direction) {
                (Some(index), FocusDirection::Previous) => index.checked_sub(1).unwrap_or(focus_nodes.len() - 1),
                (Some(index), FocusDirection::Next) => (index + 1) % focus_nodes.len(),
                (None, FocusDirection::Previous) => focus_nodes.len() - 1,
                (None, FocusDirection::Next) => 0,
                _ => unreachable!(),
            };

            focus_nodes.get(next_index).cloned()
        }
    }
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn accessible_click_opens_the_target_branch_in_both_sidebar_modes() {
    for collapsed in [false, true] {
        let mut app = gpui::TestAppContext::single();
        let (engine, cx) = app.add_window_view(|_, cx| {
            SidebarPanelEngine::from_builder(
                super::super::SidebarPanelEngineBuilder::new("accessible-sidebar")
                    .motion_enabled(false)
                    .collapsed(collapsed)
                    .item(
                        NavNode::new("branch")
                            .icon(lucide_svg_static::Icon::Search)
                            .expanded(false)
                            .child(NavNode::new("child")),
                    ),
                cx,
            )
        });
        cx.run_until_parked();
        cx.update(|window, app| {
            engine.update(app, |view, cx| {
                let event = ClickEvent::Keyboard(Default::default());
                let id = SharedString::from("branch");
                if collapsed {
                    view.handle_rail_node_click(id.clone(), &event, window, cx);
                    assert_eq!(view.open_rail_submenu.as_ref(), Some(&id));
                } else {
                    view.handle_node_click(id.clone(), &event, window, cx);
                    assert!(view.find_node(&id).unwrap().expanded);
                }
            });
        });
    }
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn an_item_in_the_rail_submenu_reports_context_requests() {
    let mut app = gpui::TestAppContext::single();
    let (engine, cx) = app.add_window_view(|_, cx| {
        SidebarPanelEngine::from_builder(
            super::super::SidebarPanelEngineBuilder::new("rail-context")
                .motion_enabled(false)
                .collapsed(true)
                .item(
                    NavNode::new("branch")
                        .icon(lucide_svg_static::Icon::Search)
                        .child(NavNode::new("child"))
                        .child(NavNode::new("folder").child(NavNode::new("nested"))),
                ),
            cx,
        )
    });
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let seen = seen.clone();
        cx.subscribe(&engine, move |_, event: &SidebarPanelEngineEvent, _| {
            if let SidebarPanelEngineEvent::ItemContextRequested { node_id, .. } = event {
                seen.borrow_mut().push(node_id.to_string());
            }
        })
    });
    cx.run_until_parked();
    // A real press on the rail button, wherever the template centers it.
    for (x, y) in (0..1920).step_by(8).flat_map(|x| (0..400).step_by(8).map(move |y| (x, y))) {
        if !seen.borrow().is_empty() {
            break;
        }
        let position = gpui::point(gpui::px(x as f32), gpui::px(y as f32));
        cx.simulate_event(MouseDownEvent { position, button: MouseButton::Right, ..Default::default() });
    }
    assert_eq!(std::mem::take(&mut *seen.borrow_mut()), ["branch"]);
    cx.update(|window, app| {
        let handlers = engine.update(app, |view, cx| {
            view.set_open_rail_submenu("branch".into(), cx);
            let model = view.render_model(window, cx);
            view.template_handlers(&model, cx)
        });
        let context = handlers.rail_submenu_context.expect("an open submenu takes context requests");
        let event = MouseDownEvent { button: MouseButton::Right, ..Default::default() };
        context(&event, window, app);
        (handlers.rail_submenu_item_hovers[0])(&true, window, app);
        context(&event, window, app);
        let interaction = handlers.rail_interaction.unwrap();
        let folder = "folder".into();
        (interaction.submenu)(&folder, true, window, app);
        assert_eq!(engine.read(app).rail_menu.open_submenu(), Some(1));
        (interaction.submenu)(&folder, false, window, app);
        assert_eq!(engine.read(app).rail_menu.open_submenu(), None);
        (handlers.rail_submenu_item_clicks[0])(&ClickEvent::Keyboard(Default::default()), window, app);
        assert_eq!(engine.read(app).model.selected_id.as_deref(), Some("child"));
        assert!(engine.read(app).open_rail_submenu.is_none());
    });
    assert_eq!(*seen.borrow(), ["child"], "only once a row is under the pointer");
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn row_handlers_reuse_and_follow_projection_and_mode_changes() {
    let mut app = gpui::TestAppContext::single();
    let (engine, cx) = app.add_window_view(|_, cx| {
        SidebarPanelEngine::from_builder(
            super::super::SidebarPanelEngineBuilder::new("cached-handlers")
                .item(NavNode::new("first").icon(lucide_svg_static::Icon::Search))
                .item(
                    NavNode::new("branch")
                        .icon(lucide_svg_static::Icon::Search)
                        .expanded(true)
                        .child(NavNode::new("child")),
                ),
            cx,
        )
    });
    cx.run_until_parked();
    cx.update(|window, app| {
        engine.update(app, |view, cx| {
            let model = view.render_model(window, cx);
            let first = view.template_handlers(&model, cx);
            let (second, allocations, _) = crate::perf_measure::allocations_for(|| view.template_handlers(&model, cx));
            assert_eq!(allocations, 0, "warm row-handler binding must not allocate temporary defaults");
            assert!(Rc::ptr_eq(&first.row_bounds, &second.row_bounds));
            assert!(Rc::ptr_eq(&first.row_hovers, &second.row_hovers));
            assert!(Rc::ptr_eq(&first.row_mouse_downs, &second.row_mouse_downs));
            assert!(Rc::ptr_eq(&first.row_mouse_ups, &second.row_mouse_ups));
            assert!(Rc::ptr_eq(&first.row_mouse_up_outs, &second.row_mouse_up_outs));
            assert!(Rc::ptr_eq(&first.row_clicks, &second.row_clicks));
            assert!(Rc::ptr_eq(&first.children_height_reports, &second.children_height_reports));
            assert!(Rc::ptr_eq(&first.row_hovers[0], &second.row_hovers[0]));
            assert!(Rc::ptr_eq(&first.row_clicks[0], &second.row_clicks[0]));
            assert!(Rc::ptr_eq(&first.children_height_reports["branch"], &second.children_height_reports["branch"]));
            // Animation completion changes the projection even without a model mutation.
            let mut collapsed_projection = view.render_model(window, cx);
            collapsed_projection.nodes[1].children.clear();
            let collapsed_children = view.template_handlers(&collapsed_projection, cx);
            assert_eq!(collapsed_children.row_hovers.len(), first.row_hovers.len() - 1);
            assert!(!Rc::ptr_eq(&first.row_hovers, &collapsed_children.row_hovers));
            view.model.nodes.swap(0, 1);
            let model = view.render_model(window, cx);
            let reordered = view.template_handlers(&model, cx);
            assert!(!Rc::ptr_eq(&first.row_hovers[0], &reordered.row_hovers[0]));
            view.model.collapsed = true;
            let model = view.render_model(window, cx);
            let rail = view.template_handlers(&model, cx);
            assert!(!Rc::ptr_eq(&reordered.row_hovers[0], &rail.row_hovers[0]));
            assert_eq!(rail.row_bounds.len(), rail.row_hovers.len());
            assert!(rail.children_height_reports.is_empty());
            view.model.nodes.clear();
            let model = view.render_model(window, cx);
            let empty = view.template_handlers(&model, cx);
            assert!(empty.row_hovers.is_empty());
            assert!(view.row_handlers.borrow().as_ref().unwrap().handlers.row_hovers.is_empty());
        })
    });
}

#[cfg(all(test, feature = "test-support"))]
#[path = "perf_tests.rs"]
mod perf_tests;

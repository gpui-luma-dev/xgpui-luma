use crate::infra::item_tracker::ItemChange;
use crate::infra::focus_report::ReportsFocus as _;
use gpui::{
    App, Bounds, ClickEvent, Context, FocusOutEvent, KeyUpEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, SharedString, Window,
};

use super::super::model::{
    ControlGroupArrowAxis, ControlGroupFocusStrategy, ControlGroupFocusTarget, ControlGroupItemLike,
    ControlGroupStateMode, ControlSelectionMode,
};
use super::super::template::ControlGroupTemplateHandlers;
use super::selection::{
    ControlGroupDirection, compute_next_selected_ids, enabled_item_index_by_id, first_enabled_index,
    last_enabled_index, next_enabled_index, next_enabled_index_no_wrap, normalize_model, selected_ids_contain,
};
use super::{ControlGroupControl, ControlGroupEvent};
use crate::key_handling::{
    ActivateControl, SelectFirstItem, SelectLastItem, SelectNextItem, SelectNextRow, SelectPreviousItem,
    SelectPreviousRow,
};

impl<T> ControlGroupControl<T>
where
    T: ControlGroupItemLike + 'static,
{
    pub(super) fn template_handlers(&self, cx: &mut Context<Self>) -> ControlGroupTemplateHandlers {
        ControlGroupTemplateHandlers {
            item_bounds: (0..self.model.items.len())
                .map(|index| {
                    Box::new(cx.listener(move |this, bounds, _window, cx| {
                        this.handle_item_bounds(index, *bounds, cx);
                    })) as _
                })
                .collect(),
            item_hovers: (0..self.model.items.len())
                .map(|index| {
                    Box::new(cx.listener(move |this, hovered, _window, cx| {
                        this.handle_item_hover(index, *hovered, cx);
                    })) as _
                })
                .collect(),
            item_mouse_downs: (0..self.model.items.len())
                .map(|index| {
                    Box::new(cx.listener(move |this, event, window, cx| {
                        this.handle_item_mouse_down(index, event, window, cx);
                    })) as _
                })
                .collect(),
            item_mouse_ups: (0..self.model.items.len())
                .map(|_| Box::new(cx.listener(Self::handle_item_mouse_up)) as _)
                .collect(),
            item_mouse_up_outs: (0..self.model.items.len())
                .map(|_| Box::new(cx.listener(Self::handle_item_mouse_up)) as _)
                .collect(),
            item_clicks: (0..self.model.items.len())
                .map(|index| {
                    Box::new(cx.listener(move |this, event, _window, cx| {
                        this.handle_item_click(index, event, cx);
                    })) as _
                })
                .collect(),
        }
    }

    pub(super) fn can_use_item(&self, index: usize) -> bool {
        self.model.enabled && self.model.items.get(index).is_some_and(ControlGroupItemLike::is_enabled)
    }

    pub(super) fn active_index(&self) -> Option<usize> {
        enabled_item_index_by_id(&self.model.items, self.model.active_id.as_ref())
    }

    pub(super) fn commit_toggle_index(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        self.commit_toggle_index_with_modifiers(index, Modifiers::default(), cx)
    }

    pub(super) fn commit_toggle_index_with_modifiers(
        &mut self,
        index: usize,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_use_item(index) {
            return false;
        }

        let Some(item) = self.model.items.get(index) else {
            return false;
        };

        let item_id = item.id().clone();
        let current = self.model.effective_selected_ids();
        let next_selected_ids = if self.model.selection_mode == ControlSelectionMode::Multiple
            && !self.model.independent_toggles
            && !(modifiers.secondary(cx) || modifiers.shift)
        {
            vec![item.id().clone()]
        } else {
            compute_next_selected_ids(&self.model.items, current, self.model.selection_mode, index)
        };
        let selected = selected_ids_contain(&next_selected_ids, &item_id);

        if next_selected_ids == current {
            cx.emit(ControlGroupEvent::Activate { item_id: item_id });
            return false;
        }

        if self.model.state_mode == ControlGroupStateMode::Unmanaged {
            self.model.default_selected_ids = next_selected_ids.clone();
            normalize_model(&mut self.model);
        }

        self.sync_selection_transitions_to(&next_selected_ids);

        cx.emit(ControlGroupEvent::SelectionChanged {
            item_id: item_id.clone(),
            selected,
            selected_ids: next_selected_ids,
        });
        cx.emit(ControlGroupEvent::Activate { item_id: item_id });
        cx.notify();
        true
    }

    pub(super) fn focus_target_for_index(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<ControlGroupFocusTarget> {
        let item = self.model.items.get(index)?;
        let provider = self.model.focus_target_provider.as_ref()?;
        provider(item, window, cx)
    }

    pub(super) fn focus_item_for_strategy(&self, index: usize, window: &mut Window, cx: &mut App) {
        match self.model.focus_strategy {
            ControlGroupFocusStrategy::ActiveDescendant => {
                self.focus_handle.focus(window, cx);
            }
            ControlGroupFocusStrategy::RovingItemFocus => {
                if let Some(target) = self.focus_target_for_index(index, window, cx) {
                    target.focus_handle.focus(window, cx);
                } else {
                    self.focus_handle.focus(window, cx);
                }
            }
        }
    }

    pub(super) fn active_focus_target(&self, window: &mut Window, cx: &mut App) -> Option<ControlGroupFocusTarget> {
        let index = self.active_index()?;
        self.focus_target_for_index(index, window, cx)
    }

    pub(super) fn group_handles_arrow_action(
        &self,
        axis: ControlGroupArrowAxis,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.model.focus_strategy == ControlGroupFocusStrategy::ActiveDescendant {
            return true;
        }

        let Some(target) = self.active_focus_target(window, cx) else {
            return true;
        };

        if !target.focus_handle.is_focused(window) {
            return true;
        }

        !target.arrow_policy.child_owns_axis(axis)
    }

    pub(super) fn set_active_id_from_focus(&mut self, item_id: SharedString, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        if enabled_item_index_by_id(&self.model.items, Some(&item_id)).is_none() {
            return;
        }

        if self.model.active_id.as_ref() == Some(&item_id) {
            return;
        }

        self.model.active_id = Some(item_id.clone());
        cx.emit(ControlGroupEvent::ActiveItemChanged { item_id });
        cx.notify();
    }

    pub(super) fn clear_focus_subscriptions(&mut self) {
        self.focus_subscriptions.reset();
    }

    pub(super) fn clear_item_focus_subscriptions(&mut self) {
        self.item_focus_subscriptions.clear();
        self.item_focus_subscription_keys.clear();
    }

    pub(super) fn any_item_focus_target_focused(&self, window: &Window) -> bool {
        self.item_focus_subscription_keys.iter().any(|(_, focus_handle)| focus_handle.is_focused(window))
    }

    pub(super) fn ensure_item_focus_subscriptions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.focus_strategy != ControlGroupFocusStrategy::RovingItemFocus
            || self.model.focus_target_provider.is_none()
        {
            self.clear_item_focus_subscriptions();
            return;
        }

        let mut desired_keys = Vec::new();
        for index in 0..self.model.items.len() {
            let Some(item) = self.model.items.get(index) else {
                continue;
            };
            if !item.is_enabled() {
                continue;
            }
            if let Some(target) = self.focus_target_for_index(index, window, cx) {
                desired_keys.push((item.id().clone(), target.focus_handle));
            }
        }

        if desired_keys == self.item_focus_subscription_keys {
            return;
        }

        self.item_focus_subscriptions.clear();
        self.item_focus_subscription_keys = desired_keys;

        for (item_id, focus_handle) in self.item_focus_subscription_keys.clone() {
            self.item_focus_subscriptions.push(cx.on_focus_in(&focus_handle, window, {
                let item_id = item_id.clone();
                move |this, _window, cx| {
                    let focus_changed = this.emit_focus_changed(true, cx);
                    this.set_active_id_from_focus(item_id.clone(), cx);
                    if focus_changed {
                        cx.notify();
                    }
                }
            }));
            self.item_focus_subscriptions.push(cx.on_focus_out(
                &focus_handle,
                window,
                move |this, _: FocusOutEvent, window, cx| {
                    if !this.focus_handle.is_focused(window)
                        && !this.any_item_focus_target_focused(window)
                        && this.emit_focus_changed(false, cx)
                    {
                        cx.notify();
                    }
                },
            ));
        }
    }

    pub(super) fn set_active_index(
        &mut self,
        index: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_use_item(index) {
            return false;
        }

        let Some(item) = self.model.items.get(index) else {
            return false;
        };

        if self.model.active_id.as_ref().is_some_and(|active_id| active_id == item.id()) {
            return false;
        }

        let item_id = item.id().clone();
        self.model.active_id = Some(item_id.clone());
        cx.emit(ControlGroupEvent::ActiveItemChanged { item_id });
        if let Some(window) = window {
            self.focus_item_for_strategy(index, window, cx);
        }
        cx.notify();
        true
    }

    pub(super) fn handle_item_hover(&mut self, index: usize, hovered: bool, cx: &mut Context<Self>) {
        // Only a usable item can be entered; any item can be left.
        if hovered && !self.can_use_item(index) {
            return;
        }
        let Some(item_id) = self.model.items.get(index).map(|item| item.id().clone()) else {
            return;
        };
        let changes = self.items_pointer.hover(item_id, hovered);
        self.emit_item_changes(changes, cx);
    }

    pub(super) fn handle_item_bounds(&mut self, index: usize, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some(item) = self.model.items.get(index) else {
            return;
        };
        if self.item_bounds.len() != self.model.items.len() {
            self.item_bounds.resize(self.model.items.len(), None);
        }
        if self.item_bounds.get(index).copied().flatten() == Some(bounds) {
            return;
        }
        self.item_bounds[index] = Some(bounds);
        cx.emit(ControlGroupEvent::ItemBoundsChanged { item_id: item.id().clone(), bounds });
    }

    pub(super) fn handle_item_mouse_down(
        &mut self,
        index: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Right && self.can_use_item(index) {
            let item_id = self.model.items[index].id().clone();
            cx.emit(ControlGroupEvent::ItemContextRequested { item_id, position: event.position });
        }
        if event.button == MouseButton::Left && self.can_use_item(index) {
            // The mouse takes over from a held key.
            self.release_key(cx);
            let changes = self.items_pointer.press(self.model.items[index].id().clone());
            self.emit_item_changes(changes, cx);
            let changed = self.set_active_index(index, Some(window), cx);
            if !changed {
                self.focus_item_for_strategy(index, window, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn handle_item_mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let changes = self.items_pointer.release();
        self.emit_item_changes(changes, cx);
    }

    /// Report item hover and press changes, in the order the tracker made them, and redraw.
    pub(super) fn emit_item_changes(&mut self, changes: Vec<ItemChange<SharedString>>, cx: &mut Context<Self>) {
        if changes.is_empty() {
            return;
        }
        for change in changes {
            cx.emit(match change {
                ItemChange::Hovered { key, hovered } => ControlGroupEvent::ItemHoverChanged { item_id: key, hovered },
                ItemChange::Pressed { key, pressed } => {
                    ControlGroupEvent::ItemPressedChanged { item_id: key, pressed, key: self.key_held.clone() }
                }
            });
        }
        cx.notify();
    }

    pub(super) fn handle_item_click(&mut self, index: usize, event: &ClickEvent, cx: &mut Context<Self>) {
        if event.is_keyboard() {
            return;
        }

        self.commit_toggle_index_with_modifiers(index, event.modifiers(), cx);
    }

    pub(super) fn move_active(
        &mut self,
        direction: ControlGroupDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.model.enabled {
            return;
        }

        if let Some(next_index) = next_enabled_index(&self.model.items, self.active_index(), direction) {
            let changed = self.set_active_index(next_index, Some(window), cx);
            if changed && self.model.selection_follows_active {
                self.commit_toggle_index(next_index, cx);
            }
        }
    }

    pub(super) fn move_active_to_boundary(&mut self, first: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        let next_index = if first {
            first_enabled_index(&self.model.items)
        } else {
            last_enabled_index(&self.model.items)
        };

        if let Some(next_index) = next_index {
            let changed = self.set_active_index(next_index, Some(window), cx);
            if changed && self.model.selection_follows_active {
                self.commit_toggle_index(next_index, cx);
            }
        }
    }

    pub(super) fn handle_select_previous_item(
        &mut self,
        _: &SelectPreviousItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.group_handles_arrow_action(ControlGroupArrowAxis::Horizontal, window, cx) {
            self.move_active(ControlGroupDirection::Previous, window, cx);
        }
    }

    pub(super) fn handle_select_next_item(&mut self, _: &SelectNextItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.group_handles_arrow_action(ControlGroupArrowAxis::Horizontal, window, cx) {
            self.move_active(ControlGroupDirection::Next, window, cx);
        }
    }

    pub(super) fn handle_select_previous_row(
        &mut self,
        _: &SelectPreviousRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.group_handles_arrow_action(ControlGroupArrowAxis::Vertical, window, cx) {
            self.move_active(ControlGroupDirection::Previous, window, cx);
        }
    }

    pub(super) fn handle_select_next_row(&mut self, _: &SelectNextRow, window: &mut Window, cx: &mut Context<Self>) {
        if self.group_handles_arrow_action(ControlGroupArrowAxis::Vertical, window, cx) {
            self.move_active(ControlGroupDirection::Next, window, cx);
        }
    }

    pub(super) fn handle_select_first_item(
        &mut self,
        _: &SelectFirstItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.group_handles_arrow_action(ControlGroupArrowAxis::Horizontal, window, cx) {
            self.move_active_to_boundary(true, window, cx);
        }
    }

    pub(super) fn handle_select_last_item(&mut self, _: &SelectLastItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.group_handles_arrow_action(ControlGroupArrowAxis::Horizontal, window, cx) {
            self.move_active_to_boundary(false, window, cx);
        }
    }

    pub(super) fn handle_activate_control(
        &mut self,
        activate: &ActivateControl,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.model.enabled {
            return;
        }

        if let Some(index) = self.active_index() {
            if self.can_use_item(index) {
                let changes = self.items_pointer.press(self.model.items[index].id().clone());
                // Nothing changes while the key repeats, or while the mouse already holds the item.
                if !changes.is_empty() {
                    self.key_held = Some(activate.key.clone());
                    self.emit_item_changes(changes, cx);
                }
            }
            self.commit_toggle_index(index, cx);
        }
    }

    /// Any key: the activating one is not known here, and bindings can be changed.
    pub(super) fn handle_key_up(&mut self, _: &KeyUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.release_key(cx);
    }

    fn release_key(&mut self, cx: &mut Context<Self>) {
        if self.key_held.is_some() {
            // The release is reported with the key still held, then forgotten.
            let changes = self.items_pointer.release();
            self.emit_item_changes(changes, cx);
            self.key_held = None;
        }
    }

    pub(super) fn handle_group_focus_entry(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.emit_focus_changed(true, cx) {
            cx.notify();
        }
    }

    pub(super) fn handle_group_focus_out(&mut self, _: FocusOutEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The key's release goes wherever focus went.
        self.release_key(cx);
        if !self.any_item_focus_target_focused(window) && self.emit_focus_changed(false, cx) {
            cx.notify();
        }
    }

    pub(super) fn handle_group_next_focus(
        &mut self,
        _: &crate::focus::NextFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // GPUI stops an action here unless told otherwise; Tab the group does not use has to reach the focus
        // scope above, or focus can never leave the group.
        if self.model.focus_strategy != ControlGroupFocusStrategy::RovingItemFocus {
            cx.propagate();
            return;
        }

        if let Some(next_index) =
            next_enabled_index_no_wrap(&self.model.items, self.active_index(), ControlGroupDirection::Next)
        {
            let changed = self.set_active_index(next_index, Some(window), cx);
            if changed && self.model.selection_follows_active {
                self.commit_toggle_index(next_index, cx);
            }
            cx.stop_propagation();
        } else {
            cx.propagate();
        }
    }

    pub(super) fn handle_group_prev_focus(
        &mut self,
        _: &crate::focus::PreviousFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // GPUI stops an action here unless told otherwise; Tab the group does not use has to reach the focus
        // scope above, or focus can never leave the group.
        if self.model.focus_strategy != ControlGroupFocusStrategy::RovingItemFocus {
            cx.propagate();
            return;
        }

        if let Some(prev_index) =
            next_enabled_index_no_wrap(&self.model.items, self.active_index(), ControlGroupDirection::Previous)
        {
            let changed = self.set_active_index(prev_index, Some(window), cx);
            if changed && self.model.selection_follows_active {
                self.commit_toggle_index(prev_index, cx);
            }
            cx.stop_propagation();
        } else {
            // The previous tab stop in order is this group's own root, which hands focus straight back to the
            // item: step off the root first.
            self.focus_handle.focus(window, cx);
            window.focus_prev(cx);
        }
    }
}

#[cfg(all(test, feature = "test-support"))]
mod visual_event_tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::TestAppContext;

    use crate::controls::control_group::{ControlGroupControl, ControlGroupEvent, ControlGroupItem};

    /// Hover and press are reported item by item, the one left before the one entered, and disabling the
    /// group releases both (#397).
    #[test]
    fn hover_and_press_are_reported_left_before_entered() {
        let mut cx = TestAppContext::single();
        let group = cx.update(|cx| {
            ControlGroupControl::new("group")
                .items([ControlGroupItem::new("a"), ControlGroupItem::new("b")])
                .spawn(cx)
        });
        let events = Rc::new(RefCell::new(Vec::<String>::new()));
        let log = events.clone();
        cx.update(|cx| {
            cx.subscribe(&group, move |_, event: &ControlGroupEvent, _| match event {
                ControlGroupEvent::ItemHoverChanged { item_id, hovered } => {
                    log.borrow_mut().push(format!("hover {item_id} {hovered}"))
                }
                ControlGroupEvent::ItemPressedChanged { item_id, pressed, .. } => {
                    log.borrow_mut().push(format!("press {item_id} {pressed}"))
                }
                _ => {}
            })
            .detach()
        });
        group.update(&mut cx, |group, cx| {
            group.handle_item_hover(0, true, cx);
            group.handle_item_hover(1, true, cx);
            let changes = group.items_pointer.press("b".into());
            group.emit_item_changes(changes, cx);
            group.set_enabled(false, cx);
        });
        assert_eq!(
            *events.borrow(),
            ["hover a true", "hover a false", "hover b true", "press b true", "press b false", "hover b false"]
        );
    }
}

#[cfg(test)]
mod focus_strategy_tests {
    use gpui::{Context, FocusHandle, Focusable, Render, TestAppContext, Window, div, prelude::*, px};

    use crate::controls::control_group::{self, ControlGroup, ControlGroupFocusStrategy, ControlGroupItem};
    use crate::focus::LumaFocusScopeExt;

    /// A group, then something else to Tab to.
    struct Host {
        group: ControlGroup<ControlGroupItem>,
        scope: FocusHandle,
        after: FocusHandle,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .luma_focus_scope(&self.scope)
                .child(self.group.clone())
                .child(div().track_focus(&self.after).size(px(10.)))
        }
    }

    /// Keys, each with where focus is after it: the group's active item, or `None` past the group.
    type Steps = &'static [(&'static str, Option<&'static str>)];

    /// Where focus is after each key: on the group's active item, or past the group (#409).
    #[test]
    fn tab_leaves_an_active_descendant_group_and_walks_a_roving_one() {
        let cases: [(ControlGroupFocusStrategy, Steps); 2] = [
            (
                ControlGroupFocusStrategy::ActiveDescendant,
                &[("right", Some("b")), ("tab", None), ("shift-tab", Some("b"))],
            ),
            (
                ControlGroupFocusStrategy::RovingItemFocus,
                &[
                    ("tab", Some("b")),
                    ("tab", Some("c")),
                    ("tab", None),
                    ("shift-tab", Some("c")),
                    ("shift-tab", Some("b")),
                ],
            ),
        ];
        for (strategy, steps) in cases {
            let mut app = TestAppContext::single();
            app.update(|cx| {
                crate::focus::bind_default_focus_keys(cx);
                crate::key_handling::bind_default_control_keys(cx);
            });
            let (host, cx) = app.add_window_view(|window, cx| {
                window.activate_window();
                let group = control_group::new("focus")
                    .items(["a", "b", "c"].map(ControlGroupItem::new))
                    .focus_strategy(strategy)
                    .spawn(cx);
                group.read(cx).focus_handle(cx).focus(window, cx);
                Host { group, scope: cx.focus_handle(), after: cx.focus_handle().tab_stop(true) }
            });
            cx.run_until_parked();
            for (key, expected) in steps {
                cx.simulate_keystrokes(key);
                cx.run_until_parked();
                cx.update(|window, cx| {
                    let host = host.read(cx);
                    let at = if host.after.is_focused(window) {
                        None
                    } else {
                        assert!(host.group.read(cx).focus_handle(cx).is_focused(window), "{strategy:?} {key}");
                        host.group.read(cx).active_id().map(|id| id.to_string())
                    };
                    assert_eq!(at.as_deref(), *expected, "{strategy:?} {key}");
                });
            }
        }
    }
}

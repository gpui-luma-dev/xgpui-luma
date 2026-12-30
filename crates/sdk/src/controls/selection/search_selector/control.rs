use crate::infra::trigger::{TriggerOpenOn, TriggerToggle, toggle_on_click};
use crate::infra::focus_report::ReportsFocus as _;
#[cfg(all(test, feature = "test-support"))]
#[path = "click_tests.rs"]
mod click_tests;

use gpui::accesskit::Action;
use super::super::accessibility;
use crate::infra::popup_placement::PopupSpace;
use crate::infra::label::{ReadingDirection, UiText};
use super::super::item::SelectionItems;
use crate::infra::attachments::{AttachmentHost, AttachmentTarget};
use crate::style::PartRead;
use gpui::{
    Bounds, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent,
    MouseDownEvent, Pixels, Render, ScrollEvent, SharedString, Subscription, TextRun, Window, div, font, prelude::*,
    px,
};

use crate::controls::selector_list::{SelectorPanelClickHandler, SelectorPanelHoverHandler, fit_list_popup};
use crate::motion::DisclosureMotion;
use crate::controls::selector::SelectorVisualState;
use crate::infra::interaction::ControlInteraction;

use crate::controls::popup_scroll_surface::PopupScrollSurface;
use crate::motion::overlay_presence::OverlayPresence;
use crate::controls::scrollbar::ScrollbarEvent;
use crate::controls::textfield::TextFieldState;
use crate::theme::observe_theme_revision;

use super::behavior::{SelectionBehavior, SelectionEvent, SelectionStatus, SubmitResult};
use super::item_template::SearchSelectorItemTemplate;
use super::model::SearchSelectorBuilder;
use super::panel_template::{SearchSelectorPanelRenderModel, SearchSelectorPanelTemplate};
use super::template::{
    SearchSelectorItemsRenderModel, SearchSelectorItemsTemplate, SearchSelectorItemsTemplateHandlers,
    SearchSelectorRenderModel, SearchSelectorTemplate, SearchSelectorTemplateHandlers,
};
use super::text_selection::{self, TextSelectionEvent};

#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum SearchSelectorEvent {
    /// The pointer moved onto (`hovered`) or off the control.
    HoverChanged {
        hovered: bool,
    },
    QueryChanged {
        query: SharedString,
    },
    /// The highlight in the open list moved; `None` when nothing is highlighted or the list closes.
    ActiveItemChanged {
        item_id: Option<SharedString>,
    },
    /// The stable item ID and a snapshot of its display text at selection.
    Select {
        item_id: SharedString,
        label: SharedString,
    },
    /// An exact completion with the same ID and display text contract as [`Self::Select`].
    Complete {
        item_id: SharedString,
        label: SharedString,
    },
    Clear,
    FocusChanged {
        focused: bool,
    },
    OpenChanged {
        open: bool,
    },
    Dismiss,
}

pub type SearchSelector = Entity<SearchSelectorControl>;

pub struct SearchSelectorControl {
    popup_search_textfield: text_selection::TextSelection,
    popup_surface: PopupScrollSurface,
    model: super::model::SearchSelectorModel,
    attachments: AttachmentHost,
    behavior: SelectionBehavior,
    interaction: ControlInteraction,
    trigger_bounds: Option<Bounds<Pixels>>,
    presence: OverlayPresence,
    last_event: SharedString,
    focus_report: crate::infra::focus_report::FocusReport,
    last_keyboard_event: SharedString,
    committed_selection: Option<usize>,
    trigger_toggle_pending: bool,
    disclosure_transition: DisclosureMotion,
    _subscriptions: Vec<Subscription>,
    reported_highlight: Option<SharedString>,
}

impl EventEmitter<SearchSelectorEvent> for SearchSelectorControl {}

impl SearchSelectorControl {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        id: impl Into<SharedString>,
        items: impl IntoIterator<Item = super::behavior::SelectionItem>,
    ) -> SearchSelectorBuilder {
        SearchSelectorBuilder::new(id, items)
    }

    crate::presence_policy!(presence, disclosure_transition);

    crate::motion_snapshot!(super::SearchSelectorMotion, model.motion);

    pub(crate) fn from_builder(builder: SearchSelectorBuilder, cx: &mut Context<Self>) -> Self {
        let mut builder = builder;
        builder.model.motion.freeze();
        let motion = builder.model.motion.profile().clone();
        let motion_enabled = builder.model.motion.enabled();
        let model = builder.model;
        let enabled = model.enabled;

        let popup_search_textfield = text_selection::new(format!("{}-popup-search", model.id))
            .placeholder(model.search_placeholder.clone())
            .enabled(model.enabled)
            .full_width(true)
            .clean_on_escape(model.clean_on_escape)
            .propagate_home_end_to_parent(true)
            .overrides(search_field_overrides(&model))
            .template(model.textfield_template.clone());
        let popup_search_textfield = match builder.search_aria_label {
            Some(label) => popup_search_textfield.aria_label(label),
            None => popup_search_textfield,
        }
        .spawn(cx);

        let mut popup_surface =
            PopupScrollSurface::new(format!("{}-popup-surface", model.id), model.scrollbar_template.clone(), cx);
        popup_surface.set_scrolling_enabled(model.scrolling);

        let subscriptions = vec![
            cx.observe_self(Self::report_highlight),
            cx.subscribe(&popup_search_textfield, |this, _, event: &crate::controls::textfield::TextFieldEvent, cx| {
                if let Some(event) = text_selection::map_event(event) {
                    this.handle_popup_search_event(event, cx);
                }
            }),
            cx.subscribe(&popup_surface.scrollbar(), |this, _, event: &ScrollbarEvent, cx| {
                if let ScrollbarEvent::ValueChanged { value } = event {
                    this.popup_surface.set_vertical_offset(*value, cx);
                    cx.notify();
                }
            }),
            observe_theme_revision(cx, |_, cx| cx.notify()),
        ];

        let committed_selection =
            builder.initial_selected_id.as_ref().and_then(|selected_id| model.items.index_by_id(selected_id));

        Self {
            popup_search_textfield,
            popup_surface,
            model,
            attachments: AttachmentHost::with_accessible_role(gpui::Role::ComboBox),
            behavior: SelectionBehavior::new(),
            interaction: ControlInteraction::new(enabled, cx),
            trigger_bounds: None,
            presence: OverlayPresence::with_motion(false, motion_enabled, motion.presence.clone()),
            last_event: SharedString::from("none"),
            focus_report: Default::default(),
            last_keyboard_event: SharedString::from("none"),
            committed_selection,
            trigger_toggle_pending: false,
            disclosure_transition: DisclosureMotion::with_transition(0.0, motion_enabled, motion.disclosure.clone()),
            _subscriptions: subscriptions,
            reported_highlight: None,
        }
    }

    pub fn selected_id(&self) -> Option<&SharedString> {
        self.committed_selection.and_then(|index| self.model.items.get(index)).map(|item| &item.id)
    }

    pub fn set_selected_id(&mut self, item_id: impl Into<SharedString>, cx: &mut Context<Self>) -> bool {
        let item_id = item_id.into();
        let next = self.model.items.index_by_id(&item_id);
        let changed = self.committed_selection != next;
        self.committed_selection = next;
        if changed {
            cx.notify();
        }
        changed
    }

    pub fn set_items(
        &mut self,
        items: impl IntoIterator<Item = super::behavior::SelectionItem>,
        cx: &mut Context<Self>,
    ) {
        let selected = self.selected_id().cloned();
        self.model.items = SelectionItems::plain(items);
        self.items_changed(selected, cx);
    }

    /// Replace localized rows by stable ID, retaining the current selection and any open search.
    pub fn set_selector_items(
        &mut self,
        items: impl IntoIterator<Item = crate::controls::selector::SelectorItem>,
        cx: &mut Context<Self>,
    ) {
        let selected = self.selected_id().cloned();
        self.model.items = SelectionItems::from_selector_items(items);
        self.items_changed(selected, cx);
    }

    fn items_changed(&mut self, selected: Option<SharedString>, cx: &mut Context<Self>) {
        self.committed_selection = selected.as_ref().and_then(|id| self.model.items.index_by_id(id));
        if self.behavior.state.open {
            self.model.items.resolve_labels(cx);
            self.filter_popup(self.behavior.state.query.clone(), cx);
        } else {
            self.behavior.apply(SelectionEvent::Clear, &self.model.items);
        }
        cx.notify();
    }

    /// Replace or clear the accessible trigger name without changing the selection.
    pub fn set_aria_label(&mut self, label: Option<UiText>, cx: &mut Context<Self>) {
        self.model.aria_label = label;
        cx.notify();
    }

    /// Replace or clear the accessible search field name without resetting its query.
    pub fn set_search_aria_label(&mut self, label: Option<UiText>, cx: &mut Context<Self>) {
        self.popup_search_textfield.update(cx, |field, cx| field.set_aria_label(label, cx));
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<UiText>, cx: &mut Context<Self>) {
        self.model.placeholder = placeholder.into();
        cx.notify();
    }

    fn handle_popup_search_event(&mut self, event: TextSelectionEvent, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        match event {
            TextSelectionEvent::Change { value } => {
                let query = SharedString::from(value);
                self.filter_popup(query.clone(), cx);
                self.last_event = SharedString::from("search:change");
                cx.emit(SearchSelectorEvent::QueryChanged { query });
                cx.notify();
            }
            TextSelectionEvent::Submit { value } => {
                self.last_event = SharedString::from(format!("search:submit:{value}"));
                let result = self.behavior.apply(SelectionEvent::Submit, &self.model.items);
                self.handle_submit_result(result, cx);
            }
            TextSelectionEvent::FocusEnter => {
                self.behavior.state.focused = true;
                self.emit_focus_changed(true, cx);
                self.filter_popup(self.behavior.state.query.clone(), cx);
                cx.notify();
            }
            TextSelectionEvent::FocusLeave => {
                let was_open = self.behavior.state.open;
                if self.trigger_toggle_pending && was_open {
                    // Trigger mouse-down moves focus away from the popup before the
                    // trigger click arrives. Preserve the open state so that click
                    // can perform the intended close instead of reopening it.
                    self.behavior.state.focused = false;
                } else {
                    self.behavior.apply(SelectionEvent::Blur, &self.model.items);
                }
                self.emit_focus_changed(self.behavior.state.focused, cx);
                if was_open && !self.trigger_toggle_pending {
                    self.emit_open_changed_if_needed(was_open, true, cx);
                }
                cx.notify();
            }
        }
    }

    fn handle_submit_result(&mut self, result: SubmitResult, cx: &mut Context<Self>) {
        match result {
            SubmitResult::None => {
                self.last_event = SharedString::from("submit:no-match");
                // Submitting an empty result must leave the query editable.
                self.behavior.state.open = true;
                cx.notify();
            }
            SubmitResult::Select { index, exact_complete } => {
                self.select_item(index, exact_complete, cx);
            }
        }
    }

    // The popup input is a filter. Its matches never replace the committed trigger value.
    fn filter_popup(&mut self, query: SharedString, cx: &mut Context<Self>) {
        let was_open = self.behavior.state.open;
        self.behavior.set_query(query, &self.model.items);
        let state = &mut self.behavior.state;
        if state.query.trim().is_empty() {
            state.filtered.extend(0..self.model.items.len());
            state.highlighted_filtered = self.model.items.iter().position(|item| item.enabled);
            state.status = SelectionStatus::Searching;
        }
        state.open = true;
        self.emit_open_changed_if_needed(was_open, false, cx);
        self.sync_popup_highlight_visibility(cx);
    }

    fn clear_popup_search(&mut self, cx: &mut Context<Self>) {
        self.behavior.apply(SelectionEvent::Clear, &self.model.items);
        self.popup_search_textfield.update(cx, |textfield, cx| textfield.set_value("", cx));
    }

    fn select_item(&mut self, index: usize, exact_complete: bool, cx: &mut Context<Self>) {
        let item = &self.model.items[index];
        let item_id = item.id.clone();
        let label = item.label_text().clone();
        let was_open = self.behavior.state.open;

        self.behavior.select_index(index);
        self.committed_selection = Some(index);
        self.last_event = SharedString::from(format!("select:{label}"));

        self.clear_popup_search(cx);
        self.emit_open_changed_if_needed(was_open, false, cx);

        if exact_complete {
            cx.emit(SearchSelectorEvent::Complete { item_id, label });
        } else {
            cx.emit(SearchSelectorEvent::Select { item_id, label });
        }
        cx.notify();
    }

    fn close_popup(&mut self, cx: &mut Context<Self>) {
        let was_open = self.behavior.state.open;
        self.behavior.state.open = false;
        self.behavior.state.highlighted_filtered = None;
        self.clear_popup_search(cx);
        self.emit_open_changed_if_needed(was_open, true, cx);
        cx.notify();
    }

    fn handle_item_hover(&mut self, index: usize, hovered: bool, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        let enabled_item = self
            .behavior
            .state
            .filtered
            .get(index)
            .and_then(|item_index| self.model.items.get(*item_index))
            .is_some_and(|item| item.enabled);

        if hovered && enabled_item && self.behavior.state.open {
            self.behavior.state.highlighted_filtered = Some(index);
            self.sync_popup_highlight_visibility(cx);
            cx.notify();
        }
    }

    fn handle_item_click(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled || !self.behavior.state.open {
            return;
        }

        if let Some(item_index) = self.model.items.index_by_id(id)
            && self.behavior.state.filtered.contains(&item_index)
            && self.model.items[item_index].enabled
        {
            self.select_item(item_index, false, cx);
            self.restore_trigger_focus(window, cx);
        }
    }

    fn popup_page_size(&self) -> usize {
        self.popup_surface.visible_row_count().clamp(1, 14)
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        self.last_keyboard_event = SharedString::from(format!("key:{}", event.keystroke.key));

        if event.keystroke.modifiers.control || event.keystroke.modifiers.secondary(cx) {
            return;
        }

        match event.keystroke.key.as_str() {
            "escape" => {
                let was_open = self.behavior.state.open;
                self.behavior.apply(SelectionEvent::Escape, &self.model.items);
                self.emit_open_changed_if_needed(was_open, true, cx);
                self.restore_trigger_focus(window, cx);
                cx.notify();
                window.prevent_default();
                cx.stop_propagation();
            }
            "enter" | "space" | "down" | "arrowdown" if !self.behavior.state.open => {
                self.open_popup_with_all_items(cx);
                self.focus_popup_search(window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            "down" | "arrowdown" => {
                if !self.behavior.state.filtered.is_empty() {
                    self.behavior.apply(SelectionEvent::MoveNext, &self.model.items);
                    self.sync_popup_highlight_visibility(cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            "up" | "arrowup" if self.behavior.state.open && !self.behavior.state.filtered.is_empty() => {
                self.behavior.apply(SelectionEvent::MovePrevious, &self.model.items);
                self.sync_popup_highlight_visibility(cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            key if self.behavior.navigate_list(key, &self.model.items, self.popup_page_size()) => {
                self.sync_popup_highlight_visibility(cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            "enter" if self.behavior.state.open => {
                let result = self.behavior.apply(SelectionEvent::Submit, &self.model.items);
                self.handle_submit_result(result, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            _ => {}
        }
        if !self.behavior.state.open {
            self.restore_trigger_focus(window, cx);
        }
    }

    fn open_popup_with_all_items(&mut self, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        self.model.items.resolve_labels(cx);
        self.popup_search_textfield.update(cx, |textfield, cx| textfield.set_value("", cx));
        self.filter_popup(SharedString::default(), cx);
        cx.notify();
    }

    fn accessible_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }
        match (action, self.behavior.state.open) {
            (Action::Click | Action::Expand, false) => {
                self.open_popup_with_all_items(cx);
                self.focus_popup_search(window, cx);
            }
            (Action::Click | Action::Collapse, true) => {
                self.close_popup(cx);
                self.restore_trigger_focus(window, cx);
            }
            _ => {}
        }
    }

    fn handle_trigger_click(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.trigger_toggle_pending = false;
        // Always on click: opening moves focus into the popup's search field.
        match toggle_on_click(TriggerOpenOn::Click, event, self.model.enabled, self.behavior.state.open) {
            Some(TriggerToggle::Close) => self.close_popup(cx),
            Some(TriggerToggle::Open) => {
                self.open_popup_with_all_items(cx);
                self.focus_popup_search(window, cx);
            }
            None => return,
        }
        cx.stop_propagation();
    }

    fn handle_trigger_hover(&mut self, hovered: &bool, _window: &mut Window, cx: &mut Context<Self>) {
        if self.interaction.handle_hover(*hovered) {
            cx.emit(SearchSelectorEvent::HoverChanged { hovered: self.interaction.hovered() });
            cx.notify();
        }
    }

    fn handle_trigger_mouse_down(&mut self, _event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.trigger_toggle_pending = self.behavior.state.open;
        if self.interaction.handle_mouse_down(self.model.enabled, window, cx) {
            cx.notify();
        }
    }

    fn handle_trigger_mouse_up(&mut self, _event: &gpui::MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.interaction.handle_mouse_up() {
            cx.notify();
        }
    }

    fn handle_trigger_mouse_up_out(
        &mut self,
        _event: &gpui::MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.trigger_toggle_pending = false;
        if self.interaction.handle_mouse_up() {
            cx.notify();
        }
    }

    fn handle_trigger_bounds(&mut self, bounds: &Bounds<Pixels>, _window: &mut Window, _cx: &mut Context<Self>) {
        self.trigger_bounds = Some(*bounds);
    }

    /// Update popup wheel without rebuilding its editor or selection.
    pub fn set_wheel_scroll_policy(&mut self, policy: crate::interaction::WheelScrollPolicy, cx: &mut Context<Self>) {
        self.model.scroll_interaction.wheel = policy;
        cx.notify();
    }

    /// Update popup boundary without rebuilding its editor or selection.
    pub fn set_scroll_boundary_policy(
        &mut self,
        policy: crate::interaction::ScrollBoundaryPolicy,
        cx: &mut Context<Self>,
    ) {
        self.model.scroll_interaction.boundary = policy;
        cx.notify();
    }

    /// Update popup focus_scope without rebuilding its editor or selection.
    pub fn set_wheel_focus_scope(&mut self, policy: crate::interaction::WheelFocusScope, cx: &mut Context<Self>) {
        self.model.scroll_interaction.focus_scope = policy;
        cx.notify();
    }

    fn handle_popup_scroll_wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        use gpui::Focusable;
        if !self.model.enabled || !self.behavior.state.open || self.behavior.state.filtered.is_empty() {
            return;
        }
        let policy = self.model.scroll_interaction;
        let owner = self.popup_search_textfield.read(cx).focus_handle(cx);
        let bar = self.popup_surface.scrollbar().read(cx).focus_handle(cx);
        if !policy.wheel.accepts(policy.focus_scope.focused(&owner, Some(&bar), window, cx)) {
            return;
        }
        if crate::interaction::wheel_delta(event, px(20.0), false).is_none() {
            return;
        }
        let moved = self.popup_surface.scroll_wheel(event, cx);
        if moved {
            cx.notify();
        }
        if policy.boundary.consumes(moved) {
            cx.stop_propagation();
        }
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.model.enabled == enabled {
            return;
        }

        self.model.enabled = enabled;
        let was_hovered = self.interaction.hovered();
        self.interaction.set_enabled(enabled);
        if was_hovered && !self.interaction.hovered() {
            cx.emit(SearchSelectorEvent::HoverChanged { hovered: false });
        }
        self.popup_search_textfield.update(cx, |textfield, cx| textfield.set_enabled(enabled, cx));
        if !enabled {
            let was_open = self.behavior.state.open;
            self.behavior.state.open = false;
            self.behavior.state.highlighted_filtered = None;
            self.clear_popup_search(cx);
            self.emit_open_changed_if_needed(was_open, false, cx);
        }
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.model.invalid != invalid {
            self.model.invalid = invalid;
            cx.notify();
        }
    }

    pub fn set_template(&mut self, template: std::sync::Arc<dyn SearchSelectorTemplate>, cx: &mut Context<Self>) {
        self.model.template = template;
        cx.notify();
    }

    /// Replace the trigger's theme (its hover, pressed, focus, disabled, invalid, open and selected looks),
    /// e.g. to rebind it to a look's `selector.lss`.
    pub fn set_selector_theme(
        &mut self,
        theme: std::sync::Arc<dyn crate::controls::selector::SelectorTheme>,
        cx: &mut Context<Self>,
    ) {
        self.model.selector_theme = theme;
        cx.notify();
    }

    /// Replace the popup search field's template, e.g. to rebind it to a look's `textfield.lss`.
    pub fn set_textfield_template(
        &mut self,
        template: std::sync::Arc<dyn crate::controls::textfield::TextFieldTemplate>,
        cx: &mut Context<Self>,
    ) {
        self.model.textfield_template = template.clone();
        self.popup_search_textfield.update(cx, |textfield, cx| textfield.set_template(template, cx));
        cx.notify();
    }

    #[deprecated(note = "Prefer set_panel_template(...) + set_item_template(...)")]
    pub fn set_items_template(
        &mut self,
        template: std::sync::Arc<dyn SearchSelectorItemsTemplate>,
        cx: &mut Context<Self>,
    ) {
        self.model.items_template = template;
        cx.notify();
    }

    pub fn set_panel_template(
        &mut self,
        template: std::sync::Arc<dyn SearchSelectorPanelTemplate>,
        cx: &mut Context<Self>,
    ) {
        self.model.panel_template = template;
        cx.notify();
    }

    /// Replace where the popup panel's style comes from, e.g. to rebind it to a look's `floating_menu.lss`.
    pub fn set_popup_menu(&mut self, menu: crate::controls::popup_menu::MenuSource, cx: &mut Context<Self>) {
        self.model.popup_menu = menu;
        cx.notify();
    }

    pub fn set_item_template(
        &mut self,
        template: Option<SearchSelectorItemTemplate<super::behavior::SelectionItem>>,
        cx: &mut Context<Self>,
    ) {
        self.model.item_template = template;
        cx.notify();
    }

    /// The highlight moves from many places, all of which redraw, so it is reported from here.
    fn report_highlight(&mut self, cx: &mut Context<Self>) {
        let item_id = self.behavior.highlighted_id(&self.model.items);
        if self.reported_highlight != item_id {
            self.reported_highlight = item_id.clone();
            cx.emit(SearchSelectorEvent::ActiveItemChanged { item_id });
        }
    }

    fn sync_popup_highlight_visibility(&self, cx: &mut Context<Self>) {
        if !self.behavior.state.open {
            return;
        }

        if let Some(visible_index) = self.behavior.state.highlighted_filtered {
            self.popup_surface.ensure_item_visible(visible_index, cx);
        }
    }

    fn sync_disabled_state(&mut self, cx: &mut Context<Self>) {
        if self.model.enabled || !self.behavior.state.open {
            return;
        }

        self.close_popup(cx);
    }

    fn emit_open_changed_if_needed(&mut self, was_open: bool, dismissed: bool, cx: &mut Context<Self>) -> bool {
        if was_open == self.behavior.state.open {
            return false;
        }

        self.presence.set_open(self.behavior.state.open);
        self.disclosure_transition.set_target(if self.behavior.state.open { 1.0 } else { 0.0 });

        cx.emit(SearchSelectorEvent::OpenChanged { open: self.behavior.state.open });
        if dismissed && !self.behavior.state.open {
            cx.emit(SearchSelectorEvent::Dismiss);
        }
        true
    }

    fn restore_trigger_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.enabled && self.popup_search_textfield.read(cx).focus_handle(cx).is_focused(window) {
            self.interaction.focus_handle().focus(window, cx);
        }
    }

    fn focus_popup_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus_handle = self.popup_search_textfield.read(cx).focus_handle(cx);
        focus_handle.focus(window, cx);
    }
}

impl Focusable for SearchSelectorControl {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.interaction.focus_handle().clone()
    }
}

impl SearchSelectorControl {
    fn trigger_root(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        self.disclosure_transition.sync();
        self.disclosure_transition.schedule_frame(window, cx);
        self.presence.sync();
        self.presence.schedule_frame(window, cx);
        self.sync_disabled_state(cx);
        if !self.model.enabled && self.interaction.focus_handle().contains_focused(window, cx) {
            window.blur(cx);
        } else if !self.behavior.state.open {
            self.restore_trigger_focus(window, cx);
        }

        let trigger_focused = self.interaction.focus_handle().is_focused(window);
        let autocomplete_style = self.model.autocomplete_theme.style().resolve(&[], 1.0);
        let autocomplete = autocomplete_style.root();
        let (status_color, muted_text_color) = (autocomplete.color("status"), autocomplete.color("muted_text"));
        let direction = ReadingDirection::of(cx);
        let menu = (self.model.popup_menu)().reading_direction(direction);
        let geometry = crate::theme::stylesheet::SearchSelectorGeometry::of_menu(&menu);
        let mut panel = crate::controls::selector_list::PanelGeometry::of(&menu);
        let placeholder = self.model.placeholder.resolve(cx);
        if self.behavior.state.open && self.model.items.resolve_labels(cx) {
            self.filter_popup(self.behavior.state.query.clone(), cx);
            self.report_highlight(cx);
        }
        let selected_label = self.committed_selection.map(|index| self.model.items.title(index, cx));

        let minimum_trigger_width = {
            let textfield_style = self.model.textfield_template.resolve_style(
                TextFieldState::default(),
                true,
                &crate::style::lss::Overrides::new(),
            );
            let textfield_look = textfield_style.root();
            let textfield_typography = textfield_look.typography(14.0, 20.0);
            let mut text_font = font(".SystemUIFont");
            text_font.weight = textfield_typography.weight;
            let placeholder_run = TextRun {
                len: placeholder.len(),
                font: text_font,
                color: muted_text_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let placeholder_line = window.text_system().shape_line(
                placeholder.clone(),
                px(textfield_typography.size),
                &[placeholder_run],
                None,
            );
            let placeholder_width = placeholder_line.width().as_f32();

            let textfield_side_padding =
                (textfield_look.number("padding_x") * 2.0) + textfield_look.number("border_width");
            let search_icon_width = geometry.search_icon_width + geometry.trigger_icon_extra_width;
            let spacing = geometry.trigger_extra_gap;

            px(textfield_side_padding + placeholder_width + search_icon_width + spacing)
        };

        let visible_indices = self.behavior.state.filtered.clone();

        let item_hovers = (0..visible_indices.len())
            .map(|index| {
                Box::new(cx.listener(move |this, hovered, _window, cx| {
                    this.handle_item_hover(index, *hovered, cx);
                })) as SelectorPanelHoverHandler
            })
            .collect::<Vec<_>>();

        let item_clicks = visible_indices
            .iter()
            .map(|&source| {
                // A deferred accessibility action may arrive after the query changed.
                let id = self.model.items[source].id.clone();
                Box::new(cx.listener(move |this, _event, window, cx| {
                    this.handle_item_click(&id, window, cx);
                })) as SelectorPanelClickHandler
            })
            .collect::<Vec<_>>();

        let (status_label, status_detail) = if self.model.debug_status {
            (
                SharedString::from(format!("status: {}", self.behavior.state.status.label())),
                SharedString::from(format!(
                    "selected: {} | matches: {} | last: {} | keyboard: {}",
                    selected_label.as_deref().unwrap_or("none"),
                    self.behavior.state.filtered.len(),
                    self.last_event,
                    self.last_keyboard_event
                )),
            )
        } else {
            (SharedString::default(), SharedString::default())
        };

        let popup_content = if self.model.enabled && self.presence.should_paint() {
            // The field's size follows the current theme, which may have changed since it was made.
            let overrides = search_field_overrides(&self.model);
            self.popup_search_textfield.update(cx, |field, cx| field.set_overrides(overrides, cx));
            let list_id = SharedString::from("search-selector-menu");
            let style = crate::controls::floating_menu::MenuStyle::resolve(&menu);
            panel.item_height = super::super::filtered_list::row_height(&style, &self.model.items, &visible_indices);
            let row_height = px(panel.item_height);
            let content_top_padding = px(panel.padding);
            let item_count = visible_indices.len();
            let min_visible_rows = self.model.min_visible_rows.max(1);
            let max_visible_rows = self.model.max_visible_rows.max(min_visible_rows);
            // Filling the viewport, the popup asks for every row; otherwise for its row limit.
            let fill = self.model.fill_popup_viewport;
            let wanted_rows = if fill {
                item_count.max(min_visible_rows)
            } else {
                item_count.max(1).clamp(min_visible_rows, max_visible_rows)
            };
            let fit = self.trigger_bounds.map(|trigger| {
                fit_list_popup(
                    trigger,
                    trigger.size.width,
                    &panel,
                    px(geometry.search_chrome_height),
                    wanted_rows,
                    PopupSpace::of(window, cx),
                )
            });
            let popup_placement = fit.map(|fit| fit.placement);
            let effective_max_visible_rows = match fit {
                Some(fit) if fill => fit.max_rows.max(min_visible_rows),
                Some(fit) => max_visible_rows.min(fit.max_rows),
                None => max_visible_rows,
            };
            let min_visible_rows = min_visible_rows.min(effective_max_visible_rows);
            let visible_rows = item_count.max(1).clamp(min_visible_rows, effective_max_visible_rows) as f32;
            let viewport_height = px((panel.padding * 2.0) + (panel.item_height * visible_rows));
            let allow_scrolling = self.model.scrolling && item_count > effective_max_visible_rows;

            self.popup_surface.set_scrolling_enabled(allow_scrolling);
            self.popup_surface.configure(item_count.max(1), row_height, content_top_padding, viewport_height);
            self.popup_surface.sync(cx);

            let list_content = if visible_indices.is_empty() {
                super::super::filtered_list::render_empty_status(
                    "search-selector-empty",
                    self.model.no_matches_text.resolve(cx),
                    &panel,
                    muted_text_color,
                    direction,
                    self.behavior.state.open,
                )
            } else {
                self.model
                    .items_template
                    .render(
                        &SearchSelectorItemsRenderModel {
                            trailing_icon_size: geometry.trailing_icon_size,
                            menu_id: &list_id,
                            search_selector_id: &self.model.id,
                            items: &self.model.items,
                            visible_indices: &visible_indices,
                            selected_source_index: self.committed_selection,
                            active_visible_index: self.behavior.state.highlighted_filtered,
                            open: self.behavior.state.open,
                            enabled: self.model.enabled,
                            item_template: self.model.item_template.as_ref(),
                            menu: menu.clone(),
                        },
                        SearchSelectorItemsTemplateHandlers { item_hovers, item_clicks },
                        cx,
                    )
                    .into_any_element()
            };

            let panel_content = self.model.panel_template.render(
                SearchSelectorPanelRenderModel {
                    geometry,
                    id: &self.model.id,
                    items: &self.model.items,
                    visible_indices: &visible_indices,
                    selected_source_index: self.committed_selection,
                    active_visible_index: self.behavior.state.highlighted_filtered,
                    open: self.behavior.state.open,
                    enabled: self.model.enabled,
                    item_template: self.model.item_template.as_ref(),
                    popup_bounds: self.trigger_bounds,
                    popup_placement,
                    popup_menu: menu.clone(),
                    search_content: Some(self.popup_search_textfield.clone().into_any_element()),
                    list_content: self
                        .popup_surface
                        .render_with_scroll_wheel(list_content, cx.listener(Self::handle_popup_scroll_wheel)),
                },
                cx,
            );

            Some(panel_content)
        } else {
            None
        };

        let handlers = SearchSelectorTemplateHandlers {
            key_down: Box::new(cx.listener(Self::handle_key_down)),
            // The popup surface owns wheel dispatch, even outside the trigger bounds.
            scroll_wheel: Box::new(|_, _, _| {}),
            trigger_click: Box::new(cx.listener(Self::handle_trigger_click)),
            trigger_hover: Box::new(cx.listener(Self::handle_trigger_hover)),
            trigger_mouse_down: Box::new(cx.listener(Self::handle_trigger_mouse_down)),
            trigger_mouse_up: Box::new(cx.listener(Self::handle_trigger_mouse_up)),
            trigger_mouse_up_out: Box::new(cx.listener(Self::handle_trigger_mouse_up_out)),
            trigger_bounds: Box::new(cx.listener(Self::handle_trigger_bounds)),
        };

        let interaction_state = self.interaction.render_state(self.model.enabled, window);
        let visual_state = SelectorVisualState {
            interaction: interaction_state,
            open: self.behavior.state.open,
            selected: self.committed_selection.is_some(),
            invalid: self.model.invalid,
        };
        let trigger = crate::controls::selector::resolve_selector_trigger(
            &self.model.selector_theme.style().reading_direction(direction),
            self.model.trigger_style,
            visual_state,
            1.0,
        );
        let trigger_label = selected_label.unwrap_or(placeholder);
        let render_model = SearchSelectorRenderModel {
            icons: self.model.icons.clone(),
            geometry,
            id: self.model.id.clone(),
            trigger_label_is_placeholder: !visual_state.selected,
            trigger_label: trigger_label.clone(),
            trigger_state: TextFieldState {
                hovered: interaction_state.hovered,
                focused: self.behavior.state.open || trigger_focused,
                // Open, the trigger is a field being typed in, so it shows focus however it got it.
                focus_visible: self.behavior.state.open || crate::infra::state::focus_visible(trigger_focused, window),
                invalid: self.model.invalid,
                ..TextFieldState::default()
            },
            trigger,
            without_elevation: self.model.without_elevation,
            trigger_typography_override: None,
            enabled: self.model.enabled,
            full_width: self.model.full_width,
            minimum_trigger_width,
            status_label,
            status_detail,
            status_color: status_color,
            muted_text_color: muted_text_color,
            popup_content,
            presence: self.presence.clone(),
            disclosure_progress: self.disclosure_transition.progress(),
        };

        let mut tip_state = self.interaction.attachment_state(self.model.enabled, window);
        tip_state.disabled |= self.behavior.state.open;
        let root = self.model.template.render(render_model, handlers, window, cx);
        let root = self.attachments.render(root, tip_state, cx);
        accessibility::trigger(
            root,
            self.model.aria_label.as_ref(),
            trigger_label,
            visual_state,
            cx,
            Self::accessible_action,
        )
    }
}

impl Render for SearchSelectorControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = self.trigger_root(window, cx);
        div()
            .when(self.model.full_width, |root| root.w_full().h_full())
            .child(
                root.when(self.model.enabled, |root| root.track_focus(self.interaction.focus_handle()))
                    .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if this.behavior.state.open && event.keystroke.key == "escape" {
                            this.handle_key_down(event, window, cx);
                        }
                    })),
            )
            .into_any_element()
    }
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn escape_from_popup_search_restores_trigger_focus() {
    use gpui::{TestAppContext, point};
    for key in ["escape", "enter"] {
        let mut app = TestAppContext::single();
        let (selector, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            SearchSelectorControl::from_builder(
                SearchSelectorBuilder::new("restore-search", [super::behavior::SelectionItem::new("one", "One")]),
                cx,
            )
        });
        cx.run_until_parked();
        cx.simulate_click(point(px(25.0), px(15.0)), Default::default());
        cx.run_until_parked();
        cx.update(|window, app| {
            let selector = selector.read(app);
            assert!(selector.behavior.state.open);
            assert!(selector.popup_search_textfield.read(app).focus_handle(app).is_focused(window));
        });
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        cx.update(|window, app| {
            let selector = selector.read(app);
            assert!(!selector.behavior.state.open);
            assert!(selector.interaction.focus_handle().is_focused(window));
        });
    }
}

impl AttachmentTarget for SearchSelectorControl {
    fn attachments(&self) -> &AttachmentHost {
        &self.attachments
    }
    fn attachments_mut(&mut self) -> &mut AttachmentHost {
        &mut self.attachments
    }
    fn attachment_anchor(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        self.trigger_bounds.unwrap_or(bounds)
    }
}

impl crate::infra::focus_report::ReportsFocus for SearchSelectorControl {
    type FocusEvent = SearchSelectorEvent;

    fn focus_report(&mut self) -> &mut crate::infra::focus_report::FocusReport {
        &mut self.focus_report
    }

    fn focus_event(focused: bool) -> SearchSelectorEvent {
        SearchSelectorEvent::FocusChanged { focused }
    }

    fn focus_enabled(&self) -> bool {
        self.model.enabled
    }
}

/// The popup search field's style over its template's: tighter padding, no fill, and a box sized to its line (#433).
fn search_field_overrides(model: &super::SearchSelectorModel) -> crate::style::lss::Overrides {
    use crate::style::PartRead;
    use crate::style::lss::{Color, Overrides, PartId, Prop};
    let geometry = crate::theme::stylesheet::SearchSelectorGeometry::of_menu(&(model.popup_menu)());
    let base = model.textfield_template.resolve_style(TextFieldState::default(), model.enabled, &Overrides::new());
    let root = base.root();
    let size = root.typography(14.0, 20.0).size;
    // The field scales override values itself, so it takes them at actual size.
    let scale = model.textfield_template.style().theme().length_scale();
    let padding_y = (root.number("padding_y") - geometry.search_padding_reduction).max(0.0);
    let height = (size + padding_y * 2.0).max(geometry.search_input_height_floor);
    Overrides::new()
        // The popup opens with focus already in the empty field.
        .set(PartId::ROOT, Prop::<f32>::new("focused_placeholder_opacity"), 1.)
        .set(PartId::ROOT, Prop::<f32>::new("padding_y"), padding_y / scale)
        .set(
            PartId::ROOT,
            Prop::<Color>::new("background"),
            crate::style::lss_color(gpui::hsla(0.0, 0.0, 0.0, 0.0)),
        )
        .set(PartId::ROOT, Prop::<f32>::new("line_height"), size / scale)
        .set(PartId::ROOT, Prop::<f32>::new("height"), height / scale)
}

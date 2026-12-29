use crate::infra::focus_report::ReportsFocus as _;
#[cfg(all(test, feature = "test-support"))]
#[path = "click_tests.rs"]
mod click_tests;

use crate::style::PartRead;
use gpui::{App, Focusable};
use gpui::{
    div, prelude::*, Bounds, ClickEvent, Context, Entity, EventEmitter, IntoElement, KeyDownEvent, MouseDownEvent,
    Pixels, Render, ScrollEvent, SharedString, Subscription, TextRun, Window, font, px,
};

use crate::infra::popup_placement::PopupSpace;
use crate::infra::label::{ReadingDirection, UiText};
use super::super::{filtered_list, item::SelectionItems};
use crate::controls::selector::SelectorItem;
use crate::controls::selector_list::{SelectorPanelClickHandler, SelectorPanelHoverHandler, fit_list_popup};
use crate::controls::scrollbar::ScrollbarEvent;
use crate::controls::textfield::TextFieldState;
use crate::theme::observe_theme_revision;
use crate::motion::overlay_presence::OverlayPresence;

use super::behavior::{SelectionBehavior, SelectionEvent, SelectionStatus, SubmitResult};
use super::item_template::ComboBoxItemTemplate;
use super::model::ComboBoxBuilder;
use super::panel_template::{ComboBoxPanelRenderModel, ComboBoxPanelTemplate};
use super::template::{ComboBoxItemsTemplate, ComboBoxTemplate};
use crate::controls::popup_scroll_surface::PopupScrollSurface;
use super::template::{
    ComboBoxItemsRenderModel, ComboBoxItemsTemplateHandlers, ComboBoxRenderModel, ComboBoxTemplateHandlers,
};
use super::text_selection::{self, TextSelectionEvent};

#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ComboBoxEvent {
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

pub type ComboBox = Entity<ComboBoxControl>;

pub struct ComboBoxControl {
    textfield: text_selection::TextSelection,
    popup_surface: PopupScrollSurface,
    model: super::model::ComboBoxModel,
    behavior: SelectionBehavior,
    trigger_bounds: Option<Bounds<Pixels>>,
    last_event: SharedString,
    focus_report: crate::infra::focus_report::FocusReport,
    last_keyboard_event: SharedString,
    committed_selection: Option<usize>,
    // Typed text can equal a title without being a committed choice.
    editing: bool,
    text_insets: (f32, f32),
    open_popup_on_next_focus: bool,
    presence: OverlayPresence,
    _subscriptions: Vec<Subscription>,
    reported_highlight: Option<SharedString>,
}

impl EventEmitter<ComboBoxEvent> for ComboBoxControl {}

impl Focusable for ComboBoxControl {
    fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        self.textfield.read(cx).focus_handle(cx)
    }
}

impl ComboBoxControl {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        id: impl Into<SharedString>,
        items: impl IntoIterator<Item = super::behavior::SelectionItem>,
    ) -> ComboBoxBuilder {
        ComboBoxBuilder::new(id, items)
    }

    crate::presence_policy!(presence);

    crate::motion_snapshot!(super::ComboBoxMotion, model.motion);

    pub(crate) fn from_builder(builder: ComboBoxBuilder, cx: &mut Context<Self>) -> Self {
        let mut builder = builder;
        builder.model.motion.freeze();
        let motion = builder.model.motion.profile().clone();
        let motion_enabled = builder.model.motion.enabled();
        let model = builder.model;
        let committed_selection = model.items.initial_selection();
        let mut behavior = SelectionBehavior::new();
        if let Some(index) = committed_selection {
            behavior.state.query = model.items.title(index, cx);
            behavior.select_index(index);
        }

        let textfield = text_selection::new(format!("{}-textfield", model.id))
            .placeholder(model.placeholder.clone())
            .value(behavior.state.query.clone())
            .enabled(model.enabled)
            .full_width(model.full_width)
            .clean_on_escape(model.clean_on_escape)
            .template(model.textfield_template.clone())
            .spawn(cx);
        let owner = cx.weak_entity();
        textfield.update(cx, |field, cx| {
            field.set_invalid(model.invalid, cx);
            field.set_aria_label(builder.aria_label, cx);
            field.attach_listbox(move |expanded, window, cx| {
                let _ = owner.update(cx, |combo, cx| combo.set_expanded(expanded, window, cx));
            });
        });

        let mut popup_surface =
            PopupScrollSurface::new(format!("{}-popup-surface", model.id), model.scrollbar_template.clone(), cx);
        popup_surface.set_scrolling_enabled(model.scrolling);

        let subscriptions = vec![
            cx.observe_self(Self::report_highlight),
            cx.subscribe(&textfield, |this, _, event: &crate::controls::textfield::TextFieldEvent, cx| {
                if let crate::controls::textfield::TextFieldEvent::HoverChanged { hovered } = event {
                    cx.emit(ComboBoxEvent::HoverChanged { hovered: *hovered });
                }
                if let Some(event) = text_selection::map_event(event) {
                    this.handle_text_selection_event(event, cx);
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

        Self {
            textfield,
            popup_surface,
            model,
            behavior,
            trigger_bounds: None,
            last_event: SharedString::from("none"),
            focus_report: Default::default(),
            last_keyboard_event: SharedString::from("none"),
            committed_selection,
            editing: false,
            text_insets: (0., 0.),
            open_popup_on_next_focus: false,
            presence: OverlayPresence::with_motion(false, motion_enabled, motion.presence.clone()),
            _subscriptions: subscriptions,
            reported_highlight: None,
        }
    }

    /// The committed choice, independent of the current query or highlighted row.
    pub fn selected_id(&self) -> Option<&SharedString> {
        self.committed_selection.map(|index| &self.model.items[index].id)
    }

    /// Replace localized choices, retaining the committed ID and any text being edited.
    pub fn set_selector_items(&mut self, items: impl IntoIterator<Item = SelectorItem>, cx: &mut Context<Self>) {
        let mut items = SelectionItems::from_selector_items(items);
        self.committed_selection = self.selected_id().and_then(|id| items.index_by_id(id));
        items.resolve_labels(cx);
        self.model.items = items;
        self.refresh_field(cx);
        cx.notify();
    }

    fn filter_query(&mut self, query: SharedString) {
        self.behavior.set_query(query, &self.model.items);
        // An empty result is still an editable search.
        if self.behavior.state.status == SelectionStatus::ErrorNoMatch {
            self.behavior.state.open = self.behavior.state.focused;
        }
    }

    fn refresh_field(&mut self, cx: &mut Context<Self>) {
        let was_open = self.behavior.state.open;
        if self.editing {
            self.filter_query(self.behavior.state.query.clone());
        } else {
            let label = self.committed_selection.map(|index| self.model.items[index].label.clone()).unwrap_or_default();
            if label != self.behavior.state.query {
                self.textfield.update(cx, |field, cx| field.set_value(label.as_ref(), cx));
            }
            self.behavior.set_query(label, &self.model.items);
            if let Some(index) = self.committed_selection {
                self.behavior.select_index(index);
            }
            if was_open {
                self.behavior.state.filtered = (0..self.model.items.len()).collect();
                self.behavior.state.highlighted_filtered = self
                    .committed_selection
                    .filter(|&i| self.model.items[i].enabled)
                    .or_else(|| self.model.items.iter().position(|item| item.enabled));
            }
        }
        self.behavior.state.open = was_open;
        self.sync_popup_highlight_visibility(cx);
    }

    fn handle_text_selection_event(&mut self, event: TextSelectionEvent, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        match event {
            TextSelectionEvent::Change { value } => {
                let was_open = self.behavior.state.open;
                self.editing = true;
                self.model.items.resolve_labels(cx);
                self.filter_query(value.clone().into());
                self.last_event = SharedString::from("change");
                self.emit_open_changed_if_needed(was_open, false, cx);
                cx.emit(ComboBoxEvent::QueryChanged { query: value.into() });
                cx.notify();
            }
            TextSelectionEvent::Submit { value } => {
                self.last_event = SharedString::from(format!("submit:{value}"));
                let result = self.behavior.apply(SelectionEvent::Submit, &self.model.items);
                self.handle_submit_result(result, cx);
            }
            TextSelectionEvent::FocusEnter => {
                let was_open = self.behavior.state.open;
                self.model.items.resolve_labels(cx);
                // A committed title is display text. Refocusing it must not filter the arrow's list.
                if self.editing {
                    self.behavior.apply(SelectionEvent::Focus, &self.model.items);
                } else {
                    self.behavior.state.focused = true;
                }
                self.emit_focus_changed(self.behavior.state.focused, cx);
                self.emit_open_changed_if_needed(was_open, false, cx);
                if self.open_popup_on_next_focus {
                    self.open_popup_on_next_focus = false;
                    self.open_popup_with_all_items(cx);
                }
                cx.notify();
            }
            TextSelectionEvent::FocusLeave => {
                let was_open = self.behavior.state.open;
                self.open_popup_on_next_focus = false;
                self.apply_blur_selection_policy(cx);
                self.behavior.apply(SelectionEvent::Blur, &self.model.items);
                self.emit_focus_changed(self.behavior.state.focused, cx);
                self.emit_open_changed_if_needed(was_open, true, cx);
                cx.notify();
            }
        }
    }

    fn handle_submit_result(&mut self, result: SubmitResult, cx: &mut Context<Self>) {
        match result {
            SubmitResult::None => {
                self.last_event = SharedString::from("submit:no-match");
                self.behavior.state.open = self.behavior.state.focused && !self.behavior.state.query.trim().is_empty();
                cx.notify();
            }
            SubmitResult::Select { index, exact_complete } => {
                self.select_item(index, exact_complete, cx);
            }
        }
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        let was_open = self.behavior.state.open;
        self.committed_selection = None;
        self.editing = false;
        self.behavior.apply(SelectionEvent::Clear, &self.model.items);
        self.last_event = SharedString::from("clear");

        self.textfield.update(cx, |textfield, cx| textfield.set_value("", cx));

        self.emit_open_changed_if_needed(was_open, false, cx);
        cx.emit(ComboBoxEvent::Clear);
        cx.notify();
    }

    fn select_item(&mut self, index: usize, exact_complete: bool, cx: &mut Context<Self>) {
        let item = &self.model.items[index];
        let item_id = item.id.clone();
        let label = item.label_text().clone();
        self.editing = false;
        let was_open = self.behavior.state.open;

        self.behavior.set_query(label.clone(), &self.model.items);
        self.behavior.select_index(index);
        self.committed_selection = Some(index);
        self.last_event = SharedString::from(format!("select:{label}"));

        self.textfield.update(cx, |textfield, cx| textfield.set_value(label.as_ref(), cx));

        self.emit_open_changed_if_needed(was_open, false, cx);
        if exact_complete {
            cx.emit(ComboBoxEvent::Complete { item_id, label });
        } else {
            cx.emit(ComboBoxEvent::Select { item_id, label });
        }
        cx.notify();
    }

    fn apply_blur_selection_policy(&mut self, cx: &mut Context<Self>) {
        if !self.editing {
            return;
        }
        self.editing = false;
        if self.behavior.state.status == SelectionStatus::Complete {
            self.committed_selection = self.behavior.state.selected_item;
            self.last_event = "blur:commit".into();
        } else if self.behavior.state.query.trim().is_empty() {
            self.committed_selection = None;
            self.last_event = "blur:clear-empty".into();
        } else {
            self.last_event = "blur:revert".into();
        }
        self.model.items.resolve_labels(cx);
        self.refresh_field(cx);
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

    fn handle_item_click(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if !self.model.enabled || !self.behavior.state.open {
            return;
        }

        if let Some(item_index) = self.model.items.index_by_id(id)
            && self.behavior.state.filtered.contains(&item_index)
            && self.model.items[item_index].enabled
        {
            self.select_item(item_index, false, cx);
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
                self.set_expanded(false, window, cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            "down" | "arrowdown" => {
                if !self.behavior.state.open {
                    self.open_popup_with_all_items(cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }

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
            _ => {}
        }
    }

    fn clear_button_accessibility(&self, cx: &Context<Self>) -> super::super::accessibility::ClearButtonAccessibility {
        super::super::accessibility::clear_button(
            self.model.clear_aria_label.as_ref(),
            self.model.enabled,
            cx,
            |control, window, cx| {
                if control.model.enabled && !control.behavior.state.query.is_empty() {
                    control.clear(cx);
                    control.focus_handle(cx).focus(window, cx);
                }
            },
        )
    }

    fn handle_clear_click(&mut self, event: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled || event.is_keyboard() {
            return;
        }

        self.clear(cx);
        cx.stop_propagation();
    }

    fn open_popup_with_all_items(&mut self, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        let was_open = self.behavior.state.open;
        self.model.items.resolve_labels(cx);
        if self.model.items.is_empty() {
            self.behavior.state.filtered.clear();
            self.behavior.state.highlighted_filtered = None;
            self.behavior.state.open = false;
            self.emit_open_changed_if_needed(was_open, false, cx);
            return;
        }

        self.behavior.state.filtered = (0..self.model.items.len()).collect();
        self.behavior.state.highlighted_filtered =
            self.model.items.iter().enumerate().find_map(|(index, item)| item.enabled.then_some(index));
        self.behavior.state.open = true;
        // Opening the list leaves the input unchanged, even when the selected label is empty.
        if self.behavior.state.status != SelectionStatus::Complete {
            self.behavior.state.status = SelectionStatus::Searching;
        }
        self.sync_popup_highlight_visibility(cx);
        self.emit_open_changed_if_needed(was_open, false, cx);
        cx.notify();
    }

    fn handle_trigger_click(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.enabled && !event.is_keyboard() {
            self.set_expanded(!self.behavior.state.open, window, cx);
            cx.stop_propagation();
        }
    }

    fn set_expanded(&mut self, expanded: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled || self.behavior.state.open == expanded {
            return;
        }
        if !expanded {
            self.behavior.state.open = false;
            self.behavior.state.highlighted_filtered = None;
            self.open_popup_on_next_focus = false;
            self.emit_open_changed_if_needed(true, true, cx);
            cx.notify();
        } else if self.is_textfield_focused(cx) {
            self.open_popup_with_all_items(cx);
        } else {
            self.open_popup_on_next_focus = true;
            self.focus_handle(cx).focus(window, cx);
        }
    }

    fn handle_trigger_mouse_down(&mut self, event: &MouseDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        if event.click_count >= 2 {
            if self.is_textfield_focused(cx) {
                self.open_popup_with_all_items(cx);
            } else {
                self.open_popup_on_next_focus = true;
            }
        }
    }

    fn is_textfield_focused(&self, cx: &mut Context<Self>) -> bool {
        let mut focused = false;
        self.textfield.update(cx, |textfield, _| {
            focused = textfield.is_focused();
        });
        focused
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
        let owner = self.textfield.read(cx).focus_handle(cx);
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

    /// Replace or remove the field name without changing the query.
    pub fn set_aria_label(&mut self, label: Option<UiText>, cx: &mut Context<Self>) {
        self.textfield.update(cx, |field, cx| field.set_aria_label(label, cx));
    }

    /// Replace or remove the clear button name.
    pub fn set_clear_aria_label(&mut self, label: Option<UiText>, cx: &mut Context<Self>) {
        self.model.clear_aria_label = label;
        cx.notify();
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.model.enabled == enabled {
            return;
        }

        self.model.enabled = enabled;
        self.textfield.update(cx, |textfield, cx| textfield.set_enabled(enabled, cx));
        if !enabled {
            let was_open = self.behavior.state.open;
            self.behavior.state.open = false;
            self.behavior.state.highlighted_filtered = None;
            self.open_popup_on_next_focus = false;
            self.emit_open_changed_if_needed(was_open, false, cx);
        }
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.model.invalid != invalid {
            self.model.invalid = invalid;
            self.textfield.update(cx, |textfield, cx| textfield.set_invalid(invalid, cx));
            cx.notify();
        }
    }

    pub fn set_template(&mut self, template: std::sync::Arc<dyn ComboBoxTemplate>, cx: &mut Context<Self>) {
        self.model.template = template;
        cx.notify();
    }

    /// Replace the hosted text field's template (where the field's hover, focus, invalid and disabled
    /// looks come from), e.g. to rebind it to a look's `textfield.lss`.
    pub fn set_textfield_template(
        &mut self,
        template: std::sync::Arc<dyn crate::controls::textfield::TextFieldTemplate>,
        cx: &mut Context<Self>,
    ) {
        self.model.textfield_template = template.clone();
        self.textfield.update(cx, |textfield, cx| textfield.set_template(template, cx));
        cx.notify();
    }

    /// Rebind the popup and the ComboBox layout to the active theme.
    pub fn set_popup_menu(&mut self, menu: crate::controls::popup_menu::MenuSource, cx: &mut Context<Self>) {
        self.model.popup_menu = menu;
        cx.notify();
    }

    pub fn set_items_template(&mut self, template: std::sync::Arc<dyn ComboBoxItemsTemplate>, cx: &mut Context<Self>) {
        self.model.items_template = template;
        cx.notify();
    }

    pub fn set_panel_template(&mut self, template: std::sync::Arc<dyn ComboBoxPanelTemplate>, cx: &mut Context<Self>) {
        self.model.panel_template = template;
        cx.notify();
    }

    pub fn set_item_template(
        &mut self,
        template: Option<ComboBoxItemTemplate<super::behavior::SelectionItem>>,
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
            cx.emit(ComboBoxEvent::ActiveItemChanged { item_id });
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

    fn emit_open_changed_if_needed(&mut self, was_open: bool, dismissed: bool, cx: &mut Context<Self>) -> bool {
        if was_open == self.behavior.state.open {
            return false;
        }

        self.presence.set_open(self.behavior.state.open);

        use crate::infra::attachments::AttachmentTarget;
        self.textfield.update(cx, |field, cx| {
            field.set_listbox_expanded(self.behavior.state.open);
            field.attachments_mut().set_blocked(self.behavior.state.open);
            if self.behavior.state.open {
                field.attachments().dismiss(cx);
            }
            cx.notify();
        });
        cx.emit(ComboBoxEvent::OpenChanged { open: self.behavior.state.open });
        if dismissed && !self.behavior.state.open {
            cx.emit(ComboBoxEvent::Dismiss);
        }
        true
    }
}

impl Render for ComboBoxControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.presence.sync();
        self.presence.schedule_frame(window, cx);
        let autocomplete_style = self.model.autocomplete_theme.style().resolve(&[], 1.0);
        let autocomplete = autocomplete_style.root();
        let (status_color, muted_text_color) = (autocomplete.color("status"), autocomplete.color("muted_text"));
        let direction = ReadingDirection::of(cx);
        let menu = (self.model.popup_menu)().reading_direction(direction);
        let geometry = crate::theme::stylesheet::ComboBoxGeometry::of_menu(&menu);
        let mut panel = crate::controls::selector_list::PanelGeometry::of(&menu);
        let layout = super::template::ButtonLayout::resolve(
            &menu,
            &geometry,
            self.model.show_down_arrow,
            self.model.show_clear_button,
            cx,
        );
        // The field scales override values itself, so it takes them at actual size.
        let scale = self.model.textfield_template.style().theme().length_scale();
        let insets = (layout.text_insets.0 / scale, layout.text_insets.1 / scale);
        if self.text_insets != insets {
            use crate::style::lss::{Overrides, PartId, Prop};
            self.text_insets = insets;
            let overrides = Overrides::new()
                .set(PartId::ROOT, Prop::<f32>::new("content_inset_left"), self.text_insets.0)
                .set(PartId::ROOT, Prop::<f32>::new("content_inset_right"), self.text_insets.1);
            self.textfield.update(cx, |field, cx| field.set_overrides(overrides, cx));
        }
        let placeholder = self.model.placeholder.resolve(cx);
        if self.behavior.state.open || self.editing {
            if self.model.items.resolve_labels(cx) {
                self.refresh_field(cx);
                self.report_highlight(cx);
            }
        } else if let Some(index) = self.committed_selection {
            // A closed field only needs its committed title. Leave the caret alone on ordinary redraws.
            let title = self.model.items.title(index, cx);
            if title != self.behavior.state.query {
                self.textfield.update(cx, |field, cx| field.set_value(title.as_ref(), cx));
                self.behavior.state.query = title;
            }
        }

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
            let placeholder_line =
                window
                    .text_system()
                    .shape_line(placeholder, px(textfield_typography.size), &[placeholder_run], None);
            let placeholder_width = placeholder_line.width().as_f32();

            let textfield_side_padding =
                (textfield_look.number("padding_x") * 2.0) + textfield_look.number("border_width");
            let affordance_width =
                reserved_affordance_width(&geometry, self.model.show_down_arrow, self.model.show_clear_button);
            px(textfield_side_padding + placeholder_width + affordance_width)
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
                // A delayed action must still identify the same option after filtering.
                let id = self.model.items[source].id.clone();
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.handle_item_click(&id, cx);
                })) as SelectorPanelClickHandler
            })
            .collect::<Vec<_>>();

        let (status_label, status_detail) = if self.model.debug_status {
            let selected_label = self.committed_selection.map(|index| self.model.items.title(index, cx));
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
            let menu_id = SharedString::from("combobox-menu");
            let style = crate::controls::floating_menu::MenuStyle::resolve(&menu);
            panel.item_height = filtered_list::row_height(&style, &self.model.items, &visible_indices);
            let row_height = px(panel.item_height);
            let content_top_padding = px(panel.padding);
            let item_count = visible_indices.len();
            let min_visible_rows = self.model.min_visible_rows.max(1);
            let max_visible_rows = self.model.max_visible_rows.max(min_visible_rows);
            let wanted_rows = item_count.clamp(min_visible_rows, max_visible_rows);
            let fit = self.trigger_bounds.map(|trigger| {
                fit_list_popup(trigger, trigger.size.width, &panel, px(0.0), wanted_rows, PopupSpace::of(window, cx))
            });
            // Rows beyond the space on the opening side scroll.
            let max_visible_rows = fit.map_or(max_visible_rows, |fit| max_visible_rows.min(fit.max_rows));
            let popup_placement = fit.map(|fit| fit.placement);
            let visible_rows = wanted_rows.min(max_visible_rows) as f32;
            let viewport_height = px((panel.padding * 2.0) + (panel.item_height * visible_rows));
            let allow_scrolling = self.model.scrolling && item_count > max_visible_rows;

            self.popup_surface.set_scrolling_enabled(allow_scrolling);
            self.popup_surface.configure(item_count, row_height, content_top_padding, viewport_height);
            self.popup_surface.sync(cx);

            let list_content = if visible_indices.is_empty() {
                filtered_list::render_empty_status(
                    "combobox-empty",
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
                        &ComboBoxItemsRenderModel {
                            menu_id: &menu_id,
                            combobox_id: &self.model.id,
                            items: &self.model.items,
                            visible_indices: &visible_indices,
                            selected_source_index: self.committed_selection,
                            active_visible_index: self.behavior.state.highlighted_filtered,
                            open: self.behavior.state.open,
                            enabled: self.model.enabled,
                            item_template: self.model.item_template.as_ref(),
                            menu: menu.clone(),
                        },
                        ComboBoxItemsTemplateHandlers { item_hovers, item_clicks },
                        cx,
                    )
                    .into_any_element()
            };

            let panel_content = self.model.panel_template.render(
                ComboBoxPanelRenderModel {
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

        let handlers = ComboBoxTemplateHandlers {
            key_down: Box::new(cx.listener(Self::handle_key_down)),
            // The popup surface owns wheel dispatch, even outside the trigger bounds.
            scroll_wheel: Box::new(|_, _, _| {}),
            clear_click: Box::new(cx.listener(Self::handle_clear_click)),
            clear_button_accessibility: self.clear_button_accessibility(cx),
            trigger_click: Box::new(cx.listener(Self::handle_trigger_click)),
            trigger_mouse_down: Box::new(cx.listener(Self::handle_trigger_mouse_down)),
            trigger_bounds: Box::new(cx.listener(Self::handle_trigger_bounds)),
        };

        // Disabled, the arrow and clear button take the field's disabled icon color, and don't brighten on hover.
        let (status_color, muted_text_color) = if self.model.enabled {
            (status_color, muted_text_color)
        } else {
            let icon = self
                .model
                .textfield_template
                .resolve_style(TextFieldState::default(), false, &crate::style::lss::Overrides::new())
                .root()
                .color("icon");
            (icon, icon)
        };
        let render_model = ComboBoxRenderModel {
            icons: self.model.icons.clone(),
            geometry,
            textfield: self.textfield.clone().into_any_element(),
            query_is_empty: self.behavior.state.query.is_empty(),
            show_down_arrow: self.model.show_down_arrow,
            show_clear_button: self.model.show_clear_button,
            full_width: self.model.full_width,
            minimum_trigger_width,
            status_label,
            status_detail,
            status_color,
            muted_text_color,
            popup_bounds: self.trigger_bounds,
            popup_menu: menu,
            popup_content,
            presence: self.presence.clone(),
        };

        let root = self.model.template.render(render_model, handlers, window, cx);
        // An open list handles navigation before the editor moves the caret or clears the query.
        div()
            .when(self.model.full_width, |root| root.w_full())
            .flex()
            .flex_col()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.behavior.state.open
                    && (event.keystroke.key == "escape"
                        || (event.keystroke.modifiers == gpui::Modifiers::default()
                            && matches!(event.keystroke.key.as_str(), "home" | "end" | "homekey" | "endkey")))
                {
                    this.handle_key_down(event, window, cx);
                }
            }))
            .child(root)
            .into_any_element()
    }
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn popup_wheel_applies_once_and_pass_through_reaches_page() {
    use gpui::{Focusable, ScrollDelta, ScrollHandle, TestAppContext, point};
    use crate::interaction::{ScrollBoundaryPolicy, WheelScrollPolicy};
    use crate::interaction_tests::Page;
    let mut app = TestAppContext::single();
    let (page, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        Page {
            child: ComboBoxBuilder::new(
                "popup-wheel",
                (0..40).map(|i| super::behavior::SelectionItem::new(i.to_string(), format!("Item {i}"))),
            )
            .spawn(cx),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    });
    cx.run_until_parked();
    let combo = cx.update(|window, app| {
        let combo = page.read(app).child.clone();
        combo.read(app).textfield.read(app).focus_handle(app).focus(window, app);
        combo
    });
    combo.update(cx, |combo, cx| combo.open_popup_with_all_items(cx));
    cx.run_until_parked();
    let position = cx.update(|_, app| {
        let bounds = combo.read(app).trigger_bounds.unwrap();
        point(bounds.left() + px(30.0), bounds.bottom() + px(40.0))
    });
    let event = ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(-25.0))), ..Default::default() };
    cx.simulate_event(event.clone());
    cx.run_until_parked();
    cx.update(|window, app| {
        assert_eq!(combo.read(app).popup_surface.vertical_offset(), px(25.0));
        assert_eq!(page.read(app).scroll.offset().y, px(0.0));
        assert!(combo.read(app).textfield.read(app).focus_handle(app).is_focused(window));
    });
    combo.update(cx, |combo, cx| {
        combo.set_wheel_scroll_policy(WheelScrollPolicy::PassThrough, cx);
        combo.set_scroll_boundary_policy(ScrollBoundaryPolicy::Contain, cx);
    });
    cx.run_until_parked();
    cx.simulate_event(event);
    cx.run_until_parked();
    cx.update(|_, app| {
        assert_eq!(combo.read(app).popup_surface.vertical_offset(), px(25.0));
        assert!(page.read(app).scroll.offset().y < px(0.0));
    });
}

// Editable selectors attach help to their existing focused TextField.
impl crate::infra::attachments::TooltipEntityExt for gpui::Entity<ComboBoxControl> {
    fn with_tooltip_theme(
        self,
        theme: std::sync::Arc<dyn crate::controls::tooltip::TooltipTheme>,
        cx: &mut App,
    ) -> Self {
        self.read(cx).textfield.clone().with_tooltip_theme(theme, cx);
        self
    }
    fn tooltip(self, config: crate::controls::tooltip::Tooltip, cx: &mut App) -> Self {
        self.read(cx).textfield.clone().tooltip(config, cx);
        self
    }
    fn clear_tooltip(self, cx: &mut App) -> Self {
        self.read(cx).textfield.clone().clear_tooltip(cx);
        self
    }
}

// Preserve the stock inset reservation while allowing a wider configured gap
// between both affordances to increase the minimum trigger width.
fn reserved_affordance_width(geometry: &crate::theme::stylesheet::ComboBoxGeometry, arrow: bool, clear: bool) -> f32 {
    let inset = geometry.affordance_inset;
    let width = geometry.affordance_width;
    let arrow_width = if arrow { width + inset } else { 0.0 };
    let clear_inset = if arrow {
        inset.max(geometry.affordance_gap)
    } else {
        inset
    };
    let clear_width = if clear { width + clear_inset } else { 0.0 };
    arrow_width + clear_width + geometry.trigger_extra_gap
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    #[test]
    fn affordance_reservation_retains_defaults_and_grows_with_configured_spacing() {
        let baseline = crate::theme::stylesheet::ComboBoxGeometry::sdk();
        assert_eq!(reserved_affordance_width(&baseline, false, false), 8.0);
        assert_eq!(reserved_affordance_width(&baseline, true, false), 36.0);
        assert_eq!(reserved_affordance_width(&baseline, false, true), 36.0);
        assert_eq!(reserved_affordance_width(&baseline, true, true), 64.0);
        let wider = crate::theme::stylesheet::ComboBoxGeometry { affordance_gap: 20.0, ..baseline };
        assert_eq!(reserved_affordance_width(&wider, true, true), 74.0);
        let zero = crate::theme::stylesheet::ComboBoxGeometry {
            affordance_inset: 0.0,
            affordance_width: 0.0,
            affordance_gap: 0.0,
            trigger_extra_gap: 0.0,
            ..baseline
        };
        assert_eq!(reserved_affordance_width(&zero, true, true), 0.0);
    }
}

impl crate::infra::focus_report::ReportsFocus for ComboBoxControl {
    type FocusEvent = ComboBoxEvent;

    fn focus_report(&mut self) -> &mut crate::infra::focus_report::FocusReport {
        &mut self.focus_report
    }

    fn focus_event(focused: bool) -> ComboBoxEvent {
        ComboBoxEvent::FocusChanged { focused }
    }

    fn focus_enabled(&self) -> bool {
        self.model.enabled
    }
}

use crate::infra::focus_report::ReportsFocus as _;
#[cfg(all(test, feature = "test-support"))]
#[path = "interaction_tests.rs"]
mod interaction_tests;
use crate::style::PartRead;
use crate::infra::label::{Label, ReadingDirection, UiText};
use gpui::Focusable;
use crate::theme::observe_theme_revision;
use super::super::{filtered_list, item::SelectionItems};
use gpui::{
    div, prelude::*, Bounds, ClickEvent, Context, Entity, EventEmitter, IntoElement, KeyDownEvent, Pixels, Render,
    ScrollEvent, SharedString, Subscription, TextRun, Window, font, px,
};
use crate::infra::popup_placement::PopupSpace;
use crate::controls::selector_list::{SelectorItem, SelectorPanelClickHandler, SelectorPanelHoverHandler, fit_list_popup};
use crate::controls::scrollbar::ScrollbarEvent;

use super::behavior::{SelectionBehavior, SelectionEvent, SelectionStatus, SubmitResult};
use super::model::AutocompleteBuilder;
use crate::controls::popup_scroll_surface::PopupScrollSurface;
use crate::motion::overlay_presence::OverlayPresence;
use super::template::{
    AutocompleteItemsRenderModel, AutocompleteItemsTemplate, AutocompleteItemsTemplateHandlers,
    AutocompleteRenderModel, AutocompleteTemplate, AutocompleteTemplateHandlers,
};
use super::text_selection::{self, TextSelectionEvent};

#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum AutocompleteEvent {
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

pub type Autocomplete = Entity<AutocompleteControl>;

pub struct AutocompleteControl {
    textfield: text_selection::TextSelection,
    popup_surface: PopupScrollSurface,
    model: super::model::AutocompleteModel,
    behavior: SelectionBehavior,
    // An exact typed match is only a candidate until the user accepts it.
    committed_selection: Option<usize>,
    text_insets: (f32, f32),
    trigger_bounds: Option<Bounds<Pixels>>,
    presence: OverlayPresence,
    last_event: SharedString,
    focus_report: crate::infra::focus_report::FocusReport,
    last_keyboard_event: SharedString,
    _subscriptions: Vec<Subscription>,
    reported_highlight: Option<SharedString>,
}

impl EventEmitter<AutocompleteEvent> for AutocompleteControl {}

impl Focusable for AutocompleteControl {
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        self.textfield.read(cx).focus_handle(cx)
    }
}

impl AutocompleteControl {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        id: impl Into<SharedString>,
        items: impl IntoIterator<Item = super::behavior::SelectionItem>,
    ) -> AutocompleteBuilder {
        AutocompleteBuilder::new(id, items)
    }

    crate::presence_policy!(presence);

    crate::motion_snapshot!(super::AutocompleteMotion, model.motion);

    pub(crate) fn from_builder(builder: AutocompleteBuilder, cx: &mut Context<Self>) -> Self {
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
                let _ = owner.update(cx, |control, cx| control.set_expanded(expanded, window, cx));
            });
        });

        let mut popup_surface =
            PopupScrollSurface::new(format!("{}-popup-surface", model.id), model.scrollbar_template.clone(), cx);
        popup_surface.set_scrolling_enabled(model.scrolling);

        let subscriptions = vec![
            cx.observe_self(Self::report_highlight),
            observe_theme_revision(cx, |_, cx| cx.notify()),
            cx.subscribe(&textfield, |this, _, event: &crate::controls::textfield::TextFieldEvent, cx| {
                if let crate::controls::textfield::TextFieldEvent::HoverChanged { hovered } = event {
                    cx.emit(AutocompleteEvent::HoverChanged { hovered: *hovered });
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
        ];

        Self {
            textfield,
            popup_surface,
            model,
            behavior,
            committed_selection,
            text_insets: (0., 0.),
            trigger_bounds: None,
            presence: OverlayPresence::with_motion(false, motion_enabled, motion.presence.clone()),
            last_event: SharedString::from("none"),
            focus_report: Default::default(),
            last_keyboard_event: SharedString::from("none"),
            _subscriptions: subscriptions,
            reported_highlight: None,
        }
    }

    /// ID of the accepted suggestion. Editing the field clears this ID until another suggestion is accepted.
    pub fn selected_id(&self) -> Option<&SharedString> {
        self.committed_selection.map(|index| &self.model.items[index].id)
    }

    /// Replace suggestions while preserving typed input or the accepted suggestion by ID.
    pub fn set_selector_items(&mut self, items: impl IntoIterator<Item = SelectorItem>, cx: &mut Context<Self>) {
        let items = SelectionItems::from_selector_items(items);
        self.committed_selection = self.selected_id().and_then(|id| items.index_by_id(id));
        self.model.items = items;
        self.model.items.resolve_labels(cx);
        self.refresh_query(cx);
        cx.notify();
    }

    fn show_empty_results(&mut self, cx: &gpui::App) {
        if self.behavior.state.status == SelectionStatus::ErrorNoMatch {
            self.behavior.state.open =
                self.behavior.state.focused && !self.model.no_matches_text.resolve(cx).is_empty();
        }
    }

    fn refresh_query(&mut self, cx: &mut Context<Self>) {
        let was_open = self.behavior.state.open;
        let hidden_empty_list = self.behavior.state.status == SelectionStatus::ErrorNoMatch
            && self.model.no_matches_text.resolve(cx).is_empty();
        if let Some(index) = self.committed_selection {
            let title = self.model.items[index].label.clone();
            if title != self.behavior.state.query {
                self.textfield.update(cx, |field, cx| field.set_value(title.as_ref(), cx));
            }
            self.behavior.set_query(title, &self.model.items);
            self.behavior.select_index(index);
            if was_open {
                self.behavior.apply(SelectionEvent::Focus, &self.model.items);
            }
        } else {
            self.behavior.set_query(self.behavior.state.query.clone(), &self.model.items);
            self.show_empty_results(cx);
            // Keep a dismissed popup closed. A previously unmatched query can now have suggestions.
            if !was_open && !hidden_empty_list {
                self.behavior.state.open = false;
                self.behavior.state.highlighted_filtered = None;
            }
        }
        self.emit_open_changed_if_needed(was_open, false, cx);
        self.sync_popup_highlight_visibility(cx);
    }

    fn handle_text_selection_event(&mut self, event: TextSelectionEvent, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        match event {
            TextSelectionEvent::Change { value } => {
                let was_open = self.behavior.state.open;
                self.committed_selection = None;
                self.model.items.resolve_labels(cx);
                let query = SharedString::from(value);
                self.behavior.set_query(query.clone(), &self.model.items);
                self.show_empty_results(cx);
                self.last_event = SharedString::from("change");
                self.emit_open_changed_if_needed(was_open, false, cx);
                self.sync_popup_highlight_visibility(cx);
                cx.emit(AutocompleteEvent::QueryChanged { query });
                cx.notify();
            }
            TextSelectionEvent::Submit { value } => {
                self.last_event = SharedString::from(format!("submit:{value}"));
                if self.behavior.state.open {
                    if self.behavior.state.highlighted_filtered.is_some() {
                        let result = self.behavior.apply(SelectionEvent::Submit, &self.model.items);
                        self.handle_submit_result(result, cx);
                    }
                } else if let Some(id) = self.selected_id() {
                    // Re-submitting a translated or duplicate title must keep the accepted ID.
                    cx.emit(AutocompleteEvent::Complete { item_id: id.clone(), label: value.into() });
                }
            }
            TextSelectionEvent::FocusEnter => {
                self.emit_focus_changed(true, cx);
                self.show_suggestions(cx);
                cx.notify();
            }
            TextSelectionEvent::FocusLeave => {
                let was_open = self.behavior.state.open;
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
        self.behavior.apply(SelectionEvent::Clear, &self.model.items);
        self.last_event = SharedString::from("clear");

        self.textfield.update(cx, |textfield, cx| textfield.set_value("", cx));

        self.emit_open_changed_if_needed(was_open, false, cx);
        cx.emit(AutocompleteEvent::Clear);
        cx.notify();
    }

    fn select_item(&mut self, index: usize, exact_complete: bool, cx: &mut Context<Self>) {
        let item = &self.model.items[index];
        let item_id = item.id.clone();
        let label = item.label_text().clone();
        let was_open = self.behavior.state.open;

        self.behavior.set_query(label.clone(), &self.model.items);
        self.behavior.select_index(index);
        self.committed_selection = Some(index);
        self.last_event = SharedString::from(format!("select:{label}"));

        self.textfield.update(cx, |textfield, cx| textfield.set_value(label.as_ref(), cx));

        self.emit_open_changed_if_needed(was_open, false, cx);
        if exact_complete {
            cx.emit(AutocompleteEvent::Complete { item_id, label });
        } else {
            cx.emit(AutocompleteEvent::Select { item_id, label });
        }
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

    fn handle_item_click(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if self.model.enabled
            && self.behavior.state.open
            && let Some(index) = self.model.items.index_by_id(id)
            && self.behavior.state.filtered.contains(&index)
        {
            self.select_item(index, false, cx);
        }
    }

    fn set_expanded(&mut self, expanded: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled || self.behavior.state.open == expanded {
            return;
        }
        if expanded {
            if !self.focus_handle(cx).is_focused(window) {
                // FocusEnter filters the current query.
                self.focus_handle(cx).focus(window, cx);
                return;
            }
            self.show_suggestions(cx);
        } else {
            self.behavior.state.open = false;
            self.behavior.state.highlighted_filtered = None;
            self.emit_open_changed_if_needed(true, true, cx);
        }
        cx.notify();
    }

    fn show_suggestions(&mut self, cx: &mut Context<Self>) {
        let was_open = self.behavior.state.open;
        self.model.items.resolve_labels(cx);
        self.behavior.apply(SelectionEvent::Focus, &self.model.items);
        self.show_empty_results(cx);
        self.emit_open_changed_if_needed(was_open, false, cx);
        self.sync_popup_highlight_visibility(cx);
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
            }
            "down" | "arrowdown" if !self.behavior.state.open && !self.behavior.state.query.trim().is_empty() => {
                self.set_expanded(true, window, cx);
                if self.behavior.state.open {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }
            "down" | "arrowdown" if self.behavior.state.open && !self.behavior.state.filtered.is_empty() => {
                self.behavior.apply(SelectionEvent::MoveNext, &self.model.items);
                self.sync_popup_highlight_visibility(cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            "up" | "arrowup" if self.behavior.state.open && !self.behavior.state.filtered.is_empty() => {
                self.behavior.apply(SelectionEvent::MovePrevious, &self.model.items);
                self.sync_popup_highlight_visibility(cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            key if self.behavior.navigate_list(
                key,
                &self.model.items,
                self.popup_surface.visible_row_count().clamp(1, 14),
            ) =>
            {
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
        if !enabled {
            let was_open = self.behavior.state.open;
            self.behavior.state.open = false;
            self.behavior.state.highlighted_filtered = None;
            self.emit_open_changed_if_needed(was_open, false, cx);
        }
        self.textfield.update(cx, |textfield, cx| textfield.set_enabled(enabled, cx));
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.model.invalid != invalid {
            self.model.invalid = invalid;
            self.textfield.update(cx, |textfield, cx| textfield.set_invalid(invalid, cx));
            cx.notify();
        }
    }

    pub fn set_template(&mut self, template: std::sync::Arc<dyn AutocompleteTemplate>, cx: &mut Context<Self>) {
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

    /// Replace where the control's look and its popup menu come from, e.g. to rebind them to a look's
    /// `autocomplete.lss` and `floating_menu.lss`.
    pub fn set_autocomplete_theme(
        &mut self,
        theme: std::sync::Arc<dyn super::theme::AutocompleteTheme>,
        cx: &mut Context<Self>,
    ) {
        self.model.autocomplete_theme = theme;
        cx.notify();
    }

    /// Replace where the popup panel's style comes from, e.g. to rebind it to a look's `floating_menu.lss`.
    pub fn set_popup_menu(&mut self, menu: crate::controls::popup_menu::MenuSource, cx: &mut Context<Self>) {
        self.model.popup_menu = menu;
        cx.notify();
    }

    pub fn set_items_template(
        &mut self,
        template: std::sync::Arc<dyn AutocompleteItemsTemplate>,
        cx: &mut Context<Self>,
    ) {
        self.model.items_template = template;
        cx.notify();
    }

    /// The highlight moves from many places, all of which redraw, so it is reported from here.
    fn report_highlight(&mut self, cx: &mut Context<Self>) {
        let item_id = self.behavior.highlighted_id(&self.model.items);
        if self.reported_highlight != item_id {
            self.reported_highlight = item_id.clone();
            cx.emit(AutocompleteEvent::ActiveItemChanged { item_id });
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
        self.textfield.update(cx, |field, cx| {
            field.set_listbox_expanded(self.behavior.state.open);
            cx.notify();
        });

        cx.emit(AutocompleteEvent::OpenChanged { open: self.behavior.state.open });
        if dismissed && !self.behavior.state.open {
            cx.emit(AutocompleteEvent::Dismiss);
        }
        true
    }
}

impl Render for AutocompleteControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.presence.sync();
        self.presence.schedule_frame(window, cx);
        let autocomplete_style = self.model.autocomplete_theme.style().resolve(&[], 1.0);
        let autocomplete = autocomplete_style.root();
        let (status_color, muted_text_color) = (autocomplete.color("status"), autocomplete.color("muted_text"));
        let geometry = crate::theme::stylesheet::AutocompleteGeometry {
            status_font_size: crate::controls::autocomplete::status_typography(autocomplete).size,
            status_line_height: crate::controls::autocomplete::status_typography(autocomplete).line_height,
            ..crate::theme::stylesheet::AutocompleteGeometry::from_binding(&self.model.autocomplete_theme.style())
        };
        let mut status_typography = crate::controls::autocomplete::status_typography(autocomplete);
        status_typography.size = geometry.status_font_size;
        status_typography.line_height = geometry.status_line_height;
        let direction = ReadingDirection::of(cx);
        let menu = (self.model.popup_menu)().reading_direction(direction);
        let mut panel = crate::controls::selector_list::PanelGeometry::of(&menu);
        if self.behavior.state.open || (self.behavior.state.focused && self.committed_selection.is_none()) {
            if self.model.items.resolve_labels(cx) {
                self.refresh_query(cx);
            }
        } else if let Some(index) = self.committed_selection {
            let title = self.model.items.title(index, cx);
            if title != self.behavior.state.query {
                self.textfield.update(cx, |field, cx| field.set_value(title.as_ref(), cx));
                self.behavior.state.query = title;
            }
        }
        let insets = if self.behavior.state.query.is_empty() {
            (0., 0.)
        } else if super::template::clear_on_left(&menu) {
            (geometry.clear_inset + geometry.clear_width, 0.)
        } else {
            (0., geometry.clear_inset + geometry.clear_width)
        };
        // The field scales override values itself, so it takes them at actual size.
        let scale = self.model.textfield_template.style().theme().length_scale();
        let insets = (insets.0 / scale, insets.1 / scale);
        if self.text_insets != insets {
            use crate::style::lss::{Overrides, PartId, Prop};
            self.text_insets = insets;
            let overrides = Overrides::new().set(PartId::ROOT, Prop::<f32>::new("content_inset_left"), insets.0).set(
                PartId::ROOT,
                Prop::<f32>::new("content_inset_right"),
                insets.1,
            );
            self.textfield.update(cx, |field, cx| field.set_overrides(overrides, cx));
        }
        let selected_label = self.committed_selection.map_or("none", |_| self.behavior.state.query.as_ref());

        let visible = if self.presence.should_paint() {
            self.behavior.state.filtered.as_slice()
        } else {
            &[]
        };
        let menu_items = visible
            .iter()
            .map(|&index| {
                let item = &self.model.items[index];
                let mut label = Label::new(item.label.clone());
                if let Some(description) = &item.description {
                    label = label.description(description.clone());
                }
                SelectorItem::new(item.id.clone())
                    .label(label)
                    .enabled(item.enabled)
                    .selected(self.committed_selection == Some(index))
            })
            .collect::<Vec<_>>();

        let item_hovers = (0..menu_items.len())
            .map(|index| {
                Box::new(cx.listener(move |this, hovered, _window, cx| {
                    this.handle_item_hover(index, *hovered, cx);
                })) as SelectorPanelHoverHandler
            })
            .collect::<Vec<_>>();

        let item_clicks = menu_items
            .iter()
            .map(|item| {
                // A queued action can outlive the order in which these results were drawn.
                let id = item.id().clone();
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.handle_item_click(&id, cx);
                })) as SelectorPanelClickHandler
            })
            .collect::<Vec<_>>();

        let (status_label, status_detail) = if self.model.debug_status {
            (
                SharedString::from(format!("status: {}", self.behavior.state.status.label())),
                SharedString::from(format!(
                    "selected: {selected_label} | matches: {} | last: {} | keyboard: {}",
                    self.behavior.state.filtered.len(),
                    self.last_event,
                    self.last_keyboard_event
                )),
            )
        } else {
            (SharedString::default(), SharedString::default())
        };

        let trigger_width = self.trigger_bounds.map(|bounds| bounds.size.width).unwrap_or(px(geometry.trigger_width));
        let style = crate::controls::floating_menu::MenuStyle::resolve(&menu);
        let empty_text = if self.behavior.state.status == SelectionStatus::ErrorNoMatch {
            self.model.no_matches_text.resolve(cx)
        } else {
            SharedString::default()
        };
        let popup_width = {
            let description_style = style.description().typography(12., 16.);
            let measure = |text: &SharedString, typography: &crate::theme::LumaTextStyle| {
                let mut text_font = font(".SystemUIFont");
                text_font.weight = typography.weight;
                let run = TextRun {
                    len: text.len(),
                    font: text_font,
                    color: gpui::transparent_black(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(text.clone(), px(typography.size), &[run], None);
                px(crate::controls::text::plain_text_width(line.width().as_f32()))
            };
            let empty_width = if empty_text.is_empty() {
                px(0.)
            } else {
                measure(&empty_text, &panel.item_typography)
            };
            let max_label_width = menu_items.iter().fold(empty_width, |width, item| {
                let width = width.max(measure(item.label_text(), &panel.item_typography));
                item.description_text().map_or(width, |text| width.max(measure(text, &description_style)))
            });
            let horizontal_chrome =
                px((panel.padding * 2.0) + (panel.item_padding_x * 2.0) + geometry.popup_extra_width);
            trigger_width.max(max_label_width + horizontal_chrome)
        };

        let mut popup_placement = None;
        let popup_content = if self.model.enabled && self.presence.should_paint() {
            let menu_id = SharedString::from("autocomplete-menu");
            panel.item_height = filtered_list::row_height(&style, &self.model.items, visible);
            let row_height = px(panel.item_height);
            let content_top_padding = px(panel.padding);
            let min_visible_rows = self.model.row_limits.0.max(1);
            let max_visible_rows = self.model.row_limits.1.max(min_visible_rows);
            let wanted_rows = menu_items.len().clamp(min_visible_rows, max_visible_rows);
            let fit = self.trigger_bounds.map(|trigger| {
                fit_list_popup(trigger, popup_width, &panel, px(0.0), wanted_rows, PopupSpace::of(window, cx))
            });
            popup_placement = fit.map(|fit| fit.placement);
            // Rows beyond the space on the opening side scroll.
            let visible_rows = fit.map_or(wanted_rows, |fit| wanted_rows.min(fit.max_rows)) as f32;
            let viewport_height = px((panel.padding * 2.0) + (panel.item_height * visible_rows));

            self.popup_surface.configure(menu_items.len(), row_height, content_top_padding, viewport_height);
            self.popup_surface.sync(cx);

            let menu_content = if menu_items.is_empty() {
                filtered_list::render_empty_status(
                    "autocomplete-empty",
                    empty_text,
                    &panel,
                    muted_text_color,
                    direction,
                    self.behavior.state.open,
                )
            } else {
                self.model
                    .items_template
                    .render(
                        &AutocompleteItemsRenderModel {
                            id: &menu_id,
                            items: &menu_items,
                            menu: menu.clone(),
                            highlighted_index: self.behavior.state.highlighted_filtered,
                        },
                        AutocompleteItemsTemplateHandlers { item_hovers, item_clicks },
                    )
                    .into_any_element()
            };

            Some(
                self.popup_surface
                    .render_with_scroll_wheel(menu_content, cx.listener(Self::handle_popup_scroll_wheel)),
            )
        } else {
            None
        };

        let handlers = AutocompleteTemplateHandlers {
            key_down: Box::new(cx.listener(Self::handle_key_down)),
            // The popup surface owns wheel dispatch, even outside the trigger bounds.
            scroll_wheel: Box::new(|_, _, _| {}),
            clear_click: Box::new(cx.listener(Self::handle_clear_click)),
            clear_button_accessibility: self.clear_button_accessibility(cx),
            trigger_bounds: Box::new(cx.listener(Self::handle_trigger_bounds)),
        };

        let render_model = AutocompleteRenderModel {
            icons: self.model.icons.clone(),
            geometry,
            status_typography,
            id: self.model.id.clone(),
            textfield: self.textfield.clone().into_any_element(),
            query_is_empty: self.behavior.state.query.is_empty(),
            popup_width,
            status_label,
            status_detail,
            status_color: status_color,
            muted_text_color: muted_text_color,
            popup_placement,
            popup_menu: menu,
            popup_content,
            presence: self.presence.clone(),
        };

        let root = self.model.template.render(render_model, handlers, window, cx);
        // Escape closes an open list before the text field can take it as "clear".
        div()
            .w_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &crate::focus::EscapeFocus, window, cx| {
                if this.behavior.state.open {
                    this.set_expanded(false, window, cx);
                } else {
                    cx.propagate();
                }
            }))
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

impl crate::infra::focus_report::ReportsFocus for AutocompleteControl {
    type FocusEvent = AutocompleteEvent;

    fn focus_report(&mut self) -> &mut crate::infra::focus_report::FocusReport {
        &mut self.focus_report
    }

    fn focus_event(focused: bool) -> AutocompleteEvent {
        AutocompleteEvent::FocusChanged { focused }
    }

    fn focus_enabled(&self) -> bool {
        self.model.enabled
    }
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn filtered_click_preserves_identity_after_disabled_and_duplicate_labels() {
    use super::SelectionItem;
    use gpui::{Focusable, TestAppContext, point};
    use std::{cell::RefCell, rc::Rc};

    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let builder = AutocompleteBuilder::new(
            "filter",
            [
                SelectionItem::new("other", "Other"),
                SelectionItem::new("disabled", "École").enabled(false),
                SelectionItem::new("first", "École"),
                SelectionItem::new("second", "École"),
            ],
        )
        .motion_enabled(false)
        .with_items_template_modifier(|root, model| {
            let id = model.items.last().unwrap().id().clone();
            root.debug_selector(move || format!("last-{id}"))
        });
        AutocompleteControl::from_builder(builder, cx)
    });
    cx.run_until_parked();
    let events = Rc::new(RefCell::new(Vec::new()));
    let capture = events.clone();
    let _subscription = cx.update(|window, app| {
        control.read(app).textfield.read(app).focus_handle(app).focus(window, app);
        app.subscribe(&control, move |_, event: &AutocompleteEvent, _| match event {
            AutocompleteEvent::Select { item_id, label } => {
                capture.borrow_mut().push(format!("select:{item_id}:{label}"))
            }
            AutocompleteEvent::Complete { item_id, label } => {
                capture.borrow_mut().push(format!("complete:{item_id}:{label}"))
            }
            _ => {}
        })
    });
    cx.run_until_parked();
    cx.simulate_input("e\u{301}co");
    cx.run_until_parked();
    let bounds = cx.debug_bounds("last-second").unwrap();
    cx.simulate_click(point(bounds.center().x, bounds.bottom() - bounds.size.height / 6.0), Default::default());
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(*events.borrow(), ["select:second:École", "complete:second:École"]);
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn blur_and_escape_keep_typed_text_without_selecting_a_suggestion() {
    use gpui::{Focusable, TestAppContext};
    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        AutocompleteControl::from_builder(
            AutocompleteBuilder::new("filter", [super::SelectionItem::new("a", "Alpha")])
                .no_matches_text("No matches")
                .motion_enabled(false),
            cx,
        )
    });
    cx.run_until_parked();
    let _subscription = cx.update(|window, app| {
        control.read(app).textfield.read(app).focus_handle(app).focus(window, app);
        app.subscribe(&control, |_, event: &AutocompleteEvent, _| {
            assert!(!matches!(event, AutocompleteEvent::Select { .. } | AutocompleteEvent::Complete { .. }));
        })
    });
    cx.run_until_parked();
    cx.simulate_input("Al");
    cx.run_until_parked();
    cx.update(|window, app| {
        assert_eq!(control.read(app).behavior.state.highlighted_filtered, Some(0));
        window.blur(app);
    });
    cx.run_until_parked();
    cx.update(|_, app| {
        let control = control.read(app);
        assert!(!control.behavior.state.open);
        assert_eq!(control.textfield.read(app).value(), "Al");
        assert!(control.selected_id().is_none());
    });
    // Replacing suggestions after an explicit dismissal must not reopen or accept a new match.
    cx.update(|window, app| control.read(app).textfield.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_input("x");
    cx.run_until_parked();
    assert!(cx.debug_bounds("autocomplete-empty").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    control.update(cx, |control, cx| {
        control.set_selector_items([SelectorItem::new("x").label("Alx")], cx);
        assert!(!control.behavior.state.open);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(control.read(app).textfield.read(app).value(), "Alx"));
}

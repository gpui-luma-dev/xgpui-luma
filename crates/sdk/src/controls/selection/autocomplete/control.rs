use crate::infra::focus_report::ReportsFocus as _;
use crate::style::PartRead;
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
    Select {
        item_id: SharedString,
        label: SharedString,
    },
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
    trigger_bounds: Option<Bounds<Pixels>>,
    presence: OverlayPresence,
    last_event: SharedString,
    focus_report: crate::infra::focus_report::FocusReport,
    last_keyboard_event: SharedString,
    _subscriptions: Vec<Subscription>,
    reported_highlight: Option<SharedString>,
}

impl EventEmitter<AutocompleteEvent> for AutocompleteControl {}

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

        let textfield = text_selection::new(format!("{}-textfield", model.id))
            .placeholder(model.placeholder.clone())
            .enabled(model.enabled)
            .full_width(model.full_width)
            .clean_on_escape(model.clean_on_escape)
            .propagate_home_end_to_parent(true)
            .template(model.textfield_template.clone())
            .spawn(cx);
        textfield.update(cx, |textfield, cx| textfield.set_invalid(model.invalid, cx));

        let mut popup_surface =
            PopupScrollSurface::new(format!("{}-popup-surface", model.id), model.scrollbar_template.clone(), cx);
        popup_surface.set_scrolling_enabled(model.scrolling);

        let subscriptions = vec![
            cx.observe_self(Self::report_highlight),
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
            behavior: SelectionBehavior::new(),
            trigger_bounds: None,
            presence: OverlayPresence::with_motion(false, motion_enabled, motion.presence.clone()),
            last_event: SharedString::from("none"),
            focus_report: Default::default(),
            last_keyboard_event: SharedString::from("none"),
            _subscriptions: subscriptions,
            reported_highlight: None,
        }
    }

    fn handle_text_selection_event(&mut self, event: TextSelectionEvent, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }

        match event {
            TextSelectionEvent::Change { value } => {
                let was_open = self.behavior.state.open;
                self.behavior.set_query(value.clone(), &self.model.items);
                self.last_event = SharedString::from("change");
                self.emit_open_changed_if_needed(was_open, false, cx);
                cx.emit(AutocompleteEvent::QueryChanged { query: value.into() });
                cx.notify();
            }
            TextSelectionEvent::Submit { value } => {
                self.last_event = SharedString::from(format!("submit:{value}"));
                let result = self.behavior.apply(SelectionEvent::Submit, &self.model.items);
                self.handle_submit_result(result, cx);
            }
            TextSelectionEvent::FocusEnter => {
                let was_open = self.behavior.state.open;
                self.behavior.apply(SelectionEvent::Focus, &self.model.items);
                self.emit_focus_changed(self.behavior.state.focused, cx);
                self.emit_open_changed_if_needed(was_open, false, cx);
                cx.notify();
            }
            TextSelectionEvent::FocusLeave => {
                if self.behavior.state.status == SelectionStatus::Searching
                    && let Some(index) = self
                        .behavior
                        .state
                        .highlighted_filtered
                        .and_then(|highlighted| self.behavior.state.filtered.get(highlighted).copied())
                {
                    self.select_item(index, false, cx);
                }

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
        let label = item.label.clone();
        let was_open = self.behavior.state.open;

        self.behavior.set_query(label.clone(), &self.model.items);
        self.behavior.select_index(index);
        self.last_event = SharedString::from(format!("select:{}", item.label));

        self.textfield.update(cx, move |textfield, cx| textfield.set_value(label.as_ref(), cx));

        let label = self.model.items[index].label.clone();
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

    fn handle_item_click(&mut self, index: usize, event: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled || event.is_keyboard() || !self.behavior.state.open {
            return;
        }

        if let Some(item_index) = self.behavior.state.filtered.get(index).copied()
            && self.model.items.get(item_index).is_some_and(|item| item.enabled)
        {
            self.select_item(item_index, false, cx);
        }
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
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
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
            _ => {}
        }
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
            ..self.model.geometry
        };
        let mut status_typography = crate::controls::autocomplete::status_typography(autocomplete);
        status_typography.size = geometry.status_font_size;
        status_typography.line_height = geometry.status_line_height;
        let menu = (self.model.popup_menu)();
        let panel = crate::controls::selector_list::PanelGeometry::of(&menu);
        let selected_label = self
            .behavior
            .state
            .selected_item
            .map(|index| self.model.items[index].label.to_string())
            .unwrap_or_else(|| "none".to_string());

        let menu_items = self
            .behavior
            .state
            .filtered
            .iter()
            .enumerate()
            .map(|(visible_index, item_index)| {
                let item = &self.model.items[*item_index];
                SelectorItem::new(format!("autocomplete-item-{}-{visible_index}", item.id))
                    .label(item.label.clone())
                    .enabled(item.enabled)
            })
            .collect::<Vec<_>>();

        let item_hovers = (0..menu_items.len())
            .map(|index| {
                Box::new(cx.listener(move |this, hovered, _window, cx| {
                    this.handle_item_hover(index, *hovered, cx);
                })) as SelectorPanelHoverHandler
            })
            .collect::<Vec<_>>();

        let item_clicks = (0..menu_items.len())
            .map(|index| {
                Box::new(cx.listener(move |this, event, window, cx| {
                    this.handle_item_click(index, event, window, cx);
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
        let popup_width = {
            let mut text_font = font(".SystemUIFont");
            text_font.weight = panel.item_typography.weight;
            let max_label_width = menu_items
                .iter()
                .map(|item| {
                    let label = item.label_text();
                    let run = TextRun {
                        len: label.len(),
                        font: text_font.clone(),
                        color: gpui::transparent_black(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    window.text_system().shape_line(label.clone(), px(panel.item_typography.size), &[run], None).width()
                })
                .max_by(|a, b| a.as_f32().total_cmp(&b.as_f32()))
                .unwrap_or(px(0.0));

            let horizontal_chrome =
                px((panel.padding * 2.0) + (panel.item_padding_x * 2.0) + geometry.popup_extra_width);
            trigger_width.max(max_label_width + horizontal_chrome)
        };

        let mut popup_placement = None;
        let popup_content = if self.model.enabled && self.presence.should_paint() && !menu_items.is_empty() {
            let menu_id = SharedString::from("autocomplete-menu");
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

            let menu_content = self.model.items_template.render(
                &AutocompleteItemsRenderModel {
                    id: &menu_id,
                    items: &menu_items,
                    menu: menu.clone(),
                    highlighted_index: self.behavior.state.highlighted_filtered,
                },
                AutocompleteItemsTemplateHandlers { item_hovers, item_clicks },
            );

            Some(self.popup_surface.render_with_scroll_wheel(
                menu_content.into_any_element(),
                cx.listener(Self::handle_popup_scroll_wheel),
            ))
        } else {
            None
        };

        let handlers = AutocompleteTemplateHandlers {
            key_down: Box::new(cx.listener(Self::handle_key_down)),
            // The popup surface owns wheel dispatch, even outside the trigger bounds.
            scroll_wheel: Box::new(|_, _, _| {}),
            clear_click: Box::new(cx.listener(Self::handle_clear_click)),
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
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.behavior.state.open && event.keystroke.key == "escape" {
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

crate::motion_profile!(AutocompleteMotion => autocomplete {
    presence: crate::motion::PresenceMotion,
});

use std::sync::Arc;

use gpui::{AppContext, Entity, SharedString};

use super::behavior::SelectionItem;
use super::super::item::SelectionItems;
use crate::controls::selector::SelectorItem;
use crate::infra::label::UiText;
use super::control::AutocompleteControl;
use super::theme::{AutocompleteTheme, default_autocomplete_theme};
use super::template::{
    AutocompleteItemsTemplate, AutocompleteTemplate, default_autocomplete_items_template,
    default_autocomplete_template, modified_autocomplete_items_template, modified_autocomplete_template,
};
use crate::controls::scrollbar::{ScrollbarTemplate, default_scrollbar_template};
use crate::controls::textfield::{TextFieldTemplate, default_textfield_template};

#[derive(Clone)]
pub struct AutocompleteModel {
    pub(crate) row_limits: (usize, usize),
    pub(crate) icons: crate::theme::stylesheet::IconsStylesheet,
    pub(crate) motion: crate::motion::MotionConfig<AutocompleteMotion>,
    pub(crate) id: SharedString,
    pub(crate) items: SelectionItems,
    pub(crate) clear_aria_label: Option<UiText>,
    pub(crate) placeholder: UiText,
    pub(crate) no_matches_text: UiText,
    pub(crate) enabled: bool,
    /// Build the diagnostic status line (search status, selection, last event and key); off by default.
    pub(crate) debug_status: bool,
    pub(crate) scroll_interaction: crate::interaction::ScrollInteraction,
    pub(crate) invalid: bool,
    pub(crate) full_width: bool,
    pub(crate) clean_on_escape: bool,
    pub(crate) scrolling: bool,
    pub(crate) textfield_template: Arc<dyn TextFieldTemplate>,
    pub(crate) scrollbar_template: Arc<dyn ScrollbarTemplate>,
    pub(crate) template: Arc<dyn AutocompleteTemplate>,
    pub(crate) items_template: Arc<dyn AutocompleteItemsTemplate>,
    pub(crate) autocomplete_theme: Arc<dyn AutocompleteTheme>,
    pub(crate) popup_menu: crate::controls::popup_menu::MenuSource,
}

pub struct AutocompleteBuilder {
    callbacks: crate::infra::callbacks::EventCallbacks<crate::controls::autocomplete::AutocompleteEvent>,

    pub(crate) aria_label: Option<UiText>,
    pub(crate) model: AutocompleteModel,
}

impl AutocompleteBuilder {
    crate::motion_methods!(AutocompleteMotion, model.motion);
    crate::motion_policy!(model.motion);

    /// Append an owner-bound handler for every semantic event.
    /// Registrations append in order; released owners are skipped.
    pub fn on_event<M: 'static>(
        mut self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::autocomplete::AutocompleteEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.callbacks = self.callbacks.on_event(cx, callback);
        self
    }

    /// Handle `AutocompleteEvent::QueryChanged` through the existing event stream.
    pub fn on_query_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::QueryChanged { query } = event {
                callback(owner, query, cx);
            }
        })
    }

    /// Handle `AutocompleteEvent::Select` through the existing event stream.
    pub fn on_select<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &gpui::SharedString, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::Select { item_id, label } = event {
                callback(owner, item_id, label, cx);
            }
        })
    }

    /// Handle `AutocompleteEvent::Complete` through the existing event stream.
    pub fn on_complete<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &gpui::SharedString, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::Complete { item_id, label } = event {
                callback(owner, item_id, label, cx);
            }
        })
    }

    /// Handle `AutocompleteEvent::Clear` through the existing event stream.
    pub fn on_clear<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::Clear = event {
                callback(owner, cx);
            }
        })
    }

    /// Handle the highlight moving in the open list.
    pub fn on_active_item_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, Option<&gpui::SharedString>, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::ActiveItemChanged { item_id } = event {
                callback(owner, item_id.as_ref(), cx);
            }
        })
    }

    /// Handle the pointer moving onto or off the control.
    pub fn on_hover_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::HoverChanged { hovered } = event {
                callback(owner, *hovered, cx);
            }
        })
    }

    /// Handle `AutocompleteEvent::FocusChanged` through the existing event stream.
    pub fn on_focus_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::FocusChanged { focused } = event {
                callback(owner, *focused, cx);
            }
        })
    }

    /// Handle `AutocompleteEvent::OpenChanged` through the existing event stream.
    pub fn on_open_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::OpenChanged { open } = event {
                callback(owner, *open, cx);
            }
        })
    }

    /// Handle `AutocompleteEvent::Dismiss` through the existing event stream.
    pub fn on_dismiss<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::autocomplete::AutocompleteEvent::Dismiss = event {
                callback(owner, cx);
            }
        })
    }

    /// Suggest localized titles with optional descriptions in the popup.
    pub fn from_selector_items(id: impl Into<SharedString>, items: impl IntoIterator<Item = SelectorItem>) -> Self {
        let mut builder = Self::new(id, []);
        builder.model.items = SelectionItems::from_selector_items(items);
        builder
    }

    pub fn new(id: impl Into<SharedString>, items: impl IntoIterator<Item = SelectionItem>) -> Self {
        Self {
            callbacks: Default::default(),

            aria_label: None,
            model: AutocompleteModel {
                motion: Default::default(),
                row_limits: crate::theme::stylesheet::CommonStylesheet::sdk_default()
                    .row_limits
                    .resolve("autocomplete"),
                icons: crate::theme::stylesheet::CommonStylesheet::sdk_default().icons.clone(),
                id: id.into(),
                items: SelectionItems::plain(items),
                clear_aria_label: None,
                placeholder: "".into(),
                no_matches_text: "".into(),
                enabled: true,
                debug_status: false,
                scroll_interaction: crate::interaction::ScrollInteraction::VIEWPORT,
                invalid: false,
                full_width: true,
                clean_on_escape: true,
                scrolling: true,
                textfield_template: default_textfield_template(),
                scrollbar_template: default_scrollbar_template(),
                template: default_autocomplete_template(),
                items_template: default_autocomplete_items_template(),
                autocomplete_theme: default_autocomplete_theme(),
                popup_menu: Arc::new(|| crate::style::StyleBinding::sdk("floating_menu")),
            },
        }
    }

    /// Geometry and per-size values resolve at render time.
    /// Text-field/popup providers and consumer template modifiers retain their own precedence.
    pub fn stylesheet(mut self, stylesheet: &crate::theme::stylesheet::CommonStylesheet) -> Self {
        self.model.row_limits = stylesheet.row_limits.resolve("autocomplete");
        self.model.icons = stylesheet.with_sdk_defaults().icons;
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = SelectionItem>) -> Self {
        self.model.items = SelectionItems::plain(items);
        self
    }

    /// Name the editable field independently of its value and placeholder.
    pub fn aria_label(mut self, label: impl Into<UiText>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Name the clear button when it is visible.
    pub fn clear_aria_label(mut self, label: impl Into<UiText>) -> Self {
        self.model.clear_aria_label = Some(label.into());
        self
    }

    /// Hint for the empty input. Defaults to empty.
    pub fn placeholder(mut self, placeholder: impl Into<UiText>) -> Self {
        self.model.placeholder = placeholder.into();
        self
    }

    /// Show this message for an unmatched query. Omit it to hide the popup when there are no matches.
    pub fn no_matches_text(mut self, text: impl Into<UiText>) -> Self {
        self.model.no_matches_text = text.into();
        self
    }

    /// Configure popup wheel independently; wheel input never focuses a row.
    pub fn wheel_scroll_policy(mut self, policy: crate::interaction::WheelScrollPolicy) -> Self {
        self.model.scroll_interaction.wheel = policy;
        self
    }

    /// Configure popup boundary independently; wheel input never focuses a row.
    pub fn scroll_boundary_policy(mut self, policy: crate::interaction::ScrollBoundaryPolicy) -> Self {
        self.model.scroll_interaction.boundary = policy;
        self
    }

    /// Configure popup focus_scope independently; wheel input never focuses a row.
    pub fn wheel_focus_scope(mut self, policy: crate::interaction::WheelFocusScope) -> Self {
        self.model.scroll_interaction.focus_scope = policy;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.model.enabled = enabled;
        self
    }

    /// Show a diagnostic status line (search status, selection, match count, last event and key)
    /// in the render model's `status_label` / `status_detail`. Off by default: both are empty.
    pub fn debug_status(mut self, debug_status: bool) -> Self {
        self.model.debug_status = debug_status;
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.model.invalid = invalid;
        self
    }

    pub fn full_width(mut self, full_width: bool) -> Self {
        self.model.full_width = full_width;
        self
    }

    pub fn clean_on_escape(mut self, clean_on_escape: bool) -> Self {
        self.model.clean_on_escape = clean_on_escape;
        self
    }

    pub fn scrolling(mut self, scrolling: bool) -> Self {
        self.model.scrolling = scrolling;
        self
    }

    pub fn textfield_template(mut self, template: Arc<dyn TextFieldTemplate>) -> Self {
        self.model.textfield_template = template;
        self
    }

    pub fn scrollbar_template(mut self, template: Arc<dyn ScrollbarTemplate>) -> Self {
        self.model.scrollbar_template = template;
        self
    }

    pub fn template(mut self, template: Arc<dyn AutocompleteTemplate>) -> Self {
        self.model.template = template;
        self
    }

    pub fn with_template_modifier<F>(mut self, modifier: F) -> Self
    where
        F: Fn(gpui::Stateful<gpui::Div>, &mut gpui::App) -> gpui::Stateful<gpui::Div> + Send + Sync + 'static,
    {
        self.model.template = modified_autocomplete_template(Arc::clone(&self.model.template), modifier);
        self
    }

    pub fn items_template(mut self, template: Arc<dyn AutocompleteItemsTemplate>) -> Self {
        self.model.items_template = template;
        self
    }

    pub fn with_items_template_modifier<F>(mut self, modifier: F) -> Self
    where
        F: for<'a> Fn(
                gpui::Stateful<gpui::Div>,
                &super::template::AutocompleteItemsRenderModel<'a>,
            ) -> gpui::Stateful<gpui::Div>
            + Send
            + Sync
            + 'static,
    {
        self.model.items_template =
            modified_autocomplete_items_template(Arc::clone(&self.model.items_template), modifier);
        self
    }

    pub fn autocomplete_theme(mut self, theme: Arc<dyn AutocompleteTheme>) -> Self {
        self.model.autocomplete_theme = theme;
        self
    }

    /// Where the popup panel's style comes from: a `floating_menu` binding, read each time it is drawn (#433).
    pub fn popup_menu(mut self, menu: crate::controls::popup_menu::MenuSource) -> Self {
        self.model.popup_menu = menu;
        self
    }

    pub fn spawn(mut self, cx: &mut impl AppContext) -> Entity<AutocompleteControl> {
        let callbacks = std::mem::take(&mut self.callbacks);
        let control = { cx.new(|cx| AutocompleteControl::from_builder(self, cx)) };
        callbacks.bind(&control, cx);
        control
    }
}

pub fn new(id: impl Into<SharedString>, items: impl IntoIterator<Item = SelectionItem>) -> AutocompleteBuilder {
    AutocompleteBuilder::new(id, items)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn with_template_modifier_wraps_template() {
        let template = default_autocomplete_template();
        let builder = AutocompleteBuilder::new("autocomplete-test", Vec::<SelectionItem>::new())
            .template(template.clone())
            .with_template_modifier(|element, _| element);

        assert!(!Arc::ptr_eq(&builder.model.template, &template));
    }

    #[test]
    fn template_modifier_composes_with_items_template() {
        let template = default_autocomplete_template();
        let items_template = default_autocomplete_items_template();
        let builder = AutocompleteBuilder::new("autocomplete-test", Vec::<SelectionItem>::new())
            .template(template.clone())
            .items_template(items_template.clone())
            .with_template_modifier(|element, _| element);

        assert!(!Arc::ptr_eq(&builder.model.template, &template));
        assert!(Arc::ptr_eq(&builder.model.items_template, &items_template));
    }

    #[test]
    fn with_items_template_modifier_wraps_items_template() {
        let items_template = default_autocomplete_items_template();
        let builder = AutocompleteBuilder::new("autocomplete-test", Vec::<SelectionItem>::new())
            .items_template(items_template.clone())
            .with_items_template_modifier(|element, _| element);

        assert!(!Arc::ptr_eq(&builder.model.items_template, &items_template));
    }
}

#[cfg(test)]
mod stylesheet_tests {
    use super::*;

    /// The layout is `autocomplete.lss`'s (#287); `stylesheet` keeps a custom theme provider.
    #[test]
    fn layout_reads_autocomplete_lss_and_stylesheet_keeps_custom_theme_provider() {
        let sheet = crate::theme::stylesheet::CommonStylesheet::sdk_default().clone();
        let original = AutocompleteBuilder::new("snapshot", []);
        let theme = original.model.autocomplete_theme.clone();
        let builder = original.stylesheet(&sheet);
        assert!(Arc::ptr_eq(&theme, &builder.model.autocomplete_theme));
        let sdk = |name| crate::style::sdk_number("autocomplete", name);
        let geometry =
            crate::theme::stylesheet::AutocompleteGeometry::from_binding(&builder.model.autocomplete_theme.style());
        assert_eq!((geometry.clear_width, geometry.clear_icon_size), (sdk("clear_width"), sdk("clear_icon_size")));
    }
}

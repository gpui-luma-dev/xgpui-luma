//! SDK selection controls on the design surface page (issue #383).
//!
//! - **Selector** (`selector`, which extends `button`) and **Split Button** (`popup_menu`, which extends
//!   `button`) take a theme, so the page binds their `.lss` and Design mode pins the picked states.
//! - **Autocomplete** (`autocomplete`) and **ComboBox** (`combobox`) take no theme of their own, but their
//!   hosted text field does: the page binds and pins the field (`textfield.lss`, shown beside their `.lss`).
//! - **SearchSelector** (`search_selector`): the page binds and pins its trigger (`selector.lss`) and binds
//!   its popup's search field (`textfield.lss`).
//! - **Selection Panel** (`selection_panel`, which extends `floating_menu`): the page binds its look and pins
//!   `:disabled`; a row's `:hover` is per-item state (#397 item 18).
//!
//! Each State matrix cell is a small control of its own, drawn in that cell's states.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use super::menu_surface::{MenuOptions, menu_items};
use xgpui_luma::controls::popup_menu::{PopupMenuTheme, StyledPopupMenuTheme};
use xgpui_luma::controls::selector::{
    Selector, SelectorBuilder, SelectorEvent, SelectorItem, SelectorTheme, StyledSelectorTheme, ThemedSelectorTemplate,
};
use xgpui_luma::controls::split_button::{SplitButton, SplitButtonBuilder, SplitButtonEvent, ThemedSplitButtonTemplate};
use xgpui_luma::controls::floating_menu::floating_menu_source;
use xgpui_luma::controls::{autocomplete, combobox, search_selector, selection_panel, selector_list};
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::style::lss::{ControlId, Theme};
use xgpui_luma::theme::MetricTokens;

use super::choice_labels::{messages, POSITIONS};
use crate::lab_controls::{Choice, labels};
use xgpui_luma::prelude::Label;
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use super::textfield_surface::{PinnedTextFieldTemplate, STATES as TEXTFIELD_STATES, template as textfield_template};
use crate::theme::Look;
use xgpui_luma::controls::textfield::TextFieldTemplate;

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

// --- Selector ----------------------------------------------------------------------------------------------

struct PinnedSelectorTheme {
    base: StyledSelectorTheme,
    pinned: Option<StateSet>,
}

impl SelectorTheme for PinnedSelectorTheme {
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

    fn menu(&self) -> xgpui_luma::style::StyleBinding {
        self.base.menu()
    }

    fn metrics(&self) -> MetricTokens {
        self.base.metrics()
    }
}

pub(super) fn selector_template(theme: Theme, pinned: Option<StateSet>) -> Arc<ThemedSelectorTemplate<SelectorItem>> {
    let panel = selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone()));
    let base = StyledSelectorTheme::new(ThemeSource::Fixed(theme), panel);
    Arc::new(ThemedSelectorTemplate::new(
        Arc::new(PinnedSelectorTheme { base, pinned }),
        selector_list::default_selector_items_template(),
    ))
}

pub(super) fn quality_labels(descriptions: bool) -> [Label; 4] {
    let label = |title, description| {
        let label = Label::new(title);
        if descriptions {
            label.description(description)
        } else {
            label
        }
    };
    [
        label(messages::msg_quality(), messages::msg_quality_description()),
        label(messages::msg_standard(), messages::msg_standard_description()),
        label(messages::msg_original(), messages::msg_original_description()),
        label(messages::msg_data_saver(), messages::msg_data_saver_description()),
    ]
}

fn selector_items(descriptions: bool) -> [SelectorItem; 4] {
    let [high, standard, original, saver] = quality_labels(descriptions);
    [
        SelectorItem::new("high").label(high),
        SelectorItem::new("standard").label(standard),
        SelectorItem::new("original").label(original).enabled(false),
        SelectorItem::new("data-saver").label(saver),
    ]
}

fn selector(id: impl Into<SharedString>, descriptions: bool) -> SelectorBuilder<SelectorItem> {
    SelectorBuilder::new(id)
        .aria_label(messages::msg_image_quality())
        .placeholder(messages::msg_select_quality())
        .items(selector_items(descriptions))
        .selected_id("high")
}

fn content_picker(
    id: &str,
    look: &Look,
    cx: &mut Context<ControlSide>,
    set_items: impl Fn([SelectorItem; 4], &mut Context<ControlSide>) + 'static,
) -> Choice {
    let content = Choice::new(
        format!("{id}-content"),
        crate::language::messages::msg_wss_content(),
        look,
        labels(&["Label only", "Label + description"]),
        1,
        cx,
        move |side, index, cx| {
            set_items(selector_items(index == 1), cx);
            side.bind_control(cx);
            cx.notify();
        },
    );
    super::group_surface::localize_options(
        &content,
        &[crate::language::messages::msg_wss_label_only, crate::language::messages::msg_wss_label_description],
        cx,
    );
    content
}

struct SelectorOptions {
    content: Choice,
    icon: Choice,
    checkmark: Choice,
}

impl SelectorOptions {
    fn new(
        id: &str,
        icon_control: &'static str,
        icon_label: fn() -> xgpui_luma_l10n::Message<'static>,
        icon_property: &'static str,
        look: &Look,
        cx: &mut Context<ControlSide>,
        set_items: impl Fn([SelectorItem; 4], &mut Context<ControlSide>) + 'static,
    ) -> Self {
        let content = content_picker(id, look, cx, set_items);
        let icon = super::group_surface::position_choice(
            format!("{id}-icon"),
            icon_label(),
            look,
            cx,
            move |side, value, cx| {
                side.set_control_root_property(ControlId::new(icon_control), icon_property, value, cx);
            },
        );
        let checkmark = super::group_surface::position_choice(
            format!("{id}-checkmark"),
            crate::language::messages::msg_wss_checkmark_position(),
            look,
            cx,
            |side, value, cx| {
                side.set_control_root_property(ControlId::new("floating_menu"), "checkmark_position", value, cx);
            },
        );
        Self { content, icon, checkmark }
    }

    fn descriptions(&self, cx: &App) -> bool {
        self.content.selector.read(cx).selected_id().is_some_and(|id| id.as_ref() == "1")
    }

    fn design_options(&self, clear: Option<Choice>) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .flex_col()
                .gap_2()
                .child(div().flex().flex_wrap().items_center().gap_3().child(self.content.clone()).children(clear))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(self.icon.clone())
                        .child(self.checkmark.clone()),
                )
                .into_any_element(),
        )
    }
}

pub(super) struct SelectorSurface {
    selector: Entity<Selector>,
    options: SelectorOptions,
    cells: Cells,
}

impl SelectorSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let selector = selector("workshop-sdk-selector", true).spawn(cx);
        let target = selector.clone();
        let options = SelectorOptions::new(
            "selector",
            "selector",
            crate::language::messages::msg_wss_chevron_position,
            "chevron_position",
            look,
            cx,
            move |items, cx| {
                target.update(cx, |selector, cx| selector.set_items(items, cx));
            },
        );
        Box::new(Self { selector, options, cells: Cells::default() })
    }

    /// The SDK selector, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn selector(&self) -> Entity<Selector> {
        self.selector.clone()
    }
}

impl SurfaceControl for SelectorSurface {
    fn title(&self) -> &'static str {
        "Selector"
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(None)
    }

    fn view(&self) -> AnyView {
        self.selector.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let template = selector_template(theme, pinned.cloned());
        self.selector.update(cx, |selector, cx| selector.set_template(template, cx));
        self.cells.clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.selector.update(cx, |selector, cx| selector.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["focused"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.selector, move |side: &mut ControlSide, _, event: &SelectorEvent, cx| {
            let state = match event {
                SelectorEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            selector(id.clone(), self.options.descriptions(cx))
                .template(selector_template(theme.clone(), Some(states.clone())))
                .spawn(cx)
                .into()
        });
        div().w(px(200.)).child(cell).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// --- Split Button ------------------------------------------------------------------------------------------

struct PinnedPopupMenuTheme {
    base: StyledPopupMenuTheme,
    pinned: Option<StateSet>,
}

impl PopupMenuTheme for PinnedPopupMenuTheme {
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

/// The `popup_menu` control in `theme`, its trigger in the picked states when some are pinned. Split Button
/// and Popup Menu share it.
pub(super) fn popup_menu_theme(theme: Theme, pinned: Option<StateSet>) -> Arc<dyn PopupMenuTheme> {
    let menu = floating_menu_source(ThemeSource::Fixed(theme.clone()));
    let base = StyledPopupMenuTheme::new(ThemeSource::Fixed(theme), menu);
    Arc::new(PinnedPopupMenuTheme { base, pinned })
}

fn split_button_template(theme: Theme, pinned: Option<StateSet>) -> Arc<ThemedSplitButtonTemplate> {
    Arc::new(ThemedSplitButtonTemplate::new(popup_menu_theme(theme, pinned)))
}

fn split_button(id: impl Into<SharedString>, descriptions: bool) -> SplitButtonBuilder {
    SplitButtonBuilder::new(id)
        .label(messages::msg_save_page())
        .menu_aria_label(messages::msg_save_page_menu())
        .aria_description(messages::msg_save_page_instructions())
        .primary_disabled_description(messages::msg_save_page_unavailable())
        .end_icon(lucide_svg_static::Icon::Save)
        .items(menu_items(descriptions))
}

pub(super) struct SplitButtonSurface {
    button: Entity<SplitButton>,
    cells: Cells,
    pub(super) options: MenuOptions,
    pub(super) chevron: Choice,
}

impl SplitButtonSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let button = split_button("workshop-sdk-split-button", true).spawn(cx);
        let target = button.clone();
        let options = MenuOptions::new("split-button", look, cx, move |items, cx| {
            target.update(cx, |button, cx| button.set_items(items, cx));
        });
        let chevron = super::group_surface::position_choice(
            "split-button-chevron",
            crate::language::messages::msg_wss_menu_button_position(),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("chevron_position", value, cx);
            },
        );
        Box::new(Self { button, cells: Cells::default(), options, chevron })
    }

    /// The SDK split button, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn button(&self) -> Entity<SplitButton> {
        self.button.clone()
    }
}

impl SurfaceControl for SplitButtonSurface {
    fn title(&self) -> &'static str {
        "Split Button"
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(Some(self.chevron.clone()))
    }

    fn view(&self) -> AnyView {
        self.button.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let template = split_button_template(theme, pinned.cloned());
        self.button.update(cx, |button, cx| button.set_template(template, cx));
        self.cells.clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.button.update(cx, |button, cx| button.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["focused"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.button, move |side: &mut ControlSide, _, event: &SplitButtonEvent, cx| {
            let state = match event {
                SplitButtonEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                SplitButtonEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            split_button(id.clone(), self.options.descriptions(cx))
                .template(split_button_template(theme.clone(), Some(states.clone())))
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

// --- Autocomplete ------------------------------------------------------------------------------------------

/// The SDK autocomplete template without its status line: the line (search status, matches, last event)
/// is left out of the drawing and kept in `status` for the page's lower panel.
struct StatusAside {
    base: Arc<dyn autocomplete::AutocompleteTemplate>,
    status: Arc<Mutex<SharedString>>,
}

impl StatusAside {
    fn wrap(status: Arc<Mutex<SharedString>>) -> Arc<dyn autocomplete::AutocompleteTemplate> {
        Arc::new(Self { base: Arc::new(autocomplete::DefaultAutocompleteTemplate::new()), status })
    }
}

impl autocomplete::AutocompleteTemplate for StatusAside {
    fn render(
        &self,
        mut model: autocomplete::AutocompleteRenderModel,
        handlers: autocomplete::AutocompleteTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        if let Ok(mut status) = self.status.lock() {
            *status = format!("{} · {}", model.status_label, model.status_detail).into();
        }
        model.status_label = SharedString::default();
        model.status_detail = SharedString::default();
        self.base.render(model, handlers, window, cx)
    }
}

// --- Autocomplete ------------------------------------------------------------------------------------------

/// Autocomplete's own `.lss` has only its status line, clear button and layout; its states are the hosted
/// text field's (`textfield.lss`, shown beside it). The page binds and pins that field's template.
pub(super) struct AutocompleteSurface {
    control: Entity<autocomplete::AutocompleteControl>,
    content: Choice,
    clear: Choice,
    cells: Cells,
    /// The status text the control would draw above itself, shown on the lower panel instead.
    status: Arc<Mutex<SharedString>>,
}

/// The hosted text field's template for the `textfield` control in `theme`, drawn in `pinned` when set.
fn autocomplete_field(theme: Theme, pinned: Option<StateSet>) -> Arc<dyn TextFieldTemplate> {
    Arc::new(PinnedTextFieldTemplate { base: textfield_template(theme), pinned })
}

/// The `autocomplete` control in `theme`, its popup the theme's floating menu.
fn autocomplete_theme(theme: Theme) -> Arc<dyn autocomplete::AutocompleteTheme> {
    let binding = xgpui_luma::style::StyleBinding::new("autocomplete", ThemeSource::Fixed(theme.clone()));
    Arc::new(autocomplete::StyledAutocompleteTheme::new(binding, floating_menu_source(ThemeSource::Fixed(theme))))
}

fn quality_autocomplete(id: impl Into<SharedString>, descriptions: bool) -> autocomplete::AutocompleteBuilder {
    autocomplete::AutocompleteBuilder::from_selector_items(id, selector_items(descriptions))
        .aria_label(messages::msg_search_quality())
        .clear_aria_label(messages::msg_clear_selection())
        .placeholder(messages::msg_search_quality_hint())
        .no_matches_text(messages::msg_no_matches())
}

impl AutocompleteSurface {
    const WIDTH: f32 = 320.;

    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let status = Arc::new(Mutex::new(SharedString::default()));
        let control = quality_autocomplete("workshop-sdk-autocomplete", true)
            .template(StatusAside::wrap(status.clone()))
            .debug_status(true)
            .spawn(cx);
        let target = control.clone();
        let content = content_picker("autocomplete", look, cx, move |items, cx| {
            target.update(cx, |control, cx| control.set_selector_items(items, cx));
        });
        let clear = super::group_surface::position_choice(
            "autocomplete-clear-position",
            crate::language::messages::msg_wss_clear_position(),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("clear_button_position", value, cx);
            },
        );
        Box::new(Self { control, content, clear, cells: Cells::default(), status })
    }
}

impl SurfaceControl for AutocompleteSurface {
    fn title(&self) -> &'static str {
        "Autocomplete Text Field"
    }

    fn stage_width(&self) -> Option<f32> {
        Some(Self::WIDTH)
    }

    fn design_options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(self.content.clone())
                .child(self.clear.clone())
                .into_any_element(),
        )
    }

    fn view(&self) -> AnyView {
        self.control.clone().into()
    }

    /// The hosted field's `textfield.lss` draws its states.
    fn composed(&self) -> &'static [&'static str] {
        &["textfield"]
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.cells.clear();
        let field = autocomplete_field(theme.clone(), pinned.cloned());
        self.control.update(cx, |control, cx| {
            control.set_autocomplete_theme(autocomplete_theme(theme.clone()), cx);
            control.set_popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme)), cx);
            control.set_textfield_template(field, cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.control.update(cx, |control, cx| control.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        TEXTFIELD_STATES.to_vec()
    }

    fn status(&self) -> Option<SharedString> {
        self.status.lock().ok().map(|status| status.clone())
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.control, move |side: &mut ControlSide, _, event: &autocomplete::AutocompleteEvent, cx| {
            let state = match event {
                autocomplete::AutocompleteEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    /// An autocomplete of its own, its field drawn in the cell's states.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            let descriptions = self.content.selector.read(cx).selected_id().is_some_and(|id| id.as_ref() == "1");
            quality_autocomplete(id.clone(), descriptions)
                .autocomplete_theme(autocomplete_theme(theme.clone()))
                .popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone())))
                .textfield_template(autocomplete_field(theme.clone(), Some(states.clone())))
                .enabled(!states.has("disabled"))
                .spawn(cx)
                .into()
        });
        div().w(px(Self::WIDTH)).child(cell).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// --- ComboBox ----------------------------------------------------------------------------------------------

pub(super) struct ComboBoxSurface {
    control: Entity<combobox::ComboBoxControl>,
    options: SelectorOptions,
    clear: Choice,
    cells: Cells,
}

fn quality_combo(id: impl Into<SharedString>, descriptions: bool) -> combobox::ComboBoxBuilder {
    let [high, standard, original, saver] = selector_items(descriptions);
    combobox::ComboBoxBuilder::from_selector_items(id, [high.selected(true), standard, original, saver])
        .input(|input| input.aria_label(messages::msg_image_quality()).placeholder(messages::msg_select_quality()))
        .clear_button(|button| button.aria_label(messages::msg_clear_selection()))
        .popup_list(|list| list.no_matches_text(messages::msg_no_matches()))
}

impl ComboBoxSurface {
    const WIDTH: f32 = 320.;

    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let control = quality_combo("workshop-sdk-combobox", true).spawn(cx);
        let target = control.clone();
        let options = SelectorOptions::new(
            "combobox",
            "combobox",
            crate::language::messages::msg_wss_arrow_position,
            "arrow_position",
            look,
            cx,
            move |items, cx| {
                target.update(cx, |control, cx| control.set_selector_items(items, cx));
            },
        );
        let clear = super::group_surface::position_choice(
            "combobox-clear-position",
            crate::language::messages::msg_wss_clear_position(),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("clear_button_position", value, cx);
            },
        );
        Box::new(Self { control, options, clear, cells: Cells::default() })
    }
}

impl SurfaceControl for ComboBoxSurface {
    fn title(&self) -> &'static str {
        "Combo Box"
    }

    fn stage_width(&self) -> Option<f32> {
        Some(Self::WIDTH)
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(Some(self.clear.clone()))
    }

    fn view(&self) -> AnyView {
        self.control.clone().into()
    }

    /// The hosted field's `textfield.lss` draws its states.
    fn composed(&self) -> &'static [&'static str] {
        &["textfield"]
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.cells.clear();
        let field = autocomplete_field(theme.clone(), pinned.cloned());
        let menu = selector_list::selector_items_panel_source(ThemeSource::Fixed(theme));
        self.control.update(cx, |control, cx| {
            control.set_textfield_template(field, cx);
            control.set_popup_menu(menu, cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.control.update(cx, |control, cx| control.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        TEXTFIELD_STATES.to_vec()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.control, move |side: &mut ControlSide, _, event: &combobox::ComboBoxEvent, cx| {
            let state = match event {
                combobox::ComboBoxEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    /// A combobox of its own, its field drawn in the cell's states.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            quality_combo(id.clone(), self.options.descriptions(cx))
                .popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone())))
                .textfield_template(autocomplete_field(theme.clone(), Some(states.clone())))
                .enabled(!states.has("disabled"))
                .spawn(cx)
                .into()
        });
        div().w(px(Self::WIDTH)).child(cell).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// --- SearchSelector ----------------------------------------------------------------------------------------

/// The trigger states SearchSelector draws through its selector theme (`selector.lss`).
const SEARCH_SELECTOR_STATES: [&str; 5] = ["hover", "pressed", "focused", "invalid", "disabled"];

/// SearchSelector's own `.lss` has only layout; its trigger is a selector (`selector.lss`) and its popup's
/// search field a text field (`textfield.lss`), both shown beside it. The page binds and pins the trigger and
/// binds the search field.
pub(super) struct SearchSelectorSurface {
    control: Entity<search_selector::SearchSelectorControl>,
    options: SelectorOptions,
    cells: Cells,
}

/// Draws the SDK template with the picked states in the trigger's state (Design mode), or as the control is.
/// The theme colors the trigger; the template decides from this state whether the focus ring shows.
struct PinnedSearchSelectorTemplate {
    pinned: Option<StateSet>,
}

impl search_selector::SearchSelectorTemplate for PinnedSearchSelectorTemplate {
    fn render(
        &self,
        mut model: search_selector::SearchSelectorRenderModel,
        handlers: search_selector::SearchSelectorTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        if let Some(states) = &self.pinned {
            let state = &mut model.trigger_state;
            state.hovered = states.has("hover");
            state.focused = states.has("focused");
            state.focus_visible = state.focused;
            state.invalid = states.has("invalid");
            model.enabled = !states.has("disabled");
        }
        search_selector::default_search_selector_template().render(model, handlers, window, cx)
    }
}

/// The trigger's theme for the `selector` control in `theme`, drawn in `pinned` when set.
fn search_selector_trigger(theme: Theme, pinned: Option<StateSet>) -> Arc<dyn SelectorTheme> {
    let panel = selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone()));
    Arc::new(PinnedSelectorTheme { base: StyledSelectorTheme::new(ThemeSource::Fixed(theme), panel), pinned })
}

fn search_quality(id: impl Into<SharedString>, descriptions: bool) -> search_selector::SearchSelectorBuilder {
    search_selector::SearchSelectorBuilder::from_selector_items(id, selector_items(descriptions))
        .aria_label(messages::msg_image_quality())
        .placeholder(messages::msg_select_quality())
        .search_aria_label(messages::msg_search_quality())
        .search_placeholder(messages::msg_search_quality_hint())
        .no_matches_text(messages::msg_no_matches())
}

impl SearchSelectorSurface {
    const WIDTH: f32 = 320.;

    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let control = search_quality("workshop-sdk-search-selector", true).spawn(cx);
        let target = control.clone();
        let options = SelectorOptions::new(
            "search-selector",
            "selector",
            crate::language::messages::msg_wss_search_icon_position,
            "search_icon_position",
            look,
            cx,
            move |items, cx| {
                target.update(cx, |control, cx| control.set_selector_items(items, cx));
            },
        );
        Box::new(Self { control, options, cells: Cells::default() })
    }
}

impl SurfaceControl for SearchSelectorSurface {
    fn title(&self) -> &'static str {
        "Search Selector"
    }

    fn stage_width(&self) -> Option<f32> {
        Some(Self::WIDTH)
    }

    fn view(&self) -> AnyView {
        self.control.clone().into()
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(None)
    }

    /// The trigger's `selector.lss` draws its states; the popup's search field reads `textfield.lss`.
    fn composed(&self) -> &'static [&'static str] {
        &["selector", "textfield"]
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.cells.clear();
        let trigger = search_selector_trigger(theme.clone(), pinned.cloned());
        let field = autocomplete_field(theme.clone(), None);
        self.control.update(cx, |control, cx| {
            control.set_selector_theme(trigger, cx);
            control.set_popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme)), cx);
            control.set_textfield_template(field, cx);
            control.set_template(Arc::new(PinnedSearchSelectorTemplate { pinned: pinned.cloned() }), cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.control.update(cx, |control, cx| control.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        SEARCH_SELECTOR_STATES.to_vec()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(
            &self.control,
            move |side: &mut ControlSide, _, event: &search_selector::SearchSelectorEvent, cx| {
                let state = match event {
                    search_selector::SearchSelectorEvent::FocusChanged { focused } => Some(("focused", *focused)),
                    _ => None,
                };
                on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
            },
        )
    }

    /// A search selector of its own, its trigger drawn in the cell's states.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            search_quality(id.clone(), self.options.descriptions(cx))
                .selector_theme(search_selector_trigger(theme.clone(), Some(states.clone())))
                .popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone())))
                .template(Arc::new(PinnedSearchSelectorTemplate { pinned: Some(states.clone()) }))
                .textfield_template(autocomplete_field(theme.clone(), None))
                .enabled(!states.has("disabled"))
                .spawn(cx)
                .into()
        });
        div().w(px(Self::WIDTH)).child(cell).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// --- SelectionPanel ----------------------------------------------------------------------------------------

/// The panel's style: the `selection_panel` control in `theme` (the floating menu's surface and rows).
fn selection_panel_menu(theme: Theme) -> xgpui_luma::controls::popup_menu::MenuSource {
    let binding = xgpui_luma::style::StyleBinding::new("selection_panel", ThemeSource::Fixed(theme));
    Arc::new(move || binding.clone())
}

/// Draws the SDK panel template enabled or disabled as Design mode picks it (Design disables the live panel's
/// input, which would otherwise draw its rows disabled), or as the panel is.
struct PinnedSelectionPanelTemplate {
    base: Arc<dyn selection_panel::SelectionPanelTemplate<selection_panel::SelectionPanelItem>>,
    pinned: Option<StateSet>,
}

impl selection_panel::SelectionPanelTemplate<selection_panel::SelectionPanelItem> for PinnedSelectionPanelTemplate {
    fn render(
        &self,
        model: &selection_panel::SelectionPanelRenderModel<'_, selection_panel::SelectionPanelItem>,
        handlers: selection_panel::SelectionPanelTemplateHandlers,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let Some(states) = &self.pinned else {
            return self.base.render(model, handlers, cx);
        };
        let pinned = selection_panel::SelectionPanelRenderModel {
            panel_id: model.panel_id,
            control_id: model.control_id,
            items: model.items,
            visible_indices: model.visible_indices,
            selected_source_index: model.selected_source_index,
            active_visible_index: model.active_visible_index,
            hovered_visible_index: model.hovered_visible_index,
            pressed_visible_index: model.pressed_visible_index,
            open: model.open,
            enabled: !states.has("disabled"),
            focus: model.focus,
            item_template: model.item_template,
            menu: model.menu.clone(),
            show_selection_marker: model.show_selection_marker,
            icons: model.icons,
            show_panel_chrome: model.show_panel_chrome,
        };
        self.base.render(&pinned, handlers, cx)
    }
}

fn selection_panel_template(
    pinned: Option<StateSet>,
) -> Arc<dyn selection_panel::SelectionPanelTemplate<selection_panel::SelectionPanelItem>> {
    Arc::new(PinnedSelectionPanelTemplate { base: selection_panel::default_selection_panel_template(), pinned })
}

fn selection_panel_items(descriptions: bool) -> [selection_panel::SelectionPanelItem; 5] {
    use lucide_svg_static::Icon;
    use selection_panel::SelectionPanelItem;

    let [high, standard, original, saver] = quality_labels(descriptions);
    [
        SelectionPanelItem::new("high").icon(Icon::Image).label(high),
        SelectionPanelItem::new("automatic").icon(Icon::WandSparkles).label(messages::msg_automatic()),
        SelectionPanelItem::new("standard").icon(Icon::SlidersHorizontal).label(standard),
        SelectionPanelItem::new("original").icon(Icon::FileImage).label(original).enabled(false),
        SelectionPanelItem::new("data-saver").icon(Icon::Gauge).label(saver),
    ]
}

pub(super) fn selection_panel_builder(
    id: impl Into<SharedString>,
    descriptions: bool,
) -> selection_panel::SelectionPanelBuilder {
    selection_panel::SelectionPanelBuilder::new(id)
        .aria_label(messages::msg_image_quality())
        .items(selection_panel_items(descriptions))
        .selected_source_index(Some(0))
        .visible_row_limits(1, 3)
}

/// SelectionPanel extends the floating menu (`selection_panel.lss`): the page binds its look to the theme
/// and pins `:disabled`. Pinning a row's `:hover` is per-item state (#397 item 18).
pub(super) struct SelectionPanelSurface {
    control: Entity<selection_panel::SelectionPanelControl>,
    options: SelectorOptions,
    cells: Cells,
}

impl SelectionPanelSurface {
    const WIDTH: f32 = 340.;

    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let control = selection_panel_builder("workshop-sdk-selection-panel", true).spawn(cx);
        let panel = control.clone();
        let content = Choice::new(
            "selection-panel-content",
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["Label only", "Label + description"]),
            1,
            cx,
            move |side, index, cx| {
                panel.update(cx, |panel, cx| panel.set_items(selection_panel_items(index == 1), cx));
                side.bind_control(cx);
                cx.notify();
            },
        );
        let icon = Choice::new(
            "selection-panel-icon",
            crate::language::messages::msg_wss_item_icon_position(),
            look,
            labels(&POSITIONS),
            1,
            cx,
            |side, index, cx| side.set_root_property("item_icon_position", POSITIONS[index], cx),
        );
        let checkmark = super::group_surface::position_choice(
            "selection-panel-checkmark",
            crate::language::messages::msg_wss_checkmark_position(),
            look,
            cx,
            |side, value, cx| side.set_root_property("checkmark_position", value, cx),
        );
        super::group_surface::localize_options(
            &content,
            &[crate::language::messages::msg_wss_label_only, crate::language::messages::msg_wss_label_description],
            cx,
        );
        let options = SelectorOptions { content, icon, checkmark };
        Box::new(Self { control, options, cells: Cells::default() })
    }
}

impl SurfaceControl for SelectionPanelSurface {
    fn title(&self) -> &'static str {
        "Selection Panel"
    }

    fn design_options(&self) -> Option<AnyElement> {
        self.options.design_options(None)
    }

    fn view(&self) -> AnyView {
        self.control.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.cells.clear();
        let (menu, template) = (selection_panel_menu(theme), selection_panel_template(pinned.cloned()));
        self.control.update(cx, |control, cx| {
            control.set_menu(menu, cx);
            control.set_template(template, cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.control.update(cx, |control, cx| control.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(
            &self.control,
            move |side: &mut ControlSide, _, event: &selection_panel::SelectionPanelEvent, cx| {
                let state = match event {
                    selection_panel::SelectionPanelEvent::HoveredItemChanged { visible_index } => {
                        Some(("hover", visible_index.is_some()))
                    }
                    _ => None,
                };
                on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
            },
        )
    }

    /// A panel of its own in the theme, enabled or disabled as the cell's states are.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let cell = self.cells.get(&id, || {
            let control = selection_panel_builder(id.clone(), self.options.descriptions(cx))
                .template(selection_panel_template(Some(states.clone())))
                .enabled(!states.has("disabled"))
                .spawn(cx);
            let menu = selection_panel_menu(theme.clone());
            control.update(cx, |control, cx| control.set_menu(menu, cx));
            control.into()
        });
        div().w(px(Self::WIDTH)).child(cell).into_any_element()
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
    use xgpui_luma::style::PartRead;
    use xgpui_luma::controls::selector::SelectorTriggerStyle;
    use xgpui_luma::theme::InteractionState;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    /// The pages open the bound theme's floating menu, not the SDK's (#397).
    #[test]
    fn popups_open_the_bound_themes_menu() {
        let dark = xgpui_luma::style::dark_theme();
        let menu_fill = |binding: &xgpui_luma::style::StyleBinding| {
            use xgpui_luma::style::PartRead;
            xgpui_luma::controls::floating_menu::MenuStyle::resolve(binding).panel().color("background")
        };
        let want = menu_fill(&xgpui_luma::style::StyleBinding::new("floating_menu", ThemeSource::Fixed(dark.clone())));
        let sdk = menu_fill(&xgpui_luma::controls::floating_menu::default_floating_menu_theme().style());
        assert_ne!(want, sdk, "the dark menu differs from the SDK's");

        let popup = popup_menu_theme(dark.clone(), None);
        assert_eq!(menu_fill(&popup.menu()), want, "popup menu and split button");
        let selector = search_selector_trigger(dark.clone(), None).menu();
        assert_eq!(menu_fill(&selector), want, "selector");
        assert_eq!(menu_fill(&autocomplete_theme(dark).menu()), want, "autocomplete");
    }

    fn pin_and_show_matrix(side: &Entity<ControlSide>, state: &str, cx: &mut gpui::VisualTestContext) {
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction(state, cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has(state), "{pinned:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw the control");
    }

    #[test]
    fn selector_keeps_the_title_and_translates_the_open_rows() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "popup-selector");
        let side = cx.update(|_, cx| page.read(cx).side());
        let selector = cx.update(|window, cx| {
            let surface = side.read(cx).control_as::<SelectorSurface>().unwrap();
            let selector = surface.selector();
            selector.read(cx).focus_handle(cx).focus(window, cx);
            selector
        });
        cx.run_until_parked();
        let value = "workshop-sdk-selector-value";
        let details = "workshop-sdk-selector-description-0";
        assert!(cx.debug_bounds(details).is_none());
        let height = cx.debug_bounds(value).unwrap().size.height;
        // Highlight Standard while High quality remains the committed selection.
        cx.simulate_keystrokes("space down");
        cx.run_until_parked();
        for (locale, left, name) in [(0, false, "Image quality"), (1, true, "جودة الصورة")] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            let title = cx.debug_bounds(value).unwrap();
            let chevron = cx.debug_bounds("workshop-sdk-selector-chevron").unwrap();
            let row = cx.debug_bounds("workshop-sdk-selector-label-0").unwrap();
            let mark = cx.debug_bounds("workshop-sdk-selector-check-0").unwrap();
            let description = cx.debug_bounds(details).unwrap();
            assert_eq!(title.size.height, height);
            assert_eq!(chevron.left() < title.left(), left);
            assert_eq!(mark.left() < row.left(), left);
            assert!(description.top() > row.top() && description.bottom() <= row.bottom());
            assert!(row.size.height > height);
            cx.update(|window, cx| {
                use xgpui_luma_l10n::L10nExt;
                assert_eq!(cx.tr_message(messages::msg_image_quality()).as_ref(), name);
                assert!(selector.read(cx).focus_handle(cx).is_focused(window));
                assert_eq!(selector.read(cx).selected_id().unwrap().as_ref(), "high");
                assert!(!side.read(cx).events_text(cx).contains("SelectionChanged"));
            });
        }
        // Click the description in the last row to catch clipping by single-line height estimates.
        let last = cx.debug_bounds("workshop-sdk-selector-description-3").unwrap();
        cx.simulate_click(last.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(selector.read(cx).selected_id().unwrap().as_ref(), "data-saver");
            let events = side.read(cx).events_text(cx);
            assert!(events.contains("توفير البيانات"), "{events}");
            assert!(!events.contains("الجوال"));
        });
        assert_eq!(cx.debug_bounds(value).unwrap().size.height, height);
    }

    #[test]
    fn selector_design_options_change_content_and_positions_independently() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "popup-selector");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (selector, content, chevron, checkmark) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<SelectorSurface>().unwrap();
            (
                surface.selector(),
                surface.options.content.clone(),
                surface.options.icon.clone(),
                surface.options.checkmark.clone(),
            )
        });
        selector.update(cx, |selector, cx| selector.set_selected_id("standard", cx));

        for (details, arrow, mark, locale, arrow_left, mark_left) in [
            (false, 2, 3, 0, true, false),
            (false, 2, 2, 0, true, true),
            (true, 3, 2, 1, false, true),
            (false, 0, 1, 1, true, false),
            (true, 0, 1, 0, false, true),
        ] {
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
            cx.update(|_, cx| {
                crate::language::set_language(locale, cx);
                content.select(usize::from(details), cx);
                chevron.select(arrow, cx);
                checkmark.select(mark, cx);
            });
            cx.run_until_parked();
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
            cx.update(|window, cx| {
                assert_eq!(selector.read(cx).selected_id().unwrap().as_ref(), "standard");
                selector.read(cx).focus_handle(cx).focus(window, cx);
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("space");
            cx.run_until_parked();
            let title = cx.debug_bounds("workshop-sdk-selector-value").unwrap();
            let row = cx.debug_bounds("workshop-sdk-selector-label-1").unwrap();
            assert_eq!(cx.debug_bounds("workshop-sdk-selector-description-1").is_some(), details);
            assert_eq!(cx.debug_bounds("workshop-sdk-selector-chevron").unwrap().left() < title.left(), arrow_left);
            assert_eq!(cx.debug_bounds("workshop-sdk-selector-check-1").unwrap().left() < row.left(), mark_left);
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
        }
    }

    #[test]
    fn the_selector_page_skips_disabled_items_and_pins_its_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "popup-selector");
        let side = cx.update(|_, cx| page.read(cx).side());
        let selector = cx.update(|_, cx| side.read(cx).control_as::<SelectorSurface>().expect("a selector").selector());
        cx.update(|window, cx| selector.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("space home down down enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(selector.read(cx).selected_id().map(|id| id.as_ref()), Some("data-saver")));
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Change"), "choosing is logged: {text}");
        pin_and_show_matrix(&side, "hover", cx);
    }

    #[test]
    fn split_button_mirrors_the_menu_button_and_keeps_the_end_icon_in_reading_order() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "split-button");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (popup, chevron) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<SplitButtonSurface>().unwrap();
            (surface.button.read(cx).inner_popup(), surface.chevron.clone())
        });
        popup.update(cx, |popup, cx| popup.set_motion_enabled(false, cx));
        for (locale, position, left) in [(0, 0, false), (1, 0, true), (1, 3, false), (0, 2, true)] {
            cx.update(|_, cx| {
                crate::language::set_language(locale, cx);
                chevron.select(position, cx);
            });
            cx.run_until_parked();
            let primary = cx.debug_bounds("workshop-sdk-split-button/primary").unwrap();
            let menu = cx.debug_bounds("workshop-sdk-split-button/disclosure").unwrap();
            assert_eq!(menu.left() < primary.left(), left, "locale={locale} position={position}");
            let icon = cx.debug_bounds("workshop-sdk-split-button/end-icon").unwrap();
            assert_eq!(icon.center().x < primary.center().x, locale == 1);
            cx.simulate_click(primary.center(), Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds("menu-row-export").is_none());
            cx.simulate_click(menu.center(), Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds("export-description-0").is_some());
            cx.simulate_keystrokes(if locale == 1 {
                "home down left enter"
            } else {
                "home down right enter"
            });
            cx.run_until_parked();
            let events = cx.update(|_, cx| side.read(cx).events_text(cx));
            assert!(events.contains("Activate") && events.contains("pdf"), "{events}");
            assert!(cx.debug_bounds("menu-row-export").is_none());
        }

        // Switch language with the second submenu command active.
        cx.simulate_keystrokes("down home down right down");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-png").is_some());
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        let parent = cx.debug_bounds("menu-row-export").unwrap();
        let png = cx.debug_bounds("menu-row-png").unwrap();
        assert!(png.center().x < parent.center().x);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let events = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(events.contains("png") && events.contains("صورة PNG"), "{events}");
    }

    #[test]
    fn the_split_button_page_acts_and_pins_its_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "split-button");
        let side = cx.update(|_, cx| page.read(cx).side());
        let button =
            cx.update(|_, cx| side.read(cx).control_as::<SplitButtonSurface>().expect("a split button").button());
        cx.update(|window, cx| button.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("space down end enter");
        cx.run_until_parked();
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Activate") && text.contains("copy"), "acting and choosing are logged: {text}");

        button.update(cx, |button, cx| button.set_primary_enabled(false, cx));
        cx.run_until_parked();
        let primary = cx.debug_bounds("workshop-sdk-split-button/primary").unwrap();
        let disclosure = cx.debug_bounds("workshop-sdk-split-button/disclosure").unwrap();
        let before = cx.update(|_, cx| side.read(cx).events_text(cx).matches("Activate").count());
        cx.simulate_click(primary.center(), Default::default());
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        let after = cx.update(|_, cx| side.read(cx).events_text(cx).matches("Activate").count());
        assert_eq!(before, after);
        cx.simulate_click(disclosure.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-export").is_some());
        cx.simulate_keystrokes("home enter");
        cx.run_until_parked();
        let events = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(events.contains("duplicate"), "{events}");
        button.update(cx, |button, cx| button.set_primary_enabled(true, cx));
        pin_and_show_matrix(&side, "pressed", cx);
    }

    #[test]
    fn autocomplete_refilters_typed_text_and_translates_accepted_suggestions() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "autocomplete-textfield");
        let side = cx.update(|_, cx| page.read(cx).side());
        let control = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<AutocompleteSurface>().unwrap();
            surface.control.clone()
        });
        let field = cx.debug_bounds("workshop-surface-control").unwrap();
        cx.simulate_click(field.center(), Default::default());
        cx.run_until_parked();
        cx.simulate_input("a");
        cx.run_until_parked();
        // In the app shell Escape is bound to EscapeFocus before raw key handlers run.
        cx.dispatch_action(xgpui_luma::focus::EscapeFocus);
        cx.run_until_parked();
        cx.update(|window, cx| assert!(control.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("home end pageup pagedown");
        cx.run_until_parked();
        assert!(cx.debug_bounds("autocomplete-popup").is_none());
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
        assert!(cx.debug_bounds("autocomplete-popup").is_some());
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        cx.update(|_, cx| {
            let events = side.read(cx).events_text(cx);
            assert!(events.contains("data-saver"), "{events}");
            assert!(control.read(cx).selected_id().is_none());
        });
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("Standard");
        cx.run_until_parked();
        for (locale, matches) in [(0, true), (1, false), (0, true)] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("autocomplete-empty").is_none(), matches);
            if let Some(empty) = cx.debug_bounds("autocomplete-empty") {
                let popup = cx.debug_bounds("autocomplete-popup").unwrap();
                assert!(popup.size.height < empty.size.height * 2., "a single empty-results row");
            }
            assert_eq!(cx.debug_bounds("autocomplete-menu-description-0").is_some(), matches);
            let clear = cx.debug_bounds("autocomplete-clear").unwrap();
            assert_eq!(clear.left() < field.center().x, locale == 1);
            cx.update(|_, cx| assert!(control.read(cx).selected_id().is_none()));
        }
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(control.read(cx).selected_id().unwrap().as_ref(), "standard");
            let status = side.read(cx).control_as::<AutocompleteSurface>().unwrap().status().unwrap();
            assert!(status.contains("selected: قياسية"), "{status}");
        });
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("الجوال");
        cx.run_until_parked();
        assert!(cx.debug_bounds("autocomplete-empty").is_some(), "descriptions are not searchable");
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("توفير");
        cx.run_until_parked();
        let details = cx.debug_bounds("autocomplete-menu-description-0").unwrap();
        cx.simulate_click(details.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(control.read(cx).selected_id().unwrap().as_ref(), "data-saver");
            assert!(side.read(cx).events_text(cx).contains("توفير البيانات"));
        });
        let clear = cx.debug_bounds("autocomplete-clear").unwrap();
        cx.simulate_click(clear.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("autocomplete-clear").is_none());
        cx.update(|_, cx| assert!(control.read(cx).selected_id().is_none()));
    }

    #[test]
    fn autocomplete_design_options_control_content_and_clear_button_side() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "autocomplete-textfield");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (content, clear) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<AutocompleteSurface>().unwrap();
            (surface.content.clone(), surface.clear.clone())
        });
        for (described, position) in [(false, 2), (true, 3)] {
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
            cx.update(|_, cx| {
                content.select(usize::from(described), cx);
                clear.select(position, cx);
            });
            cx.run_until_parked();
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
            let field = cx.debug_bounds("workshop-surface-control").unwrap();
            cx.simulate_click(field.center(), Default::default());
            cx.run_until_parked();
            cx.simulate_keystrokes("secondary-a");
            cx.simulate_input("sta");
            cx.run_until_parked();
            let clear = cx.debug_bounds("autocomplete-clear").unwrap();
            assert_eq!(clear.left() < field.center().x, position == 2);
            assert!(cx.debug_bounds("autocomplete-menu-label-0").is_some());
            assert_eq!(cx.debug_bounds("autocomplete-menu-description-0").is_some(), described);
        }
    }

    #[test]
    fn the_autocomplete_page_pins_its_text_field_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "autocomplete-textfield");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<AutocompleteSurface>().is_some()));
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.toggle_state("focused", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("focused"), "{pinned:?}");
        pin_and_show_matrix(&side, "hover", cx);
    }

    /// Autocomplete and SearchSelector open their popup in the bound theme's floating menu: switched to dark,
    /// the open popup paints the dark menu's fill, not the SDK's (#397).
    #[test]
    fn the_autocomplete_and_search_selector_popups_follow_the_bound_theme() {
        for (id, typed) in [("autocomplete-textfield", Some("a")), ("search-selector", None)] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            side.update(cx, |side, cx| side.choose_mode("dark", cx));
            cx.run_until_parked();
            let theme = cx.update(|_, cx| side.read(cx).bound_theme());
            let menu = |binding: &xgpui_luma::style::StyleBinding| {
                use xgpui_luma::style::PartRead;
                xgpui_luma::controls::floating_menu::MenuStyle::resolve(binding).panel().color("background")
            };
            let want = menu(&selector_list::selector_items_panel_source(ThemeSource::Fixed(theme))());
            let sdk = menu(&xgpui_luma::style::StyleBinding::sdk("floating_menu"));
            assert_ne!(want, sdk, "{id}: the dark menu differs from the SDK's");

            let at = cx.debug_bounds("workshop-surface-control").expect("the control").center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
            if let Some(text) = typed {
                cx.simulate_input(text);
                cx.run_until_parked();
            }
            let painted = cx.update(|window, _| {
                window.painted_quads().iter().any(|quad| quad.background == gpui::Background::from(want))
            });
            assert!(painted, "{id}: the open popup paints the dark menu's fill");
        }
    }

    /// A disabled field or trigger paints its `:disabled` fill opaque, not faded over what's behind it (#397).
    #[test]
    fn disabled_fills_are_opaque() {
        for (id, control) in [("combobox", "textfield"), ("popup-menu", "popup_menu"), ("split-button", "popup_menu")] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            side.update(cx, |side, cx| side.show_matrix(cx));
            cx.run_until_parked();
            let theme = cx.update(|_, cx| side.read(cx).bound_theme());
            let key = theme.key_named(control, &[], &["disabled"]).expect("key");
            let fill = theme.resolve(&key).root().background().expect("a disabled fill");
            let fill = gpui::Background::from(gpui::Hsla::from(fill));
            let painted = cx.update(|window, _| window.painted_quads().iter().any(|quad| quad.background == fill));
            assert!(painted, "{id}: a disabled cell paints its fill at full opacity");
        }
    }

    /// Design mode pins `state` with the key's switch (or the interaction picker for an exclusive state).
    fn pin(side: &Entity<ControlSide>, state: &str, exclusive: bool, cx: &mut gpui::VisualTestContext) -> StateSet {
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| {
            if exclusive {
                side.choose_interaction(state, cx)
            } else {
                side.toggle_state(state, cx)
            }
        });
        cx.run_until_parked();
        cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states")
    }

    #[test]
    fn combobox_preserves_the_open_query_and_matches_only_localized_titles() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "combobox");
        let side = cx.update(|_, cx| page.read(cx).side());
        let combo = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ComboBoxSurface>().unwrap();
            surface.control.clone()
        });
        let field = cx.debug_bounds("workshop-surface-control").unwrap();
        cx.simulate_click(field.center(), Default::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("down end");
        cx.run_until_parked();
        cx.simulate_keystrokes("pageup pagedown");
        cx.run_until_parked();
        cx.update(|_, cx| {
            let events = side.read(cx).events_text(cx);
            assert!(events.contains("data-saver"), "{events}");
            assert!(!events.contains("original"), "{events}");
        });
        cx.simulate_keystrokes("escape home end pageup pagedown");
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-sdk-combobox-label-0").is_none());
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("standard");
        cx.run_until_parked();
        for (locale, matches) in [(0, true), (1, false), (0, true)] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("combobox-empty").is_none(), matches);
            assert_eq!(cx.debug_bounds("workshop-sdk-combobox-label-1").is_some(), matches);
            assert!(cx.debug_bounds("workshop-sdk-combobox-label-0").is_none());
            let arrow = cx.debug_bounds("combobox-arrow").unwrap();
            let clear = cx.debug_bounds("combobox-clear").unwrap();
            assert_eq!(arrow.left() < clear.left(), locale == 1);
            assert_eq!(clear.left() < field.center().x, locale == 1);
            cx.update(|_, cx| assert_eq!(combo.read(cx).selected_id().unwrap().as_ref(), "high"));
        }
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("sharper");
        cx.run_until_parked();
        assert!(cx.debug_bounds("combobox-empty").is_some());
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("توفير");
        cx.run_until_parked();
        let details = cx.debug_bounds("workshop-sdk-combobox-description-3").unwrap();
        cx.simulate_click(details.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(combo.read(cx).selected_id().unwrap().as_ref(), "data-saver");
            let events = side.read(cx).events_text(cx);
            assert!(events.contains("توفير البيانات"), "{events}");
            assert!(!events.contains("الجوال"));
        });
        let clear = cx.debug_bounds("combobox-clear").unwrap();
        cx.simulate_click(clear.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("combobox-clear").is_none());
        cx.update(|_, cx| assert!(combo.read(cx).selected_id().is_none()));
    }

    #[test]
    fn combobox_design_overrides_move_each_button_and_checkmark_independently() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "combobox");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (content, arrow, clear, checkmark) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ComboBoxSurface>().unwrap();
            let options = &surface.options;
            (options.content.clone(), options.icon.clone(), surface.clear.clone(), options.checkmark.clone())
        });
        for (described, arrow_side, clear_side, check_side) in [(false, 2, 3, 2), (true, 3, 2, 2), (true, 2, 2, 3)] {
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
            cx.update(|_, cx| {
                content.select(usize::from(described), cx);
                arrow.select(arrow_side, cx);
                clear.select(clear_side, cx);
                checkmark.select(check_side, cx);
            });
            cx.run_until_parked();
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
            let field = cx.debug_bounds("workshop-surface-control").unwrap();
            let arrow = cx.debug_bounds("combobox-arrow").unwrap();
            let clear = cx.debug_bounds("combobox-clear").unwrap();
            assert_eq!(arrow.left() < field.center().x, arrow_side == 2);
            assert_eq!(clear.left() < field.center().x, clear_side == 2);
            assert!(arrow.right() <= clear.left() || clear.right() <= arrow.left());
            cx.simulate_click(arrow.center(), Default::default());
            cx.run_until_parked();
            let row = cx.debug_bounds("workshop-sdk-combobox-label-0").unwrap_or_else(|| {
                let events = cx.update(|_, cx| side.read(cx).events_text(cx));
                panic!("arrow {arrow_side}, clear {clear_side}, mark {check_side}: {events}");
            });
            assert!(cx.debug_bounds("workshop-sdk-combobox-label-3").is_some());
            let mark = cx.debug_bounds("workshop-sdk-combobox-check-0").unwrap();
            assert_eq!(mark.left() < row.left(), check_side == 2);
            assert_eq!(cx.debug_bounds("workshop-sdk-combobox-description-0").is_some(), described);
            cx.simulate_click(row.center(), Default::default());
            cx.run_until_parked();
        }
    }

    /// ComboBox offers its field's states; pinning `:invalid` gives the field a different border (#397).
    #[test]
    fn the_combobox_page_pins_its_field_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "combobox");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<ComboBoxSurface>().is_some()));
        let pinned = pin(&side, "invalid", false, cx);
        assert!(pinned.has("invalid"), "{pinned:?}");
        let theme = xgpui_luma::style::default_theme();
        // Resolved the way the field draws (`resolve_style`).
        let (pinned_border, plain_border) = cx.update(|_, _| {
            let border = |pinned: Option<StateSet>| {
                autocomplete_field(theme.clone(), pinned)
                    .resolve_style(Default::default(), true, &xgpui_luma::style::lss::Overrides::new())
                    .root()
                    .color("border")
            };
            (border(Some(pinned.clone())), border(None))
        });
        assert_ne!(pinned_border, plain_border, "the pinned field draws the invalid border");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw comboboxes");
    }

    #[test]
    fn search_selector_refilters_the_open_query_without_changing_the_selection() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "search-selector");
        let side = cx.update(|_, cx| page.read(cx).side());
        let control = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<SearchSelectorSurface>().unwrap();
            surface.control.clone()
        });
        control.update(cx, |control, cx| control.set_selected_id("standard", cx));
        cx.update(|window, cx| control.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        let row = "workshop-sdk-search-selector-label-0";
        let description = "workshop-sdk-search-selector-description-0";
        let empty = "search-selector-empty";
        cx.simulate_input("high");
        cx.run_until_parked();
        for (locale, matches) in [(0, true), (1, false), (0, true)] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds(empty).is_some(), !matches);
            assert_eq!(cx.debug_bounds(row).is_some(), matches);
            assert_eq!(cx.debug_bounds(description).is_some(), matches);
            assert!(cx.debug_bounds("workshop-sdk-search-selector-label-1").is_none());
            let icon = cx.debug_bounds("search-selector-icon").unwrap();
            let title = cx.debug_bounds("search-selector-label").unwrap();
            assert_eq!(icon.left() < title.left(), locale == 1);
            cx.update(|_, cx| {
                assert_eq!(control.read(cx).selected_id().unwrap().as_ref(), "standard");
                assert!(!side.read(cx).events_text(cx).contains("Clear"));
            });
        }
        cx.simulate_keystrokes("secondary-a backspace");
        cx.simulate_input("sharper");
        cx.run_until_parked();
        assert!(cx.debug_bounds(empty).is_some(), "descriptions are not searchable");
        cx.simulate_keystrokes("secondary-a backspace");
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        cx.simulate_input("جودة");
        cx.run_until_parked();
        let mark = cx.debug_bounds("workshop-sdk-search-selector-check-0").unwrap();
        assert!(mark.left() < cx.debug_bounds(row).unwrap().left());
        let details = cx.debug_bounds(description).unwrap();
        cx.simulate_click(details.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(control.read(cx).selected_id().unwrap().as_ref(), "high");
            let events = side.read(cx).events_text(cx);
            assert!(events.contains("جودة عالية"), "{events}");
            assert!(!events.contains("أوضح"));
        });
    }

    #[test]
    fn search_selector_design_overrides_survive_the_return_to_test() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "search-selector");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (content, icon, mark) = cx.update(|_, cx| {
            let options = &side.read(cx).control_as::<SearchSelectorSurface>().unwrap().options;
            (options.content.clone(), options.icon.clone(), options.checkmark.clone())
        });
        for (details, icon_side, check_side) in [(false, 2, 3), (true, 3, 2)] {
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
            cx.update(|_, cx| {
                content.select(usize::from(details), cx);
                icon.select(icon_side, cx);
                mark.select(check_side, cx);
            });
            cx.run_until_parked();
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
            let at = cx.debug_bounds("workshop-surface-control").unwrap().center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
            let icon = cx.debug_bounds("search-selector-icon").unwrap();
            let title = cx.debug_bounds("search-selector-label").unwrap();
            assert_eq!(icon.left() < title.left(), icon_side == 2);
            let row = cx.debug_bounds("workshop-sdk-search-selector-label-3").unwrap();
            let mark = cx.debug_bounds("workshop-sdk-search-selector-check-3").unwrap();
            assert_eq!(mark.left() < row.left(), check_side == 2);
            assert_eq!(cx.debug_bounds("workshop-sdk-search-selector-description-3").is_some(), details);
            cx.simulate_click(row.center(), Default::default());
            cx.run_until_parked();
        }
    }

    /// SearchSelector offers its trigger's states; pinning `:hover` gives the trigger a different background
    /// (#397).
    #[test]
    fn the_search_selector_page_pins_its_trigger_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "search-selector");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<SearchSelectorSurface>().is_some()));
        let (columns, _) = cx.update(|_, cx| side.read(cx).matrix_labels());
        assert!(columns.iter().any(|column| column == ":hover"), "the trigger's states are offered: {columns:?}");
        let pinned = pin(&side, "hover", true, cx);
        assert!(pinned.has("hover"), "{pinned:?}");
        let theme = xgpui_luma::style::default_theme();
        let background = |pinned: Option<StateSet>| {
            use xgpui_luma::style::PartRead;
            xgpui_luma::controls::selector::resolve_selector_trigger(
                &search_selector_trigger(theme.clone(), pinned).style(),
                SelectorTriggerStyle::default(),
                Default::default(),
                1.0,
            )
            .root()
            .color("background")
        };
        assert_ne!(background(Some(pinned)), background(None), "the pinned trigger draws its hover background");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw search selectors");
    }

    /// Pinning `:focused` on the SearchSelector page paints the trigger's focus ring on the stage (#397).
    #[test]
    fn the_search_selector_page_paints_a_pinned_focus_ring() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "search-selector");
        let side = cx.update(|_, cx| page.read(cx).side());
        let ring = {
            use xgpui_luma::style::PartRead;
            xgpui_luma::controls::selector::resolve_selector_trigger(
                &search_selector_trigger(xgpui_luma::style::default_theme(), None).style(),
                SelectorTriggerStyle::default(),
                xgpui_luma::controls::selector::SelectorVisualState {
                    interaction: InteractionState { focused: true, ..Default::default() },
                    ..Default::default()
                },
                1.0,
            )
            .root()
            .color("focus_border")
        };
        // Only the stage: the toolbar's switch and zoom slider are edged in the same accent as the ring.
        let ring_painted = |cx: &mut gpui::VisualTestContext| {
            let stage = cx.debug_bounds("workshop-surface-stage").expect("the stage");
            cx.update(|window, _| {
                let stage = stage.scale(window.scale_factor());
                window
                    .painted_quads()
                    .iter()
                    .any(|quad| quad.border_color == ring && stage.intersects(&quad.bounds))
            })
        };
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(!ring_painted(cx), "no ring with nothing pinned");
        let pinned = pin(&side, "focused", false, cx);
        assert!(pinned.has("focused"), "{pinned:?}");
        assert!(ring_painted(cx), "the pinned focus ring is painted");
    }

    #[test]
    fn selection_panel_mirrors_independent_positions_and_activates_the_last_visible_choice() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "selection-panel");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (panel, content, icon, check) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<SelectionPanelSurface>().unwrap();
            let options = &surface.options;
            (surface.control.clone(), options.content.clone(), options.icon.clone(), options.checkmark.clone())
        });
        for (locale, details, icon_side, mark_side, icon_left, mark_left) in [
            (0, true, 1, 0, true, false),
            (1, true, 1, 0, false, true),
            (1, false, 2, 0, true, true),
            (1, true, 1, 3, false, false),
        ] {
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
            cx.update(|_, cx| {
                crate::language::set_language(locale, cx);
                content.select(usize::from(details), cx);
                icon.select(icon_side, cx);
                check.select(mark_side, cx);
            });
            cx.run_until_parked();
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
            cx.run_until_parked();
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
            let label = cx.debug_bounds("workshop-sdk-selection-panel-label-0").unwrap();
            let icon = cx.debug_bounds("workshop-sdk-selection-panel-icon-0").unwrap();
            let check = cx.debug_bounds("workshop-sdk-selection-panel-check-0").unwrap();
            assert_eq!(cx.debug_bounds("workshop-sdk-selection-panel-description-0").is_some(), details);
            assert!(cx.debug_bounds("workshop-sdk-selection-panel-description-1").is_none());
            assert_eq!(icon.left() < label.left(), icon_left);
            assert_eq!(check.left() < label.left(), mark_left);
            if icon_left == mark_left {
                assert_eq!(check.left() < icon.left(), mark_left);
            }
        }
        let bottom = cx.debug_bounds("workshop-sdk-selection-panel-row-2").unwrap().bottom();
        cx.update(|window, cx| panel.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        // Skip disabled Original and reveal Data Saver in the measured viewport.
        cx.simulate_keystrokes("home down down down enter");
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("workshop-sdk-selection-panel-row-4").unwrap().bottom(), bottom);
        let events = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(events.contains("data-saver"), "{events}");
    }

    /// Selection Panel offers `:disabled`; pinned or not, the live panel draws enabled or disabled as picked,
    /// though Design mode disables its input (#397).
    #[test]
    fn the_selection_panel_page_binds_its_look_and_pins_disabled() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "selection-panel");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<SelectionPanelSurface>().is_some()));
        let pinned = pin(&side, "disabled", true, cx);
        assert!(pinned.has("disabled"), "{pinned:?}");
        // The style the page binds is the theme's floating-menu rows, not left at a default.
        let menu = (selection_panel_menu(xgpui_luma::style::default_theme()))();
        let rows = xgpui_luma::controls::floating_menu::MenuStyle::resolve(&menu).row_colors();
        assert!(rows.hover_background.a > 0.0, "the theme's row hover is bound");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw panels");
    }
}

//! The affordances and popup chrome of combobox, search selector and autocomplete follow the theme they
//! are given: its length scale and its own `.lss` values (#584).
use std::sync::{Arc, Mutex};

use gpui::{App, Div, Focusable, Modifiers, Pixels, Stateful, TestAppContext, VisualTestContext, Window, px};

use super::autocomplete::{self, StyledAutocompleteTheme};
use super::behavior::SelectionItem;
use super::{combobox, search_selector, selector_list};
use crate::controls::floating_menu::floating_menu_source;
use crate::controls::textfield::{
    TextFieldRenderModel, TextFieldTemplate, TextFieldTemplateHandlers, ThemedTextFieldTemplate,
};
use crate::controls::text::StyledTextFieldTheme;
use crate::style::lss::{Source, Theme};
use crate::style::{PartRead, StyleBinding, ThemeSource};

fn themed(scale: f32, lss: &str) -> Theme {
    let theme = crate::style::default_theme();
    let sheet = theme.stylesheet().with_source("look", Source::new("look.lss", lss)).expect("compiles");
    theme.with_stylesheet(&sheet).expect("binds").with_length_scale(scale).expect("scales")
}

fn field(theme: &Theme) -> Arc<dyn TextFieldTemplate> {
    Arc::new(ThemedTextFieldTemplate::new(Arc::new(StyledTextFieldTheme::new(ThemeSource::Fixed(theme.clone())))))
}

/// A field template that records the trailing text inset it draws with.
struct Recording(Arc<dyn TextFieldTemplate>, Arc<Mutex<f32>>);

impl TextFieldTemplate for Recording {
    fn style(&self) -> StyleBinding {
        self.0.style()
    }

    fn render(
        &self,
        model: &TextFieldRenderModel<'_>,
        handlers: TextFieldTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        *self.1.lock().unwrap() = model.style.root().number("content_inset_right");
        self.0.render(model, handlers, window, cx)
    }
}

fn items() -> [SelectionItem; 2] {
    [SelectionItem::new("a", "Alpha"), SelectionItem::new("b", "Beta")]
}

fn width(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
    cx.debug_bounds(selector).expect(selector).size.width
}

/// The combobox's arrow and, with text typed, its clear button.
fn combobox_widths(scale: f32, lss: &str) -> (Pixels, Pixels, f32) {
    let theme = themed(scale, lss);
    let inset = Arc::new(Mutex::new(0.));
    let template: Arc<dyn TextFieldTemplate> = Arc::new(Recording(field(&theme), inset.clone()));
    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let builder = combobox::new("zoom", items())
            .motion_enabled(false)
            .textfield_template(template.clone())
            .popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone())));
        combobox::ComboBoxControl::from_builder(builder, cx)
    });
    cx.update(|window, app| control.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_input("Al");
    cx.run_until_parked();
    let widths = (width(cx, "combobox-arrow"), width(cx, "combobox-clear"));
    let inset = *inset.lock().unwrap();
    (widths.0, widths.1, inset)
}

/// The autocomplete's clear button, with text typed.
fn autocomplete_width(scale: f32, lss: &str) -> (Pixels, f32) {
    let theme = themed(scale, lss);
    let inset = Arc::new(Mutex::new(0.));
    let template: Arc<dyn TextFieldTemplate> = Arc::new(Recording(field(&theme), inset.clone()));
    let menu = floating_menu_source(ThemeSource::Fixed(theme.clone()));
    let binding = StyleBinding::new("autocomplete", ThemeSource::Fixed(theme.clone()));
    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let builder = autocomplete::new("zoom", items())
            .textfield_template(template.clone())
            .autocomplete_theme(Arc::new(StyledAutocompleteTheme::new(binding.clone(), menu.clone())))
            .popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone())));
        autocomplete::AutocompleteControl::from_builder(builder, cx)
    });
    cx.update(|window, app| control.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_input("Al");
    cx.run_until_parked();
    let width = width(cx, "autocomplete-clear");
    let inset = *inset.lock().unwrap();
    (width, inset)
}

/// The search selector's trigger icon slot, and its popup's search area height. The theme is bound after
/// the control exists, as a zoom slider does.
fn search_selector_sizes(scale: f32, lss: &str) -> (Pixels, Pixels) {
    let theme = themed(scale, lss);
    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let builder = search_selector::new("zoom", items()).motion_enabled(false);
        search_selector::SearchSelectorControl::from_builder(builder, cx)
    });
    control.update(cx, |control, cx| {
        control.set_popup_menu(selector_list::selector_items_panel_source(ThemeSource::Fixed(theme.clone())), cx);
        control.set_textfield_template(field(&theme), cx);
    });
    cx.run_until_parked();
    let icon = width(cx, "search-selector-icon");
    let trigger = cx.debug_bounds("search-selector-label").expect("label").center();
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    (icon, cx.debug_bounds("search-selector-search").expect("search area").size.height)
}

#[test]
fn affordances_scale_with_the_theme() {
    let (arrow, clear, inset) = combobox_widths(1., "");
    assert_eq!(combobox_widths(2., ""), (arrow * 2., clear * 2., inset * 2.));

    let (clear, inset) = autocomplete_width(1., "");
    assert_eq!(autocomplete_width(2., ""), (clear * 2., inset * 2.));

    let (icon, search) = search_selector_sizes(1., "");
    let (zoomed_icon, zoomed_search) = search_selector_sizes(2., "");
    assert_eq!(zoomed_icon, icon * 2.);
    assert!((zoomed_search - search * 2.).abs() <= px(1.), "{search:?} → {zoomed_search:?}");
}

#[test]
fn affordances_follow_the_themes_lss() {
    let combo = "combobox { affordance_width = exact(30) }";
    let (arrow, clear, _) = combobox_widths(1., combo);
    assert_eq!((arrow, clear), (px(30.), px(30.)));

    let complete = "autocomplete { clear_width = exact(30) }";
    assert_eq!(autocomplete_width(1., complete).0, px(30.));

    let search = "search_selector { search_icon_width = exact(30) }";
    assert_eq!(search_selector_sizes(1., search).0, px(30.));
}

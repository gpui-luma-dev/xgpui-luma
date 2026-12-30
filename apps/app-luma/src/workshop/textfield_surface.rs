//! The SDK text field on the design surface page (issue #383), with the lab's Parley text field beside it (#105). Its
//! `.lss` (`textfield`) reads hover, focus, invalid and disabled; the fields are invalid while their text holds a
//! digit, so `:invalid` can be reached by typing one. Test mode's key follows hover and focus from either field's
//! events, so the two engines can be compared state by state. Each State matrix cell draws the SDK template, then
//! the lab's template with the sample as its text content.

use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, Render, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::text::StyledTextFieldTheme;
use xgpui_luma::controls::textfield::{
    self, TextField, TextFieldEvent, TextFieldRenderModel, TextFieldState, TextFieldTemplate,
    TextFieldTemplateHandlers, TextFieldTheme, ThemedTextFieldTemplate,
};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::ThemeSource;

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use xgpui_luma::controls::parley_text::{
    AreaChrome, AreaHandlers, FieldChrome, FieldHandlers, ParleyFieldTemplate, ParleyTextField, ParleyTextFieldEvent,
    ThemedParleyFieldTemplate, static_content,
};
use crate::theme::Look;

use super::choice_labels::{messages::*};
use xgpui_luma_l10n::L10nExt;
use lucide_svg_static::Icon;

/// The `.lss` states the text-field themes read.
pub(super) const STATES: [&str; 4] = ["hover", "focused", "invalid", "disabled"];

pub(super) struct TextFieldSurface {
    field: TextField,
    /// The lab's Parley field, drawn under the SDK field and bound the same way.
    parley: Entity<ParleyTextField>,
    /// The stage view: both fields, each under a small caption.
    stage: Entity<CompareFields>,
}

/// The two fields on one stage, each under a small caption naming its text engine.
struct CompareFields {
    /// The stage zoom, from the theme last bound.
    scale: f32,
    sdk: TextField,
    parley: Entity<ParleyTextField>,
}

impl Render for CompareFields {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let scale = self.scale;
        // The captions keep the pane's line height at actual size.
        let line_height = window.line_height() * scale;
        let caption = |text: fn() -> xgpui_luma_l10n::Message<'static>| {
            div()
                .text_size(px(11. * scale))
                .line_height(line_height)
                .text_color(gpui::rgb(0x6b6b6b))
                .child(crate::language::label(text))
        };
        div()
            .debug_selector(|| "workshop-sdk-textfield-compare".into())
            .flex()
            .flex_col()
            .w(px(290. * scale))
            .max_w_full()
            .gap(px(14. * scale))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4. * scale))
                    .child(caption(crate::language::messages::msg_wss_sdk_textfield))
                    .child(self.sdk.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4. * scale))
                    .child(caption(crate::language::messages::msg_wss_parley_textfield))
                    .child(self.parley.clone()),
            )
    }
}

/// Invalid while the text holds a digit, so `:invalid` can be reached by typing one.
pub(super) fn no_digits() -> Arc<dyn Fn(&str) -> bool + Send + Sync> {
    Arc::new(|text: &str| !text.chars().any(|c| c.is_ascii_digit()))
}

impl TextFieldSurface {
    pub(super) fn make(_look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let field = textfield::new("workshop-sdk-textfield")
            .full_width(true)
            .prefix_icon(Icon::MessageSquare)
            .aria_label(msg_textfield_reply())
            .placeholder(msg_textfield_prompt())
            .validator(no_digits())
            .spawn(cx);
        let parley = xgpui_luma::controls::parley_text::ParleyTextFieldBuilder::new("workshop-parley-textfield")
            .full_width(true)
            .prefix_icon(Icon::MessageSquare)
            .aria_label(msg_textfield_reply())
            .placeholder(msg_textfield_prompt())
            .validator(no_digits())
            .spawn(cx);
        let stage = cx.new(|_| CompareFields { scale: 1., sdk: field.clone(), parley: parley.clone() });
        Box::new(Self { field, parley, stage })
    }

    /// The SDK text field, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn field(&self) -> TextField {
        self.field.clone()
    }

    /// The Parley text field, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn parley(&self) -> Entity<ParleyTextField> {
        self.parley.clone()
    }
}

/// The text-field theme for the `textfield` control in `theme`.
pub(super) fn text_theme(theme: Theme) -> Arc<dyn TextFieldTheme> {
    Arc::new(StyledTextFieldTheme::new(ThemeSource::Fixed(theme)))
}

/// The text-field template for the `textfield` control in `theme`.
pub(super) fn template(theme: Theme) -> ThemedTextFieldTemplate {
    ThemedTextFieldTemplate::new(text_theme(theme))
}

/// `live` with the picked states in place of its hover, focus and invalid.
fn pinned_state(live: TextFieldState, states: &StateSet) -> TextFieldState {
    let focused = states.has("focused");
    TextFieldState {
        hovered: states.has("hover"),
        focused,
        focus_visible: focused,
        invalid: states.has("invalid"),
        ..live
    }
}

/// Draws the base template with the picked states (Design mode), or as the field is.
pub(super) struct PinnedTextFieldTemplate {
    pub(super) base: ThemedTextFieldTemplate,
    pub(super) pinned: Option<StateSet>,
}

impl TextFieldTemplate for PinnedTextFieldTemplate {
    fn style(&self) -> xgpui_luma::style::StyleBinding {
        self.base.style()
    }

    fn resolve_style(
        &self,
        state: TextFieldState,
        enabled: bool,
        overrides: &xgpui_luma::style::lss::Overrides,
    ) -> std::sync::Arc<xgpui_luma::style::lss::Resolved> {
        match &self.pinned {
            Some(states) => self.base.resolve_style(pinned_state(state, states), !states.has("disabled"), overrides),
            None => self.base.resolve_style(state, enabled, overrides),
        }
    }

    fn render(
        &self,
        model: &TextFieldRenderModel<'_>,
        handlers: TextFieldTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let Some(states) = &self.pinned else {
            return self.base.render(model, handlers, window, cx);
        };
        let pinned = TextFieldRenderModel {
            id: model.id,
            placeholder: model.placeholder,
            value: model.value,
            prefix_icon: model.prefix_icon,
            enabled: !states.has("disabled"),
            full_width: model.full_width,
            state: pinned_state(model.state, states),
            marked_range: model.marked_range.clone(),
            caret_visible: false,
            horizontal_scroll: model.horizontal_scroll,
            character_offsets: model.character_offsets.clone(),
            style: model.style.clone(),
        };
        self.base.render(&pinned, handlers, window, cx)
    }
}

/// Draws the lab's chrome template with the picked states (Design mode), or as the field is. The lab template resolves
/// its own style for the pinned states, as the SDK template's `resolve_style` does for the SDK field.
pub(super) struct PinnedParleyTemplate {
    pub(super) base: ThemedParleyFieldTemplate,
    pub(super) pinned: Option<StateSet>,
}

impl ParleyFieldTemplate for PinnedParleyTemplate {
    fn style(&self) -> xgpui_luma::style::StyleBinding {
        self.base.style()
    }

    fn render(
        &self,
        chrome: &FieldChrome<'_>,
        content: AnyElement,
        handlers: FieldHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let Some(states) = &self.pinned else {
            return self.base.render(chrome, content, handlers, window, cx);
        };
        let state = pinned_state(chrome.state, states);
        let enabled = !states.has("disabled");
        let pinned = FieldChrome {
            id: chrome.id,
            placeholder: chrome.placeholder,
            show_placeholder: chrome.show_placeholder,
            prefix_icon: chrome.prefix_icon,
            enabled,
            full_width: chrome.full_width,
            state,
            style: self.base.resolve_style(state, enabled, &xgpui_luma::style::lss::Overrides::new()),
        };
        self.base.render(&pinned, content, handlers, window, cx)
    }

    fn render_area(
        &self,
        chrome: &AreaChrome<'_>,
        content: AnyElement,
        scrollbar: Option<AnyElement>,
        handlers: AreaHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let Some(states) = &self.pinned else {
            return self.base.render_area(chrome, content, scrollbar, handlers, window, cx);
        };
        let state = pinned_state(chrome.state, states);
        let enabled = !states.has("disabled");
        let pinned = AreaChrome {
            id: chrome.id,
            placeholder: chrome.placeholder,
            show_placeholder: chrome.show_placeholder,
            enabled,
            full_width: chrome.full_width,
            rows: chrome.rows,
            state,
            style: self.base.resolve_style(state, enabled, &xgpui_luma::style::lss::Overrides::new()),
        };
        self.base.render_area(&pinned, content, scrollbar, handlers, window, cx)
    }
}

/// Handlers that do nothing, for a State matrix cell.
fn inert_handlers() -> TextFieldTemplateHandlers {
    TextFieldTemplateHandlers {
        editor: None,
        hover: Box::new(|_, _, _| {}),
        mouse_down: Box::new(|_, _, _| {}),
        mouse_move: Box::new(|_, _, _| {}),
        mouse_up: Box::new(|_, _, _| {}),
        mouse_up_out: Box::new(|_, _, _| {}),
        click: Box::new(|_, _, _| {}),
        key_down: Box::new(|_, _, _| {}),
        drag_move: Box::new(|_, _, _| {}),
    }
}

impl SurfaceControl for TextFieldSurface {
    fn title(&self) -> &'static str {
        "Text Field"
    }

    fn view(&self) -> AnyView {
        self.stage.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.stage.update(cx, |stage, cx| {
            stage.scale = theme.length_scale();
            cx.notify();
        });
        let sdk_template = PinnedTextFieldTemplate { base: template(theme.clone()), pinned: pinned.cloned() };
        self.field.update(cx, |field, cx| field.set_template(Arc::new(sdk_template), cx));
        // The Parley field takes the same theme for its text and the same template for its chrome.
        let parley_template = PinnedParleyTemplate {
            base: ThemedParleyFieldTemplate::new(text_theme(theme.clone())),
            pinned: pinned.cloned(),
        };
        self.parley
            .update(cx, |field, cx| field.set_theme_and_template(text_theme(theme), Arc::new(parley_template), cx));
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.field.update(cx, |field, cx| field.set_enabled(enabled, cx));
        self.parley.update(cx, |field, cx| field.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    fn lasting_states(&self, cx: &App) -> Vec<(&'static str, bool)> {
        vec![("invalid", self.field.read(cx).state().invalid)]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let on_parley = on_event;
        let sdk = cx.subscribe(&self.field, move |side: &mut ControlSide, field, event: &TextFieldEvent, cx| {
            let state = match event {
                TextFieldEvent::ValueChanged { .. } => Some(("invalid", field.read(cx).state().invalid)),
                TextFieldEvent::FocusChanged { focused } => Some(("focused", *focused)),
                TextFieldEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("SDK {event:?}"), state }, cx);
        });
        let parley =
            cx.subscribe(&self.parley, move |side: &mut ControlSide, field, event: &ParleyTextFieldEvent, cx| {
                let state = match event {
                    ParleyTextFieldEvent::ValueChanged { .. } => Some(("invalid", field.read(cx).is_invalid())),
                    ParleyTextFieldEvent::FocusChanged { focused } => Some(("focused", *focused)),
                    ParleyTextFieldEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                    ParleyTextFieldEvent::Submit { .. } | ParleyTextFieldEvent::Commit { .. } => None,
                    _ => None,
                };
                on_parley(side, SurfaceEvent { line: format!("Parley {event:?}"), state }, cx);
            });
        Subscription::join(sdk, parley)
    }

    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let template = template(theme.clone());
        let enabled = !states.has("disabled");
        let state = pinned_state(
            TextFieldState {
                reading_direction: xgpui_luma::infra::label::ReadingDirection::of(cx),
                ..Default::default()
            },
            states,
        );
        let style = template.resolve_style(state, enabled, &xgpui_luma::style::lss::Overrides::new());
        // The placeholder sizes the field; the sample text is drawn over it.
        let value = cx.tr_message(msg_textfield_sample());
        let placeholder = value.clone();
        let model = TextFieldRenderModel {
            id: &id,
            placeholder: &placeholder,
            value: &value,
            prefix_icon: None,
            enabled,
            full_width: false,
            state,
            marked_range: None,
            caret_visible: false,
            horizontal_scroll: 0.,
            character_offsets: Vec::new(),
            style,
        };
        let sdk_cell = template.render(&model, inert_handlers(), window, cx);

        // The same state drawn by the lab's template, with the sample as its text content.
        let parley_template = ThemedParleyFieldTemplate::new(text_theme(theme.clone()));
        let parley_style = parley_template.resolve_style(state, enabled, &xgpui_luma::style::lss::Overrides::new());
        let parley_id = SharedString::from(format!("{id}-parley"));
        let chrome = FieldChrome {
            id: &parley_id,
            placeholder: &placeholder,
            show_placeholder: false,
            prefix_icon: None,
            enabled,
            full_width: false,
            state,
            style: parley_style.clone(),
        };
        let parley_cell = parley_template.render(
            &chrome,
            static_content(&parley_style, value.clone()),
            FieldHandlers::inert(),
            window,
            cx,
        );
        div().flex().flex_col().gap(px(4.)).child(sdk_cell).child(parley_cell).into_any_element()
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
    fn switching_language_preserves_both_editors_and_the_focused_selection() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "textfield");
        let (sdk, parley) = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<TextFieldSurface>().unwrap();
            (surface.field(), surface.parley.clone())
        });
        assert!(cx.debug_bounds("workshop-surface-options").is_none());
        for (handle, text) in cx.update(|_, cx| {
            [(parley.read(cx).focus_handle(cx), "مرحبا Luma"), (sdk.read(cx).focus_handle(cx), "Luma مرحبا")]
        }) {
            cx.update(|window, cx| handle.focus(window, cx));
            cx.run_until_parked();
            cx.simulate_input(text);
            cx.run_until_parked();
        }
        cx.simulate_keystrokes("shift-home");
        cx.run_until_parked();
        let before = cx.update(|_, cx| {
            let before = sdk.read(cx).state().selection_range();
            assert!(before.is_some());
            crate::language::set_language(1, cx);
            before
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(cx.tr_message(msg_textfield_prompt()).as_ref(), "اكتب ردًا سريعًا…");
            assert!(sdk.read(cx).focus_handle(cx).is_focused(window));
            assert_eq!(sdk.read(cx).state().selection_range(), before);
            assert_eq!(sdk.read(cx).value(), "Luma مرحبا");
            assert_eq!(parley.read(cx).value(), "مرحبا Luma");
        });
    }

    #[test]
    fn the_text_field_page_edits_and_pins_its_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "textfield");
        assert!(cx.debug_bounds("workshop-surface-control").is_some());
        let side = cx.update(|_, cx| page.read(cx).side());
        let field = cx.update(|_, cx| side.read(cx).control_as::<TextFieldSurface>().expect("a text field").field());

        // Test: typing a digit makes the field invalid, and the key follows.
        cx.update(|window, cx| field.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Jumpy 4");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(field.read(cx).value(), "Jumpy 4"));
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Change"), "edits are logged: {text}");
        assert!(cx.update(|_, cx| side.read(cx).state_on("invalid")), "the key follows :invalid");

        // Design: the picked states draw on the field.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("hover", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("hover") && pinned.has("invalid"), "{pinned:?}");

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw fields");
    }

    #[test]
    fn the_parley_field_edits_and_drives_the_state_key_beside_the_sdk_field() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "textfield");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (sdk, parley) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<TextFieldSurface>().expect("a text field");
            (surface.field(), surface.parley())
        });

        // Typing a digit into the Parley field makes it invalid, logs its event and moves the key.
        cx.update(|window, cx| parley.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Jumpy 4");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(parley.read(cx).value(), "Jumpy 4");
            assert!(parley.read(cx).state().invalid);
            assert_eq!(sdk.read(cx).value(), "", "the SDK field beside it is untouched");
        });
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Parley ValueChanged"), "its edits are logged: {text}");
        assert!(cx.update(|_, cx| side.read(cx).state_on("invalid")), "the key follows :invalid");
    }
}

//! The Parley text field on the design surface page: the lab's Parley-laid-out field, drawn from the SDK
//! text field's `.lss` (`textfield`) exactly as the SDK text field is, so the two can be compared and the
//! picked states pinned. Test mode's key follows focus from the field's events and `:invalid` from its
//! validator (a digit makes the text invalid).

use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window};
use xgpui_luma::controls::text::StyledTextFieldTheme;
use xgpui_luma::controls::textfield::ThemedTextFieldTemplate;
use xgpui_luma::style::ThemeSource;
use xgpui_luma::style::lss::Theme;

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use super::textfield_surface::{PinnedTextFieldTemplate, STATES, matrix_cell};
use crate::parley_lab::text_field::page::font;
use crate::parley_lab::text_field::{ParleyTextField, ParleyTextFieldEvent};
use crate::theme::Look;

const PLACEHOLDER: &str = "Type a quick reply…";
/// The width the stage gives the field at actual size. The field fills the width it is given and sizes
/// itself from its placeholder only while empty, so without a width it shrank to a character once typed in.
const STAGE_WIDTH: f32 = 280.0;

pub(super) struct ParleyTextFieldSurface {
    field: Entity<ParleyTextField>,
}

impl ParleyTextFieldSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let field = ParleyTextField::new("workshop-parley-textfield")
            .look(look)
            .surface()
            .font(font())
            .placeholder(PLACEHOLDER)
            .validator(Arc::new(|text: &str| !text.chars().any(|c| c.is_ascii_digit())))
            .spawn(cx);
        Box::new(Self { field })
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn field(&self) -> Entity<ParleyTextField> {
        self.field.clone()
    }
}

impl SurfaceControl for ParleyTextFieldSurface {
    fn title(&self) -> &'static str {
        "Parley Text Field"
    }

    fn view(&self) -> AnyView {
        self.field.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let theme = Arc::new(StyledTextFieldTheme::new(ThemeSource::Fixed(theme)));
        let template =
            PinnedTextFieldTemplate { base: ThemedTextFieldTemplate::new(theme.clone()), pinned: pinned.cloned() };
        self.field.update(cx, |field, cx| field.bind_style(theme, Arc::new(template), cx));
    }

    fn stage_width(&self) -> Option<f32> {
        Some(STAGE_WIDTH)
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.field.update(cx, |field, cx| field.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    fn lasting_states(&self, cx: &App) -> Vec<(&'static str, bool)> {
        vec![("invalid", self.field.read(cx).is_invalid())]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.field, move |side: &mut ControlSide, field, event: &ParleyTextFieldEvent, cx| {
            // Enabling is the page's own doing (Design disables input), not something the person did.
            if matches!(event, ParleyTextFieldEvent::EnabledChanged { .. }) {
                return;
            }
            let state = match event {
                ParleyTextFieldEvent::Change { .. } => Some(("invalid", field.read(cx).is_invalid())),
                ParleyTextFieldEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        matrix_cell(theme, id, states, window, cx)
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
    fn the_parley_text_field_page_edits_and_pins_its_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "parley-textfield");
        assert!(cx.debug_bounds("workshop-surface-control").is_some());
        let side = cx.update(|_, cx| page.read(cx).side());
        let field = cx
            .update(|_, cx| side.read(cx).control_as::<ParleyTextFieldSurface>().expect("a Parley text field").field());

        // The field keeps its width as text is typed (it once shrank to a character).
        let width = |cx: &mut gpui::VisualTestContext| {
            cx.debug_bounds("workshop-surface-control").expect("the control").size.width
        };
        let empty_width = width(cx);
        assert!(empty_width > gpui::px(100.0), "the empty field has a usable width: {empty_width:?}");

        // Test: typing a digit makes the field invalid, and the key follows.
        cx.update(|window, cx| field.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_input("Jumpy 4");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(field.read(cx).value(), "Jumpy 4"));
        assert_eq!(width(cx), empty_width, "typing does not change the field's width");
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Change"), "edits are logged: {text}");
        assert!(cx.update(|_, cx| side.read(cx).state_on("invalid")), "the key follows :invalid");

        // Design: the picked states draw on the field; the matrix draws a cell per state.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("hover", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("hover") && pinned.has("invalid"), "{pinned:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw fields");
    }
}

//! The SDK button on the design surface page (issue #376), and the icon button (issue #393). A button
//! has no lasting state: it is never on or off, so its key only ever follows hover, press and focus,
//! and Test mode logs its clicks. The icon button is the same `Button` and `button.lss` in the Icon
//! role, which draws `icon_radius` and `icon_size` with no padding.

use std::{cell::Cell, rc::Rc, sync::Arc};
use super::choice_labels::{messages::*, POSITIONS};
use crate::lab_controls::{Choice, labels};
use xgpui_luma::controls::trigger_button::{self, TriggerButton, TriggerData};
use xgpui_luma::style::lss::ControlId;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*};
use lucide_svg_static::Icon as LucideIcon;
use xgpui_luma::controls::button::{Button, ButtonEvent, ButtonRenderModel, ButtonTemplate, StyledButtonTemplate};
use xgpui_luma::controls::button_family::ButtonFamilyRole;
use xgpui_luma::prelude::Label;
use xgpui_luma::style::lss::Theme;

use super::pinned_template::{Pin, PinnedTemplate};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

fn button_label(trigger: bool, details: bool) -> Label {
    match (trigger, details) {
        (true, true) => Label::new(msg_button_sort()).description(msg_button_sort_description()),
        (true, false) => Label::new(msg_button_sort()),
        (false, true) => Label::new(msg_button_apply()).description(msg_button_apply_description()),
        (false, false) => Label::new(msg_button_apply()),
    }
}

/// The button template sets `selected` only for a toggle; a plain button never reaches it.
const TOGGLE_ONLY: &str = "selected";

/// The icon button's glyph, on the stage and in each State matrix cell.
const ICON: LucideIcon = LucideIcon::Settings;

struct ButtonOptions {
    trigger: TriggerButton,
    variant: Choice,
    show_trigger: Rc<Cell<bool>>,
    content: Choice,
    details: Rc<Cell<bool>>,
    icon_position: Choice,
    chevron_position: Choice,
}

pub(super) struct ButtonSurface {
    button: Entity<Button>,
    // The Icon Button workspace has only an accessible name.
    options: Option<ButtonOptions>,
}

impl ButtonSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let button = Button::new("workshop-sdk-button")
            .icon(LucideIcon::Check)
            .label(button_label(false, false))
            .spawn(cx);
        let trigger = trigger_button::new("workshop-sdk-trigger").label(button_label(true, false)).spawn(cx);
        let show_trigger = Rc::new(Cell::new(false));
        let active = show_trigger.clone();
        let variant = Choice::new(
            "button-variant",
            crate::language::messages::msg_wss_button_control(),
            look,
            labels(&["Button", "Trigger Button"]),
            0,
            cx,
            move |_, index, cx| {
                active.set(index == 1);
                cx.notify();
            },
        );
        let details = Rc::new(Cell::new(false));
        let show = details.clone();
        let command = button.clone();
        let menu = trigger.clone();
        let content = Choice::new(
            "button-content",
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["Label", "Label + description"]),
            0,
            cx,
            move |_, index, cx| {
                show.set(index == 1);
                command.update(cx, |button, cx| button.set_label(button_label(false, show.get()), cx));
                menu.update(cx, |button, cx| button.set_label(button_label(true, show.get()), cx));
                cx.notify();
            },
        );
        let icon_position = Choice::new(
            "button-icon-position",
            crate::language::messages::msg_wss_icon_position(),
            look,
            labels(&POSITIONS),
            1,
            cx,
            |side, index, cx| side.set_root_property("icon_position", POSITIONS[index], cx),
        );
        let chevron_position = super::group_surface::position_choice(
            "button-chevron",
            crate::language::messages::msg_wss_chevron_position(),
            look,
            cx,
            |side, value, cx| {
                side.set_control_root_property(ControlId::new("trigger_button"), "chevron_position", value, cx);
            },
        );
        super::group_surface::localize_options(
            &variant,
            &[crate::language::messages::msg_wss_button, crate::language::messages::msg_wss_button_trigger],
            cx,
        );
        super::group_surface::localize_options(
            &content,
            &[crate::language::messages::msg_wss_label, crate::language::messages::msg_wss_label_description],
            cx,
        );
        let options =
            ButtonOptions { trigger, variant, show_trigger, content, details, icon_position, chevron_position };
        Box::new(Self { button, options: Some(options) })
    }

    pub(super) fn make_icon(_: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let button = Button::icon("workshop-sdk-icon-button", ICON).aria_label(msg_button_settings()).spawn(cx);
        Box::new(Self { button, options: None })
    }

    /// The SDK button, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn button(&self) -> Entity<Button> {
        self.button.clone()
    }
}

impl SurfaceControl for ButtonSurface {
    fn title(&self) -> &'static str {
        if self.options.is_none() {
            "Icon Button"
        } else {
            "Button"
        }
    }

    fn view(&self) -> AnyView {
        match &self.options {
            Some(options) if options.show_trigger.get() => options.trigger.clone().into(),
            _ => self.button.clone().into(),
        }
    }

    fn options(&self) -> Option<AnyElement> {
        let options = self.options.as_ref()?;
        Some(div().flex().items_center().gap(gpui::px(16.)).child(options.variant.clone()).into_any_element())
    }

    fn design_options(&self) -> Option<AnyElement> {
        let options = self.options.as_ref()?;
        let position = if options.show_trigger.get() {
            &options.chevron_position
        } else {
            &options.icon_position
        };
        Some(
            super::surface_control::options_column()
                .child(options.content.clone())
                .child(position.clone())
                .into_any_element(),
        )
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        if let Some(options) = &self.options {
            let pin =
                pinned.map(|states| Pin::<TriggerData> { state: states.interaction(), data: Arc::new(Clone::clone) });
            let template = PinnedTemplate::new(
                Arc::new(StyledButtonTemplate::<TriggerData>::new(theme.clone()).control("trigger_button")),
                pin,
            );
            options.trigger.update(cx, |trigger, cx| trigger.set_template(Arc::new(template), cx));
        }
        let pin = pinned.map(|states| Pin::<()> { state: states.interaction(), data: Arc::new(|_: &()| ()) });
        let template = PinnedTemplate::new(Arc::new(StyledButtonTemplate::<()>::new(theme)), pin);
        self.button.update(cx, |button, cx| button.set_template(Arc::new(template), cx));
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.button.update(cx, |button, cx| button.set_enabled(enabled, cx));
        if let Some(options) = &self.options {
            options.trigger.update(cx, |trigger, cx| trigger.set_enabled(enabled, cx));
        }
    }

    fn template_states(&self) -> Vec<&'static str> {
        StyledButtonTemplate::<()>::sdk().style_states().into_iter().filter(|s| *s != TOGGLE_ONLY).collect()
    }

    /// `ButtonBuilder` has no way to make a button invalid.
    fn unreachable_states(&self) -> &'static [&'static str] {
        &["invalid"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let report = move |side: &mut ControlSide, event: &ButtonEvent, cx: &mut Context<ControlSide>| {
            let state = match event {
                ButtonEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                ButtonEvent::PressedChanged { pressed, .. } => Some(("pressed", *pressed)),
                ButtonEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        };
        let events = cx.subscribe(&self.button, move |side, _, event, cx| report(side, event, cx));
        if let Some(options) = &self.options {
            Subscription::join(
                events,
                cx.subscribe(&options.trigger, move |side, _, event, cx| report(side, event, cx)),
            )
        } else {
            events
        }
    }

    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let state = states.interaction();
        let Some(options) = &self.options else {
            let model = ButtonRenderModel {
                id,
                state,
                icon: Some(ICON.into()),
                role: ButtonFamilyRole::Icon,
                round: true,
                ..Default::default()
            };
            return StyledButtonTemplate::<()>::new(theme.clone()).render(&model, window, cx).into_any_element();
        };
        let trigger = options.show_trigger.get();
        let label = button_label(trigger, options.details.get()).resolve(cx);
        if trigger {
            let mut model = ButtonRenderModel { id, state, ..Default::default() };
            StyledButtonTemplate::<TriggerData>::new(theme.clone())
                .control("trigger_button")
                .render_labeled(&mut model, &label, window, cx)
        } else {
            let mut model = ButtonRenderModel { id, state, icon: Some(LucideIcon::Check.into()), ..Default::default() };
            StyledButtonTemplate::<()>::new(theme.clone()).render_labeled(&mut model, &label, window, cx)
        }
        .into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{TestAppContext, VisualTestContext};

    use super::*;
    use crate::workshop::surface_page::{SurfacePage, WorkMode};
    use crate::workshop::{Sample, Workshop};

    fn open<'a>(app: &'a mut TestAppContext, id: &'static str) -> (Entity<SurfacePage>, &'a mut VisualTestContext) {
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::key_handling::bind_default_control_keys(cx);
        });
        let (workshop, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            Workshop::new(crate::theme::default_look(), cx)
        });
        workshop.update(cx, |v, cx| v.select(id, cx));
        cx.run_until_parked();
        let page = cx.update(|_, cx| match &workshop.read(cx).samples[id] {
            Sample::Surface(v) => v.clone(),
            _ => panic!("the {id} page is a design surface page"),
        });
        (page, cx)
    }

    #[test]
    fn button_and_trigger_follow_language_and_fixed_positions() {
        let mut app = TestAppContext::single();
        let (page, cx) = open(&mut app, "button");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (variant, content, icon, chevron) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ButtonSurface>().unwrap();
            let options = surface.options.as_ref().unwrap();
            (
                options.variant.clone(),
                options.content.clone(),
                options.icon_position.clone(),
                options.chevron_position.clone(),
            )
        });
        let left = |cx: &mut VisualTestContext, first, second| {
            cx.debug_bounds(first).unwrap().left() < cx.debug_bounds(second).unwrap().left()
        };
        let initial = cx.debug_bounds("workshop-sdk-button-face").unwrap().size.height;
        assert!(left(cx, "workshop-sdk-button-icon", "workshop-sdk-button-label"));
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert!(left(cx, "workshop-sdk-button-label", "workshop-sdk-button-icon"));
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| {
            content.select(1, cx);
            icon.select(2, cx);
        });
        cx.run_until_parked();
        assert!(left(cx, "workshop-sdk-button-icon", "workshop-sdk-button-label"));
        assert!(cx.debug_bounds("workshop-sdk-button-face").unwrap().size.height > initial);
        cx.update(|_, cx| variant.select(1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-sdk-trigger-description").is_some());
        assert!(left(cx, "workshop-sdk-trigger-chevron", "workshop-sdk-trigger-label"));
        cx.update(|_, cx| chevron.select(3, cx));
        cx.run_until_parked();
        assert!(left(cx, "workshop-sdk-trigger-label", "workshop-sdk-trigger-chevron"));
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        cx.run_until_parked();
        let at = cx.debug_bounds("workshop-sdk-trigger-face").unwrap().center();
        cx.simulate_click(at, Default::default());
        cx.run_until_parked();
        assert!(cx.update(|_, cx| side.read(cx).events_text(cx)).contains("Activate"));
    }

    #[test]
    fn the_button_page_is_a_design_surface_page() {
        let mut app = TestAppContext::single();
        let (page, cx) = open(&mut app, "button");
        for id in ["workshop-surface-pane", "workshop-surface-control", "workshop-surface-live", "style-inspector"] {
            assert!(cx.debug_bounds(id).is_some(), "{id} rendered");
        }
        assert!(cx.debug_bounds("workshop-style-column").is_none(), "no old inspector column");
        let side = cx.update(|_, cx| page.read(cx).side());
        let button = cx.update(|_, cx| side.read(cx).control_as::<ButtonSurface>().expect("a button").button());

        // Test: a click is logged; a button has no lasting state, so the key only follows hover and focus.
        let idle = ControlSide::live_row_height(cx);
        let at = cx.debug_bounds("workshop-surface-control").expect("control").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Activate"), "the activation is logged: {text}");
        // The live states went from none to :focused without the row changing height.
        assert_eq!(ControlSide::live_row_height(cx), idle, "the events below don't shift");

        // No :selected (the template sets it only for a toggle); a button can't be invalid.
        let template_only = cx.update(|_, cx| side.read(cx).template_only_states());
        assert!(template_only.iter().all(|(name, _)| name != "selected"), "{template_only:?}");
        assert!(template_only.contains(&("invalid".to_string(), false)), "{template_only:?}");

        // Design: a picked :pressed draws on the button, which ignores input.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("pressed", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        // The click focused the button, and Design keeps the key as it was, so :focused stays picked.
        assert_eq!(pinned, StateSet::new(["focused", "pressed"]));
        cx.update(|window, cx| assert!(button.read(cx).render_model(window).state.disabled, "Design: no input"));

        // The State matrix: the interaction states across, focus and invalid down.
        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        assert_eq!(columns, ["—", ":hover", ":pressed", ":disabled"]);
        assert_eq!(rows.len(), 4, "{rows:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw buttons");
        crate::workshop::surface_page::assert_matrix_controls_apart(cx);
    }

    #[test]
    fn the_icon_button_page_draws_an_icon_button() {
        let mut app = TestAppContext::single();
        let (page, cx) = open(&mut app, "icon-button");
        let side = cx.update(|_, cx| page.read(cx).side());
        let button = cx.update(|_, cx| side.read(cx).control_as::<ButtonSurface>().expect("a button").button());
        cx.update(|window, cx| {
            let model = button.read(cx).render_model(window);
            assert!(matches!(model.role, ButtonFamilyRole::Icon), "the live control is an icon button");
            assert!(model.icon.is_some(), "it has a glyph");
        });

        // Test: a click is logged, as on the Button page.
        let at = cx.debug_bounds("workshop-surface-control").expect("control").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Activate"), "the activation is logged: {text}");

        // Design pins the picked state; the matrix draws icon buttons.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("hover", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("hover"), "{pinned:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw icon buttons");
        crate::workshop::surface_page::assert_matrix_controls_apart(cx);
    }
}

//! The SDK stepper on the design surface page (issue #383). Its `.lss` (`stepper`) has one state,
//! `:disabled`; the finished, current and unstarted step colors are its own attributes. A stepper is
//! passive, so the page's options drive it: Next and Reset.

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AnyView, App, Context, Div, Entity, SharedString, Stateful, Subscription, Window, div, prelude::*, px,
};
use xgpui_luma::controls::button::Button;
use xgpui_luma::prelude::Label;
use xgpui_luma_l10n::{L10nExt, Message};
use xgpui_luma::controls::progress::{ProgressDirection, ProgressOrientation};
use xgpui_luma::controls::stepper::{
    StepState, Stepper, StepperBuilder, StepperContentRenderer, StepperLabelPlacement, StepperRenderModel,
    StepperTemplate, StepperText, StyledStepperTheme, ThemedStepperTemplate,
};
use xgpui_luma::infra::icon::SelectionStatusIcons;
use xgpui_luma::style::lss::{Theme, InlinePosition};
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::ThemeTokens;

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl};
use super::surface_page::ControlSide;
use crate::theme::Look;
use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages::*, POSITIONS};

const COUNT: usize = 3;
const STAGE_WIDTH: f32 = 480.;
const CELL_WIDTH: f32 = 420.;

fn step_labels(content: usize) -> Vec<Label> {
    if content == 0 {
        return Vec::new();
    }
    [
        (msg_stepper_account(), msg_stepper_account_description()),
        (msg_stepper_shipping(), msg_stepper_shipping_description()),
        (msg_stepper_payment(), msg_stepper_payment_description()),
    ]
    .into_iter()
    .map(|(title, description)| {
        let label = Label::new(title);
        if content == 2 {
            label.description(description)
        } else {
            label
        }
    })
    .collect()
}

fn status(state: StepState) -> Message<'static> {
    match state {
        StepState::Complete => msg_stepper_complete(),
        StepState::InProgress => msg_stepper_current(),
        StepState::Incomplete => msg_stepper_incomplete(),
    }
}

fn panel(message: Message<'_>, cx: &App) -> AnyElement {
    let palette = ThemeTokens::default().palette.surface.panel;
    div()
        .size_full()
        .bg(palette.background)
        .text_color(palette.foreground)
        .flex()
        .items_center()
        .justify_center()
        .text_center()
        .child(cx.tr_message(message))
        .into_any_element()
}

pub(super) struct StepperSurface {
    stepper: Stepper,
    next: Entity<Button>,
    reset: Entity<Button>,
    orientation: Choice,
    content: Choice,
    first_position: Choice,
    label_position: Choice,
    vertical: Rc<Cell<bool>>,
}

impl StepperSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let stepper = StepperBuilder::new("workshop-sdk-stepper", COUNT)
            .aria_label(msg_stepper_checkout())
            .state_text(status)
            .labels(step_labels(2))
            .label_placement(StepperLabelPlacement::Side)
            .content_height(60.)
            .step_content(0, |_, cx| panel(msg_stepper_account_panel(), cx))
            .step_content(1, |_, cx| panel(msg_stepper_shipping_panel(), cx))
            .step_content(2, |_, cx| panel(msg_stepper_payment_panel(), cx))
            .spawn(cx);
        let vertical = Rc::new(Cell::new(false));
        let axis = vertical.clone();
        let target = stepper.clone();
        let orientation = Choice::new(
            "stepper-orientation",
            crate::language::messages::msg_wss_layout(),
            look,
            labels(&["Horizontal", "Top to bottom", "Bottom to top"]),
            0,
            cx,
            move |_, index, cx| {
                axis.set(index != 0);
                target.update(cx, |stepper, cx| match index {
                    0 => stepper.set_orientation(ProgressOrientation::Horizontal, cx),
                    1 => stepper.set_orientation(ProgressOrientation::Vertical, cx),
                    _ => stepper.set_direction(ProgressDirection::BottomToTop, cx),
                });
                cx.notify();
            },
        );
        let target = stepper.clone();
        let content = Choice::new(
            "stepper-content",
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["No label", "Label", "Label + description"]),
            2,
            cx,
            move |_, index, cx| {
                target.update(cx, |stepper, cx| stepper.set_labels(step_labels(index), cx));
                cx.notify();
            },
        );
        let first_position = Choice::new(
            "stepper-first",
            crate::language::messages::msg_wss_first_step(),
            look,
            labels(&POSITIONS),
            1,
            cx,
            |side, index, cx| {
                side.set_root_property("first_step_position", POSITIONS[index], cx);
            },
        );
        let target = stepper.clone();
        let mut positions = labels(&POSITIONS);
        positions.push(String::from("below"));
        let label_position = Choice::new(
            "stepper-label",
            crate::language::messages::msg_wss_label_position(),
            look,
            positions,
            0,
            cx,
            move |side, index, cx| {
                let placement = if let Some(value) = POSITIONS.get(index) {
                    side.set_root_property("label_position", value, cx);
                    StepperLabelPlacement::Side
                } else {
                    StepperLabelPlacement::Below
                };
                target.update(cx, |stepper, cx| stepper.set_label_placement(placement, cx));
                cx.notify();
            },
        );
        let button = |id| Button::new(id);
        let target = stepper.clone();
        let next = button("workshop-surface-stepper-next")
            .label(msg_stepper_next())
            .on_activate(cx, move |_: &mut ControlSide, cx| {
                target.update(cx, |stepper, cx| {
                    if stepper.current_step() + 1 < stepper.step_count() {
                        stepper.set_current_step(stepper.current_step() + 1, cx);
                    } else {
                        stepper.complete(cx);
                    }
                });
            })
            .spawn(cx);
        let target = stepper.clone();
        let reset = button("workshop-surface-stepper-reset")
            .label(msg_stepper_reset())
            .on_activate(cx, move |_: &mut ControlSide, cx| {
                target.update(cx, |stepper, cx| stepper.set_current_step(0, cx));
            })
            .spawn(cx);
        super::group_surface::localize_options(
            &orientation,
            &[
                crate::language::messages::msg_wss_horizontal,
                crate::language::messages::msg_wss_top_to_bottom,
                crate::language::messages::msg_wss_bottom_to_top,
            ],
            cx,
        );
        super::group_surface::localize_options(
            &content,
            &[
                crate::language::messages::msg_wss_no_label,
                crate::language::messages::msg_wss_label,
                crate::language::messages::msg_wss_label_description,
            ],
            cx,
        );
        label_position.selector.update(cx, |selector, cx| {
            let positions = POSITIONS.iter().enumerate().map(|(index, position)| {
                xgpui_luma::controls::selector::SelectorItem::new(index.to_string()).label(*position)
            });
            let below = xgpui_luma::controls::selector::SelectorItem::new(POSITIONS.len().to_string());
            selector.set_items(positions.chain([below.label(crate::language::messages::msg_wss_below())]), cx);
        });
        Box::new(Self { stepper, next, reset, orientation, content, first_position, label_position, vertical })
    }

    /// The SDK stepper, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn stepper(&self) -> Stepper {
        self.stepper.clone()
    }

    /// The Next option, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn next(&self) -> Entity<Button> {
        self.next.clone()
    }
}

/// The stepper template for the `stepper` control in `theme`.
fn template(theme: Theme) -> ThemedStepperTemplate {
    let binding = StyleBinding::new("stepper", ThemeSource::Fixed(theme));
    ThemedStepperTemplate::new(Arc::new(StyledStepperTheme::new(binding)))
}

/// Draws the base template enabled as Design mode picks it, or as the stepper is.
struct PinnedStepperTemplate {
    base: ThemedStepperTemplate,
    enabled: Option<bool>,
}

impl StepperTemplate for PinnedStepperTemplate {
    fn first_step_position(&self, enabled: bool, cx: &App) -> InlinePosition {
        self.base.first_step_position(self.enabled.unwrap_or(enabled), cx)
    }

    fn render(&self, model: &StepperRenderModel<'_>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.render_labeled(model, &StepperText::default(), window, cx)
    }

    fn render_labeled(
        &self,
        model: &StepperRenderModel<'_>,
        text: &StepperText,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let pinned = StepperRenderModel { enabled: self.enabled.unwrap_or(model.enabled), ..*model };
        self.base.render_labeled(&pinned, text, window, cx)
    }
}

impl SurfaceControl for StepperSurface {
    fn title(&self) -> &'static str {
        "Stepper"
    }

    fn view(&self) -> AnyView {
        self.stepper.clone().into()
    }

    /// The stepper fills the width it's given; wide enough that no step label wraps.
    fn stage_width(&self) -> Option<f32> {
        Some(STAGE_WIDTH)
    }

    fn stage_height(&self) -> Option<f32> {
        self.vertical.get().then_some(258.)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let enabled = pinned.map(|states| !states.has("disabled"));
        let template = PinnedStepperTemplate { base: template(theme), enabled };
        self.stepper.update(cx, |stepper, cx| stepper.set_template(Arc::new(template), cx));
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.stepper.update(cx, |stepper, cx| stepper.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    /// A stepper emits no events.
    fn subscribe(&self, cx: &mut Context<ControlSide>, _on_event: OnSurfaceEvent) -> Subscription {
        cx.observe(&self.stepper, |_, _, _| {})
    }

    /// The stepper on its second step, so a finished, the current and an unstarted step all show.
    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let template = template(theme.clone());
        let content = self.content.selector.read(cx).selected_id().and_then(|id| id.parse().ok()).unwrap_or(2);
        let (titles, descriptions): (Vec<_>, Vec<_>) = step_labels(content)
            .iter()
            .map(|label| {
                let label = label.resolve(cx);
                (label.title, label.description)
            })
            .unzip();
        let step_states = [StepState::Complete, StepState::InProgress, StepState::Incomplete];
        let text = StepperText {
            aria_label: Some(cx.tr_message(msg_stepper_checkout())),
            descriptions,
            state_text: step_states.iter().map(|state| cx.tr_message(status(*state))).collect(),
            complete: false,
        };
        let contents: Vec<Option<StepperContentRenderer>> = vec![None; COUNT];
        let enabled = !states.has("disabled");
        let direction = if self.vertical.get() {
            self.stepper.read(cx).direction()
        } else if template.first_step_position(enabled, cx) == InlinePosition::Right {
            ProgressDirection::RightToLeft
        } else {
            ProgressDirection::LeftToRight
        };
        let icons = SelectionStatusIcons::default();
        let model = StepperRenderModel {
            id: &id,
            step_count: COUNT,
            current_step: 1,
            display_step: 1.,
            transition_progress: 1.,
            from_step: 1.,
            to_step: 1,
            step_states: &step_states,
            labels: &titles,
            label_placement: self.stepper.read(cx).label_placement(),
            direction,
            enabled,
            step_contents: &contents,
            content_height: None,
            icons: &icons,
        };
        div()
            .w(px(CELL_WIDTH))
            .when(self.vertical.get(), |cell| cell.h(px(258.)))
            .child(template.render_labeled(&model, &text, window, cx))
            .into_any_element()
    }

    fn options(&self) -> Option<AnyElement> {
        Some(
            super::surface_control::options_column()
                .child(self.orientation.clone())
                .child(self.next.clone())
                .child(self.reset.clone())
                .into_any_element(),
        )
    }

    fn design_options(&self) -> Option<AnyElement> {
        let position = if self.vertical.get() {
            &self.label_position
        } else {
            &self.first_position
        };
        Some(
            super::surface_control::options_column()
                .child(self.content.clone())
                .child(position.clone())
                .into_any_element(),
        )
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
    fn the_same_workflow_mirrors_and_keeps_label_placement_independent_of_progression() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "stepper");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (stepper, layout, content, first, label, next, reset) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<StepperSurface>().unwrap();
            (
                surface.stepper(),
                surface.orientation.clone(),
                surface.content.clone(),
                surface.first_position.clone(),
                surface.label_position.clone(),
                surface.next(),
                surface.reset.clone(),
            )
        });
        assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
        stepper.update(cx, |stepper, cx| stepper.set_motion_enabled(false, cx));
        cx.update(|window, cx| next.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        let badge = |i: usize, cx: &mut gpui::VisualTestContext| {
            cx.debug_bounds(["stepper-badge-0", "stepper-badge-1"][i]).unwrap().center()
        };
        let select = |choice: &Choice, index, cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| choice.select(index, cx));
            cx.run_until_parked();
        };
        assert!(badge(0, cx).x < badge(1, cx).x);
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert!(badge(0, cx).x > badge(1, cx).x);
        assert!(cx.debug_bounds("stepper-panel-1").is_some());
        assert!(cx.debug_bounds("stepper-description-0").is_some());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        select(&first, 2, cx);
        assert!(badge(0, cx).x < badge(1, cx).x);
        select(&layout, 1, cx);
        assert!(badge(0, cx).y < badge(1, cx).y);
        assert!(cx.debug_bounds("stepper-label-0").unwrap().right() < badge(0, cx).x);
        assert!(cx.debug_bounds("stepper-panel-1").unwrap().right() < badge(0, cx).x);
        select(&label, 3, cx);
        assert!(cx.debug_bounds("stepper-label-0").unwrap().left() > badge(0, cx).x);
        select(&layout, 2, cx);
        assert!(badge(0, cx).y > badge(1, cx).y);
        cx.update(|_, cx| crate::language::set_language(0, cx));
        cx.run_until_parked();
        assert!(badge(0, cx).y > badge(1, cx).y);
        assert!(cx.debug_bounds("stepper-panel-1").unwrap().left() > badge(0, cx).x);
        select(&label, 4, cx);
        assert!(cx.debug_bounds("stepper-label-0").unwrap().top() > badge(0, cx).y);
        select(&content, 1, cx);
        assert!(cx.debug_bounds("stepper-label-0").is_some());
        assert!(cx.debug_bounds("stepper-description-0").is_none());
        select(&content, 0, cx);
        assert!(cx.debug_bounds("stepper-label-0").is_none());
        cx.update(|_, cx| assert_eq!(stepper.read(cx).current_step(), 1));
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        cx.update(|window, cx| reset.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        assert!(cx.debug_bounds("stepper-panel-0").is_some());
    }

    #[test]
    fn the_stepper_page_advances_completes_and_pins_disabled() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "stepper");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (stepper, next) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<StepperSurface>().expect("a stepper");
            (surface.stepper(), surface.next())
        });

        cx.update(|window, cx| next.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("space space space");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(stepper.read(cx).current_step(), 2);
            assert!(stepper.read(cx).is_complete());
        });

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert_eq!(pinned, StateSet::new(["disabled"]));

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw steppers");
    }
}

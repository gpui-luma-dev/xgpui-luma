//! The SDK slider on the design surface page (issue #383). Its `.lss` (`slider`) reads hover, pressed,
//! focused and disabled. The focus ring itself is drawn outside the template, so pinning `:focused` shows
//! only what the `.lss` styles for it. The shape option draws it with any of the SDK's three templates:
//! linear, dial and ring, each with the track's outline.

use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::slider::{
    self, Slider, SliderEvent, SliderInputStrategy, SliderRenderModel, SliderTemplate, SliderTemplateHandlers,
    SliderThumbPolicy, SliderThumbRole, SliderThumbValue, StyledSliderTheme, ThemedAngularDialTemplate,
    ThemedCircularRingTemplate, ThemedSliderTemplate, ThumbId, TrackPresentation, build_track_segments,
};
use xgpui_luma::style::lss::{InlinePosition, Theme};
use xgpui_luma_l10n::L10nExt;

use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages::*, POSITIONS};
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::InteractionState;

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The `.lss` states the slider theme reads.
const STATES: [&str; 4] = ["hover", "pressed", "focused", "disabled"];

/// The live slider's starting value, and where each State matrix cell's thumb sits (0–1).
const VALUE: f32 = 30.;
const CELL_POSITION: f32 = VALUE / 100.;
/// A slider has no width of its own: the stage gives it one (scaled with the zoom), and so does each
/// matrix cell.
const STAGE_WIDTH: f32 = 240.;
const CELL_WIDTH: f32 = 200.;

/// The SDK's three slider templates, chosen with the page's shape option.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Linear,
    Vertical,
    Multi,
    /// A 270° arc open at the bottom.
    Dial,
    /// A full circle starting at the top.
    Ring,
}

impl Shape {
    const ALL: [Shape; 5] = [Shape::Linear, Shape::Vertical, Shape::Multi, Shape::Dial, Shape::Ring];

    fn id(self) -> &'static str {
        match self {
            Shape::Linear => "linear",
            Shape::Vertical => "vertical",
            Shape::Multi => "multi",
            Shape::Dial => "dial",
            Shape::Ring => "ring",
        }
    }

    fn label(self) -> fn() -> xgpui_luma_l10n::Message<'static> {
        match self {
            Shape::Linear => crate::language::messages::msg_wss_linear,
            Shape::Vertical => crate::language::messages::msg_wss_vertical,
            Shape::Multi => crate::language::messages::msg_wss_multi_thumb,
            Shape::Dial => crate::language::messages::msg_wss_dial,
            Shape::Ring => crate::language::messages::msg_wss_ring,
        }
    }

    /// How pointer input maps to a value: along the track, or around the arc.
    fn strategy(self) -> SliderInputStrategy {
        match self {
            Shape::Linear | Shape::Multi => SliderInputStrategy::Horizontal,
            Shape::Vertical => SliderInputStrategy::Vertical,
            Shape::Dial => SliderInputStrategy::Angular { min_angle: 0.75 * PI, max_angle: 2.25 * PI },
            Shape::Ring => SliderInputStrategy::Angular { min_angle: -FRAC_PI_2, max_angle: 1.5 * PI },
        }
    }

    /// The template for the `slider` control in `theme`.
    fn template(self, theme: Theme) -> Arc<dyn SliderTemplate> {
        let theme = Arc::new(StyledSliderTheme::new(StyleBinding::new("slider", ThemeSource::Fixed(theme))));
        match self {
            Shape::Linear | Shape::Vertical | Shape::Multi => Arc::new(ThemedSliderTemplate::new(theme)),
            Shape::Dial => Arc::new(ThemedAngularDialTemplate::new(theme)),
            Shape::Ring => Arc::new(ThemedCircularRingTemplate::new(theme)),
        }
    }
}

pub(super) struct SliderSurface {
    slider: Slider,
    multi: Slider,
    shape: Rc<Cell<Shape>>,
    reversed: Rc<Cell<bool>>,
    shape_picker: ControlGroup<ControlGroupItem>,
    reversal: Choice,
    minimum: Choice,
}

impl SliderSurface {
    fn current(&self) -> &Slider {
        if self.shape.get() == Shape::Multi {
            &self.multi
        } else {
            &self.slider
        }
    }

    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let slider = slider::new("workshop-sdk-slider")
            .aria_label(msg_slider_volume())
            .value_text(msg_slider_percent)
            .value(VALUE)
            .spawn(cx);
        let multi = slider::new("workshop-sdk-slider-multi")
            .aria_label(msg_slider_levels())
            .thumb_label(|index| msg_slider_level(index + 1))
            .value_text(msg_slider_percent)
            .multi_stop()
            .thumb_values([(VALUE, None), (75., None)])
            .spawn(cx);
        let shape = Rc::new(Cell::new(Shape::Linear));
        let reversed = Rc::new(Cell::new(false));
        let flag = reversed.clone();
        let reversal = Choice::new(
            "slider-reversal",
            crate::language::messages::msg_wss_reversed(),
            look,
            labels(&["No", "Yes"]),
            0,
            cx,
            move |side, index, cx| {
                flag.set(index == 1);
                side.bind_control(cx);
                cx.notify();
            },
        );
        let minimum = Choice::new(
            "slider-minimum",
            crate::language::messages::msg_wss_minimum_position(),
            look,
            labels(&POSITIONS),
            1,
            cx,
            |side, index, cx| {
                side.set_root_property("minimum_position", POSITIONS[index], cx);
            },
        );
        let shape_picker = crate::lab_controls::toggle_group(look.as_ref(), "workshop-surface-slider-shape")
            .vertical()
            .single_required()
            .items(Shape::ALL.map(|shape| ControlGroupItem::new(shape.id()).label(shape.label()())))
            .selected_ids([Shape::Linear.id()])
            .spawn(cx);
        let current = shape.clone();
        cx.subscribe(&shape_picker, move |side: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { selected_ids, .. } = event
                && let Some(shape) =
                    selected_ids.first().and_then(|id| Shape::ALL.into_iter().find(|shape| shape.id() == id.as_ref()))
            {
                current.set(shape);
                side.bind_control(cx);
                // The stage gives a linear slider its width; a dial or ring sizes itself.
                cx.notify();
            }
        })
        .detach();
        super::group_surface::localize_options(
            &reversal,
            &[crate::language::messages::msg_wss_no, crate::language::messages::msg_wss_yes],
            cx,
        );
        Box::new(Self { slider, multi, shape, reversed, shape_picker, reversal, minimum })
    }

    /// The SDK slider, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn slider(&self) -> Slider {
        self.slider.clone()
    }

    /// The shape option, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn shape_picker(&self) -> ControlGroup<ControlGroupItem> {
        self.shape_picker.clone()
    }
}

/// The picked states as the slider's interaction state.
pub(super) fn pinned_state(states: &StateSet) -> InteractionState {
    InteractionState { invalid: false, ..states.interaction() }
}

/// Draws the base template with the picked states (Design mode), or as the slider is. Any slider-based
/// control's page can wrap its template in it (the color ring's does).
pub(super) struct PinnedSliderTemplate {
    pub(super) base: Arc<dyn SliderTemplate>,
    pub(super) pinned: Option<StateSet>,
}

impl SliderTemplate for PinnedSliderTemplate {
    fn minimum_position(&self, state: InteractionState, cx: &App) -> InlinePosition {
        self.base.minimum_position(self.pinned.as_ref().map(pinned_state).unwrap_or(state), cx)
    }

    fn resolve_style(&self, state: InteractionState) -> Arc<xgpui_luma::style::lss::Resolved> {
        match &self.pinned {
            Some(states) => self.base.resolve_style(pinned_state(states)),
            None => self.base.resolve_style(state),
        }
    }

    fn render(
        &self,
        model: &SliderRenderModel<'_>,
        handlers: SliderTemplateHandlers,
        primary_thumb_id: ThumbId,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let Some(states) = &self.pinned else {
            return self.base.render(model, handlers, primary_thumb_id, window, cx);
        };
        let pinned = SliderRenderModel {
            id: model.id,
            strategy: model.strategy,
            orientation: model.orientation,
            presentation: model.presentation,
            range: model.range,
            step: model.step,
            thumbs: model.thumbs,
            track_segments: model.track_segments.clone(),
            reversed: model.reversed,
            wrapping: model.wrapping,
            enabled: !states.has("disabled"),
            corner_radius: model.corner_radius,
            thumb_radius: model.thumb_radius,
            thumb_policy: model.thumb_policy,
            active_thumb_id: model.active_thumb_id,
            state: pinned_state(states),
            domain_track: model.domain_track.clone(),
        };
        self.base.render(&pinned, handlers, primary_thumb_id, window, cx)
    }
}

/// Handlers that do nothing, for a State matrix cell.
pub(super) fn inert_handlers() -> SliderTemplateHandlers {
    SliderTemplateHandlers {
        track_bounds: Box::new(|_, _, _| {}),
        hover: Box::new(|_, _, _| {}),
        mouse_down: Box::new(|_, _, _| {}),
        mouse_move: Box::new(|_, _, _| {}),
        mouse_up: Box::new(|_, _, _| {}),
        mouse_up_out: Box::new(|_, _, _| {}),
        drag_move: Arc::new(|_, _, _| {}),
        thumb_mouse_down: Arc::new(|_, _, _, _| {}),
    }
}

impl SurfaceControl for SliderSurface {
    fn title(&self) -> &'static str {
        "Slider"
    }

    fn view(&self) -> AnyView {
        self.current().clone().into()
    }

    /// A linear slider fills the width it is given and has none of its own; a dial or ring sizes itself.
    fn stage_width(&self) -> Option<f32> {
        (self.shape.get().strategy() == SliderInputStrategy::Horizontal).then_some(STAGE_WIDTH)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let shape = self.shape.get();
        let template = PinnedSliderTemplate { base: shape.template(theme), pinned: pinned.cloned() };
        self.current().update(cx, |slider, cx| {
            slider.set_strategy(shape.strategy(), cx);
            slider.set_reversed(self.reversed.get(), cx);
            slider.set_template(Arc::new(template), cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        for slider in [&self.slider, &self.multi] {
            slider.update(cx, |slider, cx| slider.set_enabled(enabled, cx));
        }
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let [single, multi] = [&self.slider, &self.multi].map(|slider| {
            cx.subscribe(slider, move |side: &mut ControlSide, _, event: &SliderEvent, cx| {
                let state = match event {
                    SliderEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                    SliderEvent::DragStarted { .. } => Some(("pressed", true)),
                    SliderEvent::DragEnded { .. } | SliderEvent::Commit { .. } => Some(("pressed", false)),
                    _ => None,
                };
                on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
            })
        });
        Subscription::join(single, multi)
    }

    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let shape = self.shape.get();
        let template = shape.template(theme.clone());
        let state = pinned_state(states);
        let reversed = self.reversed.get()
            ^ (shape.strategy() == SliderInputStrategy::Horizontal
                && template.minimum_position(state, cx) == InlinePosition::Right);
        let mut thumbs = vec![SliderThumbValue {
            id: ThumbId::next(),
            position: CELL_POSITION,
            preview: None,
            role: SliderThumbRole::Value,
        }];
        let (presentation, thumb_policy) = if shape == Shape::Multi {
            thumbs.push(SliderThumbValue {
                id: ThumbId::next(),
                position: 0.75,
                preview: None,
                role: SliderThumbRole::Value,
            });
            (TrackPresentation::Domain, SliderThumbPolicy::multi_stop())
        } else {
            (TrackPresentation::Fill, SliderThumbPolicy::default())
        };
        let range = (0.0..100.0).into();
        let model = SliderRenderModel {
            id: &id,
            strategy: shape.strategy(),
            orientation: shape.strategy().orientation(),
            presentation,
            range,
            step: 1.,
            thumbs: &thumbs,
            track_segments: build_track_segments(presentation, CELL_POSITION, &[], range),
            reversed,
            wrapping: false,
            enabled: !states.has("disabled"),
            corner_radius: None,
            thumb_radius: None,
            thumb_policy,
            active_thumb_id: None,
            state,
            domain_track: None,
        };
        div()
            .when(shape.strategy() == SliderInputStrategy::Horizontal, |cell| cell.w(px(CELL_WIDTH)))
            .child(template.render(&model, inert_handlers(), thumbs[0].id, window, cx))
            .into_any_element()
    }

    fn readout(&self, cx: &App) -> Option<AnyElement> {
        let slider = self.current().read(cx);
        let id = slider.active_thumb_id().unwrap_or_else(|| slider.primary_thumb_id());
        let label = if self.shape.get() == Shape::Multi {
            msg_slider_level(slider.thumbs().iter().position(|thumb| thumb.id == id)? + 1)
        } else {
            msg_slider_volume()
        };
        let value = msg_slider_percent(slider.thumb_value(id)?);
        Some(div().flex().gap_2().child(cx.tr_message(label)).child(cx.tr_message(value)).into_any_element())
    }

    fn options(&self) -> Option<AnyElement> {
        Some(
            super::surface_control::options_column()
                .child(self.shape_picker.clone())
                .child(self.reversal.clone())
                .into_any_element(),
        )
    }

    fn design_options(&self) -> Option<AnyElement> {
        (self.shape.get().strategy() == SliderInputStrategy::Horizontal)
            .then(|| self.minimum.clone().into_any_element())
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

    fn choose(picker: &ControlGroup<ControlGroupItem>, shape: Shape, cx: &mut gpui::VisualTestContext) {
        picker.update(cx, |_, cx| {
            cx.emit(ControlGroupEvent::SelectionChanged {
                item_id: shape.id().into(),
                selected: true,
                selected_ids: vec![shape.id().into()],
            })
        });
        cx.run_until_parked();
    }

    /// The shape option switches the live slider between the linear, dial and ring templates and their
    /// input, and the SDK theme outlines the track they draw (#397).
    #[test]
    fn the_shape_option_switches_between_linear_dial_and_ring() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "slider");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (slider, picker) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<SliderSurface>().expect("a slider");
            (surface.slider(), surface.shape_picker())
        });
        assert!(cx.debug_bounds("workshop-surface-options").is_some(), "the shape option is shown");
        for shape in [Shape::Dial, Shape::Ring] {
            choose(&picker, shape, cx);
            cx.update(|_, cx| assert_eq!(slider.read(cx).strategy(), shape.strategy(), "{shape:?} input"));
            let drawn = cx.debug_bounds("workshop-surface-control").expect("the control").size;
            assert!(drawn.width > px(0.) && drawn.width == drawn.height, "{shape:?} draws a square: {drawn:?}");
            assert_ne!(drawn.width, px(STAGE_WIDTH), "{shape:?} sizes itself");
        }
        // Input follows the arc: a press at the dial's right-middle (angle 0, 5/6 of its 270° sweep) sets ~83.
        choose(&picker, Shape::Dial, cx);
        let dial = cx.debug_bounds("workshop-surface-control").expect("the dial");
        let right_middle = gpui::point(dial.right() - px(4.), dial.center().y);
        cx.simulate_mouse_down(right_middle, gpui::MouseButton::Left, Default::default());
        cx.simulate_mouse_up(right_middle, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        let value = cx.update(|_, cx| slider.read(cx).value());
        assert!((value - 83.).abs() <= 2., "pressing on the arc sets the value: {value}");
        choose(&picker, Shape::Linear, cx);
        cx.update(|_, cx| assert_eq!(slider.read(cx).strategy(), SliderInputStrategy::Horizontal));
        let control = cx.debug_bounds("workshop-surface-control").expect("the control");
        assert_eq!(control.size.width, px(STAGE_WIDTH), "linear takes the stage's width again");

        // The track the templates outline has a border in the SDK theme.
        let look = xgpui_luma::controls::slider::resolve_slider(
            &xgpui_luma::style::StyleBinding::sdk("slider"),
            InteractionState::default(),
        );
        use xgpui_luma::style::PartRead;
        assert!(
            look.part(xgpui_luma::style::lss::PartId::new("track")).number("border_width") > 0.0,
            "the SDK slider track has an outline"
        );
    }

    #[test]
    fn language_and_reversal_move_the_track_without_changing_the_value() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "slider");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (slider, reversal, minimum) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<SliderSurface>().unwrap();
            (surface.slider(), surface.reversal.clone(), surface.minimum.clone())
        });
        assert!(cx.debug_bounds("workshop-surface-readout").is_some());
        for (locale, reverse, expected) in [(0, 0, 25.), (1, 0, 75.), (1, 1, 25.), (0, 1, 75.)] {
            let before = cx.update(|_, cx| slider.read(cx).value());
            cx.update(|_, cx| {
                crate::language::set_language(locale, cx);
                reversal.select(reverse, cx);
            });
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(slider.read(cx).value(), before));
            let bounds = cx.debug_bounds("workshop-surface-control").unwrap();
            let quarter = gpui::point(bounds.left() + bounds.size.width * 0.25, bounds.center().y);
            cx.simulate_mouse_down(quarter, gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_up(quarter, gpui::MouseButton::Left, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(slider.read(cx).value(), expected));
            cx.simulate_keystrokes("right up pageup");
            cx.run_until_parked();
            let delta = if expected == 25. { 12. } else { 10. };
            cx.update(|_, cx| assert_eq!(slider.read(cx).value(), expected + delta));
        }

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| {
            crate::language::set_language(1, cx);
            reversal.select(0, cx);
            minimum.select(2, cx);
        });
        cx.run_until_parked();
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        cx.run_until_parked();
        cx.update(|window, cx| slider.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("home right");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(slider.read(cx).value(), 1., "forced left in Arabic"));
    }

    #[test]
    fn vertical_and_multi_thumb_examples_keep_logical_order() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "slider");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (single, multi, picker, reversal) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<SliderSurface>().unwrap();
            (surface.slider(), surface.multi.clone(), surface.shape_picker(), surface.reversal.clone())
        });
        cx.update(|_, cx| crate::language::set_language(1, cx));
        choose(&picker, Shape::Vertical, cx);
        let bounds = cx.debug_bounds("workshop-surface-control").unwrap();
        assert!(bounds.size.height > bounds.size.width, "{bounds:?}");
        cx.update(|window, cx| single.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(single.read(cx).value(), VALUE + 1.);
            reversal.select(1, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(single.read(cx).value(), VALUE);
            reversal.select(0, cx);
        });
        choose(&picker, Shape::Multi, cx);
        let (first, second) = cx.update(|window, cx| {
            multi.read(cx).focus_handle(cx).focus(window, cx);
            let slider = multi.read(cx);
            (slider.thumbs()[0].id, slider.thumbs()[1].id)
        });
        cx.dispatch_action(xgpui_luma::focus::NextFocus);
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(multi.read(cx).active_thumb_id(), Some(second));
            assert_eq!(multi.read(cx).thumb_value(second), Some(74.));
            assert_eq!(multi.read(cx).thumb_value(first), Some(VALUE));
            crate::language::set_language(0, cx);
        });
        cx.run_until_parked();
        cx.dispatch_action(xgpui_luma::focus::PreviousFocus);
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(multi.read(cx).active_thumb_id(), Some(first));
            assert_eq!(multi.read(cx).thumb_value(first), Some(VALUE + 1.));
            crate::language::set_language(1, cx);
        });
        cx.run_until_parked();
        // Insert, drag and delete a third thumb in Arabic without changing the existing pair.
        let track = cx.debug_bounds("workshop-surface-control").unwrap();
        let start = track.center();
        let end = gpui::point(track.left() + track.size.width * 0.1, start.y);
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, Default::default());
        cx.simulate_event(gpui::MouseMoveEvent {
            position: end,
            pressed_button: Some(gpui::MouseButton::Left),
            ..Default::default()
        });
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let slider = multi.read(cx);
            assert_eq!(slider.thumbs().len(), 3);
            assert_eq!(slider.thumb_value(slider.active_thumb_id().unwrap()), Some(90.));
        });
        cx.simulate_keystrokes("delete");
        cx.run_until_parked();
        cx.update(|_, cx| {
            let slider = multi.read(cx);
            assert_eq!(slider.thumbs().len(), 2);
            assert_eq!(slider.thumb_value(first), Some(VALUE + 1.));
            assert_eq!(slider.thumb_value(second), Some(74.));
        });
    }

    #[test]
    fn the_slider_page_moves_and_pins_its_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "slider");
        let side = cx.update(|_, cx| page.read(cx).side());
        // No width of its own: the stage gives it one.
        let control = cx.debug_bounds("workshop-surface-control").expect("the control");
        assert_eq!(control.size.width, px(STAGE_WIDTH), "the stage gives it a width");
        let slider = cx.update(|_, cx| side.read(cx).control_as::<SliderSurface>().expect("a slider").slider());

        cx.update(|window, cx| slider.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(slider.read(cx).value(), 100.));
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Change"), "changes are logged: {text}");

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("pressed", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("pressed"), "{pinned:?}");

        let (columns, _) = cx.update(|_, cx| side.read(cx).matrix_labels());
        assert_eq!(columns, ["—", ":hover", ":pressed", ":disabled"]);
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw sliders");
    }
}

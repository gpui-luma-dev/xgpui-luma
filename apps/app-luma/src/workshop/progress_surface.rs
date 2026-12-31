//! The SDK progress on the design surface page (issue #383). Its `.lss` (`progress`) has one state,
//! `:disabled`. Progress is passive, so the page's options drive it: the shape, amount and indeterminate state.

use crate::language::MessageFn;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Div, SharedString, Stateful, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::progress::{
    self, CircularProgressTemplate, LinearProgressTemplate, Progress, ProgressDirection, ProgressOrientation,
    ProgressRenderModel, ProgressTemplate, StyledProgressTheme,
};
use xgpui_luma::controls::slider::{self, Slider};
use xgpui_luma::infra::value::ControlRange;
use xgpui_luma::style::lss::{InlinePosition, Theme};
use xgpui_luma_l10n::L10nExt;
use super::choice_labels::{messages::*, POSITIONS};
use crate::lab_controls::{Choice, labels};
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl};
use super::surface_page::ControlSide;
use crate::theme::Look;

const VALUE: f32 = 40.;
/// A bar has no width of its own: the stage gives it one, scaled with the zoom.
const STAGE_WIDTH: f32 = 240.;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Bar,
    Vertical,
    Ring,
}

const SHAPES: [(&str, MessageFn, Shape); 3] = [
    ("bar", crate::language::messages::msg_wss_bar, Shape::Bar),
    ("vertical", crate::language::messages::msg_wss_vertical, Shape::Vertical),
    ("ring", crate::language::messages::msg_wss_ring, Shape::Ring),
];

pub(super) struct ProgressSurface {
    progress: Progress,
    shape: Rc<Cell<Shape>>,
    shape_picker: ControlGroup<ControlGroupItem>,
    mode: Choice,
    thumb: Choice,
    minimum: Choice,
    indeterminate: Rc<Cell<bool>>,
    value_slider: Slider,
}

impl ProgressSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let progress = progress::new("workshop-sdk-progress")
            .linear()
            .aria_label(msg_progress_download())
            .value_text(msg_progress_percent)
            .value(VALUE)
            .spawn(cx);
        let shape = Rc::new(Cell::new(Shape::Bar));
        let shape_picker = crate::lab_controls::toggle_group(look.as_ref(), "workshop-surface-progress-shape")
            .vertical()
            .single_required()
            .items(SHAPES.map(|(id, label, _)| ControlGroupItem::new(id).label(label())))
            .selected_ids(["bar"])
            .spawn(cx);
        let current = shape.clone();
        cx.subscribe(&shape_picker, move |side: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { selected_ids, .. } = event
                && let Some((_, _, shape)) =
                    selected_ids.first().and_then(|id| SHAPES.iter().find(|(item, _, _)| *item == id.as_ref()))
            {
                current.set(*shape);
                side.bind_control(cx);
                cx.notify();
            }
        })
        .detach();
        let target = progress.clone();
        let value_slider = slider::new("workshop-surface-progress-value")
            .template(look.slider_template())
            .aria_label(msg_progress_download())
            .value_text(msg_progress_percent)
            .value(VALUE)
            .on_value_changed(cx, move |_: &mut ControlSide, _, value, cx| {
                target.update(cx, |progress, cx| progress.set_value(value, cx));
                cx.notify();
            })
            .spawn(cx);
        let indeterminate = Rc::new(Cell::new(false));
        let pending = indeterminate.clone();
        let target = progress.clone();
        let mode = Choice::new(
            "progress-mode",
            crate::language::messages::msg_wss_mode(),
            look,
            labels(&["Determinate", "Indeterminate"]),
            0,
            cx,
            move |_, index, cx| {
                pending.set(index == 1);
                target.update(cx, |progress, cx| progress.set_indeterminate(pending.get(), cx));
                cx.notify();
            },
        );
        let target = progress.clone();
        let thumb = Choice::new(
            "progress-thumb",
            crate::language::messages::msg_wss_thumb(),
            look,
            labels(&["Off", "On"]),
            0,
            cx,
            move |_, index, cx| {
                target.update(cx, |progress, cx| progress.set_show_thumb(index == 1, cx));
                cx.notify();
            },
        );
        let minimum = Choice::new(
            "progress-minimum",
            crate::language::messages::msg_wss_minimum_position(),
            look,
            labels(&POSITIONS),
            1,
            cx,
            |side, index, cx| {
                side.set_root_property("minimum_position", POSITIONS[index], cx);
            },
        );
        super::group_surface::localize_options(
            &mode,
            &[crate::language::messages::msg_wss_determinate, crate::language::messages::msg_wss_indeterminate],
            cx,
        );
        super::group_surface::localize_options(
            &thumb,
            &[crate::language::messages::msg_wss_off, crate::language::messages::msg_wss_on],
            cx,
        );
        Box::new(Self { progress, shape, shape_picker, mode, thumb, minimum, indeterminate, value_slider })
    }

    /// The SDK progress, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn progress(&self) -> Progress {
        self.progress.clone()
    }

    /// The shape option, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn shape_picker(&self) -> ControlGroup<ControlGroupItem> {
        self.shape_picker.clone()
    }
}

/// The progress template for the `progress` control in `theme`, as a bar or a ring.
fn template(theme: Theme, ring: bool) -> Arc<dyn ProgressTemplate> {
    let styled = Arc::new(StyledProgressTheme::new(StyleBinding::new("progress", ThemeSource::Fixed(theme))));
    if ring {
        Arc::new(CircularProgressTemplate::new(styled))
    } else {
        Arc::new(LinearProgressTemplate::new(styled))
    }
}

/// Draws the base template enabled as Design mode picks it, or as the progress is.
struct PinnedProgressTemplate {
    base: Arc<dyn ProgressTemplate>,
    enabled: Option<bool>,
}

impl ProgressTemplate for PinnedProgressTemplate {
    fn minimum_position(&self, enabled: bool, cx: &App) -> InlinePosition {
        self.base.minimum_position(self.enabled.unwrap_or(enabled), cx)
    }

    fn render(&self, model: &ProgressRenderModel<'_>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let Some(enabled) = self.enabled else {
            return self.base.render(model, window, cx);
        };
        let pinned = ProgressRenderModel { enabled, ..*model };
        self.base.render(&pinned, window, cx)
    }
}

impl SurfaceControl for ProgressSurface {
    fn title(&self) -> &'static str {
        "Progress"
    }

    fn view(&self) -> AnyView {
        self.progress.clone().into()
    }

    /// A bar fills the width it is given and has none of its own; a ring sizes itself.
    fn stage_width(&self) -> Option<f32> {
        (self.shape.get() == Shape::Bar).then_some(STAGE_WIDTH)
    }

    fn stage_height(&self) -> Option<f32> {
        (self.shape.get() == Shape::Vertical).then_some(STAGE_WIDTH)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let shape = self.shape.get();
        let template = PinnedProgressTemplate {
            base: template(theme, shape == Shape::Ring),
            enabled: pinned.map(|states| !states.has("disabled")),
        };
        self.progress.update(cx, |progress, cx| {
            let orientation = if shape == Shape::Vertical {
                ProgressOrientation::Vertical
            } else {
                ProgressOrientation::Horizontal
            };
            progress.set_orientation(orientation, cx);
            progress.set_template(Arc::new(template), cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.progress.update(cx, |progress, cx| progress.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    /// Progress emits no events.
    fn subscribe(&self, cx: &mut Context<ControlSide>, _on_event: OnSurfaceEvent) -> Subscription {
        cx.observe(&self.progress, |_, _, _| {})
    }

    /// Freeze the shimmer mid-sweep so every matrix cell shows the same phase.
    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let range = ControlRange::default();
        let shape = self.shape.get();
        let template = template(theme.clone(), shape == Shape::Ring);
        let enabled = !states.has("disabled");
        let direction = match shape {
            Shape::Vertical => ProgressDirection::BottomToTop,
            Shape::Bar if template.minimum_position(enabled, cx) == InlinePosition::Right => {
                ProgressDirection::RightToLeft
            }
            _ => ProgressDirection::LeftToRight,
        };
        let progress = self.progress.read(cx);
        let model = ProgressRenderModel {
            id: &id,
            range,
            value: progress.value(),
            percentage: range.percentage(progress.value()),
            enabled,
            direction,
            show_thumb: progress.show_thumb(),
            indeterminate: progress.is_indeterminate(),
            phase: 0.5,
        };
        div()
            .when(shape == Shape::Bar, |cell| cell.w(px(200.)))
            .when(shape == Shape::Vertical, |cell| cell.h(px(160.)))
            .child(template.render(&model, window, cx))
            .into_any_element()
    }

    fn readout(&self, cx: &App) -> Option<AnyElement> {
        let progress = self.progress.read(cx);
        let message = if progress.is_indeterminate() {
            msg_progress_pending()
        } else {
            msg_progress_percent(progress.value())
        };
        Some(
            div()
                .flex()
                .gap_2()
                .child(cx.tr_message(msg_progress_download()))
                .child(cx.tr_message(message))
                .into_any_element(),
        )
    }

    fn options(&self) -> Option<AnyElement> {
        Some(
            super::surface_control::options_column()
                .child(self.shape_picker.clone())
                .child(self.mode.clone())
                .when(!self.indeterminate.get(), |options| {
                    options
                        .when(self.shape.get() != Shape::Ring, |row| row.child(self.thumb.clone()))
                        .child(div().w(px(160.)).px(px(8.)).child(self.value_slider.clone()))
                })
                .into_any_element(),
        )
    }

    fn design_options(&self) -> Option<AnyElement> {
        (self.shape.get() == Shape::Bar).then(|| self.minimum.clone().into_any_element())
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn the_bar_mirrors_in_place_and_the_design_override_pins_its_minimum() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "progress");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (progress, mode, thumb, minimum) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ProgressSurface>().unwrap();
            (surface.progress(), surface.mode.clone(), surface.thumb.clone(), surface.minimum.clone())
        });
        assert!(cx.debug_bounds("workshop-surface-readout").is_some());
        assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
        cx.update(|_, cx| thumb.select(1, cx));
        for (locale, direction) in [(0, ProgressDirection::LeftToRight), (1, ProgressDirection::RightToLeft)] {
            cx.update(|_, cx| crate::language::set_language(locale, cx));
            cx.run_until_parked();
            cx.update(|_, cx| {
                assert_eq!(progress.read(cx).direction(), direction);
                assert_eq!(progress.read(cx).value(), VALUE);
            });
            let track = cx.debug_bounds("workshop-surface-control").unwrap();
            let fill = cx.debug_bounds("progress-fill").unwrap();
            let thumb = cx.debug_bounds("progress-thumb").unwrap();
            assert_eq!(fill.size.width, track.size.width * 0.4);
            if locale == 0 {
                assert_eq!(fill.left(), track.left());
                assert_eq!(thumb.center().x, fill.right());
            } else {
                assert_eq!(fill.right(), track.right());
                assert_eq!(thumb.center().x, fill.left());
            }
        }
        cx.update(|_, cx| mode.select(1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("progress-thumb").is_none());
        assert!(cx.debug_bounds("progress-shimmer").is_some());
        cx.update(|_, cx| mode.select(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("progress-thumb").is_some());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
        cx.update(|_, cx| minimum.select(2, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(progress.read(cx).direction(), ProgressDirection::LeftToRight);
            assert_eq!(progress.read(cx).value(), VALUE);
        });
    }

    #[test]
    fn the_progress_page_changes_shape_and_pins_disabled() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "progress");
        let side = cx.update(|_, cx| page.read(cx).side());
        // No width of its own: the stage gives it one.
        let control = cx.debug_bounds("workshop-surface-control").expect("the control");
        assert_eq!(control.size.width, px(STAGE_WIDTH), "the stage gives it a width");
        let (progress, picker) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ProgressSurface>().expect("a progress");
            (surface.progress(), surface.shape_picker())
        });
        assert!(cx.debug_bounds("workshop-surface-options").is_some(), "the options are shown");
        cx.update(|_, cx| assert_eq!(progress.read(cx).value(), VALUE));

        let choose = |id: &'static str, cx: &mut gpui::VisualTestContext| {
            picker.update(cx, |_, cx| {
                cx.emit(ControlGroupEvent::SelectionChanged {
                    item_id: id.into(),
                    selected: true,
                    selected_ids: vec![id.into()],
                })
            });
            cx.run_until_parked();
        };
        choose("vertical", cx);
        let vertical = cx.debug_bounds("workshop-surface-control").unwrap();
        let fill = cx.debug_bounds("progress-fill").unwrap();
        assert_eq!(vertical.size.height, px(STAGE_WIDTH));
        assert_eq!(fill.bottom(), vertical.bottom());
        assert_eq!(fill.size.height, px(STAGE_WIDTH * VALUE / 100.));
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("progress-fill").unwrap(), fill);
        choose("ring", cx);
        cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ProgressSurface>().expect("a progress");
            assert!(surface.shape.get() == Shape::Ring, "the ring shape is chosen");
            assert_eq!(progress.read(cx).direction(), ProgressDirection::LeftToRight);
        });

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert_eq!(pinned, StateSet::new(["disabled"]));

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw progress");
    }
}

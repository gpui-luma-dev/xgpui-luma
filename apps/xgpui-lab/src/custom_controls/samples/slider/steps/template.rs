//! The Steps design: a stepped size slider with a square-ended track, a diamond thumb, tick marks
//! and labels.
//!
//! The themed template draws a rounded track and a round thumb, and no modifier changes their
//! shape, so this design is a full `SliderTemplate`. The track runs exactly from the first stop to
//! the last, with square ends, so its ends are the minimum and maximum positions. The ticks and
//! labels are children of the same box the thumb travels in, so each sits at its stop's fraction of
//! it. Pointer handling is the SDK's.
use std::sync::Arc;

use gpui::{App, Div, Hsla, PathBuilder, Stateful, Window, canvas, div, point, prelude::*, px, relative};
use xgpui_luma::controls::slider::{
    SliderInteractionHandlers, SliderRenderModel, SliderTemplate, SliderTemplateHandlers, ThumbId,
    attach_linear_interaction, attach_thumb_drag, track_bounds_canvas,
};

/// The thumb's width and height (a diamond fills its box), the track's thickness, and the whole
/// slider's height with its tick row and label row.
const THUMB: f32 = 20.;
const TRACK: f32 = 4.;
const TICK_TOP: f32 = THUMB + 4.;
const TICK: f32 = 6.;
const LABEL_TOP: f32 = TICK_TOP + TICK + 4.;
const LABEL_HEIGHT: f32 = 14.;
/// The ring around the thumb, in pixels.
const RIM: f32 = 1.5;

pub(crate) const HEIGHT: f32 = LABEL_TOP + LABEL_HEIGHT;

pub(crate) struct StepsTemplate {
    pub track: Hsla,
    pub fill: Hsla,
    pub thumb: Hsla,
    pub rim: Hsla,
    pub tick: Hsla,
    pub label: Hsla,
    pub label_active: Hsla,
    pub labels: &'static [&'static str],
    pub size: f32,
}

impl StepsTemplate {
    pub(crate) fn new(template: Self) -> Arc<dyn SliderTemplate> {
        Arc::new(template)
    }
}

impl SliderTemplate for StepsTemplate {
    fn render(
        &self,
        model: &SliderRenderModel<'_>,
        handlers: SliderTemplateHandlers,
        _primary_thumb_id: ThumbId,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Stateful<Div> {
        let SliderTemplateHandlers {
            track_bounds,
            hover,
            mouse_down,
            mouse_move,
            mouse_up,
            mouse_up_out,
            drag_move,
            thumb_mouse_down,
        } = handlers;
        let interaction = SliderInteractionHandlers {
            hover,
            mouse_down,
            mouse_move,
            mouse_up,
            mouse_up_out,
            drag_move: drag_move.clone(),
        };
        let model_id = model.id.clone();
        let enabled = model.enabled;
        let position = model.thumbs.first().map_or(0., |thumb| thumb.position.clamp(0., 1.));
        let stops = self.labels.len();
        let selected = (position * (stops - 1) as f32).round() as usize;
        let at = move |stop: usize| relative(stop as f32 / (stops - 1) as f32);
        let (thumb_color, rim_color) = (self.thumb, self.rim);

        let thumb = model.thumbs.first().map(|thumb| {
            let node = div()
                .id(("custom-controls-steps-thumb", thumb.id.as_u64() as usize))
                .absolute()
                .left(relative(position))
                .ml(px(-THUMB / 2.))
                .top(px(0.))
                .size(px(THUMB))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let (cx, cy) = (
                                (bounds.origin.x + bounds.size.width / 2.).as_f32(),
                                (bounds.origin.y + bounds.size.height / 2.).as_f32(),
                            );
                            let diamond = |half: f32, color: Hsla, window: &mut Window| {
                                let mut builder = PathBuilder::fill();
                                builder.move_to(point(px(cx), px(cy - half)));
                                builder.line_to(point(px(cx + half), px(cy)));
                                builder.line_to(point(px(cx), px(cy + half)));
                                builder.line_to(point(px(cx - half), px(cy)));
                                builder.close();
                                if let Ok(path) = builder.build() {
                                    window.paint_path(path, color);
                                }
                            };
                            let half = THUMB / 2.;
                            diamond(half, rim_color, window);
                            diamond(half - RIM * std::f32::consts::SQRT_2, thumb_color, window);
                        },
                    )
                    .size_full(),
                );
            attach_thumb_drag(node, &model_id, thumb.id, thumb_mouse_down.clone(), drag_move.clone(), enabled)
        });

        let centerline = (THUMB - TRACK) / 2.;
        // The inner box is the track: the thumb's center runs from its left edge to its right edge.
        let track = div()
            .relative()
            .size_full()
            .child(div().absolute().left_0().right_0().top(px(centerline)).h(px(TRACK)).bg(self.track))
            .child(div().absolute().left_0().w(relative(position)).top(px(centerline)).h(px(TRACK)).bg(self.fill))
            .child(div().absolute().left_0().right_0().top(px(TICK_TOP)).h(px(TICK)).children(
                (0..stops).map(|stop| div().absolute().left(at(stop)).ml(px(-1.)).w(px(2.)).h(px(TICK)).bg(self.tick)),
            ))
            .child(div().absolute().left_0().right_0().top(px(LABEL_TOP)).h(px(LABEL_HEIGHT)).children(
                self.labels.iter().enumerate().map(|(stop, name)| {
                    div()
                        .absolute()
                        .left(at(stop))
                        .ml(px(-12.))
                        .w(px(24.))
                        .flex()
                        .justify_center()
                        .text_size(px(self.size))
                        .text_color(if stop == selected {
                            self.label_active
                        } else {
                            self.label
                        })
                        .child(*name)
                }),
            ))
            .child(track_bounds_canvas(track_bounds))
            .children(thumb);
        let root = div().id(model.id.clone()).w_full().h(px(HEIGHT)).px(px(THUMB / 2.)).child(track);
        attach_linear_interaction(root, model, interaction)
    }
}

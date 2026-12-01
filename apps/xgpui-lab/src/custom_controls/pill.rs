//! The Vertical design: a thumbless pill that fills from the bottom.
//!
//! This is the "full template" rung. The Radix look's themed template draws a thin track and a
//! thumb, and no builder option or modifier turns that into a thick rounded bar, so the design
//! supplies its own `SliderTemplate`. It follows the wrapper pattern of `docs/control-specialization`:
//! the colors come from the themed template, so the pill follows the Radix look and its light and
//! dark modes; only the geometry is its own. Pointer handling is the SDK's, through
//! `attach_linear_interaction`.
use std::sync::Arc;

use gpui::{App, Div, Hsla, PathBuilder, Stateful, Window, canvas, div, point, prelude::*, px};
use lucide_svg_static::Icon;
use xgpui_luma::infra::icon::lucide_icon;
use xgpui_luma::controls::slider::{
    SliderInteractionHandlers, SliderRenderModel, SliderTemplate, SliderTemplateHandlers, ThumbId,
    attach_linear_interaction, display_position, track_bounds_canvas,
};

/// Width, height and corner radius of the pill, in pixels.
pub(crate) const WIDTH: f32 = 50.;
pub(crate) const HEIGHT: f32 = 136.;
const RADIUS: f32 = 18.;
const ICON_SIZE: f32 = 15.;
/// A fill shorter than this leaves the icon on the track, so the icon changes color there.
const ICON_ZONE: f32 = 34.;

/// The pill's colors and icon. The caller takes them from the look, so the pill follows its modes.
#[derive(Clone, Copy)]
pub(crate) struct PillStyle {
    pub track: Hsla,
    pub fill: Hsla,
    /// The icon over the fill, and over the track when the fill is too short to reach it.
    pub on_fill: Hsla,
    pub on_track: Hsla,
    pub icon: Icon,
}

pub(crate) struct PillTemplate {
    /// Slider state still resolves through the look's own template.
    themed: Arc<dyn SliderTemplate>,
    style: PillStyle,
}

impl PillTemplate {
    pub(crate) fn new(themed: Arc<dyn SliderTemplate>, style: PillStyle) -> Arc<dyn SliderTemplate> {
        Arc::new(Self { themed, style })
    }
}

impl SliderTemplate for PillTemplate {
    fn resolve_style(&self, state: xgpui_luma::theme::InteractionState) -> Arc<xgpui_luma::style::lss::Resolved> {
        self.themed.resolve_style(state)
    }

    fn render(
        &self,
        model: &SliderRenderModel<'_>,
        handlers: SliderTemplateHandlers,
        _primary_thumb_id: ThumbId,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Stateful<Div> {
        let style = self.style;
        let position = model
            .thumbs
            .first()
            .map_or(0., |thumb| display_position(thumb.position.clamp(0., 1.), model.reversed));

        let SliderTemplateHandlers {
            track_bounds,
            hover,
            mouse_down,
            mouse_move,
            mouse_up,
            mouse_up_out,
            drag_move,
            ..
        } = handlers;
        let interaction =
            SliderInteractionHandlers { hover, mouse_down, mouse_move, mouse_up, mouse_up_out, drag_move };

        let root = div()
            .id(model.id.clone())
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .child(shape_canvas(position, style))
            .child(icon(position, style))
            .child(track_bounds_canvas(track_bounds));
        attach_linear_interaction(root, model, interaction)
    }
}

/// How far in from the pill's side its outline is at height `y` (0 at the top): its rounded top and
/// bottom are circular arcs of `RADIUS`, and its sides are straight between them.
fn inset(y: f32) -> f32 {
    let from_corner = if y < RADIUS {
        RADIUS - y
    } else if y > HEIGHT - RADIUS {
        y - (HEIGHT - RADIUS)
    } else {
        return 0.;
    };
    RADIUS - (RADIUS * RADIUS - from_corner * from_corner).max(0.).sqrt()
}

/// Fills the part of the pill between heights `top` and `bottom`, following its outline exactly.
/// gpui clips only to rectangles, so the shape is a path: a fill that ends inside a rounded end
/// keeps the pill's own arc instead of getting corners of its own.
fn paint_band(origin: gpui::Point<gpui::Pixels>, top: f32, bottom: f32, color: Hsla, window: &mut Window) {
    if bottom - top < 0.01 {
        return;
    }
    let steps = ((bottom - top) / 0.5).ceil().max(1.) as usize;
    let ys: Vec<f32> = (0..=steps).map(|i| top + (bottom - top) * i as f32 / steps as f32).collect();
    let (x, y) = (origin.x.as_f32(), origin.y.as_f32());
    let mut builder = PathBuilder::fill();
    for (i, &at) in ys.iter().enumerate() {
        let p = point(px(x + inset(at)), px(y + at));
        if i == 0 {
            builder.move_to(p);
        } else {
            builder.line_to(p);
        }
    }
    for &at in ys.iter().rev() {
        builder.line_to(point(px(x + WIDTH - inset(at)), px(y + at)));
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// The track and the fill, as two bands of one outline. The track is drawn only above the fill (and
/// 2px under it, so there is no seam): a track under the fill would leave a fringe of its color
/// along the fill's anti-aliased edge.
fn shape_canvas(position: f32, style: PillStyle) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cut = HEIGHT * (1. - position.clamp(0., 1.));
            paint_band(bounds.origin, 0., (cut + 2.).min(HEIGHT), style.track, window);
            paint_band(bounds.origin, cut, HEIGHT, style.fill, window);
        },
    )
    .absolute()
    .top(px(0.))
    .left(px(0.))
    .size_full()
}

/// The icon at the bottom of the pill, dark on the fill and, when the fill is too short to reach it,
/// the muted color on the track.
fn icon(position: f32, style: PillStyle) -> Div {
    let color = if HEIGHT * position >= ICON_ZONE {
        style.on_fill
    } else {
        style.on_track
    };
    div()
        .absolute()
        .left(px(0.))
        .bottom(px(0.))
        .w_full()
        .h(px(ICON_ZONE))
        .flex()
        .items_center()
        .justify_center()
        .child(lucide_icon(style.icon, color, ICON_SIZE))
}

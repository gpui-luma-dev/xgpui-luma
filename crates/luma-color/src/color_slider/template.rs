use std::sync::{Arc, OnceLock, RwLock};

use gpui::{App, Corners, CornersRefinement, Div, Pixels, Stateful, Window, div, px, relative, prelude::*};

use crate::style::{StyledExt, color_control_style};
use xgpui_luma::style::lss::{PartId, Resolved};
use xgpui_luma::style::{PartRead, StyleBinding, StyleStates};
use xgpui_luma::theme::InteractionState;
use xgpui_luma::controls::slider::{
    SliderInteractionHandlers, SliderOrientation, SliderRenderModel, SliderTemplate, SliderTemplateHandlers,
    SliderThumbValue, ThumbId, TrackSegment, TrackSegmentKind, attach_linear_interaction, attach_thumb_drag,
    track_bounds_canvas, display_position, render_domain_track_layer, segment_corner_radii, segment_display_span,
};
use crate::size::ColorControlSize;

use super::color_thumb::{ColorThumb, ThumbAxis, ThumbShape};
use super::radius::{inset_corner_radii, inset_corner_radius, resolve_track_corner_radii};
use super::types::{ThumbConfig, ThumbPosition, ThumbSize, sizing};

/// The `.lss` control the slider's sizes and chrome come from (#545).
pub const COLOR_SLIDER_STYLE: &str = "color_slider";

#[derive(Clone)]
pub struct ColorSliderTemplateConfig {
    pub thumb: ThumbConfig,
    pub thumb_painter: Option<Arc<dyn Fn(f32) -> Option<super::color_thumb::ColorThumbPainter> + Send + Sync>>,
    pub corner_radii: CornersRefinement<gpui::AbsoluteLength>,
    /// The track size, as the `.lss` `size` attribute (`sm`, `lg`; medium is the base).
    pub size: ColorControlSize,
    /// Where the slider's `.lss` comes from; `None` reads the active look's theme (or the SDK alone).
    pub style: Option<StyleBinding>,
    /// The slider's renderer, which paints the colors inside the track with the track's resolved end radius.
    pub renderer: Option<std::sync::Weak<super::domain_renderer::ColorSliderDomainRenderer>>,
}

impl std::fmt::Debug for ColorSliderTemplateConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColorSliderTemplateConfig")
            .field("thumb", &self.thumb)
            .field("corner_radii", &self.corner_radii)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Default for ColorSliderTemplateConfig {
    fn default() -> Self {
        Self {
            thumb: ThumbConfig::default(),
            thumb_painter: None,
            corner_radii: CornersRefinement::default(),
            size: ColorControlSize::Medium,
            style: None,
            renderer: None,
        }
    }
}

#[derive(Clone)]
pub struct ColorSliderTemplate {
    config: Arc<RwLock<ColorSliderTemplateConfig>>,
}

impl ColorSliderTemplate {
    pub fn new(config: Arc<RwLock<ColorSliderTemplateConfig>>) -> Self {
        Self { config }
    }

    pub fn shared_config(&self) -> Arc<RwLock<ColorSliderTemplateConfig>> {
        Arc::clone(&self.config)
    }
}

pub fn default_color_slider_template() -> Arc<dyn SliderTemplate> {
    static TEMPLATE: OnceLock<Arc<dyn SliderTemplate>> = OnceLock::new();
    TEMPLATE
        .get_or_init(|| Arc::new(ColorSliderTemplate::new(Arc::new(RwLock::new(ColorSliderTemplateConfig::default())))))
        .clone()
}

pub fn color_slider_template(config: Arc<RwLock<ColorSliderTemplateConfig>>) -> Arc<dyn SliderTemplate> {
    Arc::new(ColorSliderTemplate::new(config))
}

impl ColorSliderTemplate {
    /// The slider's `.lss`, with its track size as the `size` attribute.
    fn binding(&self) -> StyleBinding {
        let config = self.config.read().expect("color slider template config");
        let binding = config.style.clone().unwrap_or_else(|| color_control_style(COLOR_SLIDER_STYLE));
        match config.size {
            ColorControlSize::Small => binding.attr("size", "sm"),
            ColorControlSize::Medium => binding,
            ColorControlSize::Large => binding.attr("size", "lg"),
        }
    }
}

impl SliderTemplate for ColorSliderTemplate {
    fn resolve_style(&self, state: InteractionState) -> Arc<Resolved> {
        self.binding().resolve_states(StyleStates::new(state), 1.0)
    }

    fn render(
        &self,
        model: &SliderRenderModel<'_>,
        handlers: SliderTemplateHandlers,
        primary_thumb_id: ThumbId,
        window: &mut Window,
        _cx: &mut App,
    ) -> Stateful<Div> {
        let config = self.config.read().expect("color slider template config").clone();
        let is_vertical = model.orientation == SliderOrientation::Vertical;
        let style = self.resolve_style(InteractionState { disabled: !model.enabled, ..model.state });
        let root_style = style.root();
        let track_part = style.part(PartId::new("track"));
        let track_thickness = root_style.number("track_thickness").max(1.0);
        let thumb_size =
            config.thumb.size.map(thumb_size_px).unwrap_or_else(|| root_style.number("thumb_size")).max(1.0);
        let (border_width, border_color) = (px(track_part.number("border_width")), track_part.color("border"));
        let wash = track_part.painted("background");
        let blocked = style.part(PartId::new("blocked")).painted("background");
        let track_inset = track_inset(&config.thumb, thumb_size);
        let track_hitsize = track_thickness.max(thumb_size);
        // The builder's corner radius, else the `.lss` one; never past round ends.
        let lss_radius =
            px(track_part.number_opt("radius").unwrap_or(track_thickness / 2.0).clamp(0.0, track_thickness / 2.0));
        let track_radius = resolve_track_corner_radii(&config.corner_radii, window.rem_size(), lss_radius);
        if let Some(renderer) = config.renderer.as_ref().and_then(std::sync::Weak::upgrade) {
            renderer.set_track_radius(lss_radius);
        }
        let inner_track_radii = inset_corner_radii(track_radius, border_width);
        let inner_track_radius = inset_corner_radius(track_radius.top_left, border_width);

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

        let track_selector = format!("{}-track", model.id);
        let mut track = div()
            .id(format!("{}-track", model.id))
            .debug_selector(move || track_selector.clone())
            .absolute()
            .border(border_width)
            .border_color(border_color)
            .corner_radii(track_radius)
            .overflow_hidden()
            .when(is_vertical, |this| {
                this.w(px(track_thickness))
                    .left(px((track_hitsize - track_thickness) / 2.0))
                    .top(px(track_inset))
                    .bottom(px(track_inset))
            })
            .when(!is_vertical, |this| {
                this.h(px(track_thickness))
                    .top(px((track_hitsize - track_thickness) / 2.0))
                    .left(px(track_inset))
                    .right(px(track_inset))
            });

        if let Some(layer) = render_domain_track_layer(model, inner_track_radius) {
            track = track.child(layer);
        }

        if let Some(blocked) = blocked
            && model.track_segments.iter().any(|segment| segment.kind == TrackSegmentKind::Blocked)
        {
            track = track.children(
                model.track_segments.iter().filter(|segment| segment.kind == TrackSegmentKind::Blocked).map(
                    |segment| {
                        render_blocked_segment(segment, model.orientation, model.reversed, inner_track_radius, blocked)
                    },
                ),
            );
        }

        let thumb_axis = if is_vertical {
            ThumbAxis::Vertical
        } else {
            ThumbAxis::Horizontal
        };
        let thumb_cross_offset = px((track_hitsize - thumb_size) / 2.0);
        let render_thumb = |thumb: &SliderThumbValue, id_suffix: &str| {
            // As in the SDK's linear template: the display position runs min to max (a vertical track starts at the
            // bottom), and the thumb is placed from the track's left or top edge.
            let display = display_position(thumb.position.clamp(0.0, 1.0), model.reversed);
            let display_percentage = if is_vertical { 1.0 - display } else { display };
            let thumb_main_adjust = px(thumb_main_axis_size(&config.thumb, thumb_size) * display_percentage);
            let fill_color = thumb_fill_color(&config.thumb, thumb_size, track_thickness, thumb);
            let thumb_selector = format!("{}-thumb{}", model.id, id_suffix);
            let mut node = div()
                .id(thumb_selector.clone())
                .debug_selector(move || thumb_selector.clone())
                .absolute()
                .when(is_vertical, |this| {
                    this.left(thumb_cross_offset).top(relative(display_percentage)).mt(-thumb_main_adjust)
                })
                .when(!is_vertical, |this| {
                    this.top(thumb_cross_offset).left(relative(display_percentage)).ml(-thumb_main_adjust)
                })
                .child(
                    ColorThumb::new(px(thumb_size))
                        .shape(config.thumb.shape)
                        .axis(thumb_axis)
                        .active(model.active_thumb_id == Some(thumb.id))
                        .ringed(&style)
                        .when_some(fill_color, |this, color| this.color(color))
                        .when_some(
                            config.thumb_painter.as_ref().and_then(|painter| painter(thumb.position)),
                            |this, painter| this.background_painter(painter),
                        ),
                );
            if model.enabled {
                node = attach_thumb_drag(
                    node,
                    model.id,
                    thumb.id,
                    thumb_mouse_down.clone(),
                    drag_move.clone(),
                    model.enabled,
                );
            }
            node
        };

        let mut root = div()
            .id(model.id.clone())
            .relative()
            .when(is_vertical, |this| this.w(px(track_hitsize)).h_full())
            .when(!is_vertical, |this| this.h(px(track_hitsize)).w_full())
            .child(track.child(track_bounds_canvas(track_bounds)))
            .when_some(wash.filter(|_| !model.enabled), |this, wash| {
                this.child(disabled_overlay(
                    is_vertical,
                    track_thickness,
                    track_hitsize,
                    track_inset,
                    inner_track_radii,
                    wash,
                ))
            });

        if model.enabled {
            if model.thumb_policy.is_multi_thumb() {
                root = root.children(
                    ordered_thumbs(model)
                        .into_iter()
                        .map(|thumb| render_thumb(thumb, &format!("-{}", thumb.id.as_u64()))),
                );
            } else {
                let primary_thumb =
                    model.thumbs.iter().find(|thumb| thumb.id == primary_thumb_id).or_else(|| model.thumbs.first());
                if let Some(thumb) = primary_thumb {
                    root = root.child(render_thumb(thumb, ""));
                }
            }
        }

        root = attach_linear_interaction(root, model, interaction);
        root
    }
}

/// Inactive thumbs first; active thumb last so it paints on top while dragging.
fn ordered_thumbs<'a>(model: &'a SliderRenderModel<'_>) -> Vec<&'a SliderThumbValue> {
    let mut thumbs: Vec<_> = model.thumbs.iter().collect();
    thumbs.sort_by_key(|thumb| model.active_thumb_id == Some(thumb.id));
    thumbs
}

fn render_blocked_segment(
    segment: &TrackSegment,
    orientation: SliderOrientation,
    reversed: bool,
    track_radius: Pixels,
    color: gpui::Hsla,
) -> Div {
    let (display_start, display_span) = segment_display_span(segment, reversed);
    let corner_radii = segment_corner_radii(display_start, display_span, orientation, track_radius);

    match orientation {
        SliderOrientation::Horizontal => div()
            .absolute()
            .left(relative(display_start))
            .top(px(0.0))
            .h_full()
            .w(relative(display_span))
            .bg(color)
            .corner_radii(corner_radii),
        SliderOrientation::Vertical => div()
            .absolute()
            .left(px(0.0))
            .bottom(relative(display_start))
            .w_full()
            .h(relative(display_span))
            .bg(color)
            .corner_radii(corner_radii),
    }
}

/// A builder thumb size in pixels.
fn thumb_size_px(size: ThumbSize) -> f32 {
    match size {
        ThumbSize::XSmall => sizing::THUMB_SIZE_XSMALL,
        ThumbSize::Small => sizing::THUMB_SIZE_SMALL,
        ThumbSize::Medium => sizing::THUMB_SIZE_MEDIUM,
        ThumbSize::Large => sizing::THUMB_SIZE_LARGE,
    }
}

fn effective_thumb_position(thumb: &ThumbConfig) -> ThumbPosition {
    let hint = thumb.shape.layout_hint();
    if hint.supported_positions.contains(&thumb.position) {
        thumb.position
    } else {
        hint.preferred_position
    }
}

fn track_inset(thumb: &ThumbConfig, thumb_size: f32) -> f32 {
    match effective_thumb_position(thumb) {
        ThumbPosition::InsideSlider => 0.0,
        ThumbPosition::EdgeToEdge => thumb_main_axis_size(thumb, thumb_size) / 2.0,
    }
}

fn thumb_main_axis_size(thumb: &ThumbConfig, thumb_size: f32) -> f32 {
    match thumb.shape {
        ThumbShape::Bar => super::color_thumb::bar_main_axis_size(px(thumb_size)).as_f32(),
        ThumbShape::Circle | ThumbShape::Square => thumb_size,
    }
}

fn thumb_fill_color(
    thumb: &ThumbConfig,
    thumb_size: f32,
    track_thickness: f32,
    slider_thumb: &SliderThumbValue,
) -> Option<gpui::Hsla> {
    if thumb.shape == ThumbShape::Bar {
        return slider_thumb.preview;
    }

    let thumb_extends_beyond_track = thumb_size > track_thickness;
    match effective_thumb_position(thumb) {
        ThumbPosition::InsideSlider if !thumb_extends_beyond_track => None,
        _ => slider_thumb.preview,
    }
}

fn disabled_overlay(
    is_vertical: bool,
    track_thickness: f32,
    track_hitsize: f32,
    track_inset: f32,
    radius: Corners<Pixels>,
    color: gpui::Hsla,
) -> Div {
    div()
        .absolute()
        .when(is_vertical, |this| {
            this.w(px(track_thickness))
                .left(px((track_hitsize - track_thickness) / 2.0))
                .top(px(track_inset))
                .bottom(px(track_inset))
        })
        .when(!is_vertical, |this| {
            this.h(px(track_thickness))
                .top(px((track_hitsize - track_thickness) / 2.0))
                .left(px(track_inset))
                .right(px(track_inset))
        })
        .corner_radii(radius)
        .bg(color)
}

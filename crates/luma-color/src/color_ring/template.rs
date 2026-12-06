use std::sync::{Arc, OnceLock, RwLock};

use gpui::{App, Div, Hsla, Stateful, Window, div, img, px, prelude::*};
use xgpui_luma::style::lss::{PartId, Resolved};
use xgpui_luma::style::{PartRead, StyleBinding, StyleStates};
use xgpui_luma::theme::InteractionState;

use crate::color_slider::color_thumb::styled_radial_thumb;
use crate::style::color_control_style;
use xgpui_luma::controls::slider::{
    SliderRenderModel, SliderTemplate, SliderTemplateHandlers, ThumbId, attach_radial_interaction, display_position,
    render_domain_track_layer, track_bounds_canvas,
};

use super::domain_renderer::ColorRingDomainRenderer;
use super::track_context::ColorRingTrackContext;

/// The `.lss` control the ring's chrome comes from (#545).
pub const COLOR_RING_STYLE: &str = "color_ring";

#[derive(Clone, Default)]
pub struct ColorRingTemplateConfig {
    pub context: ColorRingTrackContext,
    /// Where the ring's `.lss` comes from; `None` reads the active look's theme (or the SDK alone).
    pub style: Option<StyleBinding>,
    /// The ring's renderer, which the raster cache and hit target read the ring's geometry from: each render
    /// gives it the geometry the `.lss` resolved to (#545).
    pub renderer: Option<Arc<ColorRingDomainRenderer>>,
}

#[derive(Clone)]
pub struct ColorRingTemplate {
    config: Arc<RwLock<ColorRingTemplateConfig>>,
}

impl ColorRingTemplate {
    pub fn new(config: Arc<RwLock<ColorRingTemplateConfig>>) -> Self {
        Self { config }
    }
}

pub fn default_color_ring_template() -> Arc<dyn SliderTemplate> {
    static TEMPLATE: OnceLock<Arc<dyn SliderTemplate>> = OnceLock::new();
    TEMPLATE
        .get_or_init(|| Arc::new(ColorRingTemplate::new(Arc::new(RwLock::new(ColorRingTemplateConfig::default())))))
        .clone()
}

pub fn color_ring_template(config: Arc<RwLock<ColorRingTemplateConfig>>) -> Arc<dyn SliderTemplate> {
    Arc::new(ColorRingTemplate::new(config))
}

impl ColorRingTemplate {
    /// The ring's `.lss`.
    fn binding(&self) -> StyleBinding {
        let style = self.config.read().expect("color ring template config").style.clone();
        style.unwrap_or_else(|| color_control_style(COLOR_RING_STYLE))
    }
}

/// `context` with the geometry `style` gives it: the dial, ring thickness and thumb size, each unless the builder
/// set its own.
fn resolved_geometry(context: &ColorRingTrackContext, style: &Resolved) -> ColorRingTrackContext {
    let root = style.root();
    let length = |own: Option<f32>, name: &str| own.unwrap_or_else(|| root.number(name)).max(1.0);
    ColorRingTrackContext {
        dial_size: Some(length(context.dial_size, "dial_size")),
        ring_thickness: Some(length(context.ring_thickness, "ring_thickness")),
        thumb_size: Some(length(context.thumb_size, "thumb_size")),
        ..context.clone()
    }
}

/// One edge of the ring (`outer_edge` or `inner_edge`): its width and color, or `None` when it draws none.
fn ring_edge(style: &Resolved, part: &'static str, override_color: Option<Hsla>) -> Option<(f32, Hsla)> {
    let part = style.part(PartId::new(part));
    let width = part.number("border_width");
    let color = override_color.or_else(|| part.painted("border"))?;
    (width > 0.0).then_some((width, color))
}

impl SliderTemplate for ColorRingTemplate {
    fn resolve_style(&self, state: InteractionState) -> Arc<Resolved> {
        self.binding().resolve_states(StyleStates::new(state), 1.0)
    }

    fn render(
        &self,
        model: &SliderRenderModel<'_>,
        handlers: SliderTemplateHandlers,
        primary_thumb_id: ThumbId,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Stateful<Div> {
        let config = self.config.read().expect("color ring template config").clone();
        let style = self.resolve_style(InteractionState { disabled: !model.enabled, ..model.state });
        let context = resolved_geometry(&config.context, &style);
        if let Some(renderer) = &config.renderer {
            renderer.set_geometry(&context);
        }
        let dial_size = context.size_px();
        let ring_thickness = context.ring_thickness_px();
        let thumb_size = context.thumb_size_px();
        let outer_radius = dial_size * 0.5;
        let track_radius = (outer_radius - ring_thickness * 0.5).max(0.0);
        let outer_edge = context
            .ring_outer_border
            .then(|| ring_edge(&style, "outer_edge", context.ring_border_color))
            .flatten();
        let inner_edge = context
            .ring_inner_border
            .then(|| ring_edge(&style, "inner_edge", context.ring_border_color))
            .flatten();
        let wash = style.part(PartId::new("track")).painted("background");
        let center = style.part(PartId::new("center")).painted("background");

        let primary_thumb =
            model.thumbs.iter().find(|thumb| thumb.id == primary_thumb_id).or_else(|| model.thumbs.first());
        let thumb_position = primary_thumb.map(|thumb| thumb.position).unwrap_or(0.0);
        let thumb_color = primary_thumb.and_then(|thumb| thumb.preview).unwrap_or(gpui::hsla(0.0, 0.0, 0.0, 0.0));
        let display_percentage = display_position(thumb_position, model.reversed);
        let theta = (display_percentage - 0.25 + context.rotation_turns()) * std::f32::consts::TAU;
        let thumb_x = outer_radius + track_radius * theta.cos();
        let thumb_y = outer_radius + track_radius * theta.sin();

        let (track_bounds, interaction) = handlers.into();

        let mut root = div()
            .id(model.id.clone())
            .relative()
            .size(px(dial_size))
            .child({
                let mut track = div().absolute().size_full().rounded_full().overflow_hidden();
                if let Some(renderer) = model.domain_track.as_ref()
                    && let Some(image) = renderer.raster_image(
                        gpui::Bounds {
                            origin: gpui::point(px(0.0), px(0.0)),
                            size: gpui::size(px(dial_size), px(dial_size)),
                        },
                        model.orientation,
                        model.reversed,
                    )
                {
                    track = track.child(img(image).absolute().size_full());
                } else if let Some(layer) = render_domain_track_layer(model, px(outer_radius)) {
                    track = track.child(layer);
                }
                track
            })
            .when_some(outer_edge, |this, (width, color)| {
                this.child(div().absolute().inset_0().rounded_full().border(px(width)).border_color(color))
            })
            .when_some(inner_edge, |this, (width, color)| {
                this.child(
                    div().absolute().inset(px(ring_thickness)).rounded_full().border(px(width)).border_color(color),
                )
            })
            .when(model.enabled, |this| {
                this.child(styled_radial_thumb(
                    format!("{}-thumb", model.id),
                    (thumb_x, thumb_y),
                    thumb_size,
                    thumb_color,
                    &style,
                ))
            })
            // The wash covers the ring's band only; the center paints only if the `.lss` gives it a fill.
            .when_some(wash, |this, color| {
                this.child(div().absolute().inset_0().rounded_full().border(px(ring_thickness)).border_color(color))
            })
            .when_some(center, |this, color| {
                this.child(div().absolute().inset(px(ring_thickness)).rounded_full().bg(color))
            })
            .child(track_bounds_canvas(track_bounds));

        root = attach_radial_interaction(root, model, interaction, primary_thumb_id);
        root
    }
}

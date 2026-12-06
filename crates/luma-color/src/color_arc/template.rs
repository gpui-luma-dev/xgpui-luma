use std::sync::{Arc, OnceLock, RwLock};

use gpui::{App, Div, Stateful, Window, div, img, px, prelude::*};
use xgpui_luma::style::lss::{PartId, Resolved};
use xgpui_luma::style::{PartRead, StyleBinding, StyleStates};
use xgpui_luma::theme::InteractionState;

use crate::color_slider::color_thumb::styled_radial_thumb;
use crate::style::{Size, color_control_style, sized};
use xgpui_luma::controls::slider::{
    SliderRenderModel, SliderTemplate, SliderTemplateHandlers, ThumbId, attach_radial_interaction, display_position,
    render_domain_track_layer, track_bounds_canvas,
};

use super::common::{position_to_turn, turn_to_theta};
use super::domain_renderer::ColorArcDomainRenderer;
use super::track_context::ColorArcTrackContext;

/// The `.lss` control the arc's geometry and chrome come from (#545).
pub const COLOR_ARC_STYLE: &str = "color_arc";

#[derive(Clone, Default)]
pub struct ColorArcTemplateConfig {
    pub context: ColorArcTrackContext,
    /// Where the arc's `.lss` comes from; `None` reads the active look's theme (or the SDK alone).
    pub style: Option<StyleBinding>,
    /// The arc's renderer, which draws the edge and which the raster cache and hit target read the arc's geometry
    /// from: each render gives it what the `.lss` resolved to.
    pub renderer: Option<Arc<ColorArcDomainRenderer>>,
}

#[derive(Clone)]
pub struct ColorArcTemplate {
    config: Arc<RwLock<ColorArcTemplateConfig>>,
}

impl ColorArcTemplate {
    pub fn new(config: Arc<RwLock<ColorArcTemplateConfig>>) -> Self {
        Self { config }
    }

    pub fn shared_config(&self) -> Arc<RwLock<ColorArcTemplateConfig>> {
        Arc::clone(&self.config)
    }
}

pub fn default_color_arc_template() -> Arc<dyn SliderTemplate> {
    static TEMPLATE: OnceLock<Arc<dyn SliderTemplate>> = OnceLock::new();
    TEMPLATE
        .get_or_init(|| Arc::new(ColorArcTemplate::new(Arc::new(RwLock::new(ColorArcTemplateConfig::default())))))
        .clone()
}

pub fn color_arc_template(config: Arc<RwLock<ColorArcTemplateConfig>>) -> Arc<dyn SliderTemplate> {
    Arc::new(ColorArcTemplate::new(config))
}

impl ColorArcTemplate {
    /// The arc's `.lss`, with the builder's named size as its `size` attribute.
    fn binding(&self, size: Size) -> StyleBinding {
        let style = self.config.read().expect("color arc template config").style.clone();
        sized(style.unwrap_or_else(|| color_control_style(COLOR_ARC_STYLE)), size)
    }
}

/// `context` with the geometry and edge `style` gives it, unless the builder set its own (a pixel size, a
/// thickness or thumb size, a thickness by another size, an edge color, an end radius).
fn resolved_context(context: &ColorArcTrackContext, style: &Resolved) -> ColorArcTrackContext {
    let root = style.root();
    let custom = matches!(context.size, Size::Size(_));
    let size = if custom {
        context.size
    } else {
        Size::Size(px(root.number("dial_size")))
    };
    let arc_thickness = if custom || context.arc_thickness.is_some() || context.arc_thickness_size.is_some() {
        context.arc_thickness_px()
    } else {
        root.number("arc_thickness")
    };
    let thumb_size = if custom || context.thumb_size.is_some() {
        context.thumb_size_px()
    } else {
        root.number("thumb_size")
    };
    let end_radius = context.end_radius.unwrap_or_else(|| style.part(PartId::new("track")).number("radius"));
    let edge = style.part(PartId::new("edge"));
    let edge_color = context.border_color.or_else(|| edge.painted("border"));
    ColorArcTrackContext {
        size,
        arc_thickness: Some(arc_thickness.max(1.0)),
        arc_thickness_size: None,
        thumb_size: Some(thumb_size.max(1.0)),
        end_radius: Some(end_radius.clamp(0.0, arc_thickness.max(1.0) * 0.5)),
        border_color: Some(edge_color.unwrap_or_else(gpui::transparent_black)),
        border_width: Some(if edge_color.is_some() {
            edge.number("border_width")
        } else {
            0.0
        }),
        ..context.clone()
    }
}

impl SliderTemplate for ColorArcTemplate {
    fn resolve_style(&self, state: InteractionState) -> Arc<Resolved> {
        let size = self.config.read().expect("color arc template config").context.size;
        self.binding(size).resolve_states(StyleStates::new(state), 1.0)
    }

    fn render(
        &self,
        model: &SliderRenderModel<'_>,
        handlers: SliderTemplateHandlers,
        primary_thumb_id: ThumbId,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Stateful<Div> {
        let config = self.config.read().expect("color arc template config").clone();
        let style = self.resolve_style(InteractionState { disabled: !model.enabled, ..model.state });
        let context = resolved_context(&config.context, &style);
        if let Some(renderer) = &config.renderer {
            renderer.set_geometry(&context);
        }
        let dial_size = context.dial_size_px();
        let arc_thickness = context.arc_thickness_px();
        let thumb_size = context.thumb_size_px();
        // Disabled fades the arc's band (its colors and edge), not the square around it.
        let track_opacity = style.part(PartId::new("track")).opacity();

        let primary_thumb =
            model.thumbs.iter().find(|thumb| thumb.id == primary_thumb_id).or_else(|| model.thumbs.first());
        let thumb_position = primary_thumb.map(|thumb| thumb.position).unwrap_or(0.0);
        let thumb_color = primary_thumb.and_then(|thumb| thumb.preview).unwrap_or(gpui::hsla(0.0, 0.0, 0.0, 0.0));
        let display_percentage = display_position(thumb_position, model.reversed);

        let center = dial_size * 0.5;
        let outer_radius = dial_size * 0.5;
        let track_radius = (outer_radius - arc_thickness * 0.5).max(0.0);
        let thumb_turn = position_to_turn(display_percentage, context.start_turns(), context.sweep_turns());
        let theta = turn_to_theta(thumb_turn);
        let thumb_x = center + track_radius * theta.cos();
        let thumb_y = center + track_radius * theta.sin();

        let (track_bounds, interaction) = handlers.into();

        let mut root = div()
            .id(model.id.clone())
            .relative()
            .size(px(dial_size))
            .child({
                let mut track = div().absolute().size_full().when(track_opacity < 1.0, |t| t.opacity(track_opacity));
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
            .when(model.enabled, |this| {
                this.child(styled_radial_thumb(
                    format!("{}-thumb", model.id),
                    (thumb_x, thumb_y),
                    thumb_size,
                    thumb_color,
                    &style,
                ))
            })
            .child(track_bounds_canvas(track_bounds));

        root = attach_radial_interaction(root, model, interaction, primary_thumb_id);
        root
    }
}

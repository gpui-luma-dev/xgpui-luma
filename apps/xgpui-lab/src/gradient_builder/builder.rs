//! The `GradientBuilder` view.
//!
//! # Where each tab lives
//!
//! | Tab | State | Editing | Rendering | P3 |
//! | --- | --- | --- | --- | --- |
//! | Gradients | `gradient_stops`, `stop_colors`, `gradient_type`, `preview_renderer` | `actions.rs`, `stops.rs` | `view.rs` → `paint/gradient.rs`, `linear_shader.rs` | `p3.rs` |
//! | Mesh | `points`, `point_ids`, `background`, `mesh_*` | `actions.rs` (drag, grid, palette), `mesh_stops.rs` | `view.rs` (`mesh_shader_surface`) → `mesh_shader.rs`, `paint/mesh.rs` | `mesh_p3.rs`, `raster_p3.rs` |
//! | Freeform | `points`, `point_ids`, `background`, `point_spreads`, `point_transforms`, `freeform_*` | `freeform/actions.rs`, `freeform/handles.rs`, `mesh_stops.rs` | `freeform/mod.rs` (`freeform_surface`) → `paint/freeform.rs`, `freeform/gpu_field.rs` | `raster_p3.rs` |
//!
//! Mesh and Freeform share `points` / `point_ids` / `background`: the active
//! tab's set is live and the other tab's is parked in `inactive_*`
//! (swapped in `actions.rs::handle_top_tabs_event`; `points_are_freeform`
//! records which set is live).
//!
//! Shared pieces: `mesh.rs` (tab enum, presets, cache keys), `workshop.rs`
//! (point editors and variations), `metrics.rs` (HUD timing), `view.rs` (render and
//! canvas surface selection). The CPU raster for Mesh/Freeform and Gradients
//! is cached by `actions.rs::ensure_preview_image_cache`.
//!
//! Colors are source `ColorValue`s here; every render path encodes through
//! `gradient_builder/encode.rs` for its output.

use crate::language::LabLabel as _;
use xgpui_luma::infra::attachments::TooltipEntityExt;
use xgpui_luma::controls::tooltip::Tooltip;
use std::collections::HashMap;
use xgpui_luma::color::ColorValue;
use std::sync::Arc;
use std::time::Instant;

use gpui::{AppContext, Bounds, Context, Entity, Pixels, RenderImage, Size, Subscription, px, size};
use xgpui_luma_color::color_slider::{ColorSliderBuilder, ColorSliderDomainRenderer, ColorSliderTrackContext};
use xgpui_luma::controls::button::{Button, ButtonEvent};
use xgpui_luma::controls::selector::{Selector, SelectorEvent};
use xgpui_luma::controls::slider::{SliderControl, SliderEvent, SliderThumbPolicy, ThumbId};
use xgpui_luma::controls::tabs::{Tabs, TabsEvent, TabsWidthMode};
use xgpui_luma::theme::ThemeMode;
use crate::color_stop::ColorStop;
use crate::color_stop_list::ColorStopList;
use crate::theme::{Look, TextSize};
use xgpui_luma_look_radix as radix;
use lucide_svg_static::Icon as LucideIcon;

mod actions;
mod linear_shader;
mod mesh_shader;
mod mesh_p3;
mod raster_p3;
pub(crate) use mesh_p3::MeshOutput;
mod p3;
mod metrics;
mod mesh;
mod view;
mod linear_page;
mod page_kit;
mod workshop;
mod mesh_page;
mod freeform_page;
mod freeform;
mod stops;
mod mesh_stops;

use super::paint::{GradientType, ControlPoint, PreviewRenderer};
use super::encode::{OutputSpace, encode, encode_points, encode_stops, srgb_source};
use mesh::{
    BuilderTab, MeshAspectRatioPreset, MeshColorTarget, MeshGridPreset, PreviewImageCacheKey, builder_tab_items,
    default_mesh_background, default_mesh_points, mesh_aspect_ratio_items, mesh_grid_items, renderer_items, type_items,
};

pub struct GradientBuilder {
    look: Arc<Look>,
    selected_tab: BuilderTab,
    gradient_stops: Entity<SliderControl>,
    stop_colors: HashMap<ThumbId, ColorValue>,
    selected_stop: Option<ThumbId>,
    domain_renderer: Arc<ColorSliderDomainRenderer>,
    track_context: ColorSliderTrackContext,
    mesh_reset_button: Entity<Button>,
    export_button: Entity<Button>,
    export_status: Option<String>,
    stop_list: Entity<ColorStopList>,
    mesh_point_list: Entity<ColorStopList>,
    freeform_point_list: Entity<ColorStopList>,
    point_extras: Entity<mesh_stops::PointEditorExtras>,
    rotation_slider: Entity<SliderControl>,
    saturation_slider: Entity<SliderControl>,
    vibrance_slider: Entity<SliderControl>,
    image_adjustments: super::paint::ImageAdjustments,
    spread_slider: Entity<SliderControl>,
    spread_percent: f32,
    point_spread_slider: Entity<SliderControl>,
    point_spreads: Vec<f32>,
    point_transforms: Vec<[f32; 2]>,
    active_field_drag: Option<usize>,
    softness_slider: Entity<SliderControl>,
    softness_percent: f32,
    blend_selector: Entity<Selector>,
    freeform_hsl: bool,
    type_selector: Entity<Selector>,
    renderer_selector: Entity<Selector>,
    freeform_renderer: freeform::gpu_field::Renderer,
    freeform_mixing: super::color_field::Mixing,
    freeform_renderer_selector: Entity<Selector>,
    freeform_mixing_selector: Entity<Selector>,
    field_background_weight: f32,
    field_background_slider: Entity<SliderControl>,
    freeform_gpu_cache: freeform::gpu_field::Cache,
    freeform_p3: bool,
    freeform_p3_switch: xgpui_luma::controls::switch::Switch,
    raster_p3_cache: raster_p3::Cache,
    mesh_p3: bool,
    mesh_p3_switch: xgpui_luma::controls::switch::Switch,
    mesh_shader_enabled: bool,
    mesh_renderer_selector: Entity<Selector>,
    mesh_shader_cache: mesh_shader::Cache,
    mesh_grid_selector: Entity<Selector>,
    mesh_aspect_ratio_selector: Entity<Selector>,
    rotation_deg: f32,
    preview_metrics: metrics::Metrics,
    angle_animation: bool,
    angle_speed: f32,
    angle_speed_slider: Entity<SliderControl>,
    angle_last_frame: Instant,
    angle_player: crate::lab_controls::playback::Player,
    gradient_type: GradientType,
    preview_renderer: PreviewRenderer,
    linear_shader_cache: linear_shader::Cache,
    preview_p3: bool,
    /// The window can present Display P3 (refreshed every render).
    wide_output_available: bool,
    p3_switch: xgpui_luma::controls::switch::Switch,
    p3_cache: p3::Cache,
    mesh_palette: usize,
    mesh_palette_animation: bool,
    mesh_palette_phase: f32,
    mesh_palette_speed: f32,
    mesh_palette_last_frame: Instant,
    palette_player: crate::lab_controls::playback::Player,
    mesh_palette_speed_slider: Entity<SliderControl>,
    mesh_metrics: metrics::Metrics,
    freeform_metrics: metrics::Metrics,
    mesh_grid_preset: MeshGridPreset,
    mesh_aspect_ratio_preset: MeshAspectRatioPreset,
    /// Live Mesh or Freeform points (see `points_are_freeform`); the other tab's are in `inactive_points`.
    points: Vec<ControlPoint>,
    inactive_points: Vec<ControlPoint>,
    point_ids: Vec<u64>,
    inactive_point_ids: Vec<u64>,
    next_point_id: u64,
    inactive_background: ColorValue,
    points_are_freeform: bool,
    random_seed: u64,
    freeform_buttons: Vec<Entity<Button>>,
    /// Mesh/Freeform canvas background (swapped with `inactive_background`).
    background: ColorValue,
    background_stop: Entity<ColorStop>,
    selected_point: Option<usize>,
    mesh_color_target: MeshColorTarget,
    active_mesh_drag: Option<usize>,
    mesh_controls_visible: bool,
    freeform_controls_visible: bool,
    visibility_button: xgpui_luma::controls::switch::Switch,
    copy_css_button: Entity<Button>,
    preview_size: Size<Pixels>,
    preview_image_cache: Option<(PreviewImageCacheKey, Arc<RenderImage>)>,
    active_preview_strategy: &'static str,
    last_render_ms: Option<f32>,
    mesh_preview_container_size: Size<Pixels>,
    mesh_preview_bounds: Option<Bounds<Pixels>>,
    render_task: Option<gpui::Task<()>>,
    linear: linear_page::LinearPage,
    mesh_page: mesh_page::MeshPage,
    freeform_page: freeform_page::FreeformPage,
    _subscriptions: Vec<Subscription>,
}

impl GradientBuilder {
    pub(crate) fn export_button(&self) -> Entity<Button> {
        self.export_button.clone()
    }

    fn preview_open(&self) -> bool {
        match self.selected_tab {
            BuilderTab::Gradients => self.linear.preview,
            _ => self.point_editor().preview,
        }
    }

    pub(crate) fn suspend(&mut self, cx: &mut Context<Self>) {
        self.linear.preview = false;
        self.angle_player.leave(cx);
        self.palette_player.leave(cx);
        self.freeform_page.playback.player.leave(cx);
        if self.selected_tab != BuilderTab::Gradients {
            self.point_editor_mut().preview = false;
            self.dismiss_point_popup(cx);
        }
        self.dismiss_linear_editor(cx);
        self.angle_animation = false;
        self.mesh_palette_animation = false;
        self.set_freeform_animation(false, cx);
        self.angle_last_frame = Instant::now();
        self.mesh_palette_last_frame = self.angle_last_frame;
        self.render_task = None;
    }

    pub(crate) fn activate_page(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.handle_top_tabs_event(&TabsEvent::Activate { item_id: page.into(), label: page.into() }, cx);
        cx.notify();
    }

    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let background = default_mesh_background();
        let bar = stops::StopBar::new(&linear_page::initial_stops(), &look, cx);
        let stop_list = Self::spawn_stop_list(look.clone(), cx);
        let background_stop = Self::spawn_background_stop(look.clone(), background, cx);
        let mesh_reset_button = crate::theme::icon_button("color-viz-mesh-reset", LucideIcon::RotateCcw)
            .look(look.as_ref())
            .content_only()
            .radius(radix::Radius::Medium)
            .spawn(cx)
            .tooltip(Tooltip::new(crate::language::ui("Reset canvas")), cx);

        let export_button = radix::Button::new("color-viz-export")
            .look(look.as_ref())
            .outline()
            .icon(LucideIcon::Download)
            .lab_label("Export PNG")
            .spawn(cx);
        let rotation_slider = radix::Slider::new("color-viz-gradient-rotation")
            .look(look.as_ref())
            .size(radix::SliderSize::One)
            .range(0.0..360.0)
            .step(1.0)
            .value(90.0)
            .spawn(cx);
        let saturation_slider = super::toolbar::saturation_slider("color-viz-image-saturation", &look).spawn(cx);
        let vibrance_slider = radix::Slider::new("color-viz-image-vibrance")
            .look(look.as_ref())
            .range(-100.0..100.0)
            .step(1.0)
            .value(0.0)
            .spawn(cx);
        let spread_slider = radix::Slider::new("color-viz-freeform-spread")
            .look(look.as_ref())
            .range(10.0..150.0)
            .step(1.0)
            .value(100.0)
            .spawn(cx);
        let point_spread_slider = radix::Slider::new("color-viz-point-spread")
            .look(look.as_ref())
            .range(10.0..200.0)
            .step(1.0)
            .value(100.0)
            .with_template_modifier(|root, _| {
                use gpui::prelude::*;
                root.debug_selector(|| "point-spread-control".into())
            })
            .spawn(cx);
        let softness_slider = radix::Slider::new("color-viz-falloff-softness")
            .look(look.as_ref())
            .range(25.0..200.0)
            .step(1.0)
            .value(100.0)
            .spawn(cx);
        let blend_selector = radix::Selector::new("color-viz-freeform-blend")
            .look(look.as_ref())
            .items(vec![
                xgpui_luma::controls::selector::SelectorItem::new("rgb").label(crate::language::ui("RGB")),
                xgpui_luma::controls::selector::SelectorItem::new("hsl").label(crate::language::ui("HSL")),
            ])
            .selected_id("rgb")
            .spawn(cx);
        let top_tabs = Tabs::new("color-viz-builder-tabs")
            .template(crate::studio_tabs::template(
                Arc::new(look.with_size(xgpui_luma_look_radix::RadixSize::One)),
                true,
            ))
            .items(builder_tab_items())
            .active("gradients")
            .width_mode(TabsWidthMode::Uniform)
            .spawn(cx);
        let type_selector = radix::Selector::new("color-viz-gradient-type")
            .look(look.as_ref())
            .items(type_items())
            .selected_id("linear")
            .spawn(cx);
        let renderer_selector = radix::Selector::new("color-viz-gradient-renderer")
            .look(look.as_ref())
            .items(renderer_items())
            .selected_id("quads")
            .spawn(cx);
        let palette_player = crate::lab_controls::playback::Player::new("mesh-animate", &look, cx, |this, cx| {
            this.toggle_mesh_animation(cx);
            cx.notify();
        });
        let mesh_palette_speed_slider =
            radix::Slider::new("mesh-palette-speed").look(&look).range(0.1..2.0).step(0.1).value(0.5).spawn(cx);
        let mesh_renderer_selector = radix::Selector::new("mesh-preview-renderer")
            .look(look.as_ref())
            .items(vec![
                xgpui_luma::controls::selector::SelectorItem::new("cpu").label(crate::language::ui("CPU")),
                xgpui_luma::controls::selector::SelectorItem::new("shader").label(crate::language::ui("Shader paint")),
            ])
            .selected_id("cpu")
            .spawn(cx);
        let mesh_grid_selector = radix::Selector::new("color-viz-mesh-grid")
            .look(look.as_ref())
            .items(mesh_grid_items())
            .selected_id("3x4")
            .spawn(cx);
        let mesh_aspect_ratio_selector = radix::Selector::new("color-viz-mesh-aspect")
            .look(look.as_ref())
            .items(mesh_aspect_ratio_items())
            .selected_id("fill")
            .spawn(cx);
        let mesh_grid_preset = MeshGridPreset::SampleThreeByFour;
        let mesh_aspect_ratio_preset = MeshAspectRatioPreset::Fill;

        let visibility_button = radix::Switch::new("color-viz-point-visibility")
            .look(&look)
            .lab_label("Show points")
            .size(radix::SwitchSize::One)
            .checked(true)
            .spawn(cx)
            .tooltip(Tooltip::new(crate::language::ui("Hide/show points (right-click canvas)")), cx);
        let angle_speed_slider = radix::Slider::new("gradient-angle-speed")
            .look(&look)
            .range(1.0..180.0)
            .step(1.0)
            .value(30.0)
            .spawn(cx);
        let angle_player = crate::lab_controls::playback::Player::new("linear-animate", &look, cx, |this, cx| {
            this.angle_animation = !this.angle_animation;
            this.angle_last_frame = Instant::now();
            cx.notify();
        });
        let mut renderers = freeform::gpu_field::renderer_items();
        renderers.push(
            xgpui_luma::controls::selector::SelectorItem::new("brush")
                .label(crate::language::ui(freeform_page::FreeformEngine::ShaderBrush.label())),
        );
        let freeform_renderer_selector =
            radix::Selector::new("freeform-renderer").look(&look).items(renderers).selected_id("cpu").spawn(cx);
        let freeform_mixing_selector = radix::Selector::new("freeform-mixing")
            .look(&look)
            .items(vec![
                xgpui_luma::controls::selector::SelectorItem::new("ordered").label(crate::language::ui("Ordered")),
                xgpui_luma::controls::selector::SelectorItem::new("normalized")
                    .label(crate::language::ui("Normalized")),
            ])
            .selected_id("ordered")
            .spawn(cx);
        let field_background_slider = radix::Slider::new("field-background-weight")
            .look(&look)
            .range(0.0..2.0)
            .step(0.05)
            .value(0.25)
            .spawn(cx);
        let freeform_p3_switch = radix::Switch::new("freeform-display-p3")
            .look(&look)
            .lab_label("Wide gamut")
            .checked(false)
            .on_value_changed(cx, |this: &mut Self, on, cx| {
                this.freeform_p3 = on;
                let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                cx.notify();
            })
            .spawn(cx);
        let mesh_p3_switch = radix::Switch::new("mesh-display-p3")
            .look(&look)
            .lab_label("Wide gamut")
            .checked(false)
            .enabled(MeshOutput::SUPPORTED)
            .on_value_changed(cx, Self::set_mesh_p3)
            .spawn(cx);
        let p3_switch = radix::Switch::new("gradient-preview-color-space")
            .look(&look)
            .lab_label("Wide gamut")
            .checked(false)
            .on_value_changed(cx, |this: &mut Self, on, cx| {
                this.preview_p3 = on;
                cx.notify();
            })
            .spawn(cx);
        let copy_css_button = crate::theme::icon_button("color-viz-copy-css", LucideIcon::Copy)
            .look(&look)
            .content_only()
            .spawn(cx)
            .tooltip(Tooltip::new(crate::language::ui("Copy gradient CSS")), cx);
        let [mesh_point_list, freeform_point_list] = Self::spawn_point_lists(look.clone(), cx);
        let point_extras = Self::spawn_point_extras(look.clone(), point_spread_slider.clone(), cx);
        let linear = linear_page::LinearPage::new(&look, cx);
        let mesh_page = mesh_page::MeshPage::new(&look, cx);
        let freeform_page = freeform_page::FreeformPage::new(&look, cx);
        let mut builder = Self {
            look: look.clone(),
            selected_tab: BuilderTab::Gradients,
            gradient_stops: bar.slider,
            stop_colors: bar.colors,
            selected_stop: None,
            domain_renderer: bar.domain,
            track_context: bar.track,
            mesh_reset_button: mesh_reset_button.clone(),
            export_button: export_button.clone(),
            export_status: None,
            stop_list,
            mesh_point_list,
            freeform_point_list,
            point_extras,
            rotation_slider: rotation_slider.clone(),
            saturation_slider: saturation_slider.clone(),
            vibrance_slider: vibrance_slider.clone(),
            image_adjustments: super::paint::ImageAdjustments::default(),
            spread_slider: spread_slider.clone(),
            spread_percent: 100.0,
            point_spread_slider: point_spread_slider.clone(),
            point_spreads: vec![100.0; freeform::default_points().len()],
            point_transforms: vec![[0., 1.]; freeform::default_points().len()],
            active_field_drag: None,
            softness_slider: softness_slider.clone(),
            softness_percent: 100.0,
            blend_selector: blend_selector.clone(),
            freeform_hsl: false,
            type_selector: type_selector.clone(),
            renderer_selector: renderer_selector.clone(),
            freeform_renderer: freeform::gpu_field::Renderer::Cpu,
            freeform_mixing: super::color_field::Mixing::Ordered,
            freeform_renderer_selector: freeform_renderer_selector.clone(),
            freeform_mixing_selector: freeform_mixing_selector.clone(),
            field_background_weight: 0.25,
            field_background_slider: field_background_slider.clone(),
            freeform_gpu_cache: freeform::gpu_field::Cache::default(),
            freeform_p3: false,
            freeform_p3_switch,
            raster_p3_cache: raster_p3::Cache::default(),
            mesh_p3: false,
            mesh_p3_switch,
            mesh_shader_enabled: false,
            mesh_renderer_selector: mesh_renderer_selector.clone(),
            mesh_shader_cache: mesh_shader::Cache::default(),
            mesh_grid_selector: mesh_grid_selector.clone(),
            mesh_aspect_ratio_selector: mesh_aspect_ratio_selector.clone(),
            rotation_deg: 90.0,
            preview_metrics: metrics::Metrics::default(),
            angle_animation: false,
            angle_speed: 30.0,
            angle_speed_slider: angle_speed_slider.clone(),
            angle_last_frame: Instant::now(),
            angle_player,
            gradient_type: GradientType::Linear,
            preview_renderer: PreviewRenderer::Quads,
            linear_shader_cache: linear_shader::Cache::default(),
            preview_p3: false,
            wide_output_available: false,
            p3_switch,
            p3_cache: p3::Cache::default(),
            mesh_palette: mesh::default_mesh_palette(mesh_grid_preset),
            mesh_palette_animation: false,
            mesh_palette_phase: 0.,
            mesh_palette_speed: 0.5,
            mesh_palette_last_frame: Instant::now(),
            palette_player,
            mesh_palette_speed_slider: mesh_palette_speed_slider.clone(),
            mesh_metrics: metrics::Metrics::default(),
            freeform_metrics: metrics::Metrics::default(),
            mesh_grid_preset,
            mesh_aspect_ratio_preset,
            points: default_mesh_points(mesh_grid_preset),
            inactive_points: freeform::default_points(),
            point_ids: (0..default_mesh_points(mesh_grid_preset).len() as u64).collect(),
            inactive_point_ids: (default_mesh_points(mesh_grid_preset).len() as u64
                ..(default_mesh_points(mesh_grid_preset).len() + freeform::default_points().len()) as u64)
                .collect(),
            next_point_id: (default_mesh_points(mesh_grid_preset).len() + freeform::default_points().len()) as u64,
            inactive_background: background,
            points_are_freeform: false,
            random_seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64
                | 1,
            freeform_buttons: Vec::new(),
            background,
            background_stop,
            selected_point: None,
            mesh_color_target: MeshColorTarget::Background,
            active_mesh_drag: None,
            mesh_controls_visible: true,
            freeform_controls_visible: true,
            visibility_button: visibility_button.clone(),
            copy_css_button: copy_css_button.clone(),
            preview_size: size(px(0.0), px(0.0)),
            preview_image_cache: None,
            active_preview_strategy: "quads",
            last_render_ms: None,
            mesh_preview_container_size: size(px(0.0), px(0.0)),
            mesh_preview_bounds: None,
            render_task: None,
            linear,
            mesh_page,
            freeform_page,
            _subscriptions: Vec::new(),
        };

        builder._subscriptions.push(cx.subscribe(
            &visibility_button,
            |this, _, event: &xgpui_luma::controls::switch::SwitchEvent, cx| {
                if let xgpui_luma::controls::switch::SwitchEvent::ValueChanged { on } = event
                    && *on != this.points_visible()
                {
                    this.toggle_mesh_controls(cx);
                }
            },
        ));
        builder._subscriptions.push(cx.subscribe(&copy_css_button, |this, _, event: &ButtonEvent, cx| {
            if event.is_activate() {
                this.copy_gradient_css(cx);
            }
        }));
        builder.wire_subscriptions(
            cx,
            top_tabs,
            mesh_reset_button,
            rotation_slider,
            type_selector,
            renderer_selector,
            mesh_grid_selector,
            mesh_aspect_ratio_selector,
        );
        builder._subscriptions.push(cx.subscribe(&spread_slider, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                this.spread_percent = *value;
                this.preview_image_cache = None;
                let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                cx.notify();
            }
        }));
        builder._subscriptions.push(cx.subscribe(&blend_selector, |this, _, event: &SelectorEvent, cx| {
            if let SelectorEvent::SelectionChanged { item_id, .. } = event {
                this.freeform_hsl = item_id.as_ref() == "hsl";
                this.preview_image_cache = None;
                let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                cx.notify();
            }
        }));
        builder._subscriptions.push(cx.subscribe(&point_spread_slider, |this, _, event: &SliderEvent, cx| {
            if this.selected_tab != BuilderTab::Freeform {
                return;
            }
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                if let Some(spread) = this.selected_point.and_then(|index| this.point_spreads.get_mut(index)) {
                    *spread = *value;
                }
                this.preview_image_cache = None;
                let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                cx.notify();
            }
        }));
        builder._subscriptions.push(cx.subscribe(&softness_slider, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                this.softness_percent = *value;
                this.preview_image_cache = None;
                let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                cx.notify();
            }
        }));
        for (slider, saturation) in [(saturation_slider, true), (vibrance_slider, false)] {
            builder._subscriptions.push(cx.subscribe(&slider, move |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                    if saturation {
                        this.image_adjustments.saturation = *value;
                    } else {
                        this.image_adjustments.vibrance = *value;
                    }
                    this.preview_image_cache = None;
                    this.render_task = None;
                    let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                    cx.notify();
                }
            }));
        }
        builder._subscriptions.push(cx.subscribe(&export_button, |this, _, event: &ButtonEvent, cx| {
            if matches!(event, ButtonEvent::Activate) {
                this.export_png(cx);
            }
        }));
        builder._subscriptions.push(cx.subscribe(&angle_speed_slider, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                this.angle_speed = *value;
                cx.notify();
            }
        }));
        builder
            ._subscriptions
            .push(cx.subscribe(&mesh_renderer_selector, |this, _, event: &SelectorEvent, cx| {
                if let SelectorEvent::SelectionChanged { item_id, .. } = event {
                    this.mesh_shader_enabled = item_id.as_ref() == "shader";
                    this.render_task = None;
                    let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                    cx.notify();
                }
            }));
        builder
            ._subscriptions
            .push(cx.subscribe(&mesh_palette_speed_slider, |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                    this.mesh_palette_speed = *value;
                    cx.notify();
                }
            }));
        builder
            ._subscriptions
            .push(cx.subscribe(&freeform_renderer_selector, |this, _, event: &SelectorEvent, cx| {
                if let SelectorEvent::SelectionChanged { item_id, .. } = event {
                    if let Some(engine) = freeform_page::FreeformEngine::from_id(item_id.as_ref()) {
                        this.set_freeform_engine(engine, cx);
                    }
                }
            }));
        builder
            ._subscriptions
            .push(cx.subscribe(&freeform_mixing_selector, |this, _, event: &SelectorEvent, cx| {
                if let SelectorEvent::SelectionChanged { item_id, .. } = event {
                    this.freeform_mixing = if item_id.as_ref() == "normalized" {
                        super::color_field::Mixing::Normalized
                    } else {
                        super::color_field::Mixing::Ordered
                    };
                    this.preview_image_cache = None;
                    let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                    cx.notify();
                }
            }));
        builder
            ._subscriptions
            .push(cx.subscribe(&field_background_slider, |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                    this.field_background_weight = *value;
                    this.preview_image_cache = None;
                    let _ = this.ensure_preview_image_cache(this.preview_size, cx);
                    cx.notify();
                }
            }));
        builder.init_freeform_buttons(cx);
        // Display P3 for the starting Freeform renderer; changing renderer updates it.
        let wide = freeform_page::FreeformEngine::Cpu.wide_supported();
        builder.freeform_p3_switch.update(cx, |switch, cx| switch.set_enabled(wide, cx));
        builder.wire_stop_list(cx);
        builder.wire_mesh_background_stop(cx);
        builder.wire_point_lists(cx);
        builder.rebuild_stops(cx);
        builder
    }

    #[allow(clippy::too_many_arguments)]
    fn wire_subscriptions(
        &mut self,
        cx: &mut Context<Self>,
        top_tabs: Entity<Tabs>,
        mesh_reset_button: Entity<Button>,
        rotation_slider: Entity<SliderControl>,
        type_selector: Entity<Selector>,
        renderer_selector: Entity<Selector>,
        mesh_grid_selector: Entity<Selector>,
        mesh_aspect_ratio_selector: Entity<Selector>,
    ) {
        self._subscriptions.push(cx.subscribe(&top_tabs, |this, _, event: &TabsEvent, cx| {
            this.handle_top_tabs_event(event, cx);
        }));
        self._subscriptions.push(cx.subscribe(&mesh_reset_button, |this, _, event: &ButtonEvent, cx| {
            if matches!(event, ButtonEvent::Activate) {
                if this.selected_tab == BuilderTab::Mesh {
                    this.reset_mesh_workshop(cx);
                } else {
                    this.reset_freeform_workshop(cx);
                }
            }
        }));
        self._subscriptions.push(cx.subscribe(&rotation_slider, |this, _, event, cx| {
            this.handle_rotation_event(event, cx);
        }));
        self._subscriptions.push(cx.subscribe(&type_selector, |this, _, event, cx| {
            this.handle_type_event(event, cx);
        }));
        self._subscriptions.push(cx.subscribe(&renderer_selector, |this, _, event, cx| {
            this.handle_renderer_event(event, cx);
        }));
        self._subscriptions.push(cx.subscribe(&mesh_grid_selector, |this, _, event, cx| {
            this.handle_mesh_grid_event(event, cx);
        }));
        self._subscriptions.push(cx.subscribe(&mesh_aspect_ratio_selector, |this, _, event, cx| {
            this.handle_mesh_aspect_ratio_event(event, cx);
        }));
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use gpui::App;

    #[test]
    fn redesigned_inspector_retains_freeform_edits_across_modes() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let look = crate::theme::default_look();
        look.set_mode(ThemeMode::Dark);
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(look.clone(), cx));
        cx.run_until_parked();
        for id in ["freeform", "mesh", "gradients", "freeform"] {
            view.update(cx, |view, cx| view.activate_page(id, cx));
            cx.run_until_parked();
            if id == "freeform" {
                view.update(cx, |view, cx| {
                    assert_eq!(view.points.len(), 4);
                    if view.point_spreads[0] == 100.0 {
                        view.point_spreads[0] = 65.0;
                        view.points[0].u = 0.25;
                        view.preview_image_cache = None;
                        cx.notify();
                    } else {
                        assert_eq!(view.point_spreads[0], 65.0);
                        assert_eq!(view.points[0].u, 0.25);
                    }
                });
                cx.run_until_parked();
            }
        }
        view.update(cx, |view, cx| {
            view.dismiss_point_popup(cx);
            assert_eq!(view.selected_point, None);
            for index in [1, 0, 3, 2] {
                view.begin_mesh_drag(index, cx);
                assert_eq!(view.selected_point, Some(index));
                assert_eq!(view.mesh_color_target, MeshColorTarget::Point(index));
                view.finish_mesh_drag(cx);
                assert_eq!(view.selected_point, Some(index));
            }
            view.dismiss_point_popup(cx);
            assert_eq!(view.selected_point, None);
        });
        cx.run_until_parked();
    }
    #[test]
    fn full_aspect_and_visibility_follow_each_mode_and_both_inputs() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        cx.run_until_parked();
        let mut freeform_visible = true;
        for id in ["gradients", "mesh", "freeform", "mesh", "freeform"] {
            view.update(cx, |view, cx| view.activate_page(id, cx));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let builder = view.read(cx);
                assert_eq!(builder.mesh_aspect_ratio_preset, MeshAspectRatioPreset::Fill);
                assert_eq!(
                    builder.mesh_aspect_ratio_selector.read(cx).selected_id().map(|id| id.as_ref()),
                    Some("fill")
                );
                assert!(builder.preview_size.width > px(0.0));
                assert!(builder.preview_size.height > px(0.0));
                if id != "gradients" {
                    assert_eq!(*builder.visibility_button.read(cx).data(), builder.points_visible());
                }
            });
            if id == "mesh" {
                let bounds = cx.debug_bounds("point-visibility").expect("visible toggle");
                cx.simulate_click(bounds.center(), Default::default());
                cx.run_until_parked();
                cx.update(|_, cx| {
                    let builder = view.read(cx);
                    assert!(!builder.mesh_controls_visible);
                    assert_eq!(builder.freeform_controls_visible, freeform_visible);
                    assert!(!*builder.visibility_button.read(cx).data());
                });
                let point = cx.update(|_, cx| view.read(cx).mesh_preview_bounds.expect("preview bounds").center());
                cx.simulate_mouse_down(point, gpui::MouseButton::Right, Default::default());
                cx.simulate_mouse_up(point, gpui::MouseButton::Right, Default::default());
                cx.run_until_parked();
                cx.update(|_, cx| assert!(view.read(cx).mesh_controls_visible));
            } else if id == "freeform" {
                cx.update(|_, cx| assert_eq!(view.read(cx).freeform_controls_visible, freeform_visible));
                freeform_visible = !freeform_visible;
                let point = cx.update(|_, cx| view.read(cx).mesh_preview_bounds.expect("preview bounds").center());
                cx.simulate_mouse_down(point, gpui::MouseButton::Right, Default::default());
                cx.simulate_mouse_up(point, gpui::MouseButton::Right, Default::default());
                cx.run_until_parked();
                cx.update(|_, cx| {
                    let builder = view.read(cx);
                    assert!(builder.mesh_controls_visible);
                    assert_eq!(builder.freeform_controls_visible, freeform_visible);
                    assert_eq!(*builder.visibility_button.read(cx).data(), builder.freeform_controls_visible);
                });
            }
        }
    }

    #[test]
    fn row_actions_and_spread_target_the_corresponding_point_after_deletion() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(
                &TabsEvent::Activate { item_id: "freeform".into(), label: "Freeform".into() },
                cx,
            );
            builder.point_spreads = vec![50.0, 70.0, 90.0, 110.0];
            builder.point_transforms = vec![[0., 1.], [30., 2.], [60., 3.], [90., 4.]];
            builder.selected_point = Some(0);
            builder.random_seed = 1;
            builder.sync_point_spread(cx);
        });
        cx.run_until_parked();
        let retained_key = cx.update(|_, cx| view.read(cx).point_ids[2]);
        let (randomize, before) = cx.update(|_, cx| {
            let builder = view.read(cx);
            (builder.point_extras.read(cx).randomize_button.clone(), builder.points.clone())
        });
        // The panel's randomize button recolors the selected point only.
        view.update(cx, |builder, cx| {
            builder.selected_point = Some(2);
            builder.sync_point_spread(cx);
        });
        randomize.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let builder = view.read(cx);
            assert_eq!(builder.selected_point, Some(2));
            assert_ne!(builder.points[2].color, before[2].color);
            for index in [0, 1, 3] {
                assert_eq!(builder.points[index].color, before[index].color);
            }
            assert_eq!(builder.point_spread_slider.read(cx).value(), 90.0);
        });
        // Removing a row deletes that point and keeps per-point settings aligned.
        view.update(cx, |builder, cx| {
            let key = builder.point_ids[1];
            builder.handle_point_list_event(&crate::color_stop_list::ColorStopListEvent::Removed(key), cx);
            builder.sync_point_list(cx);
        });
        cx.run_until_parked();
        let slider = cx.update(|_, cx| {
            let builder = view.read(cx);
            assert_eq!(builder.points.len(), 3);
            assert_eq!(builder.point_ids[1], retained_key);
            assert_eq!(builder.freeform_point_list.read(cx).selected(), Some(retained_key));
            assert_eq!(builder.points[1].u, before[2].u);
            assert_eq!(builder.point_spreads, vec![50.0, 90.0, 110.0]);
            assert_eq!(builder.point_transforms, vec![[0., 1.], [60., 3.], [90., 4.]]);
            builder.point_spread_slider.clone()
        });
        slider.update(cx, |slider, cx| {
            let thumb_id = slider.thumbs()[0].id;
            cx.emit(SliderEvent::ValueChanged { thumb_id, value: 125.0 });
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(view.read(cx).point_spreads, vec![50.0, 125.0, 110.0]));
        view.update(cx, |builder, cx| {
            builder.dismiss_point_popup(cx);
            assert_eq!(builder.selected_point, None);
        });
    }

    #[test]
    fn p3_colors_stay_unclipped_from_controls_to_shader_inputs() {
        use crate::color_stop_list::ColorStopListEvent;
        use super::super::encode::{OutputSpace, encode_points, encode_rgba};
        use xgpui_color::RgbSpace;
        use xgpui_luma::color::ColorValue;

        let p3_red = ColorValue::display_p3(1.0, 0.0, 0.0, 1.0);
        assert!(!p3_red.is_in_gamut(RgbSpace::Srgb).unwrap());
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        cx.run_until_parked();

        // Gradients: list → host → gradient bar → P3 shader input.
        view.update(cx, |builder, cx| {
            let key = list_rows(builder, cx)[1].0;
            builder.handle_stop_list_event(&ColorStopListEvent::ColorChanged { key, color: p3_red }, cx);
            assert!(builder.stop_colors.values().any(|color| *color == p3_red));
            assert!(builder.stop_list.read(cx).stops().iter().any(|stop| stop.color == p3_red));
            assert!(builder.slider_gradient_stops(cx).iter().any(|stop| stop.color == p3_red));
            let stops = builder.preview_stops(cx);
            let (_, stop) = stops.iter().find(|(_, color)| *color == p3_red).copied().expect("stop");
            assert_eq!(encode_rgba(stop, OutputSpace::DisplayP3), [1.0, 0.0, 0.0, 1.0]);
            // sRGB outputs see the gamut-mapped fallback instead.
            assert!(encode_rgba(stop, OutputSpace::Srgb)[1] > 0.0);
        });

        // Mesh: point list → host point → mesh shader grid.
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(&TabsEvent::Activate { item_id: "mesh".into(), label: "mesh".into() }, cx);
            let key = builder.point_ids[0];
            builder.handle_point_list_event(&ColorStopListEvent::ColorChanged { key, color: p3_red }, cx);
            assert_eq!(builder.points[0].color, p3_red);
            let grid =
                super::super::paint::shader_mesh_grid(&encode_points(&builder.points, OutputSpace::DisplayP3)).unwrap();
            let corner = grid.points().iter().find(|p| p.position == [builder.points[0].u, builder.points[0].v]);
            let [r, g, b] = corner.expect("grid point").color;
            assert!((r - 1.0).abs() < 1e-4 && g.abs() < 1e-4 && b.abs() < 1e-4, "{r} {g} {b}");

            // A flat mesh makes the CPU raster's BGRA bytes independent of interpolation.
            if MeshOutput::SUPPORTED {
                for point in &mut builder.points {
                    point.color = p3_red;
                }
                builder.mesh_controls_visible = false;
                builder.mesh_p3 = true;
                for wide in [false, true, false] {
                    builder.wide_output_available = wide;
                    assert!(builder.ensure_preview_image_cache(size(px(40.), px(40.)), cx));
                    let image = builder.cached_preview_image().unwrap();
                    let bytes = image.as_bytes(0).unwrap();
                    let width = image.size(0).width.0 as usize;
                    let height = image.size(0).height.0 as usize;
                    let offset = 4 * ((height / 2) * width + width / 2);
                    assert_eq!(bytes[offset..offset + 4] == [0, 0, 255, 255], wide);
                }
            }
        });

        // Freeform: point list → host point → P3 color field.
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(
                &TabsEvent::Activate { item_id: "freeform".into(), label: "freeform".into() },
                cx,
            );
            let key = builder.point_ids[0];
            builder.handle_point_list_event(&ColorStopListEvent::ColorChanged { key, color: p3_red }, cx);
            assert_eq!(builder.points[0].color, p3_red);
            let field = super::super::paint::build_color_field(
                &encode_points(&builder.points, OutputSpace::DisplayP3),
                super::super::encode::encode(builder.background, OutputSpace::DisplayP3),
                builder.spread_percent,
                builder.freeform_hsl,
                &super::super::paint::FieldShape {
                    mixing: builder.freeform_mixing,
                    background_weight: builder.field_background_weight,
                    point_transforms: &builder.point_transforms,
                    point_spreads: &builder.point_spreads,
                    softness_percent: builder.softness_percent,
                },
            );
            let [r, g, b, a] = field.points[0].color;
            assert!((r - 1.0).abs() < 1e-4 && g.abs() < 1e-4 && b.abs() < 1e-4 && a == 1.0, "{:?}", field.points[0]);
            // Without a P3 window the CPU raster stays sRGB.
            builder.freeform_p3 = true;
            builder.wide_output_available = false;
            assert_eq!(builder.raster_output(), OutputSpace::Srgb);
            builder.wide_output_available = true;
            assert_eq!(builder.raster_output(), OutputSpace::wide(MeshOutput::SUPPORTED));
            // Status bar reports the presented color space and renderer note.
            builder.wide_output_available = false;
            assert_eq!(builder.output_status(), "sRGB (wide gamut unavailable)");
            assert_eq!(builder.renderer_note(), None);
            builder.freeform_p3 = false;
            assert_eq!(builder.output_status(), "sRGB");
            if MeshOutput::SUPPORTED {
                builder.freeform_p3 = true;
                builder.wide_output_available = true;
                assert_eq!(builder.output_status(), "Display P3");
                assert!(builder.renderer_note().is_some_and(|note| note.starts_with("P3 ")));
            }
        });
    }

    fn list_rows(builder: &GradientBuilder, cx: &App) -> Vec<(u64, f32)> {
        builder
            .stop_list
            .read(cx)
            .stops()
            .iter()
            .map(|stop| (stop.key, stop.position.unwrap_or(-1.0)))
            .collect()
    }

    fn bar_rows(builder: &GradientBuilder, cx: &App) -> Vec<(u64, f32)> {
        let mut rows: Vec<(u64, f32)> = builder
            .gradient_stops
            .read(cx)
            .thumbs()
            .iter()
            .map(|thumb| (thumb.id.as_u64(), thumb.position))
            .collect();
        rows.sort_by(|a, b| a.1.total_cmp(&b.1));
        rows
    }

    #[test]
    fn stop_list_mirrors_the_gradient_bar() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let builder = view.read(cx);
            assert_eq!(list_rows(builder, cx), bar_rows(builder, cx));
            assert_eq!(list_rows(builder, cx).len(), 3);
        });
        // Bar edits (insert, select) reach the list under the thumb's key.
        view.update(cx, |builder, cx| {
            builder.gradient_stops.update(cx, |slider, cx| {
                slider.insert_thumb_at(0.25, cx);
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let builder = view.read(cx);
            assert_eq!(list_rows(builder, cx), bar_rows(builder, cx));
            let selected = builder.selected_stop.map(ThumbId::as_u64);
            assert!(selected.is_some());
            assert_eq!(builder.stop_list.read(cx).selected(), selected);
        });
    }

    #[test]
    fn grabbing_a_knob_opens_its_picker_and_clicking_away_releases_it() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        cx.run_until_parked();
        let open_row = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let list = view.read(cx).stop_list.read(cx);
                list.stops().iter().map(|stop| stop.key).find(|key| list.row_expanded(*key, cx))
            })
        };
        cx.update(|window, _| window.activate_window());
        let thumb = view.update(cx, |builder, cx| builder.ordered_stop_rows(cx)[1].0);
        view.update(cx, |builder, cx| builder.handle_stops_event(&SliderEvent::DragStarted { thumb_id: thumb }, cx));
        cx.run_until_parked();
        assert_eq!(open_row(cx), Some(thumb.as_u64()));
        cx.update(|_, cx| assert_eq!(view.read(cx).selected_stop, Some(thumb)));

        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let picker = cx.debug_bounds("linear-stop-picker").expect("picker above slider");
        let bar = cx.debug_bounds("gradient-stop-bar").unwrap();
        assert!(picker.bottom() <= bar.top());
        let canvas = cx.debug_bounds("gradient-preview").expect("preview");
        cx.simulate_click(canvas.origin + gpui::point(px(6.), px(6.)), Default::default());
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(cx.debug_bounds("linear-stop-picker").is_none());
        assert_eq!(open_row(cx), None);
        cx.update(|_, cx| {
            let builder = view.read(cx);
            assert_eq!(builder.selected_stop, None);
            assert_eq!(builder.stop_list.read(cx).selected(), None);
        });
    }

    #[test]
    fn mesh_background_is_a_color_stop_that_follows_tab_swaps() {
        use crate::color_stop::ColorStopEvent;
        use xgpui_color::GamutMapping;
        use xgpui_luma::color::{ColorValue, gpui_bridge};

        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(&TabsEvent::Activate { item_id: "mesh".into(), label: "mesh".into() }, cx)
        });
        cx.run_until_parked();
        let stop = cx.update(|_, cx| view.read(cx).background_stop.clone());
        let red = ColorValue::srgb(1.0, 0.0, 0.0, 1.0);
        stop.update(cx, |_, cx| cx.emit(ColorStopEvent::ColorChanged(red)));
        cx.run_until_parked();
        let mesh_red = cx.update(|_, cx| view.read(cx).background);
        assert_eq!(mesh_red, red, "stored exactly, not as a mapped preview");

        // Freeform keeps its own background; the control follows the swap both ways.
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(
                &TabsEvent::Activate { item_id: "freeform".into(), label: "freeform".into() },
                cx,
            )
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let builder = view.read(cx);
            assert_eq!(stop.read(cx).color(), builder.background);
            let shown = gpui_bridge::to_hsla(stop.read(cx).color(), GamutMapping::CssLocalMinde).unwrap();
            assert!(shown.s < 0.9);
        });
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(&TabsEvent::Activate { item_id: "mesh".into(), label: "mesh".into() }, cx)
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let shown = gpui_bridge::to_hsla(stop.read(cx).color(), GamutMapping::CssLocalMinde).unwrap();
            assert!(shown.s > 0.95, "mesh red is back: {shown:?}");
        });
    }

    #[test]
    fn stop_list_edits_flow_back_to_the_gradient_bar() {
        use crate::color_stop_list::{ColorStopListEvent, StopData};
        use xgpui_luma::color::ColorValue;

        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        cx.run_until_parked();
        view.update(cx, |builder, cx| {
            let keys: Vec<u64> = list_rows(builder, cx).iter().map(|row| row.0).collect();
            let thumb = |builder: &GradientBuilder, cx: &App, key: u64| {
                builder.gradient_stops.read(cx).thumbs().iter().map(|thumb| thumb.id).find(|id| id.as_u64() == key)
            };

            // Color edits land in the bar's colors.
            let red = ColorValue::srgb(1.0, 0.0, 0.0, 1.0);
            builder.handle_stop_list_event(&ColorStopListEvent::ColorChanged { key: keys[1], color: red }, cx);
            let id = thumb(builder, cx, keys[1]).expect("thumb");
            assert_eq!(builder.stop_colors[&id], red);

            // Distribute: the list's positions become the bar's, slot by slot.
            builder.stop_list.update(cx, |list, cx| {
                let stops: Vec<StopData> = list
                    .stops()
                    .iter()
                    .enumerate()
                    .map(|(index, stop)| StopData { position: Some(index as f32 * 0.5), ..*stop })
                    .collect();
                list.set_keyed_stops(stops, cx);
            });
            builder.handle_stop_list_event(&ColorStopListEvent::Distributed, cx);
            let positions: Vec<f32> = bar_rows(builder, cx).iter().map(|row| row.1).collect();
            assert_eq!(positions, vec![0.0, 0.5, 1.0]);

            // Added: the list's provisional stop becomes a real thumb and is selected.
            builder.stop_list.update(cx, |list, cx| {
                let mut stops = list.stops().to_vec();
                stops.push(StopData { key: 9_999_999, color: red, position: Some(0.75) });
                list.set_keyed_stops(stops, cx);
            });
            builder.handle_stop_list_event(&ColorStopListEvent::Added(9_999_999), cx);
            assert_eq!(bar_rows(builder, cx).len(), 4);
            assert_eq!(list_rows(builder, cx), bar_rows(builder, cx));
            let selected = builder.selected_stop.expect("new stop selected");
            assert!((builder.gradient_stops.read(cx).thumb_value(selected).unwrap_or(-1.0) - 0.75).abs() < 1e-4);

            // Removed deletes the thumb.
            builder.handle_stop_list_event(&ColorStopListEvent::Removed(keys[0]), cx);
            assert_eq!(bar_rows(builder, cx).len(), 3);
            assert!(thumb(builder, cx, keys[0]).is_none());
            assert_eq!(list_rows(builder, cx), bar_rows(builder, cx));
        });
    }

    #[test]
    fn css_copy_uses_the_displayed_gradient_after_edits() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        view.update(cx, |builder, cx| {
            builder.rotation_deg = 137.0;
            builder.gradient_stops.update(cx, |slider, cx| {
                slider.insert_thumb_at(0.25, cx);
            });
        });
        cx.run_until_parked();
        let (button, expected) =
            view.update(cx, |builder, cx| (builder.copy_css_button.clone(), builder.gradient_spec(cx)));
        button.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some(expected)));
    }
    #[test]
    fn color_lists_start_unselected_and_mode_changes_do_not_select_items() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let builder = view.read(cx);
            assert_eq!(builder.selected_stop, None);
            assert_eq!(builder.selected_point, None);
            assert_eq!(builder.stop_list.read(cx).selected(), None);
        });
        for id in ["mesh", "freeform", "mesh", "freeform"] {
            view.update(cx, |builder, cx| {
                builder.handle_top_tabs_event(&TabsEvent::Activate { item_id: id.into(), label: id.into() }, cx)
            });
            cx.run_until_parked();
            view.update(cx, |builder, cx| {
                assert_eq!(builder.selected_point, None);
                builder.sync_point_list(cx);
                assert_eq!(builder.active_point_list().read(cx).selected(), None);
                builder.begin_mesh_drag(0, cx);
                assert_eq!(builder.selected_point, Some(0));
                builder.finish_mesh_drag(cx);
                builder.reset_mesh_state(cx);
            });
            cx.run_until_parked();
            view.update(cx, |builder, cx| {
                assert_eq!(builder.selected_point, None);
                builder.sync_point_list(cx);
                assert_eq!(builder.active_point_list().read(cx).selected(), None);
            });
        }
    }

    #[test]
    fn freeform_click_opens_the_point_picker_after_a_drag_keeps_it_closed() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(&TabsEvent::Activate { item_id: "freeform".into(), label: "f".into() }, cx)
        });
        cx.run_until_parked();
        view.update(cx, |builder, cx| {
            builder.begin_mesh_drag(1, cx);
            builder.finish_mesh_drag(cx);
            assert!(builder.freeform_point_list.read(cx).held_editor().is_none());
            builder.edit_point(1, cx);
            builder.sync_point_list(cx);
            let key = builder.point_ids[1];
            let list = builder.freeform_point_list.read(cx);
            assert_eq!(list.selected(), Some(key));
            assert!(list.row_expanded(key, cx), "the grabbed point's picker is open");
            assert!(!list.row_expanded(builder.point_ids[0], cx));
            builder.release_point_editor(cx);
            builder.sync_point_list(cx);
            assert!(!builder.freeform_point_list.read(cx).row_expanded(key, cx));
            assert_eq!(builder.selected_point, None);
        });
    }

    #[test]
    fn point_lists_select_by_click_and_keys_and_clear_on_canvas_click() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).expect("initialize SDK");
            xgpui_luma::key_handling::bind_default_control_keys(cx);
        });
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(Look::built_in().into(), cx));
        cx.run_until_parked();
        cx.update(|window, _| window.activate_window());
        cx.simulate_resize(size(px(1200.), px(1400.)));
        for id in ["mesh", "freeform"] {
            view.update(cx, |builder, cx| {
                builder.handle_top_tabs_event(&TabsEvent::Activate { item_id: id.into(), label: id.into() }, cx)
            });
            cx.run_until_parked();
            let inspect = cx
                .debug_bounds(if id == "mesh" {
                    "mesh-inspect"
                } else {
                    "freeform-inspect"
                })
                .unwrap();
            cx.simulate_click(inspect.center(), Default::default());
            cx.run_until_parked();
            let bounds = cx.debug_bounds("color-stop-rows-item-0").expect("point row");
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(view.read(cx).selected_point, Some(0), "{id}"));
            cx.simulate_keystrokes("down");
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(view.read(cx).selected_point, Some(1), "{id}"));
            let canvas = cx.update(|_, cx| view.read(cx).mesh_preview_bounds.expect("preview"));
            cx.simulate_click(canvas.origin + gpui::point(px(50.), px(140.)), Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                let builder = view.read(cx);
                assert_eq!(builder.selected_point, None, "{id}");
                assert_eq!(builder.active_point_list().read(cx).selected(), None, "{id}");
            });
        }
    }

    #[test]
    fn suspension_stops_all_gradient_playback_and_tab_changes_do_not_resume_it() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(crate::theme::default_look(), cx));
        view.update(cx, |builder, cx| {
            builder.angle_animation = true;
            builder.mesh_palette_animation = true;
            builder.set_freeform_animation(true, cx);
            builder.suspend(cx);
            assert!(
                !builder.angle_animation
                    && !builder.mesh_palette_animation
                    && !builder.freeform_page.playback.running()
            );
            builder.activate_page("mesh", cx);
            assert!(!builder.mesh_palette_animation);
            builder.mesh_palette_animation = true;
            builder.activate_page("freeform", cx);
            assert!(!builder.mesh_palette_animation && !builder.freeform_page.playback.running());
        });
    }
}

impl crate::mini_app::MiniApp for GradientBuilder {
    fn presentation(&self, _: &gpui::App) -> crate::mini_app::Presentation {
        crate::mini_app::Presentation { hide_titlebar: self.preview_open(), ..Default::default() }
    }

    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.activate_page(page, cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.suspend(cx);
    }
}

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("gradients"),
    label: "Gradients",
    group: crate::mini_app::Group::Lab,
    pages: &[
        ("gradients", "Linear"),
        ("mesh", "Mesh"),
        ("freeform", "Freeform"),
        ("mesh-lattice", "Mesh Lattice"),
    ],
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|_| crate::mini_app::Router::<Slot>::new(services.clone())))
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Builder,
    Lattice,
}

impl crate::mini_app::PageSet for Slot {
    fn for_page(page: &'static str) -> Self {
        if page == "mesh-lattice" {
            Self::Lattice
        } else {
            Self::Builder
        }
    }

    fn build(self, services: &crate::mini_app::Services, cx: &mut gpui::App) -> Box<dyn crate::mini_app::Mounted> {
        let look = services.look.clone();
        match self {
            Self::Builder => Box::new(cx.new(|cx| GradientBuilder::new(look, cx))),
            Self::Lattice => Box::new(cx.new(|cx| crate::curve_lab::LatticeWorkshop::new(look, cx))),
        }
    }
}

//! The Freeform page: colors placed anywhere, blended into a field, drawn by a chosen
//! renderer, with an optional split against the CPU raster, a flat settings panel and a
//! matrix of what each renderer can draw. Native GPUI has no field primitive.
//!
//! CPU raster, wgpu interop and Metal map onto the builder's existing field paths and all
//! draw the same field. Shader brush is xgpui-shader's `Brush::freeform`: a simpler field
//! (inverse-square blend of up to 16 points) that ignores spread, softness, mixing, HSL and
//! the background; the matrix says so. Display P3 is a switch, since it applies to every
//! field renderer.

use super::page_kit::{self, MatrixRow, Stats};
use super::*;

use gpui::{AnyElement, Div, Hsla, IntoElement, ParentElement, Styled, div, prelude::*, px};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::switch::Switch;
use xgpui_shader::{BlendMode, Brush, BrushPoint, Noise, painted};

use super::super::color_field::Mixing;
use super::super::paint::{FieldShape, PaintPoint, rasterize_freeform_preview};
use super::freeform::gpu_field::Renderer as FieldRenderer;
use crate::screen::{Hero, LabScreen, PanelShell};

/// The canvas height. The settings panel matches the canvas column and scrolls.
pub(super) const CANVAS_HEIGHT: f32 = 560.0;

/// Who draws the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FreeformEngine {
    Cpu,
    Wgpu,
    /// macOS only.
    Metal,
    /// xgpui-shader's `Brush::freeform`.
    ShaderBrush,
}

impl FreeformEngine {
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Wgpu, Self::Metal, Self::ShaderBrush];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU raster",
            Self::Wgpu => "wgpu interop",
            Self::Metal => "Metal",
            Self::ShaderBrush => "Shader brush",
        }
    }

    fn available(self) -> bool {
        self != Self::Metal || cfg!(target_os = "macos")
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|engine| *engine == self).unwrap_or(0)
    }

    /// The builder's field renderer behind this choice. The brush has none of its own.
    fn field(self) -> FieldRenderer {
        match self {
            Self::Cpu | Self::ShaderBrush => FieldRenderer::Cpu,
            Self::Wgpu => FieldRenderer::Wgpu,
            Self::Metal => FieldRenderer::Metal,
        }
    }

    /// Whether Display P3 output works with this renderer here, as `freeform_p3_active` decides.
    pub fn wide_supported(self) -> bool {
        match self {
            Self::ShaderBrush => false,
            Self::Wgpu => cfg!(any(target_os = "macos", target_os = "windows")),
            Self::Cpu | Self::Metal => cfg!(target_os = "macos"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Feature {
    SpreadSoftness,
    Mixing,
    Hsl,
    Background,
    WideOutput,
    Grain,
}

impl Feature {
    const ALL: [Self; 6] =
        [Self::SpreadSoftness, Self::Mixing, Self::Hsl, Self::Background, Self::WideOutput, Self::Grain];

    fn label(self) -> &'static str {
        match self {
            Self::SpreadSoftness => "Spread and softness",
            Self::Mixing => "Normalized mixing",
            Self::Hsl => "HSL blending",
            Self::Background => "Background color",
            Self::WideOutput => "Display P3 output",
            Self::Grain => "Grain",
        }
    }
}

fn support(engine: FreeformEngine, feature: Feature, wide_available: bool) -> (&'static str, bool) {
    use Feature::*;
    use FreeformEngine::*;
    match (engine, feature) {
        (Metal, _) if !cfg!(target_os = "macos") => ("macOS only", false),
        (Cpu | Wgpu | Metal, SpreadSoftness | Mixing | Hsl | Background) => ("yes", true),
        (Cpu | Wgpu | Metal, Grain) => ("no", false),
        (ShaderBrush, SpreadSoftness | Background) => ("ignores it", false),
        (ShaderBrush, Mixing) => ("inverse-square only", false),
        (ShaderBrush, Hsl) => ("RGB only", false),
        (ShaderBrush, Grain) => ("blue-noise grain", true),
        (engine, WideOutput) if engine.wide_supported() && wide_available => ("yes", true),
        (ShaderBrush, WideOutput) => ("no", false),
        (Wgpu, WideOutput) => ("macOS and Windows", false),
        (_, WideOutput) => ("macOS", false),
    }
}

/// What the CPU half of the split was rasterized from.
#[derive(Clone, PartialEq)]
struct CompareKey {
    size: Size<Pixels>,
    points: Vec<PaintPoint>,
    background: Hsla,
    spread: f32,
    softness: f32,
    hsl: bool,
    mixing: Mixing,
    background_weight: f32,
    transforms: Vec<[f32; 2]>,
    spreads: Vec<f32>,
}

/// A brush point: position and encoded-sRGB RGBA.
type BrushInput = ([f32; 2], [f32; 4]);

/// The brush for a point set and grain strength, or why it can't be built. Four or more
/// points make program constants, so it is rebuilt only when they change.
type BrushCache = (Vec<BrushInput>, f32, Result<Brush, String>);

/// The Freeform page's own controls and state.
pub(super) struct FreeformPage {
    pub engine: FreeformEngine,
    pub compare: bool,
    pub grain: f32,
    stats: [Option<Stats>; 4],
    settings: xgpui_luma::controls::scroll_container::ScrollContainer,
    cpu_image: Option<(CompareKey, Arc<RenderImage>, f32)>,
    brush: Option<BrushCache>,
    engine_group: ControlGroup<ControlGroupItem>,
    compare_switch: Switch,
    grain_slider: Entity<SliderControl>,
}

impl FreeformPage {
    pub fn new(look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let renderers = FreeformEngine::ALL.map(|engine| (engine.label(), engine.available()));
        let engine_group = page_kit::renderer_switch(look, "freeform-renderer-switch", &renderers, cx);
        cx.subscribe(&engine_group, |this: &mut GradientBuilder, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { selected_ids, .. } = event
                && let Some(engine) = selected_ids
                    .first()
                    .and_then(|id| id.parse::<usize>().ok())
                    .and_then(|i| FreeformEngine::ALL.get(i))
            {
                this.set_freeform_engine(*engine, cx);
            }
        })
        .detach();
        let compare_switch = radix::Switch::new("freeform-compare-cpu")
            .look(look)
            .label("Compare with CPU raster")
            .checked(false)
            .enabled(false)
            .on_value_changed(cx, |this: &mut GradientBuilder, on, cx| {
                this.freeform_page.compare = on;
                cx.notify();
            })
            .spawn(cx);
        let grain_slider =
            radix::Slider::new("freeform-grain").look(look).range(0.0..0.1).step(0.005).value(0.0).spawn(cx);
        cx.subscribe(&grain_slider, |this: &mut GradientBuilder, _, event: &SliderEvent, cx| {
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                this.freeform_page.grain = *value;
                cx.notify();
            }
        })
        .detach();
        Self {
            engine: FreeformEngine::Cpu,
            compare: false,
            grain: 0.0,
            stats: [None; 4],
            settings: page_kit::settings_scroll(
                look,
                "gradient-freeform-settings",
                |this| &this.freeform_page.settings,
                cx,
            ),
            cpu_image: None,
            brush: None,
            engine_group,
            compare_switch,
            grain_slider,
        }
    }

    /// Whether the CPU half of the split is shown: comparing the CPU raster with itself shows nothing.
    pub fn split(&self) -> bool {
        self.compare && self.engine != FreeformEngine::Cpu
    }

    /// The brush draws the canvas; no CPU raster is needed for it.
    pub fn brush(&self) -> bool {
        self.engine == FreeformEngine::ShaderBrush
    }
}

impl GradientBuilder {
    /// Draw the field with `engine`, through the hidden field renderer selector.
    pub(super) fn set_freeform_engine(&mut self, engine: FreeformEngine, cx: &mut Context<Self>) {
        if !engine.available() {
            return;
        }
        self.freeform_page.engine = engine;
        self.freeform_page
            .compare_switch
            .update(cx, |switch, cx| switch.set_enabled(engine != FreeformEngine::Cpu, cx));
        self.freeform_p3_switch.update(cx, |switch, cx| switch.set_enabled(engine.wide_supported(), cx));
        let field = engine.field();
        let id = match field {
            FieldRenderer::Cpu => "cpu",
            FieldRenderer::Wgpu => "wgpu",
            FieldRenderer::Metal => "metal",
        };
        self.freeform_renderer_selector.update(cx, |selector, cx| {
            selector.set_selected_id(id, cx);
        });
        self.freeform_renderer = field;
        self.freeform_gpu_cache.retry(cx);
        self.render_task = None;
        self.preview_image_cache = None;
        let _ = self.ensure_preview_image_cache(self.preview_size, cx);
        cx.notify();
    }

    pub(super) fn record_freeform_stats(&mut self) {
        let raster_ms = (self.freeform_page.engine == FreeformEngine::Cpu).then_some(self.last_render_ms).flatten();
        self.freeform_page.stats[self.freeform_page.engine.index()] =
            Some(Stats { cpu_ms: self.freeform_metrics.cpu_ms, fps: self.freeform_metrics.fps, raster_ms });
    }

    pub(super) fn freeform_overlay(&self) -> String {
        let fps = self.freeform_metrics.fps.map(|fps| format!("{fps:.0}")).unwrap_or_else(|| "—".into());
        format!(
            "{} · CPU prep {:.2} ms · {fps} fps",
            self.freeform_page.engine.label(),
            self.freeform_metrics.cpu_ms
        )
    }

    fn field_shape(&self) -> FieldShape<'_> {
        FieldShape {
            mixing: self.freeform_mixing,
            background_weight: self.field_background_weight,
            point_transforms: &self.point_transforms,
            point_spreads: &self.point_spreads,
            softness_percent: self.softness_percent,
        }
    }

    /// The CPU raster of the current field for the split, and how long it took.
    pub(super) fn freeform_compare_image(&mut self) -> Option<(Arc<RenderImage>, f32)> {
        let size = self.preview_size;
        if size.width <= px(0.) || size.height <= px(0.) {
            return None;
        }
        let key = CompareKey {
            size,
            points: encode_points(&self.render_points(), OutputSpace::Srgb),
            background: encode(self.render_background(), OutputSpace::Srgb),
            spread: self.spread_percent,
            softness: self.softness_percent,
            hsl: self.freeform_hsl,
            mixing: self.freeform_mixing,
            background_weight: self.field_background_weight,
            transforms: self.point_transforms.clone(),
            spreads: self.point_spreads.clone(),
        };
        if self.freeform_page.cpu_image.as_ref().is_none_or(|(old, _, _)| *old != key) {
            let started = Instant::now();
            let image = rasterize_freeform_preview(
                size,
                &key.points,
                key.background,
                key.spread,
                key.hsl,
                &self.field_shape(),
            )?;
            self.freeform_page.cpu_image = Some((key, image, started.elapsed().as_secs_f32() * 1000.));
        }
        self.freeform_page.cpu_image.as_ref().map(|(_, image, ms)| (image.clone(), *ms))
    }

    /// The Shader brush's surface, or a note naming why it can't draw.
    pub(super) fn freeform_brush_surface(&mut self) -> Option<AnyElement> {
        if !self.freeform_page.brush() {
            return None;
        }
        let points: Vec<BrushInput> = encode_points(&self.render_points(), OutputSpace::Srgb)
            .iter()
            .map(|point| {
                let rgb = point.color.to_rgb();
                ([point.u, point.v], [rgb.r, rgb.g, rgb.b, point.color.a].map(|v| v.clamp(0., 1.)))
            })
            .collect();
        let grain = self.freeform_page.grain;
        if self
            .freeform_page
            .brush
            .as_ref()
            .is_none_or(|(old, old_grain, _)| *old != points || *old_grain != grain)
        {
            let brush =
                Brush::freeform(points.iter().map(|(position, color)| BrushPoint::new(*position, *color)).collect())
                    .and_then(|brush| {
                        if grain > 0. {
                            brush.with_noise(Noise::dither(grain), BlendMode::Overlay)
                        } else {
                            Ok(brush)
                        }
                    })
                    .map_err(|error| error.to_string());
            self.freeform_page.brush = Some((points, grain, brush));
        }
        Some(match &self.freeform_page.brush.as_ref().expect("built above").2 {
            Ok(brush) => painted().size_full().bg_brush(brush.clone()).into_any_element(),
            Err(reason) => div().p_3().child(reason.clone()).into_any_element(),
        })
    }

    /// The page around `canvas` (the field frame built by the render).
    pub(super) fn render_freeform_page(&mut self, canvas: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        self.freeform_page.settings.sync_scrollbar(cx);
        let editor = div()
            .flex_1()
            .min_w(px(360.))
            .flex()
            .flex_col()
            .gap_3()
            .child(div().flex().items_center().child(self.freeform_page.engine_group.clone()))
            .child(canvas);
        let hero = div()
            .flex()
            .flex_wrap()
            .items_stretch()
            .gap(px(20.))
            .child(editor)
            .child(self.freeform_settings_panel(cx));
        let size = format!("{:.0} × {:.0}", self.preview_size.width.as_f32(), self.preview_size.height.as_f32());
        let brush_note = self
            .freeform_page
            .brush()
            .then(|| "Shader brush ignores spread, softness, mixing, HSL and the background".to_string());
        let caption = self.export_status.clone().unwrap_or_else(|| {
            [
                Some(format!("{} points", self.points.len())),
                self.renderer_note().map(str::to_owned),
                Some(size),
                Some(self.output_status().to_owned()),
                brush_note,
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
        });
        LabScreen::new("gradient-freeform", self.look.clone())
            .crumb("Gradients", "Freeform")
            .title("Freeform")
            .lede(
                "Place colors anywhere on the canvas and let them blend into each other. Native GPUI has no field \
                 primitive, so the comparison is the CPU raster against the GPU renderers.",
            )
            .hero(Hero::full(hero))
            .caption(caption)
            .section_panel(self.freeform_matrix())
            .into_any_element()
    }

    fn freeform_settings_panel(&self, cx: &mut Context<Self>) -> Div {
        let look = &*self.look;
        let renderer = vec![
            self.freeform_page.compare_switch.clone().into_any_element(),
            self.freeform_p3_switch.clone().into_any_element(),
        ];
        let mut field = vec![
            page_kit::setting(look, "Blend", self.blend_selector.clone()),
            page_kit::setting(look, "Mixing", self.freeform_mixing_selector.clone()),
        ];
        if self.freeform_mixing == Mixing::Normalized {
            field.push(page_kit::slider_setting(
                look,
                "Base weight",
                &self.field_background_slider,
                format!("{:.2}", self.field_background_weight),
            ));
        }
        field.extend([
            page_kit::setting(look, "Background", self.background_stop.clone()),
            page_kit::setting(look, "Aspect", self.mesh_aspect_ratio_selector.clone()),
            page_kit::setting(look, "Reset points", self.mesh_reset_button.clone()),
        ]);
        // Points and their canvas handles share one selection: a press anywhere else releases it.
        let points = vec![
            div().flex().items_center().gap_2().children(self.freeform_buttons.clone()).into_any_element(),
            div()
                .w_full()
                .on_mouse_down_out(cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| this.release_point_editor(cx)))
                .child(self.freeform_point_list.clone())
                .into_any_element(),
        ];
        let spread = vec![
            page_kit::slider_setting(look, "Spread · All", &self.spread_slider, format!("{:.0}%", self.spread_percent)),
            page_kit::slider_setting(
                look,
                "Softness · All",
                &self.softness_slider,
                format!("{:.0}%", self.softness_percent),
            ),
            page_kit::slider_setting(look, "Speed", &self.spread_speed_slider, format!("{:.2}/s", self.spread_speed)),
            page_kit::setting(look, "Animate", self.spread_animate_button.clone()),
        ];
        let adjust = vec![
            page_kit::slider_setting(
                look,
                "Saturation",
                &self.saturation_slider,
                format!("{:+.0}", self.image_adjustments.saturation),
            ),
            page_kit::slider_setting(
                look,
                "Vibrance",
                &self.vibrance_slider,
                format!("{:+.0}", self.image_adjustments.vibrance),
            ),
        ];
        let texture = vec![page_kit::slider_setting(
            look,
            "Grain",
            &self.freeform_page.grain_slider,
            format!("{:.3}", self.freeform_page.grain),
        )];
        page_kit::settings_panel(
            look,
            &self.freeform_page.settings,
            [
                page_kit::settings_group(look, "Renderer", None, renderer),
                page_kit::settings_group(look, "Field", None, field),
                page_kit::settings_group(look, "Points", None, points),
                page_kit::settings_group(look, "Spread", None, spread),
                page_kit::settings_group(look, "Adjust", None, adjust),
                page_kit::settings_group(look, "Texture", Some("Shader brush"), texture),
            ],
            page_kit::settings_footer(
                look,
                format!("{} points", self.points.len()),
                vec![self.export_button().into_any_element()],
            ),
        )
    }

    fn freeform_matrix(&self) -> PanelShell {
        let in_use = |feature: Feature| match feature {
            Feature::SpreadSoftness | Feature::Background => true,
            Feature::Mixing => self.freeform_mixing == Mixing::Normalized,
            Feature::Hsl => self.freeform_hsl,
            Feature::WideOutput => self.freeform_p3,
            Feature::Grain => self.freeform_page.grain > 0.,
        };
        let rows = Feature::ALL
            .iter()
            .map(|feature| MatrixRow {
                label: feature.label(),
                current: in_use(*feature),
                cells: FreeformEngine::ALL
                    .iter()
                    .map(|engine| support(*engine, *feature, self.wide_output_available))
                    .collect(),
            })
            .collect();
        page_kit::renderer_matrix(
            &self.look,
            // Native GPUI has no field primitive, so it has no column; the lede says so.
            &FreeformEngine::ALL.map(FreeformEngine::label),
            self.freeform_page.engine.index(),
            rows,
            &self.freeform_page.stats,
            "Fps is measured while the spread animates. The CPU raster is not timed while it draws the compare half.",
        )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, size};
    use xgpui_luma::theme::ThemeMode;

    fn open_freeform(
        app: &mut TestAppContext,
        look: Arc<Look>,
    ) -> (Entity<GradientBuilder>, &mut gpui::VisualTestContext) {
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(look, cx));
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(
                &TabsEvent::Activate { item_id: "freeform".into(), label: "freeform".into() },
                cx,
            )
        });
        cx.run_until_parked();
        (view, cx)
    }

    #[test]
    fn each_freeform_renderer_choice_draws_through_its_builder_path() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_freeform(&mut app, crate::theme::default_look());
        let points = cx.update(|_, cx| view.read(cx).points.clone());
        for (engine, field) in [
            (FreeformEngine::Wgpu, FieldRenderer::Wgpu),
            (FreeformEngine::ShaderBrush, FieldRenderer::Cpu),
            (FreeformEngine::Cpu, FieldRenderer::Cpu),
        ] {
            let group = cx.update(|_, cx| view.read(cx).freeform_page.engine_group.clone());
            cx.update(|_, cx| crate::lab_controls::choose(&group, engine.index(), cx));
            cx.run_until_parked();
            view.update(cx, |builder, cx| {
                assert_eq!(builder.freeform_page.engine, engine);
                assert_eq!(builder.freeform_renderer, field, "{engine:?}");
                // The brush draws the canvas, so no CPU raster is made for it.
                assert_eq!(builder.uses_render_preview(cx), engine == FreeformEngine::Cpu, "{engine:?}");
                assert_eq!(builder.points, points, "switching renderer never moves points");
            });
        }
    }

    #[test]
    fn freeform_compare_draws_a_cpu_half_only_beside_another_renderer() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_freeform(&mut app, crate::theme::default_look());
        for (engine, compare, half) in [
            (FreeformEngine::Cpu, true, false),
            (FreeformEngine::ShaderBrush, false, false),
            (FreeformEngine::ShaderBrush, true, true),
        ] {
            view.update(cx, |builder, cx| {
                builder.freeform_page.compare = compare;
                builder.set_freeform_engine(engine, cx);
            });
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("field-cpu-half").is_some(), half, "{engine:?}, compare {compare}");
        }
    }

    #[test]
    fn freeform_matrix_records_known_renderer_limits() {
        for (engine, feature, supported) in [
            (FreeformEngine::Cpu, Feature::Mixing, true),
            (FreeformEngine::Wgpu, Feature::Hsl, true),
            (FreeformEngine::ShaderBrush, Feature::SpreadSoftness, false),
            (FreeformEngine::ShaderBrush, Feature::Mixing, false),
            (FreeformEngine::ShaderBrush, Feature::Hsl, false),
            (FreeformEngine::ShaderBrush, Feature::WideOutput, false),
            (FreeformEngine::ShaderBrush, Feature::Grain, true),
            (FreeformEngine::Cpu, Feature::Grain, false),
        ] {
            assert_eq!(support(engine, feature, true).1, supported, "{engine:?}");
        }
    }

    #[test]
    fn freeform_page_fits_and_its_panel_scrolls_beside_the_canvas() {
        const SLOTS: [&str; 6] = [
            "gradient-freeform-crumb",
            "gradient-freeform-title",
            "gradient-freeform-hero",
            "gradient-freeform-caption",
            "gradient-freeform-section",
            "gradient-settings",
        ];
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut app = TestAppContext::single();
            let look = crate::theme::default_look();
            look.set_mode(mode);
            let (_view, cx) = open_freeform(&mut app, look);
            for width in [1280., 720.] {
                cx.simulate_resize(size(px(width), px(2400.)));
                cx.run_until_parked();
                for slot in SLOTS {
                    let bounds = cx.debug_bounds(slot).unwrap_or_else(|| panic!("{slot}"));
                    assert!(bounds.right() <= px(width), "{slot} overflows at {width}");
                }
                assert!(cx.debug_bounds("color-stop-rows-item-0").is_some(), "point rows");
                if width == 1280. {
                    let (settings, canvas) =
                        (cx.debug_bounds("gradient-settings").unwrap(), cx.debug_bounds("field-canvas").unwrap());
                    assert!((settings.bottom() - canvas.bottom()).abs() < px(1.), "{settings:?} vs {canvas:?}");
                }
            }
        }
    }
}

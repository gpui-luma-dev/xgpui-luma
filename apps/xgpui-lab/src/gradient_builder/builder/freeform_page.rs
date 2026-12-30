//! Freeform gradient workshop. The field renderers share spread, transforms and mixing.
//! Shader brush uses inverse-square blending and exposes grain instead of field controls.
mod motion;
mod variations;
use variations::{FieldSnapshot, Variation};

use super::page_kit::{self, MatrixRow, Stats};
use super::*;

use gpui::{AnyElement, Div, Hsla, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use xgpui_luma::controls::switch::Switch;
use xgpui_shader::{BlendMode, Brush, BrushPoint, Noise, painted};

use super::super::color_field::Mixing;
use super::super::paint::{FieldShape, PaintPoint, rasterize_freeform_preview};
use super::freeform::gpu_field::Renderer as FieldRenderer;
use crate::{
    gradient_builder::toolbar,
    screen::{Hero, LabScreen, PanelShell, TextRole, control_row, text},
    language::ui,
};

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

    pub(super) fn from_id(id: &str) -> Option<Self> {
        if id == "brush" {
            return Some(Self::ShaderBrush);
        }
        Some(match FieldRenderer::from_id(id)? {
            FieldRenderer::Cpu => Self::Cpu,
            FieldRenderer::Wgpu => Self::Wgpu,
            FieldRenderer::Metal => Self::Metal,
        })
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
            Self::Cpu | Self::Wgpu => MeshOutput::SUPPORTED,
            Self::Metal => cfg!(target_os = "macos"),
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
        (_, WideOutput) => ("not on this display", false),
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
    pub(super) playback: motion::Playback,
    pub compare: bool,
    pub grain: f32,
    stats: [Option<Stats>; 4],
    pub(super) editor: workshop::PointEditor,
    benchmarks: Entity<Button<bool>>,
    variations: Vec<Variation>,
    previous: Option<FieldSnapshot>,
    save: Entity<Button>,
    undo: Entity<Button>,
    cpu_image: Option<(CompareKey, Arc<RenderImage>, f32)>,
    brush: Option<BrushCache>,
    compare_switch: Switch,
    grain_slider: Entity<SliderControl>,
}

impl FreeformPage {
    pub fn new(look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let editor = workshop::PointEditor::new("freeform-preview", "freeform-inspect", "freeform-swatch", look, cx);
        let benchmarks = workshop::benchmarks("freeform-bench", look, cx, |lab| &lab.freeform_page.benchmarks);
        let save = crate::theme::icon_button("freeform-save", LucideIcon::Plus)
            .look(look)
            .outline()
            .with_template_modifier(|row, _| row.debug_selector(|| "freeform-save".into()))
            .on_activate(cx, GradientBuilder::save_freeform)
            .spawn(cx)
            .tooltip(Tooltip::new(ui("Save variation")), cx);
        save.update(cx, |b, cx| b.set_aria_label(Some(ui("Save variation")), cx));
        let undo = radix::Button::new("freeform-undo")
            .look(look)
            .outline()
            .lab_label("Undo switch")
            .with_template_modifier(|row, _| row.debug_selector(|| "freeform-undo".into()))
            .on_activate(cx, |lab, cx| {
                if let Some(snapshot) = lab.freeform_page.previous.take() {
                    lab.load_freeform(snapshot, cx);
                }
            })
            .spawn(cx);
        let compare_switch = radix::Switch::new("freeform-compare-cpu")
            .look(look)
            .lab_label("Compare with CPU raster")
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
            playback: motion::Playback::new(look, cx),
            compare: false,
            grain: 0.0,
            stats: [None; 4],
            editor,
            benchmarks,
            save,
            undo,
            previous: None,
            variations: Variation::presets(look, cx),
            cpu_image: None,
            brush: None,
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
    /// Change the drawing path while keeping the current field and output preference.
    pub(super) fn set_freeform_engine(&mut self, engine: FreeformEngine, cx: &mut Context<Self>) {
        if !engine.available() {
            return;
        }
        if engine == FreeformEngine::ShaderBrush {
            self.freeform_page.playback.use_drift(cx);
        }
        self.freeform_page.engine = engine;
        self.freeform_page
            .compare_switch
            .update(cx, |switch, cx| switch.set_enabled(engine != FreeformEngine::Cpu, cx));
        self.freeform_p3_switch.update(cx, |switch, cx| switch.set_enabled(engine.wide_supported(), cx));
        self.freeform_renderer = engine.field();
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
            spread: self.frame_spread(),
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

    pub(super) fn render_freeform_page(
        &self,
        canvas: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page = &self.freeform_page;
        if !page.editor.preview {
            page.editor.preview_controls.restore_focus(window, cx);
        }
        let actions = control_row()
            .gap_2()
            .child(div().debug_selector(|| "freeform-p3-switch".into()).child(self.freeform_p3_switch.clone()))
            .child(self.mesh_reset_button.clone())
            .child(page.editor.preview_controls.button.clone());
        let playing = page.playback.running();
        let (label, slider, value) = if playing {
            ("Speed", &page.playback.speed_slider, format!("{:.2}/s", page.playback.speed))
        } else if page.brush() {
            ("Grain", &page.grain_slider, format!("{:.3}", page.grain))
        } else {
            ("Spread", &self.spread_slider, format!("{:.0}%", self.spread_percent))
        };
        let toolbar = control_row()
            .gap_2()
            .justify_between()
            .child(toolbar::slider(&self.look, label, slider, value, "freeform-field-slider"))
            .child(toolbar::saturation(
                &self.look,
                &self.saturation_slider,
                self.image_adjustments.saturation,
                "freeform-saturation",
            ))
            .child(page_kit::setting(&self.look, "Aspect", self.mesh_aspect_ratio_selector.clone()))
            .child(
                control_row()
                    .gap_2()
                    .child(page_kit::setting(&self.look, "Renderer", self.freeform_renderer_selector.clone()))
                    .child(self.point_inspect_button(Self::freeform_inspector, window, cx)),
            );
        let footer = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                control_row()
                    .justify_between()
                    .when(playing, |row| row.child(page.playback.controls(&self.look, page.brush())))
                    .when(!playing, |row| {
                        row.child(
                            control_row()
                                .gap_2()
                                .child(self.point_swatches(cx))
                                .children(self.freeform_buttons.clone()),
                        )
                    })
                    .child(
                        control_row()
                            .when(!playing, |row| {
                                row.child(
                                    div()
                                        .debug_selector(|| "point-visibility".into())
                                        .child(self.visibility_button.clone()),
                                )
                            })
                            .child(self.export_button()),
                    ),
            )
            .child(self.freeform_variations(cx));
        let caption = self.export_status.clone().unwrap_or_else(|| {
            format!(
                "{} points · {} · {:.0} × {:.0} · {}",
                self.points.len(),
                self.renderer_note().unwrap_or(page.engine.label()),
                self.preview_size.width.as_f32(),
                self.preview_size.height.as_f32(),
                self.output_status()
            )
        });
        let mut screen = LabScreen::new("gradient-freeform", self.look.clone())
            .crumb("Gradients", "Freeform")
            .title("Freeform")
            .title_actions(actions)
            .lede(if playing {
                "Use + under Variations to save this frame. Stop returns to your original layout."
            } else if page.brush() {
                "Drag a point to move it or click to edit its color. Shader brush uses inverse-square RGB blending."
            } else {
                "Drag a point to move it. Click to edit its color or pull its arrow to rotate and stretch the blend."
            })
            .hero(Hero::editor_viewport(
                div().size_full().child(canvas).when(!page.editor.preview, |stage| {
                    page.playback.player.bar(page.playback.running(), "Animate field").stop().editor().attach(stage)
                }),
                toolbar,
                footer,
            ))
            .caption(caption)
            .section(control_row().child(page.benchmarks.clone()));
        if self.freeform_p3 && !page.brush() {
            screen = screen.notice(crate::display_output::clamp_warning(&window.color_status()));
        }
        if *page.benchmarks.read(cx).data() {
            screen = screen.section_panel(self.freeform_matrix());
        }
        screen.into_any_element()
    }

    fn freeform_inspector(&self) -> Div {
        let look = &self.look;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(text(look, TextRole::Name, "Renderer"))
            .child(self.freeform_page.compare_switch.clone())
            .when(!self.freeform_page.brush(), |panel| {
                panel
                    .child(text(look, TextRole::Name, "Field"))
                    .child(page_kit::setting(look, "Blend", self.blend_selector.clone()))
                    .child(page_kit::setting(look, "Mixing", self.freeform_mixing_selector.clone()))
                    .when(self.freeform_mixing == Mixing::Normalized, |panel| {
                        panel.child(page_kit::slider_setting(
                            look,
                            "Base weight",
                            &self.field_background_slider,
                            format!("{:.2}", self.field_background_weight),
                        ))
                    })
                    .child(page_kit::slider_setting(
                        look,
                        "Softness",
                        &self.softness_slider,
                        format!("{:.0}%", self.softness_percent),
                    ))
            })
            .child(page_kit::slider_setting(
                look,
                "Vibrance",
                &self.vibrance_slider,
                format!("{:+.0}", self.image_adjustments.vibrance),
            ))
            .when(!self.freeform_page.brush(), |panel| {
                panel.child(text(look, TextRole::Name, "Background")).child(self.background_stop.clone())
            })
            .when(!self.freeform_page.playback.running(), |panel| {
                panel.child(text(look, TextRole::Name, "Points")).child(self.freeform_point_list.clone())
            })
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
            &FreeformEngine::ALL.map(FreeformEngine::label),
            self.freeform_page.engine.index(),
            rows,
            &self.freeform_page.stats,
            "FPS is measured during playback. The CPU raster is not timed while it draws the compare half.",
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
        for (id, engine, field) in [
            ("wgpu", FreeformEngine::Wgpu, FieldRenderer::Wgpu),
            ("brush", FreeformEngine::ShaderBrush, FieldRenderer::Cpu),
            ("cpu", FreeformEngine::Cpu, FieldRenderer::Cpu),
        ] {
            let selector = cx.update(|_, cx| view.read(cx).freeform_renderer_selector.clone());
            selector.update(cx, |_, cx| {
                cx.emit(SelectorEvent::SelectionChanged { item_id: id.into(), label: engine.label().into() })
            });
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
            (FreeformEngine::Cpu, Feature::WideOutput, cfg!(any(target_os = "macos", target_os = "windows"))),
            (FreeformEngine::Wgpu, Feature::WideOutput, cfg!(any(target_os = "macos", target_os = "windows"))),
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

    fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
        let at = cx.debug_bounds(selector).expect(selector).center();
        cx.simulate_click(at, Default::default());
        cx.run_until_parked();
    }

    #[test]
    fn freeform_editor_keeps_the_handle_accessible_and_preview_hides_the_controls() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_freeform(&mut app, crate::theme::default_look());
        cx.update(|w, _| w.activate_window());
        cx.simulate_resize(size(px(1150.), px(1300.)));
        cx.run_until_parked();
        if cfg!(any(target_os = "windows", target_os = "macos")) {
            click(cx, "freeform-p3-switch");
            view.update(cx, |lab, _| {
                assert!(lab.freeform_p3);
                assert_eq!(lab.output_status(), "sRGB (wide gamut unavailable)");
            });
            click(cx, "freeform-p3-switch");
            view.update(cx, |lab, _| assert!(!lab.freeform_p3));
        }
        click(cx, "mesh-handle-1");
        let picker = cx.debug_bounds("freeform-point-picker").unwrap();
        assert!(cx.debug_bounds("point-spread-control").is_some());
        let arrow = cx.debug_bounds("freeform-angle-stretch-handle").unwrap().center();
        assert!(!picker.contains(&arrow));
        cx.simulate_mouse_down(arrow, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("freeform-point-picker").is_none());
        view.update(cx, |lab, _| assert_eq!(lab.active_field_drag, Some(1)));
        cx.simulate_mouse_up(arrow, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        click(cx, "freeform-swatch-3");
        assert!(cx.debug_bounds("freeform-point-picker").is_some());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("freeform-point-picker").is_none());
        click(cx, "freeform-inspect");
        assert!(cx.debug_bounds("freeform-inspector").is_some());
        click(cx, "freeform-inspect");
        assert!(cx.debug_bounds("freeform-inspector").is_none());
        cx.simulate_resize(size(px(720.), px(480.)));
        cx.run_until_parked();
        click(cx, "mesh-handle-1");
        let picker = cx.debug_bounds("freeform-point-picker").unwrap();
        assert!(picker.top() >= px(0.) && picker.bottom() <= px(480.));
        assert!(picker.left() >= px(0.) && picker.right() <= px(720.));
        assert!(!picker.contains(&cx.debug_bounds("freeform-angle-stretch-handle").unwrap().center()));
        cx.simulate_keystrokes("escape");
        cx.simulate_resize(size(px(1150.), px(1300.)));
        cx.run_until_parked();
        click(cx, "freeform-bench");
        view.update(cx, |lab, cx| {
            assert!(*lab.freeform_page.benchmarks.read(cx).data());
            lab.set_freeform_engine(FreeformEngine::ShaderBrush, cx);
            lab.freeform_page.compare = true;
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("field-cpu-half").is_some());
        click(cx, "freeform-swatch-1");
        assert!(cx.debug_bounds("freeform-point-picker").is_some());
        assert!(cx.debug_bounds("point-spread-control").is_none());
        assert!(cx.debug_bounds("freeform-angle-stretch-handle").is_none());
        click(cx, "freeform-preview");
        assert!(cx.debug_bounds("freeform-preview-artwork").is_some());
        assert!(cx.debug_bounds("field-cpu-half").is_none());
        assert!(cx.debug_bounds("mesh-handle-0").is_none());
        click(cx, "gradient-close-preview");
        assert!(cx.debug_bounds("field-cpu-half").is_some());
        assert!(cx.debug_bounds("freeform-point-picker").is_none());
    }

    #[test]
    fn freeform_motion_previews_and_saves_a_frame_without_overwriting_the_source() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_freeform(&mut app, crate::theme::default_look());
        cx.update(|window, _| window.activate_window());
        cx.simulate_resize(size(px(1100.), px(1100.)));
        cx.run_until_parked();
        let original = view.update(cx, |lab, _| lab.freeform_snapshot());
        click(cx, "freeform-animate");
        assert!(cx.debug_bounds("freeform-travel").is_some());
        assert!(cx.debug_bounds("mesh-handle-1").is_none());
        let saved = view.update(cx, |lab, cx| {
            let playback = &mut lab.freeform_page.playback;
            assert!(playback.running());
            playback.tick(Instant::now() + std::time::Duration::from_millis(100));
            let frame = lab.freeform_snapshot();
            assert!(frame != original);
            assert_ne!(lab.render_points(), lab.points);
            lab.save_freeform(cx);
            frame
        });
        cx.run_until_parked();
        click(cx, "freeform-preview");
        assert!(cx.debug_bounds("freeform-preview-artwork").is_some());
        view.update(cx, |lab, _| assert!(lab.freeform_page.playback.running()));
        click(cx, "gradient-close-preview");
        click(cx, "freeform-animate");
        assert!(cx.debug_bounds("mesh-handle-1").is_some());
        view.update(cx, |lab, _| assert!(lab.freeform_snapshot() == original));
        click(cx, "freeform-variation-5");
        view.update(cx, |lab, _| assert!(lab.freeform_snapshot() == saved));
        click(cx, "freeform-animate");
        view.update(cx, |lab, cx| lab.freeform_page.playback.motion.select(1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("freeform-travel").is_none());
        view.update(cx, |lab, cx| {
            lab.freeform_page.playback.tick(Instant::now() + std::time::Duration::from_millis(100));
            assert_ne!(lab.frame_spread(), lab.spread_percent);
            assert_eq!(lab.render_points(), lab.points);
            lab.set_freeform_engine(FreeformEngine::ShaderBrush, cx);
            assert!(lab.freeform_page.playback.running());
            lab.freeform_page.playback.tick(Instant::now() + std::time::Duration::from_millis(300));
            assert_ne!(lab.render_points(), lab.points);
            assert_eq!(lab.frame_spread(), lab.spread_percent);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("freeform-travel").is_some());
        click(cx, "freeform-animate");
        view.update(cx, |lab, _| assert!(lab.freeform_snapshot() == saved));
        click(cx, "freeform-animate");
        view.update(cx, |lab, cx| {
            assert!(lab.freeform_page.playback.running());
            lab.reset_freeform_workshop(cx);
            assert!(!lab.freeform_page.playback.running());
            assert!(lab.freeform_snapshot() == original);
        });
    }

    #[test]
    fn freeform_preview_fits_the_selected_aspect_inside_the_padded_window() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_freeform(&mut app, crate::theme::default_look());
        cx.update(|w, _| w.activate_window());
        for (id, width, height) in [
            ("9:19", 288., 608.),
            ("3:4", 456., 608.),
            ("1:1", 608., 608.),
            ("2:3", 608. * 2. / 3., 608.),
            ("fill", 1000., 608.),
        ] {
            cx.simulate_resize(size(px(1104.), px(712.)));
            view.update(cx, |lab, cx| {
                lab.handle_mesh_aspect_ratio_event(
                    &SelectorEvent::SelectionChanged { item_id: id.into(), label: id.into() },
                    cx,
                );
            });
            cx.run_until_parked();
            let editor = view.update(cx, |lab, _| lab.preview_size);
            click(cx, "freeform-preview");
            let artwork = cx.debug_bounds("freeform-preview-artwork").unwrap();
            let overlay = cx.debug_bounds("gradient-preview-overlay").unwrap();
            let close = cx.debug_bounds("gradient-close-preview").unwrap();
            assert!((artwork.size.width - px(width)).abs() < px(1.), "{id}: {artwork:?}");
            assert!((artwork.size.height - px(height)).abs() < px(1.), "{id}: {artwork:?}");
            assert!((artwork.center().x - overlay.center().x).abs() < px(1.));
            assert!((artwork.center().y - overlay.center().y).abs() < px(1.));
            assert!(close.bottom() < artwork.top());
            assert!((close.right() - artwork.right()).abs() < px(1.));
            let rendered = view.update(cx, |lab, _| lab.preview_size);
            assert!((rendered.width - artwork.size.width).abs() < px(1.));
            assert!((rendered.height - artwork.size.height).abs() < px(1.));
            if id == "3:4" {
                cx.simulate_resize(size(px(704.), px(1320.)));
                cx.run_until_parked();
                let portrait = cx.debug_bounds("freeform-preview-artwork").unwrap();
                assert_eq!(portrait.size, size(px(600.), px(800.)));
                cx.simulate_resize(size(px(1104.), px(712.)));
                cx.run_until_parked();
            }
            click(cx, "gradient-close-preview");
            assert_eq!(view.update(cx, |lab, _| lab.preview_size), editor);
        }
    }

    #[test]
    fn freeform_switch_undo_and_save_restore_geometry_and_field_settings() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_freeform(&mut app, crate::theme::default_look());
        cx.simulate_resize(size(px(1200.), px(1400.)));
        let original = view.update(cx, |lab, _| lab.freeform_snapshot());
        let saved = view.update(cx, |lab, cx| {
            lab.point_transforms[2] = [72., 2.];
            lab.point_spreads[0] = 65.;
            lab.freeform_mixing = Mixing::Normalized;
            lab.field_background_weight = 0.4;
            lab.softness_percent = 81.;
            lab.freeform_hsl = true;
            lab.image_adjustments.saturation = -20.;
            cx.notify();
            lab.freeform_snapshot()
        });
        cx.run_until_parked();
        click(cx, "freeform-save");
        click(cx, "freeform-variation-1");
        view.update(cx, |lab, _| {
            assert_eq!(lab.points.len(), 5);
            assert_eq!(lab.point_ids.len(), lab.points.len());
            assert_eq!(lab.point_transforms.len(), lab.points.len());
            assert_eq!(lab.point_spreads.len(), lab.points.len());
        });
        click(cx, "freeform-undo");
        view.update(cx, |lab, cx| {
            assert!(lab.freeform_snapshot() == saved);
            lab.reset_freeform_workshop(cx);
            assert!(lab.freeform_snapshot() == original);
        });
        cx.run_until_parked();
        click(cx, "freeform-variation-5");
        view.update(cx, |lab, cx| {
            assert!(lab.freeform_snapshot() == saved);
            assert_eq!(lab.freeform_mixing_selector.read(cx).selected_id().map(|id| id.as_ref()), Some("normalized"));
        });
    }

    #[test]
    fn freeform_workshop_fits_both_themes_and_widths() {
        const SLOTS: [&str; 10] = [
            "gradient-freeform-crumb",
            "gradient-freeform-title",
            "gradient-freeform-hero",
            "gradient-freeform-caption",
            "gradient-freeform-section",
            "field-canvas",
            "freeform-inspect",
            "freeform-saturation",
            "freeform-swatch-3",
            "freeform-bench",
        ];
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut app = TestAppContext::single();
            let look = crate::theme::default_look();
            look.set_mode(mode);
            let (_view, cx) = open_freeform(&mut app, look);
            for (width, height) in [(1280., 700.), (1280., 1200.), (1280., 2400.), (720., 2400.), (720., 700.)] {
                cx.simulate_resize(size(px(width), px(height)));
                cx.run_until_parked();
                // Apply the square cap measured after the toolbar and footer wrap.
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
                for slot in SLOTS {
                    let bounds = cx.debug_bounds(slot).unwrap_or_else(|| panic!("{slot}"));
                    assert!(bounds.right() <= px(width), "{slot} overflows at {width}");
                }
                let canvas = cx.debug_bounds("field-canvas").unwrap();
                let hero = cx.debug_bounds("gradient-freeform-hero").unwrap();
                match height {
                    700. => assert_eq!(canvas.size.height, px(400.)),
                    2400. => assert_eq!(canvas.size.height, canvas.size.width),
                    _ => assert!(canvas.size.height > px(400.) && canvas.size.height < canvas.size.width),
                }
                assert!((hero.size.width - canvas.size.width).abs() < px(1.));
                assert!(cx.debug_bounds("freeform-inspector").is_none());
                assert!(cx.debug_bounds("freeform-point-picker").is_none());
                assert!(cx.debug_bounds("gradient-settings").is_none());
            }
        }
    }
}

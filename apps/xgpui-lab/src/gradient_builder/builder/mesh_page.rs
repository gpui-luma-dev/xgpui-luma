//! The Mesh page: one mesh drawn by a chosen renderer, an optional split against the
//! CPU raster (native GPUI has no mesh primitive), a flat settings panel, and a matrix
//! of what each renderer can draw.
//!
//! CPU raster, Shader paint and Shader · P3 map onto the builder's existing mesh paths.
//! Shader brush is xgpui-shader's Hermite mesh brush; when it can't draw the mesh the
//! canvas falls back to Shader paint and the caption says why.

use super::page_kit::{self, MatrixRow, Stats};
use super::*;

use gpui::{AnyElement, Div, IntoElement, ParentElement, Styled, div, prelude::*, px};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::selector::SelectorItem;
use xgpui_luma::controls::switch::Switch;

use super::super::paint::rasterize_mesh_gradient_preview;
use super::mesh::{MESH_PALETTE_NAMES, preview_mesh_cache_key};
use crate::screen::{Hero, LabScreen, PanelShell};

/// The canvas height. The settings panel matches the canvas column and scrolls.
pub(super) const CANVAS_HEIGHT: f32 = 560.0;

/// Who draws the mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MeshEngine {
    /// Coons patches rasterized on the CPU.
    Cpu,
    /// xgpui-shader's `MeshGradient`: Hermite patches in a shader paint.
    ShaderPaint,
    /// xgpui-shader's Hermite mesh brush: one main pass, up to 3 × 3, optional grain.
    ShaderBrush,
    /// `MeshGradient` presented as Display P3 (macOS, wide output).
    ShaderP3,
}

impl MeshEngine {
    pub const ALL: [Self; 4] = [Self::Cpu, Self::ShaderPaint, Self::ShaderBrush, Self::ShaderP3];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU raster",
            Self::ShaderPaint => "Shader paint",
            Self::ShaderBrush => "Shader brush",
            Self::ShaderP3 => "Shader · P3",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|engine| *engine == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Feature {
    SmallGrid,
    LargeGrid,
    Folds,
    Transparent,
    Grain,
    WideOutput,
}

impl Feature {
    const ALL: [Self; 6] =
        [Self::SmallGrid, Self::LargeGrid, Self::Folds, Self::Transparent, Self::Grain, Self::WideOutput];

    fn label(self) -> &'static str {
        match self {
            Self::SmallGrid => "2 × 2 to 3 × 3 grid",
            Self::LargeGrid => "3 × 4 and 4 × 4 grid",
            Self::Folds => "Bent or folded patches",
            Self::Transparent => "Transparent point colors",
            Self::Grain => "Grain",
            Self::WideOutput => "Display P3 output",
        }
    }
}

/// How a renderer handles a feature, from the code: the shader grids take opaque colors
/// only, `Brush::from_mesh_grid` takes 2..=3 rows and columns and rejects folds and strong
/// bends (it gets full-length tangents, see `brush_mesh_grid`), and the P3 path is macOS only.
fn support(engine: MeshEngine, feature: Feature, wide_available: bool) -> (&'static str, bool) {
    use Feature::*;
    use MeshEngine::*;
    match (engine, feature) {
        (Cpu, SmallGrid | LargeGrid) => ("Coons patches", true),
        (Cpu, Folds) => ("draws them", true),
        (Cpu, Transparent) => ("yes", true),
        (Cpu, Grain) => ("no", false),
        (Cpu, WideOutput) => ("no, 8-bit sRGB", false),
        (ShaderPaint | ShaderP3, SmallGrid | LargeGrid) => ("Hermite mesh", true),
        (ShaderPaint | ShaderP3, Folds) => ("draws them", true),
        (ShaderPaint | ShaderP3 | ShaderBrush, Transparent) => ("opaque only", false),
        (ShaderPaint | ShaderP3, Grain) => ("no", false),
        (ShaderPaint | ShaderBrush, WideOutput) => ("no", false),
        (ShaderP3, WideOutput) if cfg!(target_os = "macos") && wide_available => ("macOS", true),
        (ShaderP3, WideOutput) => ("not on this display", false),
        (ShaderBrush, SmallGrid) => ("Hermite, one pass", true),
        (ShaderBrush, LargeGrid) => ("up to 3 × 3", false),
        (ShaderBrush, Folds) => ("rejects them", false),
        (ShaderBrush, Grain) => ("blue-noise grain", true),
    }
}

/// The Mesh page's own controls and state.
pub(super) struct MeshPage {
    pub engine: MeshEngine,
    pub compare: bool,
    pub grain: f32,
    /// Why the Shader brush couldn't draw the last frame, when it fell back to Shader paint.
    pub brush_fallback: Option<String>,
    stats: [Option<Stats>; 4],
    settings: xgpui_luma::controls::scroll_container::ScrollContainer,
    cpu_image: Option<(PreviewImageCacheKey, Arc<RenderImage>, f32)>,
    engine_group: ControlGroup<ControlGroupItem>,
    compare_switch: Switch,
    grain_slider: Entity<SliderControl>,
    palette_selector: Entity<Selector>,
}

impl MeshPage {
    pub fn new(look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let labels = MeshEngine::ALL.map(MeshEngine::label);
        let engine_group = page_kit::renderer_switch(look, "mesh-renderer", &labels, cx);
        cx.subscribe(&engine_group, |this: &mut GradientBuilder, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::Change { selected_ids, .. } = event
                && let Some(engine) =
                    selected_ids.first().and_then(|id| id.parse::<usize>().ok()).and_then(|i| MeshEngine::ALL.get(i))
            {
                this.set_mesh_engine(*engine, cx);
            }
        })
        .detach();
        let compare_switch = radix::Switch::new("mesh-compare-cpu")
            .look(look)
            .label("Compare with CPU raster")
            .checked(false)
            .enabled(false)
            .on_value_changed(cx, |this: &mut GradientBuilder, on, cx| {
                this.mesh_page.compare = on;
                cx.notify();
            })
            .spawn(cx);
        let grain_slider = radix::Slider::new("mesh-grain").look(look).range(0.0..0.1).step(0.005).value(0.0).spawn(cx);
        cx.subscribe(&grain_slider, |this: &mut GradientBuilder, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change { value, .. } | SliderEvent::Release { value, .. } = event {
                this.mesh_page.grain = *value;
                cx.notify();
            }
        })
        .detach();
        let palette_selector = radix::Selector::new("mesh-palette")
            .look(look)
            .items(
                MESH_PALETTE_NAMES
                    .iter()
                    .enumerate()
                    .map(|(index, name)| SelectorItem::new(index.to_string()).label(*name))
                    .collect::<Vec<_>>(),
            )
            .selected_id("0")
            .spawn(cx);
        cx.subscribe(&palette_selector, |this: &mut GradientBuilder, _, event: &SelectorEvent, cx| {
            if let SelectorEvent::Change { item_id, .. } = event
                && let Ok(index) = item_id.parse::<usize>()
            {
                this.choose_mesh_palette(index, cx);
            }
        })
        .detach();
        Self {
            engine: MeshEngine::Cpu,
            compare: false,
            grain: 0.0,
            brush_fallback: None,
            stats: [None; 4],
            cpu_image: None,
            engine_group,
            compare_switch,
            settings: page_kit::settings_scroll(look, "gradient-mesh-settings", |this| &this.mesh_page.settings, cx),
            grain_slider,
            palette_selector,
        }
    }

    /// Whether the CPU half of the split is shown: comparing the CPU raster with itself shows nothing.
    pub fn split(&self) -> bool {
        self.compare && self.engine != MeshEngine::Cpu
    }
}

impl GradientBuilder {
    /// Draw the mesh with `engine`, through the hidden mesh renderer selector and P3 switch.
    pub(super) fn set_mesh_engine(&mut self, engine: MeshEngine, cx: &mut Context<Self>) {
        self.mesh_page.engine = engine;
        self.mesh_page.brush_fallback = None;
        self.mesh_page
            .compare_switch
            .update(cx, |switch, cx| switch.set_enabled(engine != MeshEngine::Cpu, cx));
        let shader = engine != MeshEngine::Cpu;
        self.mesh_shader_enabled = shader;
        self.mesh_renderer_selector.update(cx, |selector, cx| {
            selector.set_selected_id(if shader { "shader" } else { "cpu" }, cx);
        });
        let p3 = engine == MeshEngine::ShaderP3;
        self.mesh_p3 = p3;
        self.mesh_p3_switch.update(cx, |switch, cx| switch.set_data(p3, cx));
        self.render_task = None;
        let _ = self.ensure_preview_image_cache(self.preview_size, cx);
        cx.notify();
    }

    /// Jump to a named palette, as Cycle does for the next one.
    fn choose_mesh_palette(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.selected_tab != BuilderTab::Mesh || index >= MESH_PALETTE_NAMES.len() || index == self.mesh_palette {
            return;
        }
        self.mesh_palette = (index + MESH_PALETTE_NAMES.len() - 1) % MESH_PALETTE_NAMES.len();
        self.cycle_mesh_palette(cx);
    }

    /// Keep the palette selector on the palette shown, which animation and Reset also change.
    fn sync_palette_selector(&self, cx: &mut Context<Self>) {
        let id = self.mesh_palette.to_string();
        let selector = self.mesh_page.palette_selector.clone();
        if selector.read(cx).selected_id().map(|current| current.as_ref()) != Some(id.as_str()) {
            selector.update(cx, |selector, cx| {
                selector.set_selected_id(id, cx);
            });
        }
    }

    /// Record the active renderer's cost for the matrix.
    pub(super) fn record_mesh_stats(&mut self) {
        let raster_ms = (self.mesh_page.engine == MeshEngine::Cpu).then_some(self.last_render_ms).flatten();
        self.mesh_page.stats[self.mesh_page.engine.index()] =
            Some(Stats { cpu_ms: self.mesh_metrics.cpu_ms, fps: self.mesh_metrics.fps, raster_ms });
    }

    /// The canvas label for the active renderer: its name and cost.
    pub(super) fn mesh_overlay(&self) -> String {
        let fps = self.mesh_metrics.fps.map(|fps| format!("{fps:.0}")).unwrap_or_else(|| "—".into());
        let engine = match (&self.mesh_page.brush_fallback, self.mesh_page.engine) {
            (Some(_), MeshEngine::ShaderBrush) => "Shader brush → Shader paint",
            (_, engine) => engine.label(),
        };
        format!("{engine} · CPU prep {:.2} ms · {fps} fps", self.mesh_metrics.cpu_ms)
    }

    /// The CPU raster of the current mesh for the split, and how long it took.
    pub(super) fn mesh_compare_image(&mut self) -> Option<(Arc<RenderImage>, f32)> {
        let size = self.preview_size;
        if size.width <= px(0.) || size.height <= px(0.) {
            return None;
        }
        let points = encode_points(&self.render_points(), OutputSpace::Srgb);
        let background = encode(self.render_background(), OutputSpace::Srgb);
        let key = preview_mesh_cache_key(size, &points, background);
        if self.mesh_page.cpu_image.as_ref().is_none_or(|(old, _, _)| *old != key) {
            let started = Instant::now();
            let image = rasterize_mesh_gradient_preview(size, &points, background, false)?;
            self.mesh_page.cpu_image = Some((key, image, started.elapsed().as_secs_f32() * 1000.));
        }
        self.mesh_page.cpu_image.as_ref().map(|(_, image, ms)| (image.clone(), *ms))
    }

    /// The Shader brush's surface, or `None` (with the reason kept for the caption) when
    /// the brush can't draw this mesh and Shader paint draws it instead.
    pub(super) fn mesh_brush_surface(&mut self, frame_size: Size<Pixels>) -> Option<AnyElement> {
        if self.mesh_page.engine != MeshEngine::ShaderBrush {
            return None;
        }
        let points = encode_points(&self.render_points(), OutputSpace::Srgb);
        let background = encode(self.render_background(), OutputSpace::Srgb);
        match self.mesh_shader_cache.brush_element(
            &points,
            frame_size,
            background,
            self.mesh_controls_visible,
            self.mesh_page.grain,
        ) {
            Ok(surface) => {
                self.mesh_page.brush_fallback = None;
                Some(surface)
            }
            Err(reason) => {
                self.mesh_page.brush_fallback = Some(reason);
                None
            }
        }
    }

    fn current_mesh_feature(&self) -> Feature {
        match self.mesh_grid_preset {
            MeshGridPreset::TwoByTwo | MeshGridPreset::ThreeByThree => Feature::SmallGrid,
            MeshGridPreset::SampleThreeByFour | MeshGridPreset::FourByFour => Feature::LargeGrid,
        }
    }

    /// The page around `canvas` (the mesh frame built by the render).
    pub(super) fn render_mesh_page(&mut self, canvas: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        self.sync_palette_selector(cx);
        self.mesh_page.settings.sync_scrollbar(cx);
        let editor = div()
            .flex_1()
            .min_w(px(360.))
            .flex()
            .flex_col()
            .gap_3()
            .child(div().flex().items_center().child(self.mesh_page.engine_group.clone()))
            .child(canvas);
        let hero = div()
            .flex()
            .flex_wrap()
            .items_stretch()
            .gap(px(20.))
            .child(editor)
            .child(self.mesh_settings_panel(cx));
        let size = format!("{:.0} × {:.0}", self.preview_size.width.as_f32(), self.preview_size.height.as_f32());
        let fallback = self
            .mesh_page
            .brush_fallback
            .as_ref()
            .map(|reason| format!("Shader brush can't draw this mesh ({reason}); Shader paint draws it"));
        let caption = self.export_status.clone().unwrap_or_else(|| {
            [
                Some(format!("{} points", self.points.len())),
                Some(format!("{} grid", self.mesh_grid_preset.label())),
                Some(size),
                Some(self.output_status().to_owned()),
                fallback,
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
        });
        LabScreen::new("gradient-mesh", self.look.clone())
            .crumb("Gradients", "Mesh")
            .title("Mesh")
            .lede(
                "Blend colors across a grid of points and drag a point to reshape the mesh. Native GPUI has no mesh \
                 primitive, so the comparison is the CPU raster against xgpui-shader.",
            )
            .hero(Hero::full(hero))
            .caption(caption)
            .section_panel(self.mesh_matrix())
            .into_any_element()
    }

    fn mesh_settings_panel(&self, cx: &mut Context<Self>) -> Div {
        let look = &*self.look;
        let renderer = vec![
            self.mesh_page.compare_switch.clone().into_any_element(),
            div()
                .debug_selector(|| "point-visibility".into())
                .child(self.visibility_button.clone())
                .into_any_element(),
        ];
        let mesh = page_kit::settings_group(
            look,
            "Mesh",
            None,
            vec![
                page_kit::setting(look, "Grid", self.mesh_grid_selector.clone()),
                page_kit::setting(look, "Aspect", self.mesh_aspect_ratio_selector.clone()),
                page_kit::setting(look, "Reset points", self.mesh_reset_button.clone()),
            ],
        );
        // Points and their canvas handles share one selection: a press anywhere else releases it.
        let points = div()
            .w_full()
            .on_mouse_down_out(cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| this.release_point_editor(cx)))
            .child(self.mesh_point_list.clone());
        let palette = vec![
            page_kit::setting(look, "Palette", self.mesh_page.palette_selector.clone()),
            page_kit::slider_setting(
                look,
                "Speed",
                &self.mesh_palette_speed_slider,
                format!("{:.1}/s", self.mesh_palette_speed),
            ),
            page_kit::setting(look, "Animate", self.mesh_palette_animate_button.clone()),
            page_kit::setting(look, "Background", self.background_stop.clone()),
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
            &self.mesh_page.grain_slider,
            format!("{:.3}", self.mesh_page.grain),
        )];
        page_kit::settings_panel(
            look,
            &self.mesh_page.settings,
            [
                page_kit::settings_group(look, "Renderer", None, renderer),
                mesh,
                page_kit::settings_group(look, "Points", None, vec![points.into_any_element()]),
                page_kit::settings_group(look, "Palette", None, palette),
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

    fn mesh_matrix(&self) -> PanelShell {
        let current = self.current_mesh_feature();
        let rows = Feature::ALL
            .iter()
            .map(|feature| MatrixRow {
                label: feature.label(),
                current: *feature == current,
                cells: MeshEngine::ALL
                    .iter()
                    .map(|engine| support(*engine, *feature, self.wide_output_available))
                    .collect(),
            })
            .collect();
        page_kit::renderer_matrix(
            &self.look,
            // Native GPUI has no mesh primitive, so it has no column; the lede says so.
            &MeshEngine::ALL.map(MeshEngine::label),
            self.mesh_page.engine.index(),
            rows,
            &self.mesh_page.stats,
            "Fps is measured while the palette animates. The CPU raster is not timed while it draws the compare half.",
        )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, size};
    use xgpui_luma::theme::ThemeMode;

    fn open_mesh(app: &mut TestAppContext, look: Arc<Look>) -> (Entity<GradientBuilder>, &mut gpui::VisualTestContext) {
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(look, cx));
        view.update(cx, |builder, cx| {
            builder.handle_top_tabs_event(&TabsEvent::Activate { tab_id: "mesh".into(), label: "mesh".into() }, cx)
        });
        cx.run_until_parked();
        (view, cx)
    }

    #[test]
    fn each_mesh_renderer_choice_draws_through_its_builder_path() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        let points = cx.update(|_, cx| view.read(cx).points.clone());
        for (engine, shader, p3) in [
            (MeshEngine::ShaderPaint, true, false),
            (MeshEngine::ShaderBrush, true, false),
            (MeshEngine::ShaderP3, true, true),
            (MeshEngine::Cpu, false, false),
        ] {
            let group = cx.update(|_, cx| view.read(cx).mesh_page.engine_group.clone());
            cx.update(|_, cx| crate::lab_controls::choose(&group, engine.index(), cx));
            cx.run_until_parked();
            view.update(cx, |builder, _| {
                assert_eq!(builder.mesh_page.engine, engine);
                assert_eq!((builder.mesh_shader_enabled, builder.mesh_p3), (shader, p3), "{engine:?}");
                assert_eq!(builder.points, points, "switching renderer never moves points");
            });
        }
    }

    #[test]
    fn shader_brush_draws_small_grids_and_says_why_it_falls_back_on_large_ones() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        view.update(cx, |builder, cx| builder.set_mesh_engine(MeshEngine::ShaderBrush, cx));
        for (grid, falls_back) in [("3x4", true), ("3x3", false), ("2x2", false), ("4x4", true)] {
            let selector = cx.update(|_, cx| view.read(cx).mesh_grid_selector.clone());
            selector.update(cx, |_, cx| cx.emit(SelectorEvent::Change { item_id: grid.into(), label: grid.into() }));
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            cx.update(|_, cx| {
                let fallback = &view.read(cx).mesh_page.brush_fallback;
                assert_eq!(fallback.is_some(), falls_back, "{grid}: {fallback:?}");
            });
        }
    }

    #[test]
    fn mesh_compare_draws_a_cpu_half_only_beside_a_shader() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        for (engine, compare, half) in [
            (MeshEngine::Cpu, true, false),
            (MeshEngine::ShaderPaint, false, false),
            (MeshEngine::ShaderPaint, true, true),
            (MeshEngine::ShaderBrush, true, true),
        ] {
            view.update(cx, |builder, cx| {
                builder.mesh_page.compare = compare;
                builder.set_mesh_engine(engine, cx);
            });
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("mesh-cpu-half").is_some(), half, "{engine:?}, compare {compare}");
        }
    }

    #[test]
    fn palette_selector_follows_cycle_and_jumps_to_a_palette() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        let selector = cx.update(|_, cx| view.read(cx).mesh_page.palette_selector.clone());
        selector.update(cx, |_, cx| cx.emit(SelectorEvent::Change { item_id: "3".into(), label: "Citrus".into() }));
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(view.read(cx).mesh_palette, 3));
        view.update(cx, |builder, cx| builder.cycle_mesh_palette(cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(view.read(cx).mesh_palette, 4);
            assert_eq!(selector.read(cx).selected_id().map(|id| id.to_string()), Some("4".to_string()));
        });
    }

    #[test]
    fn wheel_over_the_point_list_scrolls_the_settings_panel() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        cx.simulate_resize(size(px(1280.), px(1200.)));
        cx.run_until_parked();
        let row = cx.debug_bounds("color-stop-rows-item-1").expect("a point row");
        cx.simulate_event(gpui::ScrollEvent {
            position: row.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-120.))),
            ..Default::default()
        });
        cx.run_until_parked();
        // The list fits its rows and passes the wheel on; the panel around it scrolls.
        cx.update(|_, cx| assert!(view.read(cx).mesh_page.settings.vertical_offset() > px(0.)));
    }

    #[test]
    fn mesh_matrix_records_known_renderer_limits() {
        for (engine, feature, supported) in [
            (MeshEngine::Cpu, Feature::Transparent, true),
            (MeshEngine::ShaderPaint, Feature::Transparent, false),
            (MeshEngine::ShaderPaint, Feature::LargeGrid, true),
            (MeshEngine::ShaderBrush, Feature::LargeGrid, false),
            (MeshEngine::ShaderBrush, Feature::Folds, false),
            (MeshEngine::ShaderBrush, Feature::Grain, true),
            (MeshEngine::Cpu, Feature::WideOutput, false),
        ] {
            assert_eq!(support(engine, feature, true).1, supported, "{engine:?}");
        }
    }

    #[test]
    fn mesh_page_fits_in_both_themes_and_widths() {
        const SLOTS: [&str; 6] = [
            "gradient-mesh-crumb",
            "gradient-mesh-title",
            "gradient-mesh-hero",
            "gradient-mesh-caption",
            "gradient-mesh-section",
            "gradient-settings",
        ];
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut app = TestAppContext::single();
            let look = crate::theme::default_look();
            look.set_mode(mode);
            let (_view, cx) = open_mesh(&mut app, look);
            for width in [1280., 720.] {
                cx.simulate_resize(size(px(width), px(2400.)));
                cx.run_until_parked();
                for slot in SLOTS {
                    let bounds = cx.debug_bounds(slot).unwrap_or_else(|| panic!("{slot}"));
                    assert!(bounds.right() <= px(width), "{slot} overflows at {width}");
                }
                assert!(cx.debug_bounds("color-stop-rows-item-0").is_some(), "point rows");
                if width == 1280. {
                    // Beside the canvas, the settings panel ends with it and scrolls the long point list.
                    let (settings, canvas) =
                        (cx.debug_bounds("gradient-settings").unwrap(), cx.debug_bounds("mesh-canvas").unwrap());
                    assert!((settings.bottom() - canvas.bottom()).abs() < px(1.), "{settings:?} vs {canvas:?}");
                }
            }
        }
    }
}

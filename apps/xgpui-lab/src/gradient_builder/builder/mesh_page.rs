//! Mesh workshop with draggable points, editable palettes, and a CPU comparison.
mod variations;
use variations::{MeshSnapshot, Variation};
use super::page_kit::{self, MatrixRow, Stats};
use super::*;
use gpui::{AnyElement, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use xgpui_luma::controls::switch::Switch;
use super::super::paint::rasterize_mesh_gradient_preview;
use super::mesh::{MESH_PALETTE_NAMES, preview_mesh_cache_key};
use crate::{
    screen::{Hero, LabScreen, PanelShell, TextRole, control_row, text},
    gradient_builder::toolbar,
    lab_controls::Choice,
    language::ui,
};

pub(super) const CANVAS_HEIGHT: f32 = 500.0;

/// Who draws the mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MeshEngine {
    /// Coons patches rasterized on the CPU.
    Cpu,
    /// xgpui-shader's `MeshGradient`: Hermite patches in a shader paint.
    ShaderPaint,
    /// xgpui-shader's Hermite mesh brush: one main pass, up to 3 × 3, optional grain.
    ShaderBrush,
    /// `MeshGradient` presented as Display P3 on a wide output.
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
/// bends (it gets full-length tangents, see `brush_mesh_grid`).
fn support(engine: MeshEngine, feature: Feature, wide_available: bool) -> (&'static str, bool) {
    use Feature::*;
    use MeshEngine::*;
    match (engine, feature) {
        (Cpu, SmallGrid | LargeGrid) => ("Coons patches", true),
        (Cpu, Folds) => ("draws them", true),
        (Cpu, Transparent) => ("yes", true),
        (Cpu, Grain) => ("no", false),
        (ShaderPaint | ShaderP3, SmallGrid | LargeGrid) => ("Hermite mesh", true),
        (ShaderPaint | ShaderP3, Folds) => ("draws them", true),
        (ShaderPaint | ShaderP3 | ShaderBrush, Transparent) => ("opaque only", false),
        (ShaderPaint | ShaderP3, Grain) => ("no", false),
        (ShaderPaint | ShaderBrush, WideOutput) => ("no", false),
        (Cpu | ShaderP3, WideOutput) if MeshOutput::SUPPORTED && wide_available => ("yes", true),
        (Cpu | ShaderP3, WideOutput) => ("not on this display", false),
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
    cpu_image: Option<(PreviewImageCacheKey, Arc<RenderImage>, f32)>,
    renderer: Choice,
    pub(super) editor: workshop::PointEditor,
    benchmarks: Entity<Button<bool>>,
    variations: Vec<Variation>,
    previous: Option<MeshSnapshot>,
    save: Entity<Button>,
    undo: Entity<Button>,
    compare_switch: Switch,
    grain_slider: Entity<SliderControl>,
}

impl MeshPage {
    pub fn new(look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let renderer = Choice::new(
            "mesh-renderer",
            "Renderer",
            look,
            MeshEngine::ALL.map(|e| e.label().to_owned()).into(),
            0,
            cx,
            |lab, i, cx| lab.set_mesh_engine(MeshEngine::ALL[i], cx),
        );
        let editor = workshop::PointEditor::new("mesh-preview", "mesh-inspect", "mesh-swatch", look, cx);
        let benchmarks = workshop::benchmarks("mesh-bench", look, cx, |lab| &lab.mesh_page.benchmarks);
        let save = crate::theme::icon_button("mesh-save", LucideIcon::Plus)
            .look(look)
            .outline()
            .with_template_modifier(|row, _| row.debug_selector(|| "mesh-save".into()))
            .on_activate(cx, GradientBuilder::save_mesh)
            .spawn(cx)
            .tooltip(Tooltip::new(ui("Save variation")), cx);
        save.update(cx, |b, cx| b.set_aria_label(Some(ui("Save variation")), cx));
        let undo = radix::Button::new("mesh-undo")
            .look(look)
            .outline()
            .lab_label("Undo switch")
            .with_template_modifier(|row, _| row.debug_selector(|| "mesh-undo".into()))
            .on_activate(cx, |lab, cx| {
                if let Some(mesh) = lab.mesh_page.previous.take() {
                    lab.load_mesh(mesh, cx);
                }
            })
            .spawn(cx);
        let compare_switch = radix::Switch::new("mesh-compare-cpu")
            .look(look)
            .lab_label("Compare with CPU raster")
            .checked(false)
            .enabled(false)
            .on_value_changed(cx, |this: &mut GradientBuilder, on, cx| {
                this.mesh_page.compare = on;
                cx.notify();
            })
            .spawn(cx);
        let grain_slider = radix::Slider::new("mesh-grain").look(look).range(0.0..0.1).step(0.005).value(0.0).spawn(cx);
        cx.subscribe(&grain_slider, |this: &mut GradientBuilder, _, event: &SliderEvent, cx| {
            if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                this.mesh_page.grain = *value;
                cx.notify();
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
            renderer,
            editor,
            benchmarks,
            save,
            undo,
            previous: None,
            variations: Variation::presets(look, cx),
            compare_switch,
            grain_slider,
        }
    }

    /// Whether the CPU half of the split is shown: comparing the CPU raster with itself shows nothing.
    pub fn split(&self) -> bool {
        self.compare && self.engine != MeshEngine::Cpu
    }
}

impl GradientBuilder {
    /// Keep the Coons raster on the CPU. Shader paint has separate sRGB and P3 entries.
    pub(super) fn set_mesh_p3(&mut self, on: bool, cx: &mut Context<Self>) {
        match self.mesh_page.engine {
            MeshEngine::Cpu => {
                self.mesh_p3 = on;
                let _ = self.ensure_preview_image_cache(self.preview_size, cx);
                cx.notify();
            }
            MeshEngine::ShaderPaint | MeshEngine::ShaderP3 => {
                let engine = if on {
                    MeshEngine::ShaderP3
                } else {
                    MeshEngine::ShaderPaint
                };
                self.set_mesh_engine(engine, cx);
            }
            MeshEngine::ShaderBrush => {}
        }
    }

    pub(super) fn set_mesh_engine(&mut self, engine: MeshEngine, cx: &mut Context<Self>) {
        self.mesh_page.engine = engine;
        self.mesh_page.renderer.selector.update(cx, |selector, cx| {
            selector.set_selected_id(engine.index().to_string(), cx);
        });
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
        self.mesh_p3_switch.update(cx, |switch, cx| {
            switch.set_enabled(MeshOutput::SUPPORTED && engine != MeshEngine::ShaderBrush, cx);
            switch.set_data(p3, cx);
        });
        self.render_task = None;
        let _ = self.ensure_preview_image_cache(self.preview_size, cx);
        cx.notify();
    }

    pub(super) fn mesh_guides(&self) -> bool {
        self.mesh_controls_visible && !self.mesh_page.editor.preview
    }

    pub(super) fn reset_mesh_workshop(&mut self, cx: &mut Context<Self>) {
        if self.mesh_palette_animation {
            self.toggle_mesh_animation(cx);
        }
        self.dismiss_point_popup(cx);
        self.mesh_page.previous = None;
        self.export_status = None;
        self.mesh_palette_speed = 0.5;
        self.mesh_palette_speed_slider.update(cx, |slider, cx| slider.set_value(0.5, cx));
        self.set_mesh_adjustments(Default::default(), 0., cx);
        self.reset_mesh_state(cx);
    }

    pub(super) fn toggle_mesh_animation(&mut self, cx: &mut Context<Self>) {
        self.dismiss_point_popup(cx);
        self.mesh_palette_animation = !self.mesh_palette_animation;
        if self.mesh_palette_animation {
            self.mesh_page.previous = Some(self.mesh_snapshot());
        }
        self.mesh_palette_last_frame = Instant::now();
    }

    /// Record the active renderer's cost for the matrix.
    pub(super) fn record_mesh_stats(&mut self) {
        let raster_ms = (self.mesh_page.engine == MeshEngine::Cpu).then_some(self.last_render_ms).flatten();
        self.mesh_page.stats[self.mesh_page.engine.index()] =
            Some(Stats { cpu_ms: self.mesh_metrics.cpu_ms, fps: self.mesh_metrics.fps, raster_ms });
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
            self.mesh_guides(),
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

    pub(super) fn render_mesh_page(
        &mut self,
        canvas: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.mesh_page.editor.preview {
            self.mesh_page.editor.preview_controls.restore_focus(window, cx);
        }
        let page = &self.mesh_page;
        let actions = control_row()
            .gap_2()
            .child(div().debug_selector(|| "mesh-p3-switch".into()).child(self.mesh_p3_switch.clone()))
            .child(self.mesh_reset_button.clone())
            .child(page.editor.preview_controls.button.clone());
        let inspect = self.point_inspect_button(Self::mesh_inspector, window, cx);
        let toolbar = control_row()
            .gap_2()
            .justify_between()
            .child(page_kit::setting(&self.look, "Grid", self.mesh_grid_selector.clone()))
            .child(page_kit::setting(&self.look, "Aspect", self.mesh_aspect_ratio_selector.clone()))
            .child(toolbar::saturation(
                &self.look,
                &self.saturation_slider,
                self.image_adjustments.saturation,
                "mesh-saturation",
            ))
            .child(div().debug_selector(|| "point-visibility".into()).child(self.visibility_button.clone()))
            .child(
                control_row()
                    .gap_2()
                    .child(page_kit::setting(&self.look, "Renderer", page.renderer.selector.clone()))
                    .child(inspect),
            );
        let colors = if self.mesh_palette_animation {
            toolbar::slider(
                &self.look,
                "Speed",
                &self.mesh_palette_speed_slider,
                format!("{:.1}/s", self.mesh_palette_speed),
                "mesh-speed",
            )
        } else {
            self.point_swatches(cx)
        };
        let hero = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(toolbar)
            .child(div().w_full().h(px(CANVAS_HEIGHT)).flex_shrink_0().child(canvas).when(
                !page.editor.preview,
                |stage| {
                    self.palette_player
                        .bar(self.mesh_palette_animation, "Animate palette")
                        .editor()
                        .stop()
                        .attach(stage)
                },
            ))
            .child(control_row().justify_between().child(colors).child(self.export_button()))
            .child(self.mesh_variations(cx));
        let caption = self.export_status.clone().unwrap_or_else(|| {
            format!(
                "{} points · {} grid · {} · {:.0} × {:.0} · {}",
                self.points.len(),
                self.mesh_grid_preset.label(),
                page.engine.label(),
                self.preview_size.width.as_f32(),
                self.preview_size.height.as_f32(),
                self.output_status()
            )
        });
        let mut screen = LabScreen::new("gradient-mesh", self.look.clone())
            .crumb("Gradients", "Mesh")
            .title("Mesh")
            .title_actions(actions)
            .lede(if self.mesh_palette_animation {
                "Save the current frame with + or stop to edit its colors. Undo switch restores the starting mesh."
            } else {
                "Drag a point to reshape the mesh. Click a point or swatch to edit its color."
            })
            .hero(Hero::full(hero))
            .caption(caption)
            .section(control_row().child(page.benchmarks.clone()));
        if self.mesh_p3 {
            screen = screen.notice(crate::display_output::clamp_warning(&window.color_status()));
        }
        if let Some(reason) = &page.brush_fallback {
            screen = screen
                .notice(Some(format!("Shader paint is drawing this mesh. Shader brush could not draw it ({reason}).")));
        }
        if *page.benchmarks.read(cx).data() {
            screen = screen.section_panel(self.mesh_matrix());
        }
        screen.into_any_element()
    }

    fn mesh_inspector(&self) -> Div {
        let look = &self.look;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(text(look, TextRole::Name, "Renderer"))
            .child(self.mesh_page.compare_switch.clone())
            .when(self.mesh_page.engine == MeshEngine::ShaderBrush, |panel| {
                panel.child(page_kit::slider_setting(
                    look,
                    "Grain",
                    &self.mesh_page.grain_slider,
                    format!("{:.3}", self.mesh_page.grain),
                ))
            })
            .child(text(look, TextRole::Name, "Adjust"))
            .child(page_kit::slider_setting(
                look,
                "Vibrance",
                &self.vibrance_slider,
                format!("{:+.0}", self.image_adjustments.vibrance),
            ))
            .child(text(look, TextRole::Name, "Background"))
            .child(self.background_stop.clone())
            .when(!self.mesh_palette_animation, |panel| {
                panel.child(text(look, TextRole::Name, "Points")).child(self.mesh_point_list.clone())
            })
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
            // Native GPUI has no mesh primitive.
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
            builder.handle_top_tabs_event(&TabsEvent::Activate { item_id: "mesh".into(), label: "mesh".into() }, cx)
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
            let group = cx.update(|_, cx| view.read(cx).mesh_page.renderer.clone());
            cx.update(|_, cx| group.select(engine.index(), cx));
            cx.run_until_parked();
            view.update(cx, |builder, _| {
                assert_eq!(builder.mesh_page.engine, engine);
                assert_eq!((builder.mesh_shader_enabled, builder.mesh_p3), (shader, p3), "{engine:?}");
                assert_eq!(builder.points, points, "switching renderer never moves points");
            });
        }
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn mesh_p3_switch_preserves_edits_and_tracks_the_renderer() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        cx.update(|w, _| w.activate_window());
        cx.simulate_resize(size(px(1100.), px(1200.)));
        let original = view.update(cx, |lab, _| {
            lab.points[5].color = ColorValue::display_p3(1., 0., 0., 1.);
            lab.points[5].u = 0.4;
            lab.mesh_snapshot()
        });
        cx.run_until_parked();
        let selector = view.update(cx, |lab, _| lab.mesh_page.renderer.clone());
        use MeshEngine::*;
        for (from, expected, requested) in [
            (Cpu, Cpu, true),
            (ShaderPaint, ShaderP3, true),
            (ShaderP3, ShaderPaint, false),
            (ShaderBrush, ShaderBrush, false),
        ] {
            cx.update(|_, cx| selector.select(from.index(), cx));
            cx.run_until_parked();
            click(cx, "mesh-p3-switch");
            view.update(cx, |lab, cx| {
                assert_eq!(lab.mesh_page.engine, expected);
                assert_eq!(selector.selector.read(cx).selected_id().unwrap().as_str(), expected.index().to_string());
                assert_eq!(*lab.mesh_p3_switch.read(cx).data(), requested);
                assert_eq!(lab.mesh_p3, requested);
                assert_eq!(
                    lab.output_status(),
                    if requested {
                        "sRGB (Display P3 unavailable)"
                    } else {
                        "sRGB"
                    }
                );
                lab.wide_output_available = true;
                assert_eq!(lab.mesh_p3_active(), requested);
                assert!(lab.mesh_snapshot() == original);
                lab.wide_output_available = false;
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
            selector.update(cx, |_, cx| {
                cx.emit(SelectorEvent::SelectionChanged { item_id: grid.into(), label: grid.into() })
            });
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

    fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
        let at = cx.debug_bounds(selector).expect(selector).center();
        cx.simulate_click(at, Default::default());
        cx.run_until_parked();
    }

    #[test]
    fn point_clicks_open_a_bounded_picker_and_dragging_only_moves_the_point() {
        use gpui::{Focusable, MouseButton, point};
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        cx.update(|w, _| w.activate_window());
        cx.simulate_resize(size(px(1050.), px(1100.)));
        cx.run_until_parked();
        let from = cx.debug_bounds("mesh-handle-5").unwrap().center();
        let to = from + point(px(35.), px(25.));
        let original = view.update(cx, |lab, _| lab.points[5]);
        cx.simulate_mouse_down(from, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_up(to, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("mesh-point-picker").is_none());
        assert_ne!(view.update(cx, |lab, _| lab.points[5].u), original.u);
        for (trigger, i) in [("mesh-handle-0", 0), ("mesh-swatch-11", 11)] {
            click(cx, trigger);
            view.update(cx, |lab, _| assert_eq!(lab.selected_point, Some(i)));
            let picker = cx.debug_bounds("mesh-point-picker").expect(trigger);
            assert!(picker.left() >= px(0.) && picker.right() <= px(1050.));
            assert!(picker.top() >= px(0.) && picker.bottom() <= px(1100.));
            if i == 0 {
                cx.simulate_keystrokes("escape");
            } else {
                let preview = view.update(cx, |lab, cx| lab.mesh_page.editor.preview_controls.button.focus_handle(cx));
                cx.update(|window, cx| window.focus(&preview, cx));
            }
            cx.run_until_parked();
            assert!(cx.debug_bounds("mesh-point-picker").is_none(), "picker still open for {trigger}");
        }
        cx.simulate_resize(size(px(720.), px(480.)));
        cx.run_until_parked();
        click(cx, "mesh-inspect");
        let inspector = cx.debug_bounds("mesh-inspector").unwrap();
        assert!(inspector.left() >= px(0.) && inspector.right() <= px(720.));
        assert!(inspector.top() >= px(0.) && inspector.bottom() <= px(480.));
        assert!(!inspector.contains(&cx.debug_bounds("mesh-inspect").unwrap().center()));
        click(cx, "mesh-inspect");
        assert!(cx.debug_bounds("mesh-inspector").is_none());
    }

    #[test]
    fn palette_switch_preserves_shape_and_saved_mesh_restores_the_complete_edit() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        cx.simulate_resize(size(px(1200.), px(1400.)));
        view.update(cx, |lab, cx| {
            lab.points[5].u = 0.25;
            lab.points[5].color = ColorValue::display_p3(1., 0.1, 0.2, 1.);
            lab.image_adjustments.saturation = -25.;
            lab.mesh_page.grain = 0.04;
            lab.background = ColorValue::srgb(0.1, 0.2, 0.3, 1.);
            cx.notify();
        });
        cx.run_until_parked();
        let saved = view.update(cx, |lab, _| lab.mesh_snapshot());
        click(cx, "mesh-save");
        click(cx, "mesh-variation-3");
        view.update(cx, |lab, _| {
            assert_eq!(lab.mesh_palette, 3);
            assert_eq!(lab.points[5].u, 0.25);
            assert_eq!(lab.image_adjustments.saturation, -25.);
            assert!(lab.mesh_snapshot() != saved);
        });
        click(cx, "mesh-undo");
        view.update(cx, |lab, cx| {
            assert!(lab.mesh_snapshot() == saved);
            lab.handle_mesh_grid_event(
                &SelectorEvent::SelectionChanged { item_id: "2x2".into(), label: "2 x 2".into() },
                cx,
            );
            lab.image_adjustments.saturation = 10.;
            lab.mesh_page.grain = 0.;
        });
        cx.run_until_parked();
        click(cx, "mesh-variation-5");
        view.update(cx, |lab, cx| {
            assert!(lab.mesh_snapshot() == saved);
            assert_eq!(lab.point_ids.len(), 12);
            assert_eq!(lab.mesh_grid_selector.read(cx).selected_id().map(|id| id.as_ref()), Some("3x4"));
            assert!(!lab.mesh_page.save.read(cx).is_enabled());
        });
    }

    #[test]
    fn animated_variations_capture_a_frame_and_reset_stops_playback() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        view.update(cx, |lab, cx| {
            let original = lab.mesh_snapshot();
            lab.toggle_mesh_animation(cx);
            lab.advance_mesh_palette(0.7);
            let frame = lab.mesh_snapshot();
            assert!(frame != original);
            lab.save_mesh(cx);
            lab.advance_mesh_palette(0.4);
            lab.recall_mesh(MESH_PALETTE_NAMES.len(), cx);
            assert!(!lab.mesh_palette_animation);
            assert!(lab.mesh_snapshot() == frame);
            lab.toggle_mesh_animation(cx);
            lab.image_adjustments.saturation = 25.;
            lab.reset_mesh_workshop(cx);
            assert!(!lab.mesh_palette_animation);
            assert!(lab.mesh_snapshot() == original);
        });
    }

    #[test]
    fn mesh_preview_hides_guides_and_comparison_then_restores_the_editor() {
        let mut app = TestAppContext::single();
        let (view, cx) = open_mesh(&mut app, crate::theme::default_look());
        cx.update(|w, _| w.activate_window());
        cx.simulate_resize(size(px(1100.), px(1200.)));
        cx.run_until_parked();
        click(cx, "mesh-bench");
        for engine in [MeshEngine::Cpu, MeshEngine::ShaderP3, MeshEngine::ShaderBrush] {
            view.update(cx, |lab, cx| {
                assert!(*lab.mesh_page.benchmarks.read(cx).data());
                lab.set_mesh_engine(engine, cx);
                lab.mesh_page.compare = true;
                lab.mesh_aspect_ratio_preset = MeshAspectRatioPreset::OneByOne;
            });
            cx.run_until_parked();
            let editor = view.update(cx, |lab, _| lab.preview_size);
            assert_eq!(editor.width, editor.height);
            click(cx, "mesh-preview");
            assert!(cx.debug_bounds("mesh-preview-artwork").is_some());
            assert!(cx.debug_bounds("mesh-cpu-half").is_none());
            assert!(cx.debug_bounds("mesh-handle-0").is_none());
            view.update(cx, |lab, _| assert!(!lab.mesh_guides()));
            if engine == MeshEngine::Cpu {
                click(cx, "gradient-close-preview");
            } else {
                cx.simulate_keystrokes("escape");
                cx.run_until_parked();
            }
            assert!(cx.debug_bounds("mesh-preview-artwork").is_none());
            assert_eq!(cx.debug_bounds("mesh-cpu-half").is_some(), engine != MeshEngine::Cpu);
            view.update(cx, |lab, _| {
                assert!(lab.mesh_guides());
                assert_eq!(lab.preview_size, editor);
            });
        }
    }

    #[test]
    fn mesh_matrix_records_known_renderer_limits() {
        for engine in MeshEngine::ALL {
            assert!(!support(engine, Feature::WideOutput, false).1);
        }
        for (engine, feature, supported) in [
            (MeshEngine::Cpu, Feature::Transparent, true),
            (MeshEngine::ShaderPaint, Feature::Transparent, false),
            (MeshEngine::ShaderPaint, Feature::LargeGrid, true),
            (MeshEngine::ShaderBrush, Feature::LargeGrid, false),
            (MeshEngine::ShaderBrush, Feature::Folds, false),
            (MeshEngine::ShaderBrush, Feature::Grain, true),
            (MeshEngine::Cpu, Feature::WideOutput, MeshOutput::SUPPORTED),
            (MeshEngine::ShaderP3, Feature::WideOutput, MeshOutput::SUPPORTED),
            (MeshEngine::ShaderBrush, Feature::WideOutput, false),
        ] {
            assert_eq!(support(engine, feature, true).1, supported, "{engine:?}");
        }
    }

    #[test]
    fn mesh_page_fits_in_both_themes_and_widths() {
        const SLOTS: [&str; 10] = [
            "gradient-mesh-crumb",
            "gradient-mesh-title",
            "gradient-mesh-hero",
            "gradient-mesh-caption",
            "gradient-mesh-section",
            "mesh-canvas",
            "mesh-saturation",
            "mesh-p3-switch",
            "mesh-swatch-11",
            "mesh-bench",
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
                assert!(cx.debug_bounds("gradient-settings").is_none());
                assert!(cx.debug_bounds("mesh-inspector").is_none());
                assert!(cx.debug_bounds("mesh-point-picker").is_none());
                let canvas = cx.debug_bounds("mesh-canvas").unwrap();
                let hero = cx.debug_bounds("gradient-mesh-hero").unwrap();
                assert!((canvas.size.width - hero.size.width).abs() < px(1.));
            }
        }
    }
}

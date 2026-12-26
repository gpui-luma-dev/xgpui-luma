//! Linear workshop. The stop bar owns the editable colors and positions.
//! The picker and inspector share the same stop controls, shown one at a time.

mod variations;
pub(super) use variations::initial_stops;

use super::*;
use super::page_kit::{self, MatrixRow, Stats};
use crate::{
    gradient_builder::{preview::GradientPreview, toolbar},
    lab_controls::Choice,
    language::ui,
    screen::{Hero, LabScreen, PanelShell, TextRole, control_row, text},
};
use gpui::{AnyElement, Div, IntoElement, ParentElement, Styled, Window, div, point, prelude::*, px};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::infra::ElementExt;
use xgpui_luma_color::ColorSwatchData;
use variations::{Gradient, Variation};

pub(super) const CANVAS_HEIGHT: f32 = 460.0;

/// The shared preview frame reserves padding and room for Mesh's point handles on every side.
/// Linear has no handles, so its frame extends by this much to fill the canvas exactly.
pub(super) const FRAME_INSET: f32 = super::mesh::MESH_PREVIEW_PADDING + super::mesh::MESH_HANDLE_SIZE * 0.5;

/// Who draws the canvas. Each maps onto an existing builder path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Engine {
    /// GPUI quads: a native two-stop gradient quad, bands for more stops, sampled quads otherwise.
    Native,
    /// A CPU-rasterized image, on the UI thread or a background thread.
    Cpu,
    ShaderPaint,
    ShaderBrush,
    /// The Display P3 shader; sRGB when the window has no wide output.
    ShaderP3,
}

impl Engine {
    pub const ALL: [Self; 5] = [Self::Native, Self::Cpu, Self::ShaderPaint, Self::ShaderBrush, Self::ShaderP3];

    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "Native GPUI",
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

/// A feature the matrix compares.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Feature {
    LinearTwo,
    LinearMany,
    Radial,
    Conic,
    WideOutput,
    OffThread,
}

impl Feature {
    const ALL: [Self; 6] =
        [Self::LinearTwo, Self::LinearMany, Self::Radial, Self::Conic, Self::WideOutput, Self::OffThread];

    fn label(self) -> &'static str {
        match self {
            Self::LinearTwo => "Linear, 2 stops",
            Self::LinearMany => "Linear, 3+ stops",
            Self::Radial => "Radial",
            Self::Conic => "Conic",
            Self::WideOutput => "Display P3 output",
            Self::OffThread => "Work off the UI thread",
        }
    }
}

/// How a renderer handles a feature: the cell's words, and whether it is supported as asked.
fn support(engine: Engine, feature: Feature, wide_available: bool) -> (&'static str, bool) {
    use Engine::*;
    use Feature::*;
    match (engine, feature) {
        (Native, LinearTwo) => ("GPU gradient quad", true),
        (Native, LinearMany) => ("a quad per segment at 0/90/180/270°, else an 8 px grid of flat quads", false),
        (Native, Radial | Conic) => ("8 px grid of flat quads", false),
        (Native, WideOutput) => ("no", false),
        (Native, OffThread) => ("no", false),
        (Cpu, LinearTwo | LinearMany | Radial | Conic) => ("raster image", true),
        (Cpu, WideOutput) => ("no, 8-bit sRGB", false),
        (Cpu, OffThread) => ("with Background thread", true),
        (ShaderPaint, WideOutput) | (ShaderBrush, WideOutput) => ("no", false),
        (ShaderPaint, _) => ("GPU", true),
        (ShaderBrush, LinearTwo | Radial) => ("GPU", true),
        (ShaderBrush, LinearMany) => ("up to 3 stops", false),
        (ShaderBrush, Conic) => ("no", false),
        (ShaderBrush, OffThread) => ("GPU", true),
        (ShaderP3, WideOutput) if !wide_available => ("not on this display", false),
        (ShaderP3, _) => ("GPU", true),
    }
}

/// What native GPUI paints for a gradient, as `paint_gradient_preview` decides it. A GPUI
/// gradient quad takes two stops and is only split into segments along an axis; anything else
/// is a grid of flat quads, one color each, which shows as steps.
fn native_strategy(kind: GradientType, stops: usize, angle: f32) -> &'static str {
    let on_axis = angle.rem_euclid(90.0) < f32::EPSILON;
    match (kind, stops) {
        (_, 0 | 1) => "solid quad",
        (GradientType::Linear, 2) => "gradient quad",
        (GradientType::Linear, _) if on_axis => "a gradient quad per segment",
        _ => "8 px grid of flat quads",
    }
}

/// The Linear page's own controls and state.
pub(super) struct LinearPage {
    pub engine: Engine,
    pub compare: bool,
    cpu_background: bool,
    stats: [Option<Stats>; 5],
    renderer: Choice,
    pub(super) preview: bool,
    stop_focus: gpui::FocusHandle,
    pub(super) focus_editor: bool,
    angle_drag: Option<(gpui::Point<Pixels>, gpui::Point<Pixels>)>,
    pub(super) inspecting: bool,
    inspect: Entity<Button>,
    inspect_bounds: Bounds<Pixels>,
    pub(super) preview_controls: GradientPreview<GradientBuilder>,
    reset: Entity<Button>,
    benchmarks: Entity<Button<bool>>,
    swatches: Vec<Entity<Button<ColorSwatchData>>>,
    variations: Vec<Variation>,
    previous: Option<Gradient>,
    undo: Entity<Button>,
    save: Entity<Button>,
    background_switch: Switch,
    compare_switch: Switch,
}

impl LinearPage {
    pub fn new(look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let renderer = Choice::new(
            "gradient-renderer",
            "Renderer",
            look,
            Engine::ALL.map(|e| e.label().to_owned()).into(),
            0,
            cx,
            |lab, i, cx| lab.set_engine(Engine::ALL[i], cx),
        );
        let inspect = radix::Button::new("linear-inspect")
            .look(look)
            .outline()
            .lab_label("Inspect")
            .with_template_modifier(|row, _| row.debug_selector(|| "linear-inspect".into()))
            .on_activate(cx, |lab, cx| {
                let open = !lab.linear.inspecting;
                lab.dismiss_linear_editor(cx);
                lab.linear.inspecting = open;
                cx.notify();
            })
            .spawn(cx);
        let preview_controls = GradientPreview::new("linear-preview", look, cx, |lab, open, cx| {
            if open {
                lab.dismiss_linear_editor(cx);
            }
            lab.linear.preview = open;
        });
        let undo = radix::Button::new("linear-undo")
            .look(look)
            .outline()
            .lab_label("Undo switch")
            .with_template_modifier(|row, _| row.debug_selector(|| "linear-undo".into()))
            .on_activate(cx, |lab, cx| {
                if let Some(gradient) = lab.linear.previous.take() {
                    lab.load_linear(gradient, cx);
                }
            })
            .spawn(cx);
        let reset = crate::theme::icon_button("linear-reset", LucideIcon::RotateCcw)
            .look(look)
            .ghost()
            .gray()
            .on_activate(cx, GradientBuilder::reset_linear)
            .spawn(cx)
            .tooltip(Tooltip::new(ui("Reset")), cx);
        reset.update(cx, |b, cx| b.set_aria_label(Some(ui("Reset")), cx));
        let save = crate::theme::icon_button("linear-save", LucideIcon::Plus)
            .look(look)
            .outline()
            .with_template_modifier(|row, _| row.debug_selector(|| "linear-save".into()))
            .on_activate(cx, GradientBuilder::save_linear)
            .spawn(cx)
            .tooltip(Tooltip::new(ui("Save variation")), cx);
        save.update(cx, |b, cx| b.set_aria_label(Some(ui("Save variation")), cx));
        let benchmarks = workshop::benchmarks("linear-bench", look, cx, |lab| &lab.linear.benchmarks);
        let swatches = workshop::swatches("linear-swatch", stops::STOP_LIMITS.1, cx, |lab, index, cx| {
            if let Some(&(id, _, _)) = lab.ordered_stop_rows(cx).get(index) {
                lab.select_stop_row(id, cx);
                lab.open_stop_editor(id, cx);
            }
        });
        let background_switch = radix::Switch::new("gradient-cpu-background")
            .look(look)
            .lab_label("Background thread")
            .checked(false)
            .enabled(false)
            .on_value_changed(cx, |this: &mut GradientBuilder, on, cx| {
                this.linear.cpu_background = on;
                this.set_engine(this.linear.engine, cx);
            })
            .spawn(cx);
        let compare_switch = radix::Switch::new("gradient-compare-native")
            .look(look)
            .lab_label("Compare with native")
            .checked(false)
            .enabled(false)
            .on_value_changed(cx, |this: &mut GradientBuilder, on, cx| {
                this.linear.compare = on;
                cx.notify();
            })
            .spawn(cx);
        Self {
            engine: Engine::Native,
            compare: false,
            cpu_background: false,
            stats: [None; 5],
            renderer,
            preview: false,
            stop_focus: cx.focus_handle(),
            focus_editor: false,
            angle_drag: None,
            inspecting: false,
            inspect,
            inspect_bounds: Bounds::default(),
            preview_controls,
            reset,
            benchmarks,
            swatches,
            variations: Variation::presets(look, cx),
            previous: None,
            save,
            undo,
            background_switch,
            compare_switch,
        }
    }

    /// Whether the native half of the split is shown: comparing native with itself shows nothing.
    pub fn split(&self) -> bool {
        self.compare && self.engine != Engine::Native
    }
}

impl GradientBuilder {
    /// Draw with `engine`, through the hidden renderer selector and P3 switch.
    pub(super) fn set_engine(&mut self, engine: Engine, cx: &mut Context<Self>) {
        self.linear.engine = engine;
        self.linear.background_switch.update(cx, |switch, cx| switch.set_enabled(engine == Engine::Cpu, cx));
        self.linear.compare_switch.update(cx, |switch, cx| switch.set_enabled(engine != Engine::Native, cx));
        let id = match engine {
            Engine::Native => "quads",
            Engine::Cpu if self.linear.cpu_background => "render_async",
            Engine::Cpu => "render",
            Engine::ShaderPaint | Engine::ShaderP3 => "shader_paint",
            Engine::ShaderBrush => "shader_brush",
        };
        self.renderer_selector.update(cx, |selector, cx| {
            selector.set_selected_id(id, cx);
        });
        self.handle_renderer_event(&SelectorEvent::SelectionChanged { item_id: id.into(), label: id.into() }, cx);
        let p3 = engine == Engine::ShaderP3;
        self.preview_p3 = p3;
        self.p3_switch.update(cx, |switch, cx| switch.set_data(p3, cx));
        cx.notify();
    }

    /// Record the active renderer's cost for the matrix.
    pub(super) fn record_engine_stats(&mut self) {
        let raster_ms = matches!(self.active_preview_strategy, "render (sync)" | "render (async)")
            .then_some(self.last_render_ms)
            .flatten();
        self.linear.stats[self.linear.engine.index()] =
            Some(Stats { cpu_ms: self.preview_metrics.cpu_ms, fps: self.preview_metrics.fps, raster_ms });
    }

    /// What native GPUI uses for the current gradient, for the split's label.
    pub(super) fn native_strategy(&self, stops: usize) -> &'static str {
        native_strategy(self.gradient_type, stops, self.rotation_deg)
    }

    fn current_feature(&self, stops: usize) -> Feature {
        match self.gradient_type {
            GradientType::Linear if stops <= 2 => Feature::LinearTwo,
            GradientType::Linear => Feature::LinearMany,
            GradientType::Radial => Feature::Radial,
            GradientType::Conic => Feature::Conic,
        }
    }

    pub(super) fn stop_rotation(&mut self, _cx: &mut Context<Self>) {
        self.angle_animation = false;
    }

    pub(super) fn dismiss_linear_editor(&mut self, cx: &mut Context<Self>) {
        self.linear.angle_drag = None;
        self.linear.focus_editor = false;
        self.linear.inspecting = false;
        self.selected_stop = None;
        self.stop_list.update(cx, |list, cx| {
            list.open_editor(None, cx);
            list.select(None, cx);
        });
        cx.notify();
    }

    /// The gesture sets a clockwise angle from vertical. A click by itself only
    /// dismisses the picker, and playback owns the angle while it is running.
    pub(super) fn angle_gesture(&self, surface: gpui::Stateful<Div>, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, canvas};
        if self.angle_animation || self.gradient_type == GradientType::Radial {
            return surface;
        }
        surface
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|lab, event: &MouseDownEvent, _, _| {
                    lab.linear.angle_drag = Some((event.position, event.position));
                }),
            )
            .on_mouse_move(cx.listener(|lab, event: &MouseMoveEvent, _, cx| {
                let Some((start, _)) = lab.linear.angle_drag else {
                    return;
                };
                if event.pressed_button != Some(MouseButton::Left) {
                    lab.end_angle_drag(cx);
                    return;
                }
                let delta = event.position - start;
                let dx = delta.x.as_f32();
                let dy = delta.y.as_f32();
                if dx.hypot(dy) < 4. {
                    return;
                }
                let angle = dx.atan2(-dy).to_degrees().round().rem_euclid(360.);
                lab.linear.angle_drag = Some((start, event.position));
                lab.rotation_deg = angle;
                lab.rotation_slider.update(cx, |slider, cx| slider.set_value(angle, cx));
                let _ = lab.ensure_preview_image_cache(lab.preview_size, cx);
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|lab, _, _, cx| lab.end_angle_drag(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|lab, _, _, cx| lab.end_angle_drag(cx)))
            .when_some(self.linear.angle_drag.filter(|(a, b)| a != b), |surface, (start, end)| {
                surface.child(
                    div().absolute().inset_0().size_full().debug_selector(|| "linear-angle-guide".into()).child(
                        canvas(
                            |_, _, _| (),
                            move |_, _, window, _| {
                                let delta = end - start;
                                let angle = delta.y.as_f32().atan2(delta.x.as_f32());
                                for (width, color) in [(4., gpui::hsla(0., 0., 0., 0.65)), (2., gpui::white())] {
                                    let mut path = PathBuilder::stroke(px(width));
                                    path.move_to(start);
                                    path.line_to(end);
                                    for offset in [-0.5, 0.5] {
                                        path.move_to(
                                            end - point(
                                                px(12. * (angle + offset).cos()),
                                                px(12. * (angle + offset).sin()),
                                            ),
                                        );
                                        path.line_to(end);
                                    }
                                    if let Ok(path) = path.build() {
                                        window.paint_path(path, color);
                                    }
                                }
                            },
                        )
                        .size_full(),
                    ),
                )
            })
    }

    fn end_angle_drag(&mut self, cx: &mut Context<Self>) {
        if self.linear.angle_drag.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn render_linear_page(
        &mut self,
        canvas: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.linear.preview {
            self.linear.preview_controls.restore_focus(window, cx);
        }
        // A pointer drag keeps keyboard focus on the slider. A swatch opens
        // the same editor within the shared focus scope.
        let opening = std::mem::take(&mut self.linear.focus_editor);
        if self.stop_list.read(cx).held_editor().is_some() && !self.linear.stop_focus.contains_focused(window, cx) {
            if opening {
                window.focus(&self.linear.stop_focus, cx);
            } else {
                self.dismiss_linear_editor(cx);
            }
        }
        let stops = self.gradient_stops.read(cx).thumbs().len();
        let angled = self.gradient_type != GradientType::Radial;
        let title_actions = control_row()
            .gap_2()
            .child(self.linear.reset.clone())
            .child(self.linear.preview_controls.button.clone());
        let hero = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.linear_toolbar(window, cx))
            .child(
                div()
                    .w_full()
                    .h(px(CANVAS_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .child(canvas)
                    .when(angled && !self.linear.preview, |stage| {
                        self.angle_player.bar(self.angle_animation, "Animate angle").editor().attach(stage)
                    }),
            )
            .capture_key_down(cx.listener(|lab, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && (lab.linear.inspecting || lab.selected_stop.is_some()) {
                    lab.release_stop_editor(window, cx);
                    cx.stop_propagation();
                }
            }));
        let controls = div()
            .track_focus(&self.linear.stop_focus)
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.stop_bar(window, cx))
            .child(self.stop_actions(cx));
        let hero = hero.child(controls).child(self.linear_variations(cx));
        let size = format!("{:.0} × {:.0}", self.preview_size.width.as_f32(), self.preview_size.height.as_f32());
        let caption = self.export_status.clone().unwrap_or_else(|| {
            format!("{stops} stops · {} · {size} · {}", self.linear.engine.label(), self.output_status())
        });
        let mut page = LabScreen::new("gradient-linear", self.look.clone())
            .crumb("Gradients", "Linear")
            .title("Linear")
            .title_actions(title_actions)
            .hero(Hero::full(hero))
            .caption(caption)
            .lede(if angled && !self.angle_animation {
                "Drag across the canvas to set the angle. Move stops on the bar or click a swatch to edit its color."
            } else {
                "Drag a stop to move it or click a swatch to edit its color."
            })
            .section(control_row().child(self.linear.benchmarks.clone()));
        if *self.linear.benchmarks.read(cx).data() {
            page = page.section_panel(self.renderer_matrix(stops));
        }
        page.into_any_element()
    }

    fn linear_toolbar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let look = &self.look;
        let owner = cx.entity();
        let inspect = div()
            .on_prepaint(move |bounds, _, cx| {
                owner.update(cx, |lab, _| lab.linear.inspect_bounds = bounds);
            })
            .relative()
            .child(self.linear.inspect.clone())
            .when(self.linear.inspecting, |button| {
                button.child(self.editor_panel(
                    self.inspector(),
                    workshop::EditorAnchor::Inspect(self.linear.inspect_bounds),
                    window,
                    cx,
                ))
            });
        control_row()
            .gap_2()
            .justify_between()
            .child(page_kit::setting(look, "Type", self.type_selector.clone()))
            .when(self.gradient_type != GradientType::Radial, |row| {
                let (label, track, value) = if self.angle_animation {
                    ("Speed", &self.angle_speed_slider, format!("{:.0}°/s", self.angle_speed))
                } else {
                    ("Angle", &self.rotation_slider, format!("{:.0}°", self.rotation_deg))
                };
                row.child(toolbar::slider(look, label, track, value, "linear-angle"))
            })
            .child(toolbar::saturation(
                look,
                &self.saturation_slider,
                self.image_adjustments.saturation,
                "linear-saturation",
            ))
            .child(page_kit::setting(look, "Aspect", self.mesh_aspect_ratio_selector.clone()))
            .child(
                control_row()
                    .gap_2()
                    .child(page_kit::setting(look, "Renderer", self.linear.renderer.selector.clone()))
                    .child(inspect),
            )
    }

    fn stop_actions(&self, cx: &mut Context<Self>) -> Div {
        let rows = self.ordered_stop_rows(cx);
        let swatches = rows.into_iter().zip(&self.linear.swatches).map(|((id, position, color), button)| {
            let open = self.selected_stop == Some(id);
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(workshop::swatch(&self.look, button, color, open, cx))
                .child(text(&self.look, TextRole::Label, format!("{:.0}%", position * 100.)))
        });
        control_row()
            .children(swatches)
            .when(!self.linear.inspecting, |row| {
                row.child(control_row().gap_1().children(self.stop_list.read(cx).header_buttons()))
            })
            .child(div().flex_1())
            .child(control_row().gap_2().child(self.copy_css_button.clone()).child(self.export_button()))
    }

    fn inspector(&self) -> Div {
        let look = &self.look;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(text(look, TextRole::Name, "Renderer"))
            .child(self.linear.compare_switch.clone())
            .when(self.linear.engine == Engine::Cpu, |panel| panel.child(self.linear.background_switch.clone()))
            .child(text(look, TextRole::Name, "Adjust"))
            .child(page_kit::slider_setting(
                look,
                "Vibrance",
                &self.vibrance_slider,
                format!("{:+.0}", self.image_adjustments.vibrance),
            ))
            .child(text(look, TextRole::Name, "Gradient stops"))
            .child(self.stop_list.clone())
    }

    fn stop_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let bar = div()
            .w_full()
            .relative()
            .debug_selector(|| "gradient-stop-bar".into())
            .child(self.gradient_stops.clone());
        if let Some(row) = self.stop_list.read(cx).held_editor()
            && let Some(id) = self.selected_stop
            && let Some(position) = self.gradient_stops.read(cx).thumb_value(id)
        {
            let editor = div().w_full().debug_selector(|| "linear-stop-picker".into()).child(row);
            return bar.child(self.editor_panel(editor, workshop::EditorAnchor::Stop(position), window, cx));
        }
        bar
    }

    /// Renderers by features, with the active renderer and current feature marked.
    fn renderer_matrix(&self, stops: usize) -> PanelShell {
        let current = self.current_feature(stops);
        let rows = Feature::ALL
            .iter()
            .map(|feature| MatrixRow {
                label: feature.label(),
                current: *feature == current,
                cells: Engine::ALL
                    .iter()
                    .map(|engine| support(*engine, *feature, self.wide_output_available))
                    .collect(),
            })
            .collect();
        page_kit::renderer_matrix(
            &self.look,
            &Engine::ALL.map(Engine::label),
            self.linear.engine.index(),
            rows,
            &self.linear.stats,
            "Fps is measured while the angle animates. Native GPUI is not timed while it draws the compare half.",
        )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, size};
    use xgpui_luma::theme::ThemeMode;

    fn open(app: &mut TestAppContext, look: Arc<Look>) -> (Entity<GradientBuilder>, &mut gpui::VisualTestContext) {
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(look, cx));
        cx.run_until_parked();
        (view, cx)
    }

    #[test]
    fn each_renderer_choice_draws_through_its_builder_path() {
        let mut app = TestAppContext::single();
        let (view, cx) = open(&mut app, crate::theme::default_look());
        let (stops, rotation) = view.update(cx, |builder, cx| (builder.preview_stops(cx), builder.rotation_deg));
        for (engine, background, renderer, p3) in [
            (Engine::Cpu, false, PreviewRenderer::RenderImageSync, false),
            (Engine::Cpu, true, PreviewRenderer::RenderImageAsync, false),
            (Engine::ShaderPaint, false, PreviewRenderer::ShaderPaint, false),
            (Engine::ShaderBrush, false, PreviewRenderer::ShaderBrush, false),
            (Engine::ShaderP3, false, PreviewRenderer::ShaderPaint, true),
            (Engine::Native, false, PreviewRenderer::Quads, false),
        ] {
            view.update(cx, |builder, _| builder.linear.cpu_background = background);
            let group = cx.update(|_, cx| view.read(cx).linear.renderer.clone());
            cx.update(|_, cx| group.select(engine.index(), cx));
            cx.run_until_parked();
            view.update(cx, |builder, cx| {
                assert_eq!(builder.linear.engine, engine);
                assert_eq!((builder.preview_renderer, builder.preview_p3), (renderer, p3), "{engine:?}");
                // Switching renderer never edits the gradient.
                assert_eq!((builder.preview_stops(cx), builder.rotation_deg), (stops.clone(), rotation));
            });
        }
    }

    #[test]
    fn compare_draws_a_native_half_only_beside_another_renderer() {
        let mut app = TestAppContext::single();
        let (view, cx) = open(&mut app, crate::theme::default_look());
        for (engine, compare, half) in [
            (Engine::Native, false, false),
            (Engine::Native, true, false),
            (Engine::ShaderPaint, false, false),
            (Engine::ShaderPaint, true, true),
            (Engine::Cpu, true, true),
        ] {
            view.update(cx, |builder, cx| {
                builder.linear.compare = compare;
                builder.set_engine(engine, cx);
            });
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("gradient-native-half").is_some(), half, "{engine:?}, compare {compare}");
        }
    }

    #[test]
    fn native_label_names_what_quads_paint_at_each_angle() {
        for (kind, stops, angle, expected) in [
            (GradientType::Linear, 1, 33., "solid quad"),
            (GradientType::Linear, 2, 83., "gradient quad"),
            (GradientType::Linear, 3, 0., "a gradient quad per segment"),
            (GradientType::Linear, 3, 90., "a gradient quad per segment"),
            (GradientType::Linear, 3, 180., "a gradient quad per segment"),
            (GradientType::Linear, 3, 270., "a gradient quad per segment"),
            (GradientType::Linear, 3, 83., "8 px grid of flat quads"),
            (GradientType::Radial, 2, 90., "8 px grid of flat quads"),
            (GradientType::Conic, 3, 0., "8 px grid of flat quads"),
        ] {
            assert_eq!(native_strategy(kind, stops, angle), expected, "{kind:?} {stops} stops at {angle}°");
        }
    }

    #[test]
    fn matrix_records_known_renderer_limits() {
        for (engine, feature, wide, supported) in [
            (Engine::Native, Feature::LinearTwo, true, true),
            (Engine::Native, Feature::Radial, true, false),
            (Engine::Native, Feature::WideOutput, true, false),
            (Engine::Cpu, Feature::Conic, true, true),
            (Engine::Cpu, Feature::WideOutput, true, false),
            (Engine::ShaderBrush, Feature::Conic, true, false),
            (Engine::ShaderBrush, Feature::LinearMany, true, false),
            (Engine::ShaderPaint, Feature::Conic, true, true),
            (Engine::ShaderP3, Feature::WideOutput, true, true),
            (Engine::ShaderP3, Feature::WideOutput, false, false),
        ] {
            assert_eq!(support(engine, feature, wide).1, supported, "{engine:?}");
        }
    }

    #[test]
    fn linear_page_fits_in_both_themes_and_widths() {
        const SLOTS: [&str; 9] = [
            "gradient-linear-crumb",
            "gradient-linear-title",
            "gradient-linear-hero",
            "gradient-linear-caption",
            "gradient-linear-section",
            "gradient-canvas",
            "linear-saturation",
            "gradient-stop-bar",
            "linear-bench",
        ];
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut app = TestAppContext::single();
            let look = crate::theme::default_look();
            look.set_mode(mode);
            let (_view, cx) = open(&mut app, look);
            for width in [1280., 720.] {
                cx.simulate_resize(size(px(width), px(2000.)));
                cx.run_until_parked();
                for slot in SLOTS {
                    let bounds = cx.debug_bounds(slot).unwrap_or_else(|| panic!("{slot}"));
                    assert!(bounds.right() <= px(width), "{slot} overflows at {width}");
                }
                // The stop bar spans the canvas, so stops line up with the colors they set.
                let (canvas, bar) =
                    (cx.debug_bounds("gradient-canvas").unwrap(), cx.debug_bounds("gradient-stop-bar").unwrap());
                assert_eq!((canvas.left(), canvas.size.width), (bar.left(), bar.size.width));
                let hero = cx.debug_bounds("gradient-linear-hero").unwrap();
                assert!((hero.size.width - canvas.size.width).abs() < px(1.));
                assert!(cx.debug_bounds("gradient-settings").is_none());
                assert!(cx.debug_bounds("linear-stop-picker").is_none());
                assert!(cx.debug_bounds("linear-inspector").is_none());
            }
        }
    }

    #[test]
    fn saturation_adjusts_both_outputs_without_editing_wide_stops() {
        let mut app = TestAppContext::single();
        let (view, cx) = open(&mut app, crate::theme::default_look());
        cx.simulate_resize(size(px(1100.), px(1200.)));
        cx.run_until_parked();
        let preset = cx.debug_bounds("linear-variation-1").unwrap().center();
        cx.simulate_click(preset, Default::default());
        cx.run_until_parked();
        let original = view.update(cx, |lab, cx| lab.preview_stops(cx));
        assert!(original.iter().any(|(_, c)| !c.is_in_gamut(xgpui_color::RgbSpace::Srgb).unwrap()));

        let track = cx.debug_bounds("linear-saturation").unwrap();
        let left = point(track.left(), track.center().y);
        cx.simulate_mouse_down(track.center(), gpui::MouseButton::Left, Default::default());
        cx.simulate_mouse_move(track.center() - point(px(12.), px(0.)), gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(left, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_up(left, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        for (engine, space) in [(Engine::Native, OutputSpace::Srgb), (Engine::ShaderP3, OutputSpace::DisplayP3)] {
            view.update(cx, |lab, cx| lab.set_engine(engine, cx));
            cx.run_until_parked();
            view.update(cx, |lab, cx| {
                assert_eq!(lab.image_adjustments.saturation, -100.);
                assert_eq!(lab.preview_stops(cx), original);
                for (_, color) in lab.render_stops(cx) {
                    let [r, g, b, _] = crate::gradient_builder::encode::encode_rgba(color, space);
                    assert!((r - g).abs() < 1e-5 && (g - b).abs() < 1e-5, "{space:?}: {r} {g} {b}");
                }
            });
        }
        let neutral = cx.debug_bounds("linear-saturation").unwrap().center();
        cx.simulate_click(neutral, Default::default());
        cx.run_until_parked();
        view.update(cx, |lab, cx| assert_eq!(lab.render_stops(cx), original));
    }

    #[test]
    fn dragging_sets_the_angle_and_saved_variations_restore_the_edit() {
        let mut app = TestAppContext::single();
        let (view, cx) = open(&mut app, crate::theme::default_look());
        cx.simulate_resize(size(px(1100.), px(1200.)));
        cx.run_until_parked();
        let start = cx.debug_bounds("gradient-preview").unwrap().center();
        let end = start + point(px(100.), px(100.));
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("linear-angle-guide").is_some());
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("linear-angle-guide").is_none());
        view.update(cx, |lab, cx| {
            assert_eq!(lab.rotation_deg, 135.);
            lab.image_adjustments.saturation = -25.;
            let thumb = lab.ordered_stop_rows(cx)[1].0;
            lab.gradient_stops.update(cx, |slider, cx| {
                slider.set_thumb_position(thumb, 0.32, cx);
            });
        });
        cx.run_until_parked();
        let edited = view.update(cx, |lab, cx| lab.preview_stops(cx));
        for selector in ["linear-save", "linear-variation-2", "linear-variation-6"] {
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
        }
        view.update(cx, |lab, cx| {
            assert_eq!(lab.rotation_deg, 135.);
            assert_eq!(lab.image_adjustments.saturation, -25.);
            assert_eq!(lab.preview_stops(cx), edited);
            assert!(!lab.linear.save.read(cx).is_enabled());
        });
    }

    #[test]
    fn workshop_controls_preserve_stops_and_dismiss_overlays() {
        let mut app = TestAppContext::single();
        let (view, cx) = open(&mut app, crate::theme::default_look());
        cx.update(|window, _| window.activate_window());
        cx.simulate_resize(size(px(720.), px(1160.)));
        cx.run_until_parked();
        let click = |cx: &mut gpui::VisualTestContext, selector: &'static str| {
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
        };
        let original = view.update(cx, |lab, cx| lab.preview_stops(cx));
        click(cx, "linear-variation-1");
        let next = view.update(cx, |lab, cx| lab.preview_stops(cx));
        assert_eq!(next.len(), 5);
        assert!(next.iter().all(|(_, c)| matches!(c, ColorValue::DisplayP3(_))));
        click(cx, "linear-undo");
        view.update(cx, |lab, cx| assert_eq!(lab.preview_stops(cx), original));
        for swatch in ["linear-swatch-0", "linear-swatch-2"] {
            click(cx, swatch);
            let picker = cx.debug_bounds("linear-stop-picker").expect("stop editor");
            assert!(picker.left() >= px(0.) && picker.right() <= px(720.));
            assert!(picker.top() >= px(0.) && picker.bottom() <= px(1160.));
            if swatch == "linear-swatch-0" {
                cx.simulate_keystrokes("escape");
            } else {
                use gpui::Focusable;
                let preview = view.update(cx, |lab, cx| lab.linear.preview_controls.button.focus_handle(cx));
                let group = view.update(cx, |lab, _| lab.linear.stop_focus.clone());
                assert!(cx.update(|w, cx| group.contains_focused(w, cx)), "no focus before leaving");
                cx.update(|window, cx| window.focus(&preview, cx));
            }
            cx.run_until_parked();
            assert!(cx.debug_bounds("linear-stop-picker").is_none(), "{swatch}");
        }
        cx.simulate_resize(size(px(720.), px(480.)));
        cx.run_until_parked();
        click(cx, "linear-inspect");
        let inspector = cx.debug_bounds("linear-inspector").expect("inspector fits on a short screen");
        assert!(inspector.left() >= px(0.) && inspector.right() <= px(720.));
        assert!(inspector.top() >= px(0.) && inspector.bottom() <= px(480.));
        assert!(!inspector.contains(&cx.debug_bounds("linear-inspect").unwrap().center()));
        click(cx, "linear-inspect");
        assert!(cx.debug_bounds("linear-inspector").is_none());
        cx.simulate_resize(size(px(720.), px(1160.)));
        cx.run_until_parked();
        click(cx, "linear-bench");
        view.update(cx, |lab, cx| {
            lab.mesh_aspect_ratio_preset = MeshAspectRatioPreset::OneByOne;
            lab.linear.compare = true;
            lab.set_engine(Engine::ShaderPaint, cx);
        });
        cx.run_until_parked();
        let editor = cx.debug_bounds("gradient-preview").unwrap();
        assert_eq!(editor.size.width, editor.size.height);
        assert!(cx.debug_bounds("gradient-native-half").is_some());
        click(cx, "linear-preview");
        assert!(cx.debug_bounds("gradient-native-half").is_none());
        assert_eq!(cx.debug_bounds("gradient-preview").unwrap().size, size(px(616.), px(1056.)));
        click(cx, "gradient-close-preview");
        assert!(cx.debug_bounds("gradient-preview-overlay").is_none());
        assert_eq!(cx.debug_bounds("gradient-preview").unwrap(), editor);
        click(cx, "linear-preview");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("gradient-preview").unwrap(), editor);
        assert!(cx.debug_bounds("gradient-native-half").is_some());
        view.update(cx, |lab, cx| assert!(*lab.linear.benchmarks.read(cx).data()));
        assert!(cx.debug_bounds("gradient-stop-bar").is_some());
    }
}

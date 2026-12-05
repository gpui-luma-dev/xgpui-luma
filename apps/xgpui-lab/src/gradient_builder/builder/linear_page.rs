//! The Linear page: one canvas drawn by a chosen renderer, an optional split against
//! native GPUI, a flat settings panel, and a matrix of what each renderer can draw.
//!
//! Renderers map onto the builder's existing paths (`PreviewRenderer` and the Display P3
//! shader), so the hidden renderer selector and P3 switch stay the single source of state.

use super::*;
use super::view::compact_slider_row;

use gpui::{AnyElement, Div, IntoElement, ParentElement, Styled, div, prelude::*, px};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::switch::Switch;

use crate::screen::{Hero, LabScreen, PanelShell, TextRole, text};
use crate::theme::ColorVizLookExt;

/// The canvas's minimum height; beside a taller settings panel it grows to match.
pub(super) const CANVAS_HEIGHT: f32 = 380.0;
/// The shared preview frame reserves padding and room for Mesh's point handles on every side.
/// Linear has no handles, so its frame extends by this much to fill the canvas exactly.
pub(super) const FRAME_INSET: f32 = super::mesh::MESH_PREVIEW_PADDING + super::mesh::MESH_HANDLE_SIZE * 0.5;
/// Width of the settings panel beside the canvas.
const SETTINGS_WIDTH: f32 = 300.0;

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

/// The last measured cost of one renderer on this page.
#[derive(Clone, Copy, Default)]
pub(super) struct Stats {
    cpu_ms: f64,
    fps: Option<f64>,
    raster_ms: Option<f32>,
}

/// The Linear page's own controls and state.
pub(super) struct LinearPage {
    pub engine: Engine,
    pub compare: bool,
    cpu_background: bool,
    stats: [Option<Stats>; 5],
    engine_group: ControlGroup<ControlGroupItem>,
    background_switch: Switch,
    compare_switch: Switch,
}

impl LinearPage {
    pub fn new(look: &Look, cx: &mut Context<GradientBuilder>) -> Self {
        let engine_group = radix::control_group_builder(look, "gradient-renderer", look.size())
            .horizontal()
            .single_required()
            .items(
                Engine::ALL
                    .iter()
                    .enumerate()
                    .map(|(index, engine)| ControlGroupItem::new(index.to_string()).label(engine.label())),
            )
            .selected_ids([Engine::Native.index().to_string()])
            .spawn(cx);
        cx.subscribe(&engine_group, |this: &mut GradientBuilder, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::Change { selected_ids, .. } = event
                && let Some(engine) =
                    selected_ids.first().and_then(|id| id.parse::<usize>().ok()).and_then(|i| Engine::ALL.get(i))
            {
                this.set_engine(*engine, cx);
            }
        })
        .detach();
        let background_switch = radix::Switch::new("gradient-cpu-background")
            .look(look)
            .label("Background thread")
            .checked(false)
            .enabled(false)
            .on_value_changed(cx, |this: &mut GradientBuilder, on, cx| {
                this.linear.cpu_background = on;
                this.set_engine(this.linear.engine, cx);
            })
            .spawn(cx);
        let compare_switch = radix::Switch::new("gradient-compare-native")
            .look(look)
            .label("Compare with native")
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
            engine_group,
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
        // Background thread applies to the CPU raster only; it stays visible and is disabled otherwise.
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
        self.handle_renderer_event(&SelectorEvent::Change { item_id: id.into(), label: id.into() }, cx);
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

    /// The canvas label for the active renderer: its name and cost.
    pub(super) fn engine_overlay(&self) -> String {
        let fps = self.preview_metrics.fps.map(|fps| format!("{fps:.0}")).unwrap_or_else(|| "—".into());
        format!("{} · CPU prep {:.2} ms · {} fps", self.linear.engine.label(), self.preview_metrics.cpu_ms, fps)
    }

    fn current_feature(&self, stops: usize) -> Feature {
        match self.gradient_type {
            GradientType::Linear if stops <= 2 => Feature::LinearTwo,
            GradientType::Linear => Feature::LinearMany,
            GradientType::Radial => Feature::Radial,
            GradientType::Conic => Feature::Conic,
        }
    }

    /// The page around `canvas` (the preview frame built by the render).
    pub(super) fn render_linear_page(&mut self, canvas: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let stops = self.preview_stops(cx).len();
        // Only the renderer choice sits above the canvas; its options live in the settings
        // panel and stay in place whichever renderer is chosen.
        let renderer_row = div().flex().items_center().child(self.linear.engine_group.clone());
        let editor = div()
            .flex_1()
            .min_w(px(360.))
            .flex()
            .flex_col()
            .gap_3()
            .child(renderer_row)
            // A press on the canvas also closes the open stop editor.
            .child(
                div()
                    .w_full()
                    // The canvas takes the height the settings panel leaves, never less than its minimum.
                    .flex_1()
                    .min_h(px(CANVAS_HEIGHT))
                    .flex()
                    .flex_col()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| this.release_stop_editor(window, cx)),
                    )
                    .child(canvas),
            )
            .child(div().w_full().debug_selector(|| "gradient-stop-bar".into()).child(self.gradient_stops.clone()));
        let hero = div()
            .flex()
            .flex_wrap()
            .items_stretch()
            .gap(px(20.))
            // The stop bar and the stop list share one selection: a press anywhere else releases it.
            .on_mouse_down_out(cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                this.release_stop_editor(window, cx);
            }))
            .child(editor)
            .child(self.settings_panel(stops));
        let size = format!("{:.0} × {:.0}", self.preview_size.width.as_f32(), self.preview_size.height.as_f32());
        let caption = self.export_status.clone().unwrap_or_else(|| {
            [
                Some(format!("{stops} stops")),
                self.renderer_note().map(str::to_owned),
                Some(size),
                Some(self.output_status().to_owned()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
        });
        LabScreen::new("gradient-linear", self.look.clone())
            .crumb("Gradients", "Linear")
            .title("Linear")
            .lede("Draw one gradient with each renderer, and see what native GPUI can't do that xgpui-shader can.")
            .hero(Hero::full(hero))
            .caption(caption)
            .section_panel(self.renderer_matrix(stops))
            .into_any_element()
    }

    /// One flat panel: groups divided by rules, each a short list of labeled settings.
    fn settings_panel(&self, stops: usize) -> Div {
        let look = &self.look;
        let chrome = look.chrome();
        let style = look.typography_scale(TextSize::Sm);
        let slider = |label, slider: &Entity<SliderControl>, value: String| {
            compact_slider_row(label, slider.clone(), value, style, chrome).into_any_element()
        };
        let setting = |label: &'static str, control: AnyElement| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(text(look, TextRole::Label, label))
                .child(control)
                .into_any_element()
        };
        let group = |title: &'static str, first: bool, rows: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .when(!first, |group| group.border_t_1().border_color(chrome.border))
                .child(text(look, TextRole::Name, title))
                .children(rows)
        };
        let angled = self.gradient_type != GradientType::Radial;
        let mut gradient = vec![setting("Type", self.type_selector.clone().into_any_element())];
        if angled {
            gradient.push(slider("Angle", &self.rotation_slider, format!("{:.0}°", self.rotation_deg)));
        }
        gradient.push(setting("Aspect", self.mesh_aspect_ratio_selector.clone().into_any_element()));
        div()
            .w(px(SETTINGS_WIDTH))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .rounded_lg()
            .bg(chrome.panel_background)
            .border_1()
            .border_color(chrome.border)
            .debug_selector(|| "gradient-settings".into())
            .child(group(
                "Renderer",
                true,
                vec![
                    self.linear.compare_switch.clone().into_any_element(),
                    self.linear.background_switch.clone().into_any_element(),
                ],
            ))
            .child(group("Gradient", false, gradient))
            .child(group("Colors", false, vec![self.stop_list.clone().into_any_element()]))
            .child(group(
                "Adjust",
                false,
                vec![
                    slider("Saturation", &self.saturation_slider, format!("{:+.0}", self.image_adjustments.saturation)),
                    slider("Vibrance", &self.vibrance_slider, format!("{:+.0}", self.image_adjustments.vibrance)),
                ],
            ))
            .when(angled, |panel| {
                panel.child(group(
                    "Motion",
                    false,
                    vec![
                        slider("Speed", &self.angle_speed_slider, format!("{:.0}°/s", self.angle_speed)),
                        self.animate_angle_button.clone().into_any_element(),
                    ],
                ))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_3()
                    .border_t_1()
                    .border_color(chrome.border)
                    .child(text(look, TextRole::Detail, format!("{stops} stops")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.copy_css_button.clone())
                            .child(self.export_button()),
                    ),
            )
    }

    /// Renderers by features, with the active renderer and current feature named,
    /// and each renderer's last measured cost on this page.
    fn renderer_matrix(&self, stops: usize) -> PanelShell {
        let look = &self.look;
        let chrome = look.chrome();
        let active = self.linear.engine;
        let current = self.current_feature(stops);
        let cell = |content: Div| div().flex_1().min_w(px(0.)).px_2().child(content);
        let row = |label: Div, cells: Vec<Div>| {
            div()
                .flex()
                .items_center()
                .py_2()
                .border_b_1()
                .border_color(chrome.border)
                .child(div().w(px(190.)).flex_shrink_0().child(label))
                .children(cells.into_iter().map(cell))
        };
        // One size throughout: foreground for what is supported or in use, muted otherwise,
        // and a dot on the renderer in use and the gradient on the canvas.
        let shown = |on: bool, words: String| text(look, if on { TextRole::Detail } else { TextRole::Label }, words);
        let marked = |on: bool, words: &str| shown(on, if on { format!("● {words}") } else { words.to_string() });
        let header = row(
            text(look, TextRole::Label, "Feature"),
            Engine::ALL.iter().map(|engine| marked(*engine == active, engine.label())).collect(),
        );
        let features = Feature::ALL.iter().map(|feature| {
            row(
                marked(*feature == current, feature.label()),
                Engine::ALL
                    .iter()
                    .map(|engine| {
                        let (words, supported) = support(*engine, *feature, self.wide_output_available);
                        shown(supported, words.to_string())
                    })
                    .collect(),
            )
        });
        let cost = row(
            text(look, TextRole::Label, "CPU prep · fps"),
            Engine::ALL
                .iter()
                .map(|engine| {
                    let words = match self.linear.stats[engine.index()] {
                        Some(stats) => {
                            let fps = stats.fps.map(|fps| format!(" · {fps:.0}")).unwrap_or_default();
                            let raster = stats.raster_ms.map(|ms| format!(" · raster {ms:.1} ms")).unwrap_or_default();
                            format!("{:.2} ms{fps}{raster}", stats.cpu_ms)
                        }
                        None => "not drawn yet".into(),
                    };
                    shown(*engine == active, words)
                })
                .collect(),
        );
        PanelShell::new("Renderers")
            .subtitle(
                "What each renderer can draw, and its last measured cost on this page. A dot marks the renderer in \
                 use and the gradient on the canvas.",
            )
            .child(div().flex().flex_col().child(header).children(features).child(cost))
            .footer(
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
            let group = cx.update(|_, cx| view.read(cx).linear.engine_group.clone());
            cx.update(|_, cx| crate::lab_controls::choose(&group, engine.index(), cx));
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
        const SLOTS: [&str; 8] = [
            "gradient-linear-crumb",
            "gradient-linear-title",
            "gradient-linear-hero",
            "gradient-linear-caption",
            "gradient-linear-section",
            "gradient-canvas",
            "gradient-stop-bar",
            "gradient-settings",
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
            }
        }
    }
}

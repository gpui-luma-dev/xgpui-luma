//! Draw real SDK controls in isolation. Timings include synchronous raster generation,
//! and keep the platform's render + pixel readback separate from CPU frame preparation.
mod motion;
use super::*;
use crate::screen::{TextRole, panel_surface, text};
use anyhow::{Context as _, ensure};
use crate::benchmarks::hidden_window::HiddenWindow;
use gpui::{App, AsyncApp, Bounds, Div, Task, WindowBounds, WindowOptions, size};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) enum Case {
    Field(Model),
    Radial(radial::Kind),
}

impl Case {
    fn label(self) -> &'static str {
        match self {
            Self::Field(model) => model.label(),
            Self::Radial(kind) => kind.label(),
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Field(model) => model as usize,
            Self::Radial(kind) => Model::ALL.len() + kind as usize,
        }
    }
    fn all(self) -> Vec<Self> {
        match self {
            Self::Field(_) => Model::ALL.map(Self::Field).to_vec(),
            Self::Radial(_) => radial::Kind::ALL.map(Self::Radial).to_vec(),
        }
    }
}

const SIDE: f32 = 192.;
const DRAGS: usize = 24;

#[derive(Clone, Copy)]
struct Frame {
    cpu: f64,
    readback: f64,
}

impl Frame {
    fn total(self) -> f64 {
        self.cpu + self.readback
    }
}

struct Report {
    scale: f32,
    first: Frame,
    cached: Vec<Frame>,
    rebuilt: Frame,
    drag: Vec<Frame>,
}

fn percentile<T: Copy>(frames: &[T], p: usize, metric: impl Fn(T) -> f64) -> f64 {
    let mut times: Vec<_> = frames.iter().copied().map(metric).collect();
    times.sort_by(f64::total_cmp);
    times[(p * times.len()).div_ceil(100) - 1]
}

impl Report {
    fn metrics(&self) -> [f64; 7] {
        [
            self.first.total(),
            percentile(&self.cached, 50, Frame::total),
            self.rebuilt.total(),
            percentile(&self.drag, 50, Frame::total),
            percentile(&self.drag, 95, Frame::total),
            percentile(&self.drag, 50, |f| f.cpu),
            percentile(&self.drag, 50, |f| f.readback),
        ]
    }
}

// Mount only after opening the window so the first draw is part of the measurement.
struct Stage(Option<Visual>);

impl Render for Stage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size(px(SIDE)).children(self.0.clone())
    }
}

enum Sample {
    Field(Model, Field, Arc<AtomicBool>),
    Dial(radial::Kind, radial::Dial),
}

fn watch(paint: ColorFieldBackgroundPainter, failed: &Arc<AtomicBool>) -> ColorFieldBackgroundPainter {
    let error = failed.clone();
    Arc::new(move |bounds, hsv, window, cx| {
        paint(bounds, hsv, window, cx).inspect_err(|_| error.store(true, Ordering::Relaxed))
    })
}

impl Sample {
    fn new(
        case: Case,
        renderer: usize,
        space: Space,
        side: f32,
        hsv: Option<Hsv>,
        shader: Option<&FieldShader>,
        cx: &mut App,
    ) -> anyhow::Result<Self> {
        Ok(match case {
            Case::Field(model) => {
                ensure!(renderer < 2 || shader.is_some(), "Shader unavailable");
                let failed = Arc::new(AtomicBool::new(false));
                let field = FieldDemo::configured(
                    model,
                    hsv.unwrap_or_else(|| model.initial()),
                    renderer,
                    space,
                    shader,
                    |paint| watch(paint, &failed),
                    cx,
                );
                Self::Field(model, field, failed)
            }
            Case::Radial(kind) => Self::Dial(kind, radial::Dial::new(kind, renderer, space, side, cx)),
        })
    }

    fn view(&self) -> Visual {
        match self {
            Self::Field(_, field, _) => field.visual.clone(),
            Self::Dial(_, dial) => dial.visual.clone(),
        }
    }

    fn check(&self) -> anyhow::Result<()> {
        match self {
            Self::Field(_, _, failed) => {
                ensure!(!failed.load(Ordering::Relaxed), "Field painting fell back to sRGB vector")
            }
            Self::Dial(_, dial) => {
                if let Some(err) = dial.error() {
                    anyhow::bail!("{err}");
                }
            }
        }
        Ok(())
    }
}

async fn measure(mut sample: Sample, renderer: usize, space: Space, cx: &mut AsyncApp) -> anyhow::Result<Report> {
    let requested = size(px(SIDE), px(SIDE));
    let bounds = cx.update(|cx| Bounds::centered(None, requested, cx));
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            show: false,
            focus: false,
            titlebar: None,
            ..Default::default()
        },
        |_, cx| cx.new(|_| Stage(None)),
    )?;
    let target = HiddenWindow::ready(handle.into(), requested, cx).await?;
    let stage = cx.update_window(handle.into(), |root, window, cx| -> anyhow::Result<_> {
        // Negotiate the same output for all columns before timing the first draw.
        let mode = match space {
            Space::Srgb => gpui::WindowColorMode::Default,
            Space::P3 => gpui::WindowColorMode::WideGamutSdr,
        };
        window.set_color_mode(mode)?;
        window.refresh();
        window.draw(cx).clear(cx);
        ensure!(window.color_status().effective() == mode, "Requested benchmark output is unavailable");
        root.downcast::<Stage>().ok().context("Missing benchmark stage")
    })??;

    const CACHED: usize = 5;
    const REBUILD: usize = 1 + CACHED;
    let mut frames = Vec::with_capacity(REBUILD + 1 + DRAGS);
    for index in 0..=REBUILD + DRAGS {
        // Give input and cancellation a turn outside both timers, even within a column.
        cx.background_executor().timer(Duration::from_millis(1)).await;
        let frame = cx.update_window(handle.into(), |_, window, cx| -> anyhow::Result<Frame> {
            target.check_viewport(window)?;
            if index == 0 {
                stage.update(cx, |stage, cx| {
                    stage.0 = Some(sample.view());
                    cx.notify();
                });
            }
            let rebuild = index == REBUILD;
            let next = (index > REBUILD).then(|| (index - REBUILD - 1) as f32 / (DRAGS - 1) as f32);
            let start = Instant::now();
            match &mut sample {
                Sample::Dial(kind, dial) => {
                    if rebuild {
                        *dial = radial::Dial::new(*kind, renderer, space, SIDE, cx);
                        stage.update(cx, |stage, cx| {
                            stage.0 = Some(dial.visual.clone());
                            cx.notify();
                        });
                    }
                    if let Some(t) = next {
                        dial.set(t, cx);
                    }
                }
                Sample::Field(model, field, failed) => field.state.update(cx, |state, cx| {
                    if rebuild {
                        state.set_model(model.sdk(), cx);
                        // The P3 texture cache belongs to the Lab painter, outside the SDK state.
                        if renderer == 1 && space == Space::P3 {
                            state.set_background_painter(Some(watch(p3::raster(*model), failed)), cx);
                        }
                    }
                    if let Some(t) = next {
                        // This path stays inside every domain, including the upright triangle.
                        let mut hsv = model.initial();
                        state
                            .model
                            .apply_uv(&mut hsv, (0.30 + t * 0.4, 0.55 + 0.15 * (t * std::f32::consts::TAU).sin()));
                        state.set_hsv(hsv, cx);
                    }
                    // Include image generation in CPU time and avoid timing a blank first frame.
                    if rebuild || state.bounds.size.width == px(0.) {
                        state.prewarm_raster_cache_square_in_place(SIDE);
                    }
                    cx.notify();
                }),
            }
            window.refresh();
            window.draw(cx).clear(cx);
            let cpu = start.elapsed().as_secs_f64() * 1000.;
            sample.check()?;
            let start = Instant::now();
            let (width, height) = match space {
                Space::Srgb => window.render_to_image()?.dimensions(),
                Space::P3 => {
                    let image = window.render_to_linear_p3()?;
                    ensure!(!image.pixels.is_empty(), "Empty P3 readback");
                    (image.size.width.0 as u32, image.size.height.0 as u32)
                }
            };
            let readback = start.elapsed().as_secs_f64() * 1000.;
            target.check_readback(width, height)?;
            Ok(Frame { cpu, readback })
        })??;
        frames.push(frame);
    }
    Ok(Report {
        scale: target.scale,
        first: frames[0],
        cached: frames[1..REBUILD].to_vec(),
        rebuilt: frames[REBUILD],
        drag: frames.split_off(REBUILD + 1),
    })
}

type Results = [Option<Result<Report, String>>; COUNT];

pub(super) struct Benchmarks {
    buttons: [Entity<Button>; 3],
    pub(super) player: crate::lab_controls::playback::Player,
    sweep: Option<motion::Sweep>,
    motion_reports: [[Option<motion::Report>; Model::ALL.len() + radial::Kind::ALL.len()]; 2],
    reports: [[Results; Model::ALL.len() + radial::Kind::ALL.len()]; 2],
    running: Option<Task<()>>,
    progress: String,
}

impl Benchmarks {
    pub fn new(look: &Look, cx: &mut Context<FieldDemo>) -> Self {
        let buttons = ["Run benchmark", "Run all", "Cancel"].map(|label| {
            radix::Button::new(format!("field-benchmark-{label}"))
                .look(look)
                .outline()
                .lab_label(label)
                .on_activate(cx, move |page, cx| {
                    if label == "Cancel" {
                        page.benchmarks.cancel(cx);
                    } else {
                        page.benchmarks.start(page.case(), page.space, label == "Run all", cx);
                    }
                })
                .spawn(cx)
        });
        Self {
            buttons,
            player: crate::lab_controls::playback::Player::new("field-sweep", look, cx, |page, cx| {
                if page.benchmarks.sweep.is_some() {
                    page.benchmarks.cancel(cx);
                } else {
                    page.start_sweep(cx);
                }
            }),
            sweep: None,
            motion_reports: Default::default(),
            reports: Default::default(),
            running: None,
            progress: String::new(),
        }
    }

    fn start(&mut self, current: Case, space: Space, all: bool, cx: &mut Context<FieldDemo>) {
        if self.running.is_some() || self.sweep.is_some() {
            return;
        }
        let models = if all { current.all() } else { vec![current] };
        for model in &models {
            self.reports[space as usize][model.index()] = Default::default();
        }
        self.progress = "Preparing benchmark…".into();
        self.running = Some(cx.spawn(async move |this, cx| {
            let count = models.len() * RENDERERS.len();
            for (index, model) in models.iter().copied().enumerate() {
                for (renderer, name) in RENDERERS.iter().enumerate() {
                    if this
                        .update(cx, |page, cx| {
                            page.benchmarks.progress =
                                format!("{} / {count} · {} · {name}", index * COUNT + renderer + 1, model.label());
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                    // Give navigation and cancellation a turn between isolated runs.
                    cx.background_executor().timer(Duration::from_millis(20)).await;
                    let Ok(sample) = this.update(cx, |page, cx| {
                        Sample::new(model, renderer, space, SIDE, None, page.shader.as_ref().ok(), cx)
                    }) else {
                        return;
                    };
                    let result = match sample {
                        Ok(sample) => measure(sample, renderer, space, cx).await,
                        Err(error) => Err(error),
                    };
                    if this
                        .update(cx, |page, cx| {
                            page.benchmarks.reports[space as usize][model.index()][renderer] =
                                Some(result.map_err(|e| format!("{e:#}")));
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }
            let _ = this.update(cx, |page, cx| {
                page.benchmarks.running = None;
                let completed = models
                    .iter()
                    .flat_map(|m| &page.benchmarks.reports[space as usize][m.index()])
                    .flatten()
                    .filter(|r| r.is_ok())
                    .count();
                page.benchmarks.progress = if all && completed < count {
                    format!("{completed} / {count} · Some measurements failed. Select a model for details.")
                } else if all {
                    "Run complete. Select a model to see its results.".into()
                } else {
                    String::new()
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn change_space(&mut self, cx: &mut Context<FieldDemo>) {
        self.cancel(cx);
        self.progress.clear();
    }

    pub fn cancel(&mut self, cx: &mut Context<FieldDemo>) {
        if self.running.take().is_some() || self.sweep.take().is_some() {
            self.progress = "Benchmark cancelled".into();
            cx.notify();
        }
    }

    pub(super) fn sweep_player(&self) -> crate::lab_controls::playback::PlayerBar {
        self.player.bar(self.sweep.is_some(), "Test smoothness").sweep().enabled(self.running.is_none())
    }

    pub fn panel(&self, model: Case, space: Space, hsv: Hsv, look: &Look) -> Div {
        let results = &self.reports[space as usize][model.index()];
        let mut heading = crate::screen::control_row()
            .child(text(
                look,
                TextRole::Name,
                match model {
                    Case::Field(_) => "Field benchmark",
                    Case::Radial(_) => "Ring & arc benchmark",
                },
            ))
            .child(div().flex_1());
        if self.running.is_some() {
            heading = heading.child(self.buttons[2].clone());
        } else {
            heading = heading.children(self.buttons[..2].iter().cloned());
        }
        let mut panel = panel_surface(look).child(heading);
        if !self.progress.is_empty() {
            panel = panel.child(text(look, TextRole::Caption, self.progress.clone()));
        }
        let row = |label: &str, values: [String; COUNT], role| {
            div()
                .flex()
                .gap_2()
                .child(text(look, TextRole::Detail, label.to_owned()).flex_1())
                .children(values.map(|v| text(look, role, v).flex_1().text_right()))
        };
        if let Some(report) = &self.motion_reports[space as usize][model.index()]
            && report.matches(model, hsv)
        {
            panel = panel.child(row("Thumb smoothness", space.headings().map(str::to_owned), TextRole::Label));
            for (label, values) in report.rows() {
                panel = panel.child(row(label, values, TextRole::Value));
            }
            panel = panel.child(text(look, TextRole::Caption, report.caption()));
            if report.background {
                panel = panel.child(text(
                    look,
                    TextRole::Caption,
                    "The window was inactive during this run. Background throttling can affect frame timing.",
                ));
            }
        }
        if results.iter().any(Option::is_some) {
            panel = panel.child(row("Milliseconds", space.headings().map(str::to_owned), TextRole::Label));
            let metrics =
                results.each_ref().map(|report| report.as_ref().and_then(|r| r.as_ref().ok()).map(Report::metrics));
            for (i, label) in [
                "First draw",
                "Cached redraw · median",
                "Rebuild",
                "Drag · median",
                "Drag · p95",
                "Drag CPU · median",
                "Drag render + readback · median",
            ]
            .iter()
            .enumerate()
            {
                panel = panel.child(row(
                    label,
                    metrics.map(|m| m.map_or_else(|| "—".into(), |v| format!("{:.3}", v[i]))),
                    TextRole::Value,
                ));
            }
            for (name, result) in RENDERERS.iter().zip(results) {
                if let Some(Err(error)) = result {
                    panel = panel.child(text(look, TextRole::Caption, format!("{name} · {error}")));
                }
            }
            if let Some(report) = results.iter().flatten().find_map(|r| r.as_ref().ok()) {
                let output = match space {
                    Space::Srgb => "sRGB · RGBA8",
                    Space::P3 => "Display P3 · RGBA16F",
                };
                let profile = if cfg!(debug_assertions) { "Debug" } else { "Release" };
                let pixels = (SIDE * report.scale).round();
                panel = panel.child(text(
                    look,
                    TextRole::Caption,
                    format!(
                        "{} · {SIDE} × {SIDE} at {}× · {pixels} × {pixels} px · {output} · {profile}",
                        model.label(),
                        report.scale
                    ),
                ));
            }
        }
        panel.child(text(
            look,
            TextRole::Caption,
            "Run benchmark includes pixel readback and 24 simulated drag positions. Test smoothness measures live frame gaps.",
        ))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn drag_percentiles_use_whole_frames_and_separate_components() {
        let frames = (1..=24).rev().map(|i| Frame { cpu: i as f64, readback: 25. - i as f64 }).collect::<Vec<_>>();
        assert_eq!(percentile(&frames, 50, |f| f.cpu), 12.);
        assert_eq!(percentile(&frames, 95, |f| f.readback), 23.);
        assert_eq!(percentile(&frames, 95, Frame::total), 25.);
    }

    #[test]
    fn combined_samples_suppress_sdk_thumb_quads() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (stage, cx) = app.add_window_view(|_, _| Stage(None));
        let shader = FieldShader::new().unwrap();
        for case in Model::ALL.into_iter().map(Case::Field).chain(radial::Kind::ALL.map(Case::Radial)) {
            for space in [Space::Srgb, Space::P3] {
                let sample =
                    cx.update(|_, cx| Sample::new(case, COMBINED, space, SIDE, None, Some(&shader), cx).unwrap());
                stage.update(cx, |stage, cx| {
                    stage.0 = Some(sample.view());
                    cx.notify();
                });
                cx.run_until_parked();
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    sample.check().unwrap();
                    assert!(window.painted_quads().is_empty(), "{}", case.label());
                });
            }
        }
    }

    #[test]
    fn failed_readback_closes_stage_and_leaving_cancels_the_queue() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| FieldDemo::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        let before = cx.update(|_, cx| cx.windows().len());
        // GPUI's test platform has no native readback. Each failed column must close.
        page.update(cx, |demo, cx| demo.benchmarks.start(demo.case(), demo.space, false, cx));
        cx.run_until_parked();
        for _ in 0..COUNT {
            for ms in [20, 1] {
                cx.executor().advance_clock(Duration::from_millis(ms));
                cx.run_until_parked();
            }
            cx.update(|_, cx| assert_eq!(cx.windows().len(), before));
        }
        page.update(cx, |demo, cx| {
            assert!(demo.benchmarks.running.is_none());
            assert!(
                demo.benchmarks.reports[demo.space as usize][demo.case().index()]
                    .iter()
                    .all(|column| matches!(column, Some(Err(_))))
            );
            demo.benchmarks.start(demo.case(), demo.space, true, cx);
        });
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        // Cancel while the hidden stage is live, before a whole column completes.
        cx.update(|_, cx| assert_eq!(cx.windows().len(), before + 1));
        page.update(cx, |demo, cx| {
            demo.leave(cx);
            assert!(demo.benchmarks.running.is_none());
            assert_eq!(demo.hsv(), demo.model.initial());
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(cx.windows().len(), before));
    }
}

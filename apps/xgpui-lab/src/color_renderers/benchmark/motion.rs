//! Visible, display-paced thumb motion. Each callback advances by elapsed time,
//! so a delayed frame produces a larger step instead of slowing the whole test.
use super::*;

const SIZE: f32 = 240.;
const WARMUP: Duration = Duration::from_millis(400);
const RUN: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
struct Step {
    gap: Duration,
    distance: f32,
}

struct Metrics {
    fps: f64,
    median: f64,
    p95: f64,
    worst: f64,
    largest: f32,
    missed: Option<u64>,
}

impl Metrics {
    fn new(steps: &[Step], budget: Option<Duration>) -> Self {
        let ms = |s: Step| s.gap.as_secs_f64() * 1000.;
        let elapsed: Duration = steps.iter().map(|s| s.gap).sum();
        let missed = budget.filter(|d| !d.is_zero()).map(|interval| {
            steps
                .iter()
                .map(|s| ((s.gap.as_secs_f64() / interval.as_secs_f64()).round() as u64).saturating_sub(1))
                .sum()
        });
        Self {
            fps: steps.len() as f64 / elapsed.as_secs_f64(),
            median: percentile(steps, 50, ms),
            p95: percentile(steps, 95, ms),
            worst: steps.iter().copied().map(ms).fold(0., f64::max),
            largest: steps.iter().map(|s| s.distance).fold(0., f32::max),
            missed,
        }
    }
}

impl Case {
    fn fixed(self, hsv: Hsv) -> f32 {
        match self {
            Self::Field(model) => model.fixed_channel(hsv),
            Self::Radial(_) => 0.,
        }
    }
}

pub(super) struct Report {
    pub(super) background: bool,
    fixed: f32,
    budget: Option<Duration>,
    columns: [Metrics; COUNT],
}

impl Report {
    pub(super) fn matches(&self, case: Case, hsv: Hsv) -> bool {
        self.fixed == case.fixed(hsv)
    }

    pub(super) fn rows(&self) -> [(&'static str, [String; COUNT]); 6] {
        let columns = self.columns.each_ref();
        [
            ("Average FPS", columns.map(|m| format!("{:.1}", m.fps))),
            ("Frame gap · median", columns.map(|m| format!("{:.2} ms", m.median))),
            ("Frame gap · p95", columns.map(|m| format!("{:.2} ms", m.p95))),
            ("Longest frame gap", columns.map(|m| format!("{:.2} ms", m.worst))),
            ("Largest thumb step", columns.map(|m| format!("{:.1} px", m.largest))),
            (
                "Estimated missed refreshes",
                columns.map(|m| m.missed.map_or_else(|| "—".into(), |v| v.to_string())),
            ),
        ]
    }
    pub(super) fn caption(&self) -> String {
        let refresh = self.budget.map_or_else(|| "—".into(), |b| format!("{:.1} Hz", 1. / b.as_secs_f64()));
        format!("{SIZE} × {SIZE} · {refresh} · 2 s per renderer · Frame callbacks without readback")
    }
}

impl Sample {
    fn advance(&self, t: f32, cx: &mut App) -> (f32, f32) {
        match self {
            Self::Field(model, field, _) => field.state.update(cx, |state, cx| {
                let (sin, cos) = (t * std::f32::consts::TAU).sin_cos();
                // The upright triangle needs a smaller, lower orbit.
                let (radius, y) = if *model == Model::Triangle {
                    (0.24, 0.62)
                } else {
                    (0.38, 0.5)
                };
                let mut hsv = state.hsv;
                state.model.apply_uv(&mut hsv, (0.5 + radius * cos, y + radius * sin));
                state.set_hsv(hsv, cx);
                let (u, v) = state.model.uv_from_hsv(&state.hsv);
                (u * SIZE, v * SIZE)
            }),
            Self::Dial(kind, dial) => {
                dial.set(t, cx);
                kind.thumb_point(SIZE, dial.slider.read(cx).thumbs()[0].position)
            }
        }
    }
}

pub(super) struct Sweep {
    background: bool,
    id: Instant,
    scheduled: bool,
    case: Case,
    space: Space,
    fixed: f32,
    samples: [Sample; COUNT],
    index: usize,
    warm: Option<Instant>,
    start: Option<Instant>,
    previous: Option<(Instant, (f32, f32))>,
    steps: [Vec<Step>; COUNT],
    budget: Option<Duration>,
}

impl Sweep {
    fn new(page: &FieldDemo, cx: &mut App) -> anyhow::Result<Self> {
        let case = page.case();
        let space = page.space;
        let mut make = |i| Sample::new(case, i, space, SIZE, Some(page.hsv()), page.shader.as_ref().ok(), cx);
        let samples = [make(0)?, make(1)?, make(2)?, make(3)?];
        Ok(Self {
            background: false,
            id: Instant::now(),
            scheduled: false,
            case,
            space,
            fixed: case.fixed(page.hsv()),
            samples,
            index: 0,
            warm: None,
            start: None,
            previous: None,
            steps: Default::default(),
            budget: None,
        })
    }

    fn tick(&mut self, now: Instant, budget: Option<Duration>, cx: &mut App) -> anyhow::Result<Option<Report>> {
        let sample = &self.samples[self.index];
        sample.check()?;
        if self.index == 0 && self.warm.is_none() {
            self.budget = budget;
        }
        ensure!(self.budget == budget, "Display refresh rate changed. Run the test again.");
        if now.duration_since(*self.warm.get_or_insert(now)) < WARMUP {
            sample.advance(0., cx);
            return Ok(None);
        }
        // Give the final thumb position a frame of its own before changing panes.
        if let (Some(start), Some((last, _))) = (self.start, self.previous)
            && last.duration_since(start) >= RUN
        {
            self.index += 1;
            self.start = None;
            self.warm = None;
            self.previous = None;
            if self.index == self.samples.len() {
                return Ok(Some(Report {
                    background: self.background,
                    fixed: self.fixed,
                    budget,
                    columns: self.steps.each_ref().map(|s| Metrics::new(s, budget)),
                }));
            }
            return Ok(None);
        }
        let elapsed = now.duration_since(*self.start.get_or_insert(now));
        let t = (elapsed.as_secs_f32() / RUN.as_secs_f32()).min(1.);
        let point = sample.advance(t, cx);
        if let Some((last, (x, y))) = self.previous.replace((now, point)) {
            self.steps[self.index].push(Step { gap: now - last, distance: (point.0 - x).hypot(point.1 - y) });
        }
        Ok(None)
    }
}

impl FieldDemo {
    pub(in crate::color_renderers) fn start_sweep(&mut self, cx: &mut Context<Self>) {
        if self.benchmarks.running.is_some() || self.benchmarks.sweep.is_some() {
            return;
        }
        self.benchmarks.progress.clear();
        match Sweep::new(self, cx) {
            Ok(sweep) => self.benchmarks.sweep = Some(sweep),
            Err(err) => self.benchmarks.progress = err.to_string(),
        }
        cx.notify();
    }

    pub(in crate::color_renderers) fn sweep_screen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<LabScreen> {
        let sweep = self.benchmarks.sweep.as_mut()?;
        if !sweep.scheduled {
            sweep.scheduled = true;
            let id = sweep.id;
            let page = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let now = Instant::now();
                let _ = page.update(cx, |page, cx| {
                    let bench = &mut page.benchmarks;
                    let Some(run) = &mut bench.sweep else {
                        return;
                    };
                    if run.id != id {
                        return;
                    }
                    run.scheduled = false;
                    run.background |= !window.is_window_active();
                    let outcome = if run.space == Space::P3
                        && window.color_status().effective() != gpui::WindowColorMode::WideGamutSdr
                    {
                        Err(anyhow::anyhow!("Requested benchmark output is unavailable"))
                    } else {
                        run.tick(now, window.refresh_interval(cx).filter(|d| !d.is_zero()), cx)
                    };
                    match outcome {
                        Ok(Some(report)) => {
                            bench.motion_reports[run.space as usize][run.case.index()] = Some(report);
                            bench.sweep = None;
                        }
                        Ok(None) => {}
                        Err(err) => {
                            bench.progress = err.to_string();
                            bench.sweep = None;
                        }
                    }
                    cx.notify();
                });
            });
        }
        let index = sweep.index;
        let visual = div()
            .relative()
            .size(px(SIZE))
            .mx_auto()
            .child(sweep.samples[index].view())
            .child(div().absolute().inset_0().block_mouse_except_scroll());
        let pane = ComparePane::new(sweep.space.headings()[index], visual).without_surface();
        Some(
            LabScreen::new("color-renderers-motion", self.look.clone())
                .crumb(APP.label, sweep.case.label())
                .title("Thumb smoothness")
                .lede("Each renderer follows the same path for two seconds after warm-up. Keep this window active.")
                .hero(Hero::stage(pane))
                .caption(format!("{} / {COUNT} · {}", index + 1, sweep.case.label()))
                .player(self.benchmarks.sweep_player()),
        )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn gap_statistics_distinguish_a_hitch_from_a_uniform_run() {
        let mut steps = [Step { gap: Duration::from_millis(10), distance: 2. }; 20];
        let budget = Some(steps[0].gap);
        let even = Metrics::new(&steps, budget);
        assert_eq!(even.missed, Some(0));
        assert_eq!(even.fps, 100.);
        steps[1] = Step { gap: Duration::from_millis(40), distance: 8. };
        let hitch = Metrics::new(&steps, budget);
        assert_eq!(hitch.missed, Some(3));
        assert_eq!((hitch.median, hitch.p95, hitch.worst, hitch.largest), (10., 10., 40., 8.));
        assert!((hitch.fps - 20. / 0.23).abs() < 0.01);
        assert_eq!(Metrics::new(&steps, None).missed, None);
    }

    #[test]
    fn sweeps_skip_warmup_preserve_selections_and_cancel_on_navigation() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| FieldDemo::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| {
            page.set_model(Model::Triangle, cx);
            for route in ["Field", "Radial"] {
                page.enter(route, cx);
                let hsv = page.hsv();
                let position = page.active_radial().map(|r| r.dials[0].slider.read(cx).thumbs()[0].position);
                let mut sweep = Sweep::new(page, cx).unwrap();
                let mut now = Instant::now();
                let mut result = None;
                let interval = Duration::from_millis(20);
                for _ in RENDERERS {
                    sweep.tick(now, Some(interval), cx).unwrap();
                    now += WARMUP;
                    for _ in 0..=100 {
                        assert!(sweep.tick(now, Some(interval), cx).unwrap().is_none());
                        now += interval;
                    }
                    result = sweep.tick(now, Some(interval), cx).unwrap();
                    now += interval;
                }
                let report = result.unwrap();
                for m in report.columns {
                    assert_eq!(m.fps, 50.);
                    assert_eq!(m.missed, Some(0));
                    assert!(m.largest > 2. && m.largest < 7.);
                }
                assert_eq!(page.hsv(), hsv);
                assert_eq!(page.active_radial().map(|r| r.dials[0].slider.read(cx).thumbs()[0].position), position);
                page.start_sweep(cx);
                assert!(page.benchmarks.sweep.is_some());
                page.leave(cx);
                assert!(page.benchmarks.sweep.is_none());
            }
        });
    }
}

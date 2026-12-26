//! Embedded svg-lab scene, progressive scheduling, and media-lab path effects.
mod scene;
mod paths;
mod views;
mod camera;
mod imports;
mod scaling;
mod screens;
mod palette;
pub(crate) mod benchmarks;

use crate::language::LabLabel as _;
use std::{sync::Arc, time::Instant};
use gpui::{AppContext, Context, Entity, RenderImage, SharedString, size};
use xgpui_luma::{
    interaction::surface::{Navigation, Surface, SurfaceExt, SurfacePolicy},
    controls::{button::Button, slider::Slider, switch::Switch},
};
use xgpui_luma_look_radix::{self as radix, Look};
use xgpui_svg::{SvgDocument, SvgStatus, SvgScheduler, SchedulerLimits, RasterPolicy, MIB};
use xgpui_curve::measure::MeasuredPath;

struct Asset {
    document: SvgDocument,
    fixed: Arc<RenderImage>,
    parse_ms: f64,
    raster_ms: f64,
    logical: gpui::Size<f32>,
    bytes: Vec<u8>,
    source: Option<std::path::PathBuf>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Clip,
    Shadow,
    Background,
    Budget,
    Jobs,
    Pool,
    Tiles,
    Dash,
    Reset,
    Benchmark,
    Open,
    Builtin,
    Gallery,
    Eager,
    Animate,
    Zoom1,
    Zoom2,
    Zoom4,
    Zoom8,
    Zoom16,
    DevicePixels,
    ScalingBudget,
    Preview,
    Settle,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parameter {
    Zoom,
    PanX,
    PanY,
    Trim,
    Phase,
    Width,
}
impl Parameter {
    fn config(self) -> (&'static str, f32, f32, f32) {
        match self {
            Self::Zoom => ("Zoom", 0.25, 16., 1.),
            Self::PanX => ("Pan X", -600., 600., 0.),
            Self::PanY => ("Pan Y", -400., 400., 0.),
            Self::Trim => ("Trim", 0., 1., 0.68),
            Self::Phase => ("Dash phase", 0., 80., 0.),
            Self::Width => ("Stroke width", 2., 16., 4.),
        }
    }
}
#[derive(Clone, Copy)]
enum Backdrop {
    Dark,
    White,
    Transparent,
}
impl Backdrop {
    fn color(self) -> gpui::Hsla {
        match self {
            Self::Dark => gpui::rgb(palette::DARK).into(),
            Self::White => gpui::rgb(palette::WHITE).into(),
            Self::Transparent => gpui::rgba(0).into(),
        }
    }
}
pub struct SvgPage {
    transport: crate::lab_controls::playback::Player,
    look: Arc<Look>,
    active_tab: SharedString,
    asset: anyhow::Result<Asset>,
    status: Option<SvgStatus>,
    rendering_status: Option<SvgStatus>,
    policy: RasterPolicy,
    scheduler: anyhow::Result<SvgScheduler>,
    jobs: usize,
    pool_index: usize,
    tiles: usize,
    clipped: bool,
    shadow: bool,
    backdrop: Backdrop,
    dash: usize,
    values: [f32; 6],
    paths: anyhow::Result<Vec<MeasuredPath>>,
    buttons: Vec<(Action, Entity<Button>)>,
    choices: Vec<(Action, crate::lab_controls::Choice)>,
    sliders: Vec<(Parameter, Slider)>,
    numbers: Vec<crate::screen::Number>,
    switches: Vec<(Action, Switch)>,
    benchmarking: bool,
    bench_progress: crate::benchmarks::progress::Progress,
    bench_result: Option<Result<Vec<serde_json::Value>, String>>,
    bench_table: xgpui_luma::controls::table::Table<crate::benchmarks::svg_table::Row>,
    bench_thumbnail: Option<Arc<RenderImage>>,
    density: f32,
    camera: camera::Camera,
    panels: [Surface<Self>; 2],
    gallery_zoom: Surface<Self>,
    animate: bool,
    motion_allowed: bool,
    started: Instant,
    load_request: u64,
    loading: bool,
    load_error: Option<String>,
    /// A gallery folder's artwork; empty shows the built-in scene and `samples`.
    gallery_docs: Vec<(String, SvgDocument)>,
    /// The bundled sample artwork, parsed once.
    samples: Vec<(String, SvgDocument)>,
    gallery_columns: usize,
    eager: bool,
}
impl SvgPage {
    fn init_choices(&mut self, cx: &mut Context<Self>) {
        self.choices = [
            Action::ScalingBudget,
            Action::Preview,
            Action::Settle,
            Action::Budget,
            Action::Jobs,
            Action::Pool,
            Action::Tiles,
            Action::Dash,
            Action::Background,
        ]
        .into_iter()
        .map(|action| {
            let (label, options, selected) = self.choice_options(action);
            let choice = crate::lab_controls::Choice::new(
                format!("svg_lab-{action:?}"),
                label,
                &self.look,
                options,
                selected,
                cx,
                move |this: &mut Self, index, cx| this.select_choice(action, index, cx),
            );
            (action, choice)
        })
        .collect();
    }
    fn sync_choices(&self, cx: &mut gpui::App) {
        for (action, choice) in &self.choices {
            let (_, options, selected) = self.choice_options(*action);
            choice.sync(options, selected, cx);
        }
    }
    fn choice_options(&self, action: Action) -> (&'static str, Vec<String>, usize) {
        match action {
            Action::Background => {
                ("Backdrop", crate::lab_controls::labels(&["Dark", "White", "Transparent"]), self.backdrop as usize)
            }
            Action::ScalingBudget => (
                "Scaling budget",
                crate::lab_controls::labels(&["256 KiB", "1 MiB", "4 MiB", "16 MiB", "32 MiB"]),
                [MIB / 4, MIB, 4 * MIB, 16 * MIB, 32 * MIB]
                    .iter()
                    .position(|&n| n == self.policy.max_output_bytes)
                    .unwrap_or(3),
            ),
            Action::Preview => (
                "Preview resolution",
                crate::lab_controls::labels(&["128 px", "320 px", "640 px"]),
                [128, 320, 640].iter().position(|&n| n == self.policy.preview_edge).unwrap_or(0),
            ),
            Action::Settle => (
                "Settle delay",
                crate::lab_controls::labels(&["50 ms", "120 ms", "300 ms"]),
                [50, 120, 300].iter().position(|&n| n == self.policy.settle_delay.as_millis()).unwrap_or(1),
            ),
            Action::Budget => (
                "Output budget",
                crate::lab_controls::labels(&["256 KiB", "1 MiB", "4 MiB", "16 MiB", "32 MiB"]),
                [MIB / 4, MIB, 4 * MIB, 16 * MIB, 32 * MIB]
                    .iter()
                    .position(|&n| n == self.policy.max_output_bytes)
                    .unwrap_or(3),
            ),
            Action::Jobs => (
                "Job limit",
                crate::lab_controls::labels(&["1", "2", "4"]),
                [1, 2, 4].iter().position(|&n| n == self.jobs).unwrap_or(0),
            ),
            Action::Pool => {
                ("Pool budget", crate::lab_controls::labels(&["16 MiB", "32 MiB", "64 MiB"]), self.pool_index)
            }
            Action::Tiles => (
                "Gallery size",
                crate::lab_controls::labels(&["6", "12", "24", "48", "96"]),
                [6, 12, 24, 48, 96].iter().position(|&n| n == self.tiles).unwrap_or(0),
            ),
            Action::Dash => (
                "Dash pattern",
                crate::lab_controls::labels(&["Solid", "16 / 8 px", "4 / 7 px", "18 / 5 / 3 px"]),
                self.dash,
            ),
            _ => unreachable!("action has no selector"),
        }
    }
    fn select_choice(&mut self, action: Action, index: usize, cx: &mut Context<Self>) {
        match action {
            Action::Background => self.backdrop = [Backdrop::Dark, Backdrop::White, Backdrop::Transparent][index],
            Action::ScalingBudget => {
                self.policy.max_output_bytes = [MIB / 4, MIB, 4 * MIB, 16 * MIB, 32 * MIB][index];
            }
            Action::Preview => {
                self.policy.preview_edge = [128, 320, 640][index];
            }
            Action::Settle => {
                self.policy.settle_delay = std::time::Duration::from_millis([50, 120, 300][index]);
            }
            Action::Budget => {
                self.policy.max_output_bytes = [MIB / 4, MIB, 4 * MIB, 16 * MIB, 32 * MIB][index];
            }
            Action::Jobs => {
                self.jobs = [1, 2, 4][index];
                self.reset_scheduler();
            }
            Action::Pool => {
                self.pool_index = index;
                self.reset_scheduler();
            }
            Action::Tiles => {
                self.tiles = [6, 12, 24, 48, 96][index];
            }
            Action::Dash => {
                self.dash = index;
            }
            _ => unreachable!("action has no selector"),
        }

        cx.notify();
    }

    /// The gallery's documents: an opened folder's, or the built-in scene then the samples.
    pub(super) fn gallery_len(&self) -> usize {
        if self.gallery_docs.is_empty() {
            1 + self.samples.len()
        } else {
            self.gallery_docs.len()
        }
    }
    /// The gallery tile `index`'s name and document, repeating the set across the tiles.
    pub(super) fn gallery_doc(&self, builtin: &SvgDocument, index: usize) -> (&str, SvgDocument) {
        let index = index % self.gallery_len();
        if !self.gallery_docs.is_empty() {
            let (name, doc) = &self.gallery_docs[index];
            (name.as_str(), doc.clone())
        } else if index == 0 {
            ("Ribbon/leaf · built-in", builtin.clone())
        } else {
            let (name, doc) = &self.samples[index - 1];
            (name.as_str(), doc.clone())
        }
    }

    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let buttons = [
            (Action::Zoom1, "1×"),
            (Action::Zoom2, "2×"),
            (Action::Zoom4, "4×"),
            (Action::Zoom8, "8×"),
            (Action::Zoom16, "16×"),
            (Action::DevicePixels, "1 source px / device px"),
            (Action::Open, "Open SVG…"),
            (Action::Builtin, "Built-in scene"),
            (Action::Gallery, "Open gallery folder…"),
            (Action::Eager, "Toggle visible / eager"),
            (Action::Clip, "Toggle SVG clipping"),
            (Action::Shadow, "Toggle SVG shadow"),
            (Action::Reset, "Reset view"),
            (Action::Benchmark, "Run 5 CPU samples"),
        ]
        .map(|(action, label)| {
            (
                action,
                radix::Button::new(format!("svg-lab-{action:?}"))
                    .look(look.as_ref())
                    .outline()
                    .lab_label(label)
                    .on_activate(cx, move |this: &mut Self, cx| this.action(action, cx))
                    .spawn(cx),
            )
        })
        .to_vec();
        let sliders = [
            Parameter::Zoom,
            Parameter::PanX,
            Parameter::PanY,
            Parameter::Trim,
            Parameter::Phase,
            Parameter::Width,
        ]
        .map(|parameter| {
            let (_, min, max, value) = parameter.config();
            (
                parameter,
                radix::Slider::new(format!("svg-lab-{parameter:?}"))
                    .look(look.as_ref())
                    .size(radix::SliderSize::One)
                    .range(min..max)
                    .value(value as f64)
                    .step(if matches!(parameter, Parameter::Zoom | Parameter::Trim) {
                        0.01
                    } else {
                        1.
                    })
                    .on_value_changed(cx, move |this: &mut Self, _, value, cx| {
                        if parameter == Parameter::Zoom {
                            this.camera.zoom_at(gpui::point(gpui::px(0.), gpui::px(0.)), value / this.camera.zoom);
                            this.copy_camera(cx);
                        } else {
                            this.values[parameter as usize] = value;
                            this.camera.pan = gpui::point(gpui::px(this.values[1]), gpui::px(this.values[2]));
                        }
                        cx.notify();
                    })
                    .spawn(cx),
            )
        })
        .to_vec();
        let asset = Self::build(false, true, cx);
        let bench_thumbnail = asset.as_ref().ok().map(|asset| asset.fixed.clone());
        let bench_table = crate::benchmarks::svg_table::build(&look, cx);
        bench_table.update(cx, |t, cx| {
            let _ = t.set_items(
                crate::benchmarks::svg_table::with_image(
                    crate::benchmarks::svg_table::rows(&crate::benchmarks::svg_table::samples(1.)),
                    bench_thumbnail.clone(),
                ),
                cx,
            );
        });
        let mut page = Self {
            bench_table,
            bench_thumbnail,
            transport: crate::lab_controls::playback::Player::new(
                "svg-action-Animate",
                &look,
                cx,
                |page: &mut Self, cx| {
                    page.action(Action::Animate, cx);
                },
            ),
            look: look.clone(),
            numbers: Vec::new(),
            switches: Vec::new(),
            active_tab: "Rendering".into(),
            asset,
            status: None,
            rendering_status: None,
            policy: Default::default(),
            scheduler: SvgScheduler::new(SchedulerLimits { max_jobs: 2, max_bytes: 64 * MIB }),
            jobs: 2,
            pool_index: 2,
            tiles: 24,
            clipped: false,
            shadow: true,
            backdrop: Backdrop::Dark,
            dash: 1,
            values: [1., 0., 0., 0.68, 0., 4.],
            paths: paths::samples(),
            buttons,
            choices: Vec::new(),
            sliders,
            benchmarking: false,
            bench_progress: Default::default(),
            bench_result: None,
            density: 1.,
            camera: Default::default(),
            panels: std::array::from_fn(|_| SurfacePolicy::viewer().on_navigate_in(Self::navigate).bind(cx)),
            gallery_zoom: SurfacePolicy::viewer()
                .zoom_only()
                .on_navigate_in(|page: &mut Self, request, input| {
                    let Navigation::Zoom { factor, .. } = request else {
                        return false;
                    };
                    page.zoom_at(Default::default(), factor as f32, input.app);
                    true
                })
                .bind(cx),
            animate: false,
            motion_allowed: true,
            started: Instant::now(),
            load_request: 0,
            loading: false,
            load_error: None,
            gallery_docs: vec![],
            samples: bundled_samples(&cx.svg_renderer()),
            gallery_columns: 3,
            eager: false,
        };
        page.numbers = page
            .sliders
            .iter()
            .map(|(parameter, slider)| {
                let parameter = *parameter;
                let (label, min, max, value) = parameter.config();
                crate::screen::Number::attach(
                    &format!("svg-number-{parameter:?}"),
                    label,
                    (
                        min,
                        max,
                        if matches!(parameter, Parameter::Zoom | Parameter::Trim) {
                            0.01
                        } else {
                            1.
                        },
                    ),
                    value,
                    slider.clone(),
                    &look,
                    cx,
                    move |this: &mut Self, value, cx| {
                        if parameter == Parameter::Zoom {
                            this.camera.zoom_at(gpui::point(gpui::px(0.), gpui::px(0.)), value / this.camera.zoom);
                            this.copy_camera(cx);
                        } else {
                            this.values[parameter as usize] = value;
                            if matches!(parameter, Parameter::PanX | Parameter::PanY) {
                                this.camera.pan = gpui::point(gpui::px(this.values[1]), gpui::px(this.values[2]));
                            } else {
                                this.animate = false;
                            }
                        }
                        this.values[parameter as usize]
                    },
                )
            })
            .collect();
        page.switches = [
            (Action::Clip, "Clip artwork", false),
            (Action::Shadow, "Artwork shadow", true),
            (Action::Eager, "Eager loading", false),
        ]
        .into_iter()
        .map(|(action, label, on)| {
            let switch = radix::Switch::new(format!("svg-switch-{action:?}"))
                .look(&look)
                .lab_label(label)
                .checked(on)
                .on_value_changed(cx, move |this: &mut Self, on, cx| {
                    if this.switch_value(action) != on {
                        this.action(action, cx);
                    }
                })
                .spawn(cx);
            (action, switch)
        })
        .collect();
        page.init_choices(cx);
        page
    }
    fn build(clipped: bool, shadow: bool, cx: &Context<Self>) -> anyhow::Result<Asset> {
        Self::from_bytes(&cx.svg_renderer(), scene::svg(clipped, shadow).into_bytes(), None)
    }

    pub fn activate(&mut self, tab: SharedString, cx: &mut Context<Self>) {
        self.cancel_navigation();
        self.active_tab = tab;
        cx.notify();
    }
    fn reset_scheduler(&mut self) {
        self.scheduler =
            SvgScheduler::new(SchedulerLimits { max_jobs: self.jobs, max_bytes: [16, 32, 64][self.pool_index] * MIB });
    }
    fn action(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::ScalingBudget
            | Action::Preview
            | Action::Settle
            | Action::Budget
            | Action::Jobs
            | Action::Pool
            | Action::Tiles
            | Action::Dash
            | Action::Background => unreachable!("selector setting"),
            Action::Zoom1 | Action::Zoom2 | Action::Zoom4 | Action::Zoom8 | Action::Zoom16 | Action::DevicePixels => {
                let zoom = match action {
                    Action::Zoom2 => 2.,
                    Action::Zoom4 => 4.,
                    Action::Zoom8 => 8.,
                    Action::Zoom16 => 16.,
                    Action::DevicePixels => 1. / self.density,
                    _ => 1.,
                };
                self.zoom_at(gpui::point(gpui::px(0.), gpui::px(0.)), zoom / self.camera.zoom, cx);
            }
            Action::Open => self.open_svg(cx),
            Action::Gallery => self.open_gallery(cx),
            Action::Eager => self.eager = !self.eager,
            Action::Builtin => {
                self.load_request += 1;
                self.loading = false;
                self.load_error = None;
                self.asset = Self::build(self.clipped, self.shadow, cx);
                self.status = None;
                self.rendering_status = None;
                self.camera = Default::default();
                self.copy_camera(cx);
                self.gallery_docs.clear();
            }
            Action::Animate => {
                if self.animate {
                    self.values[3] = self.effective_trim();
                    self.values[4] = self.effective_phase().rem_euclid(80.);
                }
                self.animate = !self.animate;
                self.started = Instant::now();
            }
            Action::Clip | Action::Shadow => {
                if self.asset.as_ref().is_ok_and(|asset| asset.source.is_some()) {
                    return;
                }
                if action == Action::Clip {
                    self.clipped = !self.clipped;
                } else {
                    self.shadow = !self.shadow;
                }
                self.load_request += 1;
                self.loading = false;
                self.asset = Self::build(self.clipped, self.shadow, cx);
                self.camera.scene_size = gpui::size(320., 240.);
                self.status = None;
                self.rendering_status = None;
            }
            Action::Reset => {
                if self.active_tab == "Path Effects" {
                    self.animate = false;
                    for (parameter, slider) in self.sliders.iter().skip(3) {
                        self.values[*parameter as usize] = parameter.config().3;
                        slider.update(cx, |slider, cx| slider.set_value(parameter.config().3, cx));
                    }
                } else {
                    self.camera.zoom = 1.;
                    self.camera.pan = gpui::point(gpui::px(0.), gpui::px(0.));
                    self.policy = RasterPolicy::default();
                    self.copy_camera(cx);
                }
            }
            Action::Benchmark => self.benchmark(cx),
        }
        cx.notify();
    }
    fn sync_bench_thumbnail(&mut self, cx: &mut Context<Self>) {
        if self.benchmarking || self.bench_result.is_some() {
            return;
        }
        let image = self.asset.as_ref().ok().map(|asset| asset.fixed.clone());
        let same = match (&image, &self.bench_thumbnail) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.bench_thumbnail = image.clone();
        let rows = crate::benchmarks::svg_table::with_image(
            crate::benchmarks::svg_table::rows(&crate::benchmarks::svg_table::samples(self.values[0])),
            image,
        );
        self.bench_table.update(cx, |t, cx| {
            let _ = t.set_items(rows, cx);
        });
    }
    fn benchmark(&mut self, cx: &mut Context<Self>) {
        if self.benchmarking {
            return;
        }
        let renderer = cx.svg_renderer();
        let source = match &self.asset {
            Ok(asset) => asset.bytes.clone(),
            Err(_) => return,
        };
        self.benchmarking = true;
        self.bench_result = None;
        self.bench_thumbnail = self.asset.as_ref().ok().map(|asset| asset.fixed.clone());
        self.bench_progress = Default::default();
        let progress = self.bench_progress.clone();
        let plan = crate::benchmarks::svg_table::samples(self.values[0]);
        self.bench_table.update(cx, |t, cx| {
            let _ = t.set_items(
                crate::benchmarks::svg_table::with_image(
                    crate::benchmarks::svg_table::rows(&plan),
                    self.bench_thumbnail.clone(),
                ),
                cx,
            );
        });
        progress.plan(plan);
        progress.case("Artwork / five CPU samples");
        let ticker = progress.clone();
        cx.spawn(async move |this, cx| {
            let mut last_rows = Vec::new();
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
                let (_, partial) = ticker.snapshot();
                let keep = this
                    .update(cx, |this, cx| {
                        if !this.benchmarking || !this.bench_progress.same(&ticker) {
                            return false;
                        }
                        if partial != last_rows {
                            let rows = crate::benchmarks::svg_table::with_image(
                                crate::benchmarks::svg_table::rows(&partial),
                                this.bench_thumbnail.clone(),
                            );
                            this.bench_table.update(cx, |t, cx| {
                                let _ = t.set_items(rows, cx);
                            });
                            last_rows = partial.clone();
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
        let policy = self.policy;
        let logical = self.camera.scene_size;
        let zoom = self.values[0];
        let density = self.density;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut rows = Vec::new();
                    let resolution = policy.resolution(logical, zoom, density)?;
                    for index in 0..5 {
                        progress.running(&format!("Sample {}",index+1),zoom as f64);
                        progress.stage(format!("Parsing sample {} of 5",index+1));
                        let start = Instant::now();
                        let document = SvgDocument::parse(&renderer, &source)?;
                        let parse = start.elapsed().as_secs_f64() * 1000.;
                        progress.stage(format!("Rasterizing sample {} of 5 · {}×{} px",index+1,i32::from(resolution.output.width),i32::from(resolution.output.height)));
                        let raster = document.rasterize(&renderer, resolution.output, policy.max_output_bytes)?;
                        let report=serde_json::json!({"id":format!("Sample {}",index+1),"zoom":zoom,
                            "parse_ms":parse,"raster_ms":raster.ms,
                            "pixel_width":i32::from(resolution.output.width),"pixel_height":i32::from(resolution.output.height)});
                        progress.completed(report.clone());
                        rows.push(report);
                    }
                    Ok::<_, anyhow::Error>(rows)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.benchmarking = false;
                this.bench_progress.settle(None,false);
                let rows=crate::benchmarks::svg_table::with_image(crate::benchmarks::svg_table::rows(&this.bench_progress.snapshot().1),this.bench_thumbnail.clone());
                this.bench_table.update(cx,|table,cx|{let _=table.set_items(rows,cx);});
                this.bench_result = Some(result.map_err(|error| error.to_string()));
                cx.notify();
            });
        })
        .detach();
    }
}

/// The bundled sample artwork for the gallery (the benchmark corpus's files, credited in NOTICE and
/// `corpus.json`), labelled with title and creator. A file that fails to parse is left out.
fn bundled_samples(renderer: &gpui::SvgRenderer) -> Vec<(String, SvgDocument)> {
    fn label(id: &str) -> &str {
        match id {
            "camera" => "Digital camera · AJ Ashton",
            "grapes" => "Green grapes · rg1024",
            "metal" => "Metal effect · rg1024",
            "dragon" => "Dragon · Ebaychatter0, CC BY-SA 3.0",
            other => other,
        }
    }
    benchmarks::SAMPLES
        .iter()
        .filter_map(|(id, bytes)| match SvgDocument::parse(renderer, bytes) {
            Ok(document) => Some((label(id).to_owned(), document)),
            Err(error) => {
                log::warn!("Bundled SVG sample {id}: {error:#}");
                None
            }
        })
        .collect()
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{Action, SvgPage, MIB};
    use gpui::{TestAppContext, px};
    use xgpui_luma::controls::button::ButtonEvent;

    #[test]
    fn the_gallery_starts_with_the_built_in_scene_and_the_bundled_samples() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (page, cx) = app.add_window_view(|_, cx| SvgPage::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| page.activate("Scheduling & Cache".into(), cx));
        cx.run_until_parked();
        let names = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let page = page.read(cx);
                let builtin = page.asset.as_ref().unwrap().document.clone();
                (0..page.gallery_len()).map(|i| page.gallery_doc(&builtin, i).0.to_owned()).collect::<Vec<_>>()
            })
        };
        let expected = [
            "Ribbon/leaf · built-in",
            "Digital camera · AJ Ashton",
            "Green grapes · rg1024",
            "Metal effect · rg1024",
            "Dragon · Ebaychatter0, CC BY-SA 3.0",
        ];
        assert_eq!(names(cx), expected, "every bundled sample parses and is credited");
        // A folder's artwork replaces them; Built-in scene brings them back.
        let folder = cx.update(|_, cx| page.read(cx).samples[0].1.clone());
        page.update(cx, |page, _| page.gallery_docs = vec![("mine.svg".into(), folder)]);
        assert_eq!(names(cx), ["mine.svg"]);
        let builtin =
            cx.update(|_, cx| page.read(cx).buttons.iter().find(|(id, _)| *id == Action::Builtin).unwrap().1.clone());
        builtin.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        cx.run_until_parked();
        assert_eq!(names(cx), expected);
    }

    #[test]
    fn svg_tabs_render_and_luma_budget_controls_update_scheduler() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (page, cx) = app.add_window_view(|_, cx| SvgPage::new(crate::theme::default_look(), cx));
        for tab in ["Rendering", "Scaling", "Path Effects", "Scheduling & Cache", "Benchmarks"] {
            page.update(cx, |page, cx| page.activate(tab.into(), cx));
            cx.run_until_parked();
        }
        let pool =
            cx.update(|_, cx| page.read(cx).choices.iter().find(|(id, _)| *id == Action::Pool).unwrap().1.clone());
        cx.update(|_, cx| pool.select(0, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert!(page.asset.is_ok());
            assert_eq!(page.scheduler.as_ref().unwrap().limits().max_bytes, 16 * MIB);
            let paths = page.paths.as_ref().unwrap();
            assert_eq!(paths.len(), 3);
            for path in paths {
                assert!(path.length() > 0.);
                let effect = super::paths::effect(0.68, 3, 11.).unwrap();
                assert!(super::paths::stroke(path, &effect, 4.).unwrap().is_some());
            }
        });
        let run =
            cx.update(|_, cx| page.read(cx).buttons.iter().find(|(id, _)| *id == Action::Benchmark).unwrap().1.clone());
        run.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert!(!page.benchmarking);
            assert_eq!(page.bench_result.as_ref().unwrap().as_ref().unwrap().len(), 5);
        });
    }
    #[test]
    fn rendering_and_scaling_have_distinct_controls_and_preserve_scaling_camera() {
        use gpui::{VisualTestContext, div, point, prelude::*, size};
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let window =
            app.open_window(size(px(1600.), px(1800.)), |_, cx| SvgPage::new(crate::theme::default_look(), cx));
        let page = window.root(&mut app).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), &app);
        let draw = |cx: &mut VisualTestContext| {
            cx.draw(point(px(0.), px(0.)), size(px(1600.), px(1800.)), |_, _| div().size_full().child(page.clone()));
        };
        draw(&mut cx);
        assert!(cx.debug_bounds("svg-rendering-comparison").is_some());
        assert!(cx.debug_bounds("svg-scaling-comparison").is_none());
        assert!(cx.debug_bounds("svg-action-Clip").is_some());
        assert!(cx.debug_bounds("svg-action-Zoom8").is_none());
        page.update(&mut cx, |page, cx| page.activate("Scaling".into(), cx));
        draw(&mut cx);
        assert!(cx.debug_bounds("svg-scaling-comparison").is_some());
        assert!(cx.debug_bounds("svg-rendering-comparison").is_none());
        assert!(cx.debug_bounds("svg-action-Clip").is_none());
        assert!(cx.debug_bounds("svg-action-Zoom8").is_some());
        let zoom =
            cx.update(|_, cx| page.read(cx).buttons.iter().find(|(id, _)| *id == Action::Zoom8).unwrap().1.clone());
        zoom.update(&mut cx, |_, cx| cx.emit(ButtonEvent::Activate));
        cx.run_until_parked();
        page.update(&mut cx, |page, cx| {
            page.zoom_at(point(px(30.), px(20.)), 1., cx);
            page.camera.pan = point(px(70.), px(-20.));
            page.copy_camera(cx);
            page.activate("Rendering".into(), cx);
        });
        draw(&mut cx);
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert_eq!(page.camera.zoom, 8.);
            assert_eq!(page.camera.pan, point(px(70.), px(-20.)));
            let status = page.rendering_status.as_ref().expect("independent Rendering SVG status");
            let actual = status.resolution.unwrap().requested;
            let logical = page.asset.as_ref().unwrap().logical;
            assert_eq!(
                i32::from(actual.width),
                (logical.width * page.density).ceil() as i32,
                "Rendering must remain at 1× despite the retained Scaling camera"
            );
        });
        page.update(&mut cx, |page, cx| page.activate("Scaling".into(), cx));
        draw(&mut cx);
        cx.update(|_, cx| assert_eq!(page.read(cx).camera.zoom, 8.));
    }

    #[test]
    fn scaling_budget_caps_detail_and_reset_preserves_path_parameters() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| SvgPage::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| {
            page.activate("Scaling".into(), cx);
            page.action(Action::Zoom16, cx);
            page.select_choice(Action::ScalingBudget, 0, cx); // 0.25 MiB
            page.select_choice(Action::Preview, 0, cx);
            page.select_choice(Action::Settle, 2, cx);
            let logical = page.asset.as_ref().unwrap().logical;
            let resolution = page.policy.resolution(logical, page.camera.zoom, 2.).unwrap();
            assert!(resolution.limited());
            assert!(xgpui_svg::image_bytes(resolution.output) <= MIB / 4);
            let preview = page.policy.preview(resolution.output);
            assert!(i32::from(preview.width) <= 128 && i32::from(preview.height) <= 128);
            assert_eq!(page.policy.settle_delay.as_millis(), 300);
            page.values[3] = 0.25;
            page.action(Action::Reset, cx);
            assert_eq!(page.camera.zoom, 1.);
            assert_eq!(page.policy, super::RasterPolicy::default());
            assert_eq!(page.values[3], 0.25, "Scaling reset must not reset Path Effects");
            page.action(Action::Zoom4, cx);
            page.activate("Path Effects".into(), cx);
            page.action(Action::Reset, cx);
            assert_eq!(page.values[3], 0.68);
            assert_eq!(page.camera.zoom, 4., "Path reset must not reset the Scaling camera");
        });
        cx.run_until_parked();
    }
}

#[cfg(all(test, feature = "test-support"))]
mod screen_tests;
#[cfg(all(test, feature = "test-support"))]
mod animation_checks;

/// The page entity that serves an SVG page: the tabbed lab, or the benchmark suite.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Tabs,
    Benchmarks,
}

impl crate::mini_app::PageSet for Slot {
    fn for_page(page: &'static str) -> Self {
        match page {
            "Benchmarks" => Self::Benchmarks,
            _ => Self::Tabs,
        }
    }

    fn build(self, services: &crate::mini_app::Services, cx: &mut gpui::App) -> Box<dyn crate::mini_app::Mounted> {
        use gpui::AppContext as _;
        let look = services.look.clone();
        match self {
            Self::Tabs => Box::new(cx.new(|cx| SvgPage::new(look, cx))),
            Self::Benchmarks => {
                Box::new(cx.new(|cx| crate::benchmarks::Page::new(crate::benchmarks::Suite::Svg, look, cx)))
            }
        }
    }
}

impl crate::mini_app::MiniApp for SvgPage {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.activate(page.into(), cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.transport.leave(cx);
        self.suspend();
    }
}

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("xgpui-svg"),
    label: "xgpui-svg",
    group: crate::mini_app::Group::Extension,
    pages: &[
        ("Rendering", "Rendering"),
        ("Scaling", "Scaling"),
        ("Path Effects", "Path Effects"),
        ("Scheduling & Cache", "Scheduling & Cache"),
        ("Benchmarks", "Benchmarks"),
    ],
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|_| crate::mini_app::Router::<Slot>::new(services.clone())))
    },
};

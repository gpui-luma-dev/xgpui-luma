//! Explicit native capture probe for the imported app pages; never runs on normal navigation.
use crate::app::Route;
use crate::mini_app::{ColorRequirement, Mounted};
use crate::theme::ColorVizLookExt;
use anyhow::Result;
use gpui::{prelude::*, *};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Pages to capture, resolved with the same `section/page` rules as `--open`.
const PAGES: [&str; 6] = [
    "xgpui-canvas/Spatial Canvas",
    "xgpui-canvas/Mandelbrot",
    "xgpui-shader/Pastel Waves",
    "Standalone Benchmarks/Quad Benchmark",
    "Standalone Benchmarks/Color Field Benchmark",
    "Standalone Benchmarks/Dense Metal Producers",
];
const MIN_TICKS: usize = 20;
const MIN_SETTLE: Duration = Duration::from_millis(400);
const MAX_SETTLE: Duration = Duration::from_secs(15);

struct Probe {
    /// The page being captured, mounted through the same factory the shell navigates with.
    page: Option<(Route, Box<dyn Mounted>)>,
    stage: usize,
    ticks: usize,
    started: Instant,
    output: PathBuf,
    reports: Vec<serde_json::Value>,
    pending: bool,
}

impl Probe {
    /// Mount and enter the current stage's page.
    fn begin_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = Route::resolve(PAGES[self.stage]).expect("demo-check page exists");
        let app = route.mount(&crate::mini_app::Services { look: crate::theme::default_look(), p3_error: None }, cx);
        app.enter(route.page(), cx);
        let color = match app.presentation(cx).color {
            ColorRequirement::Sdr => WindowColorMode::Default,
            ColorRequirement::Any | ColorRequirement::WideGamut => WindowColorMode::WideGamutSdr,
        };
        let _ = window.set_color_mode(color);
        self.page = Some((route, app));
        self.started = Instant::now();
    }

    fn settled(&self, cx: &App) -> bool {
        self.page.as_ref().is_some_and(|(_, app)| app.ready_for_capture(cx))
    }

    /// Save the frame, stop the page, and move to the next stage or finish.
    fn finish_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let (route, app) = self.page.take().expect("a stage is running");
        anyhow::ensure!(
            self.started.elapsed() < MAX_SETTLE || app.ready_for_capture(cx),
            "page did not settle within 15 seconds: {}",
            route.page()
        );
        let image = window.render_to_image()?;
        anyhow::ensure!(image.width() > 0 && image.height() > 0, "empty page capture");
        let filename = format!("{}.png", self.stage);
        image.save(self.output.join(&filename))?;
        self.reports.push(serde_json::json!({
            "page": route.page(), "capture": filename, "width": image.width(), "height": image.height()
        }));
        app.leave(cx);
        if self.stage + 1 == PAGES.len() {
            let report = serde_json::json!({
                "pages": self.reports,
                "errors": [],
                "scope": "Native app page rendering; benchmark runs are separate",
            });
            std::fs::write(self.output.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
            cx.quit();
        } else {
            self.stage += 1;
            self.ticks = 0;
            cx.notify();
            window.refresh();
        }
        Ok(())
    }
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.ticks == 0 {
            self.begin_stage(window, cx);
        }
        self.ticks += 1;
        if !self.pending {
            self.pending = true;
            let entity = cx.entity();
            window.on_next_frame(move |window, cx| {
                entity.update(cx, |this, cx| {
                    this.pending = false;
                    let warm = this.ticks >= MIN_TICKS && this.started.elapsed() >= MIN_SETTLE;
                    if !(warm && this.settled(cx)) && this.started.elapsed() < MAX_SETTLE {
                        cx.notify();
                        window.refresh();
                        return;
                    }
                    if let Err(error) = this.finish_stage(window, cx) {
                        eprintln!("Demo check: {error:#}");
                        std::process::exit(1);
                    }
                })
            });
            window.refresh();
        }
        let chrome = crate::theme::default_look().chrome();
        div()
            .bg(chrome.panel_background)
            .text_color(chrome.body_text)
            .size_full()
            .children(self.page.as_ref().map(|(_, app)| app.view()))
    }
}

pub fn run(cx: &mut App, output: PathBuf) -> Result<()> {
    std::fs::create_dir_all(&output)?;
    xgpui_luma::init(cx)?;
    xgpui_luma::focus::bind_default_focus_keys(cx);
    xgpui_luma::key_handling::bind_default_control_keys(cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1100.), px(800.)), cx))),
            inactive_frame_interval: None,
            ..Default::default()
        },
        |_, cx| {
            cx.new(|_| Probe {
                page: None,
                stage: 0,
                ticks: 0,
                started: Instant::now(),
                output,
                reports: Vec::new(),
                pending: false,
            })
        },
    )?;
    cx.activate(true);
    Ok(())
}

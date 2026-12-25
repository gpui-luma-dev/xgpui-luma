//! In-app adaptation of gamut-lab's checks.rs: draw the real lab and read back its scene.
use super::*;
use anyhow::{Context as _, Result, ensure};
use crate::benchmarks::hidden_window::HiddenWindow;
use gpui::{AsyncApp, AppContext, Bounds, WindowBounds, WindowOptions, size};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

const FRAMES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Texture,
    Instanced,
    Gradient,
    Sdr,
    Controls,
}
impl Case {
    const ALL: [Self; 5] = [Self::Texture, Self::Instanced, Self::Gradient, Self::Sdr, Self::Controls];
    fn id(self) -> &'static str {
        match self {
            Self::Texture => "texture",
            Self::Instanced => "instanced",
            Self::Gradient => "gradient",
            Self::Sdr => "sdr",
            Self::Controls => "controls",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Texture => "Wide texture",
            Self::Instanced => "Wide instanced",
            Self::Gradient => "Wide gradient",
            Self::Sdr => "SDR baseline",
            Self::Controls => "Current lab controls",
        }
    }
    fn settings(self, current: &Settings) -> Settings {
        if self == Self::Controls {
            return current.clone();
        }
        Settings {
            tab: "Overlays".into(),
            route: match self {
                Self::Instanced => 1,
                Self::Gradient => 2,
                _ => 0,
            },
            wide: self != Self::Sdr,
            ..Settings::default()
        }
    }
}

#[derive(Clone)]
struct Settings {
    tab: SharedString,
    preset: usize,
    policy: GamutMapping,
    translucent: bool,
    overlay: bool,
    half_opacity: bool,
    reverse: bool,
    background: Background,
    route: usize,
    wide: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            tab: "Overlays".into(),
            preset: 1,
            policy: GamutMapping::Clip,
            translucent: false,
            overlay: true,
            half_opacity: false,
            reverse: false,
            background: Background::Dark,
            route: 0,
            wide: true,
        }
    }
}
impl Settings {
    fn apply(&self, page: &mut GamutPage, cx: &mut Context<GamutPage>) {
        page.active_tab = self.tab.clone();
        page.preset = self.preset;
        page.policy = self.policy;
        page.translucent = self.translucent;
        page.overlay = self.overlay;
        page.half_opacity = self.half_opacity;
        page.reverse = self.reverse;
        page.background = self.background;
        page.route = self.route;
        page.requested_wide = self.wide;
        for (action, switch) in &page.switches {
            let checked = if *action == Action::Alpha {
                self.translucent
            } else {
                self.overlay
            };
            switch.update(cx, |switch, cx| switch.set_data(checked, cx));
        }
    }
}

struct Capture {
    image: image::RgbaImage,
    report: Value,
}

fn median(values: &[f64]) -> f64 {
    let mut values = values.to_vec();
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.
    } else {
        values[middle]
    }
}

async fn capture(case: Case, current: &Settings, look: Arc<Look>, cx: &mut AsyncApp) -> Result<Capture> {
    let settings = case.settings(current);
    let requested = size(px(1100.), px(920.));
    let bounds = cx.update(|cx| Bounds::centered(None, requested, cx));
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            show: false,
            focus: false,
            ..Default::default()
        },
        |window, cx| {
            window.set_window_title("XGPUI Lab · Gamut benchmark");
            cx.new(|cx| {
                let mut page = GamutPage::new(look, None, cx);
                settings.apply(&mut page, cx);
                page
            })
        },
    )?;
    let target = HiddenWindow::ready(handle.into(), requested, cx).await?;
    cx.update(|cx| -> Result<Capture> {
        let mode = if settings.wide {
            WindowColorMode::WideGamutSdr
        } else {
            WindowColorMode::Default
        };
        handle.update(cx, |page, window, _| -> Result<()> {
            window.set_color_mode(mode).context("negotiating benchmark presentation")?;
            ensure!(page.samples.is_ok(), "Gamut color references could not be initialized");
            if settings.wide && settings.route > 0 {
                page.painter.as_ref().map_err(|error| anyhow::anyhow!("{error:#}"))?;
            }
            Ok(())
        })??;
        let errors = handle.read(cx)?.paint_errors.clone();
        cx.update_window(handle.into(), |_, window, cx| -> Result<Capture> {
            target.check_viewport(window)?;
            let status = window.color_status();
            let fallback = settings.wide && status.effective() != WindowColorMode::WideGamutSdr;
            let mut draw_ms = Vec::with_capacity(FRAMES);
            let mut readback_ms = Vec::with_capacity(FRAMES);
            let mut image = None;
            for _ in 0..FRAMES {
                window.refresh();
                let started = Instant::now();
                window.draw(cx).clear(cx);
                draw_ms.push(started.elapsed().as_secs_f64() * 1000.);
                ensure!(errors.borrow().is_empty(), "Gamut painting failed: {}", errors.borrow().join("; "));
                let started = Instant::now();
                let frame = window.render_to_image().context("reading back Gamut lab pixels")?;
                readback_ms.push(started.elapsed().as_secs_f64() * 1000.);
                target.check_readback(frame.width(), frame.height())?;
                image = Some(frame);
            }
            let image = image.context("benchmark produced no frame")?;
            let report = json!({
                "case": case.id(), "label": case.label(), "outcome": if fallback { "sRGB fallback" } else { "completed" },
                "app_version": env!("CARGO_PKG_VERSION"), "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
                "tab": settings.tab.as_ref(), "route": (["texture", "instanced", "gradient"][settings.route]),
                "settings": { "palette": reference::PRESETS[settings.preset], "mapping": format!("{:?}", settings.policy),
                    "transparency": settings.translucent, "overlays": settings.overlay, "half_opacity": settings.half_opacity,
                    "reverse": settings.reverse, "dark_background": settings.background == Background::Dark, "background": settings.background.label() },
                "requested": format!("{mode:?}"), "accepted": format!("{:?}", status.requested()),
                "effective": format!("{:?}", status.effective()), "display_wide_gamut": status.display_wide_gamut(),
                "supports_wide_gamut_sdr": status.supports_wide_gamut_sdr(), "fallback": format!("{:?}", status.fallback()),
                "frames": FRAMES, "width": image.width(), "height": image.height(), "scale_factor": window.scale_factor(),
                "draw_ms": draw_ms, "render_readback_ms": readback_ms,
                "first_draw_ms": draw_ms[0], "warm_draw_median_ms": median(&draw_ms[1..]),
                "first_render_readback_ms": readback_ms[0], "warm_render_readback_median_ms": median(&readback_ms[1..]),
                "measurement": "CPU layout/paint and render + readback; excludes PNG encoding and file writes. Not GPU execution time or display calibration.",
                "preview": "Clipped sRGB PNG; does not preserve or verify physical P3 output."
            });
            Ok(Capture { image, report })
        })?
    })
}

fn save_capture(mut capture: Capture, output: &Path, case: Case) -> Result<Value> {
    std::fs::create_dir_all(output)?;
    capture.report["pixel_checks"] = super::compositing_checks::verify(&output.join("compositing"))?;
    capture.image.save(output.join(format!("{}.png", case.id())))?;
    std::fs::write(output.join(format!("{}.json", case.id())), serde_json::to_vec_pretty(&capture.report)?)?;
    Ok(capture.report)
}

fn write_summary(output: &Path, results: &[Value]) -> Result<()> {
    std::fs::write(output.join("report.json"), serde_json::to_vec_pretty(&json!({"cases": results}))?)?;
    Ok(())
}

pub(crate) fn run_cli(args: &[String]) -> Result<()> {
    let case = args
        .iter()
        .position(|arg| arg == "--gamut-benchmark")
        .and_then(|index| args.get(index + 1))
        .context("expected --gamut-benchmark <all|texture|instanced|gradient|sdr|controls|navigation>")?;
    let navigation = case == "navigation";
    let cases = if navigation {
        Vec::new()
    } else if case == "all" {
        Case::ALL.to_vec()
    } else {
        vec![Case::ALL.into_iter().find(|candidate| candidate.id() == case).context("unknown Gamut benchmark")?]
    };
    let output = args
        .iter()
        .position(|arg| arg == "--output")
        .and_then(|index| args.get(index + 1))
        .map(PathBuf::from)
        .context("Gamut benchmarks require --output <directory>")?;
    std::fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    gpui_platform::application().with_assets(crate::assets::Assets).run(move |cx| {
        // Each case closes its only window. Keep the CLI alive until it writes the summary.
        cx.set_quit_mode(gpui::QuitMode::Explicit);
        if let Err(error) = xgpui_luma::init(cx) {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        let mut results = Vec::new();
        if navigation {
            let result = crate::app::navigation_regression::run(cx, &output);
            results.push(result.unwrap_or_else(|error| json!({"case": "navigation", "error": format!("{error:#}")})));
        }
        cx.spawn(async move |cx| {
            for case in cases {
                let result = capture(case, &Settings::default(), crate::theme::default_look(), cx)
                    .await
                    .and_then(|capture| save_capture(capture, &output, case));
                results.push(result.unwrap_or_else(|error| json!({"case": case.id(), "error": format!("{error:#}")})));
            }
            let saved = write_summary(&output, &results);

            if saved.is_err() || results.iter().any(|result| result.get("error").is_some()) {
                eprintln!("Gamut benchmarks failed: {results:#?}; report save: {saved:?}");
                std::process::exit(1);
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workloads_select_routes_and_preserve_the_current_controls_snapshot() {
        let current =
            Settings { tab: "Gamut Mapping".into(), route: 2, wide: false, overlay: false, ..Settings::default() };
        for (case, route, wide) in [
            (Case::Texture, 0, true),
            (Case::Instanced, 1, true),
            (Case::Gradient, 2, true),
            (Case::Sdr, 0, false),
        ] {
            let settings = case.settings(&current);
            assert_eq!(settings.tab.as_ref(), "Overlays");
            assert_eq!(settings.route, route);
            assert_eq!(settings.wide, wide);
        }
        let controls = Case::Controls.settings(&current);
        assert_eq!(controls.tab.as_ref(), "Gamut Mapping");
        assert_eq!(controls.route, 2);
        assert!(!controls.wide && !controls.overlay);
        assert_eq!(current.tab.as_ref(), "Gamut Mapping");
    }
    #[cfg(feature = "test-support")]
    #[test]
    fn failed_readback_closes_its_window() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (_, cx) = app.add_window_view(|_, cx| GamutPage::new(crate::theme::default_look(), None, cx));
        let before = cx.update(|_, cx| cx.windows().len());
        cx.update(|_, cx| {
            // The mocked platform has no pixel readback. Failure must still close the hidden window.
            cx.spawn(async move |cx| {
                assert!(capture(Case::Sdr, &Settings::default(), crate::theme::default_look(), cx).await.is_err());
            })
            .detach();
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(cx.windows().len(), before));
    }

    #[test]
    fn reports_keep_failures_and_measurement_samples() {
        assert_eq!(median(&[9., 1., 5., 3.]), 4.);
        let output = tempfile::tempdir().unwrap();
        let results = vec![
            json!({"case": "texture", "draw_ms": [1., 2.]}),
            json!({"case": "gradient", "error": "readback failed"}),
        ];
        write_summary(output.path(), &results).unwrap();
        let report: Value = serde_json::from_slice(&std::fs::read(output.path().join("report.json")).unwrap()).unwrap();
        assert_eq!(report["cases"][0]["draw_ms"], json!([1., 2.]));
        assert_eq!(report["cases"][1]["error"], "readback failed");
    }
}

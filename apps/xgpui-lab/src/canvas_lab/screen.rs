//! Spatial Canvas and Mandelbrot, laid out with `LabScreen`. One `Lab` hosts both;
//! `fractal.enabled` picks the page.
use crate::language::LabLabel as _;
use lucide_svg_static::Icon;
use xgpui_luma::controls::{button::Button, switch::Switch};
use xgpui_luma_look_radix::{self as radix, Badge, BadgeVariant};

use super::profile::SWEEP_FRAMES;
use super::*;
use crate::lab_controls::{Choice, labels};
use crate::screen::{Hero, LabCard, LabScreen, labeled_control};

const SCENE_SIZES: [usize; 2] = [10_000, 100_000];

const CANVAS_NOTE: &str = "Pan (H) lets you drag anywhere. In Select (V), drag a card to move it or drag empty space to select a group. Shift-click toggles a card. Shift-drag adds to the selection. Hold Alt or Option to skip snapping. Use two fingers, middle drag or Space-drag to pan. Pinch or use the wheel to zoom. Esc cancels a drag. G grid · R reset · O overview · B 10k / 100k · M map · T map mode.";
const CANVAS_CREDITS: &str = "Cards too small for full detail draw as filled proxies, then as 1 px points. The current-view map copies the drawn canvas, which adds capture cost. Each sweep stage skips 30 warmup frames and measures 120 frames. Mean and P95 show the average and 95th percentile of render callback intervals. CPU shows average time spent culling and building cards.";
const FRACTAL_NOTE: &str = "Drag or scroll with two fingers to pan. Pinch or use the wheel to zoom up to 10¹⁰×. The shown frame stays whole while its successor renders offscreen; a settled view refines and blends in. Keys: R reset · M preview.";
const FRACTAL_CREDITS: &str = "The Metal route computes in f32 and is used only up to 64× zoom; deeper views use f64 on the CPU, without perturbation. Colors are a sine palette, linearized and shown in Display P3. The preview copies the drawn frame, which adds capture cost.";

/// Counts of what the canvas drew this frame.
#[derive(Clone, Copy, Default)]
pub(super) struct Drawn {
    pub cards: usize,
    pub proxies: usize,
    pub points: usize,
}

/// The Lab's controls. Each one's look and callback are declared together in `Controls::new`.
pub(super) struct Controls {
    pub scene: Choice,
    pub tools: tools::ToolPicker,
    grid: Choice,
    map: Choice,
    renderer: Choice,
    preview: Switch,
    pub reset: Entity<Button>,
    overview: Entity<Button>,
    pub sweep: crate::lab_controls::playback::Player,
}

impl Controls {
    pub fn new(look: &Look, cx: &mut Context<Lab>) -> Self {
        let mut button = |id: &str, label: &str, action: fn(&mut Lab, &mut Context<Lab>)| {
            radix::Button::new(format!("canvas-{id}"))
                .look(look)
                .outline()
                .lab_label(label)
                .on_activate(cx, move |lab: &mut Lab, cx| {
                    lab.cancel_interaction();
                    action(lab, cx);
                    cx.notify();
                })
                .spawn(cx)
        };
        let reset = button("reset", "Reset view", |lab, _| lab.reset_view());
        let overview = button("overview", "Overview", |lab, _| lab.overview_zoom());
        let choice = |id: &str,
                      label: &str,
                      options: &[&str],
                      cx: &mut Context<Lab>,
                      on_change: fn(&mut Lab, usize)| {
            Choice::new(format!("canvas-{id}"), label, look, labels(options), 0, cx, move |lab: &mut Lab, index, cx| {
                lab.cancel_interaction();
                on_change(lab, index);
                cx.notify();
            })
        };
        let scene = choice("scene", "Cards", &["10k", "100k"], cx, |lab, index| lab.set_scene_size(SCENE_SIZES[index]));
        let grid = choice("grid", "Grid", &["Lines", "Dots"], cx, |lab, index| {
            lab.grid_style = [GridStyle::Lines, GridStyle::Dots][index];
        });
        let map = choice("map", "Map", &["Whole scene", "Current view", "Hidden"], cx, |lab, index| {
            lab.show_minimap = index < 2;
            if index < 2 {
                lab.whole_scene_map = index == 0;
            }
        });
        let renderer = choice("renderer", "Renderer", &["Auto", "CPU"], cx, |lab, index| {
            if (index == 1) != lab.fractal.cpu_forced() {
                lab.fractal.toggle_backend();
            }
        });
        let preview = radix::Switch::new("canvas-preview-switch")
            .look(look)
            .lab_label("Preview")
            .checked(false)
            .on_value_changed(cx, |lab: &mut Lab, on, cx| {
                lab.cancel_interaction();
                lab.show_minimap = on;
                cx.notify();
            })
            .spawn(cx);
        Self {
            tools: tools::picker(look, cx, Lab::set_tool),
            scene,
            grid,
            map,
            renderer,
            preview,
            reset,
            overview,
            sweep: crate::lab_controls::playback::Player::new("canvas-run-sweep", look, cx, |lab, cx| {
                lab.cancel_interaction();
                if lab.profile.take().is_some() {
                    lab.status = Some("Sweep cancelled.".into());
                } else {
                    lab.run_sweep();
                }
                cx.notify();
            }),
        }
    }
}

impl Lab {
    pub(super) fn set_scene_size(&mut self, count: usize) {
        if self.scene.len() != count {
            self.scene = make_scene(count);
            self.selected.clear();
            self.invalidate_preview();
        }
    }

    pub(super) fn overview_zoom(&mut self) {
        self.camera = Camera2D::default();
        let viewport = self.viewport();
        self.camera.zoom_at(WorldPoint::new(viewport.x / 2., viewport.y / 2.), viewport, 0.01);
    }

    fn run_sweep(&mut self) {
        if self.fractal.enabled {
            self.status = Some("Select Spatial Canvas to run its camera sweep.".into());
        } else if self.profile.is_none() {
            self.reset_view();
            self.results = None;
            self.profile = Some(profile::Profile::default());
            self.status = Some("Running 450 frames. Keep this pane visible and in the foreground.".into());
        }
    }

    /// Keep the controls in step with state changed by keys, the sweep or the window.
    fn sync_controls(&self, cx: &mut Context<Self>) {
        let controls = &self.controls;
        let scene = SCENE_SIZES.iter().position(|&count| count == self.scene.len()).unwrap_or(0);
        controls.scene.sync(labels(&["10k", "100k"]), scene, cx);
        controls
            .grid
            .sync(labels(&["Lines", "Dots"]), usize::from(matches!(self.grid_style, GridStyle::Dots)), cx);
        let map = match (self.show_minimap, self.whole_scene_map) {
            (false, _) => 2,
            (true, whole) => usize::from(!whole),
        };
        controls.map.sync(labels(&["Whole scene", "Current view", "Hidden"]), map, cx);
        controls.renderer.sync(labels(&["Auto", "CPU"]), usize::from(self.fractal.cpu_forced()), cx);
        if *controls.preview.read(cx).data() != self.show_minimap {
            let on = self.show_minimap;
            controls.preview.update(cx, |switch, cx| switch.set_data(on, cx));
        }
    }

    /// The page around the viewport: Spatial Canvas, or Mandelbrot when the fractal is on.
    pub(super) fn screen(&self, viewport: AnyElement, drawn: Drawn, wide: bool, cx: &mut Context<Self>) -> LabScreen {
        self.sync_controls(cx);
        let look = &self.look;
        let choice = |choice: &Choice| labeled_control(look, choice.clone().into_element());
        let toolbar = (!self.fractal.enabled).then(|| {
            tools::sync(&self.controls.tools, self.spatial_input.tool(), cx);
            div()
                .debug_selector(|| "canvas-tools".into())
                .flex()
                .child(self.controls.tools.clone())
                .into_any_element()
        });
        let hero = Hero::viewport(viewport, toolbar);
        if self.fractal.enabled {
            return LabScreen::new("mandelbrot", look.clone())
                .crumb("xgpui-canvas", "Mandelbrot")
                .title("Mandelbrot")
                .lede("Explore the Mandelbrot set from the whole set down to 10¹⁰× zoom, rendered on the GPU or in f64 on the CPU.")
                .hero(hero)
                .caption(self.fractal_caption())
                .control(choice(&self.controls.renderer))
                .control(self.controls.preview.clone())
                .action(self.controls.reset.clone())
                .notice(self.status.clone())
                .notice(self.fractal.error().map(|error| format!("Frame error: {error}")))
                .cards(self.fractal_cards(wide))
                .note(FRACTAL_NOTE)
                .credits(FRACTAL_CREDITS);
        }
        LabScreen::new("spatial-canvas", look.clone())
            .crumb("xgpui-canvas", "Spatial Canvas")
            .title("Spatial Canvas")
            .lede("Explore a scene of 10,000 or 100,000 cards on an infinite canvas: pan, zoom, select and snap, with level of detail as cards shrink.")
            .hero(hero)
            .caption_element(self.canvas_caption(drawn))
            .control(choice(&self.controls.scene))
            .control(choice(&self.controls.grid))
            .control(choice(&self.controls.map))
            .action(self.controls.overview.clone())
            .action(self.controls.reset.clone())
            .player(self.controls.sweep.bar(self.profile.is_some(), "Run sweep").sweep())
            .notice(self.status.clone())
            .cards(self.canvas_cards(drawn))
            .when_some(self.results.as_ref(), |screen, results| {
                let stages = ["10k · 100%", "100k · 100%", "100k · 1%"];
                screen.cards(stages.into_iter().zip(results).enumerate().map(|(index, (label, timing))| {
                    LabCard::new(label).debug_selector(|| format!("canvas-timing-{index}")).icon(Icon::Gauge).values([
                        ("Mean", format!("{:.2} ms", timing.mean_ms)),
                        ("P95", format!("{:.2} ms", timing.p95_ms)),
                        ("CPU", format!("{:.2} ms", timing.mean_build_ms)),
                    ])
                }))
            })
            .note(CANVAS_NOTE)
            .credits(CANVAS_CREDITS)
    }

    fn canvas_caption(&self, drawn: Drawn) -> Div {
        let look = &self.look;
        // Reserve seven monospace characters for 100,000 or 6400.0%.
        // Wrap whole measurements so a changing digit never moves the next label.
        let width = px(4.5 * TextRole::Caption.style(look).size);
        let value = |number: String| {
            div().w(width).flex_none().text_right().font_family(crate::screen::mono_family(look)).child(number)
        };
        let group = || div().flex().flex_none().items_baseline().gap_1().whitespace_nowrap();
        TextRole::Caption
            .apply(look, div().flex().flex_wrap().items_baseline().gap_1())
            .child(group().child(value(format!("{:.1}%", self.camera.zoom() * 100.))).child("zoom ·"))
            .child(
                group()
                    .child(value(grouped(drawn.cards + drawn.proxies)))
                    .child("of")
                    .child(value(grouped(self.scene.len())))
                    .child("cards visible ·"),
            )
            .child(group().child(value(grouped(drawn.cards))).child("drawn in full ·"))
            .child(group().child(value(grouped(drawn.proxies))).child("proxies ·"))
            .child(group().child(value(grouped(drawn.points))).child("points ·"))
            .child(
                group()
                    .debug_selector(|| "canvas-caption-selected".into())
                    .child(value(grouped(self.selected.len())))
                    .child("selected"),
            )
    }

    fn canvas_cards(&self, drawn: Drawn) -> [LabCard; 4] {
        let center = self.center();
        let sweep = self.profile.as_ref().map(|profile| profile.frame.min(SWEEP_FRAMES));
        let (state, active) = match (sweep, &self.results) {
            (Some(_), _) => ("Running", true),
            (None, Some(_)) => ("Finished", false),
            (None, None) => ("Idle", false),
        };
        [
            LabCard::new("Scene")
                .icon(Icon::LayoutGrid)
                .subtitle("160 × 80 cards, 100 per row")
                .values([("cards", grouped(self.scene.len())), ("selected", grouped(self.selected.len()))]),
            LabCard::new("Level of detail").icon(Icon::Layers).subtitle("Full cards, proxies, points").values([
                ("full", grouped(drawn.cards)),
                ("proxy", grouped(drawn.proxies - drawn.points)),
                ("point", grouped(drawn.points)),
            ]),
            LabCard::new("Camera").icon(Icon::Scan).subtitle("Zoom 1% to 6400%").values([
                ("zoom", format!("{:.1}%", self.camera.zoom() * 100.)),
                ("x", format!("{:.0}", center.x)),
                ("y", format!("{:.0}", center.y)),
            ]),
            LabCard::new("Sweep")
                .icon(Icon::Gauge)
                .subtitle("450-frame camera sweep")
                .badge(self.badge(state, active))
                .values([(
                    "frame",
                    sweep
                        .or(self.results.as_ref().map(|_| SWEEP_FRAMES))
                        .map_or("—".into(), |frame| format!("{frame} / {SWEEP_FRAMES}")),
                )]),
        ]
    }

    fn fractal_caption(&self) -> String {
        let mut parts =
            vec![format!("{} zoom", zoom_factor(self.camera.zoom())), format!("c = {}", self.complex_center())];
        parts.extend(self.fractal.limit().map(|limit| format!("{limit} iterations")));
        parts.extend(self.fractal.route().map(str::to_owned));
        parts.extend(self.fractal.frame_size().map(|[w, h]| format!("{w}×{h}")));
        parts.push(if self.fractal.refined { "refined" } else { "interactive" }.into());
        parts.join(" · ")
    }

    fn fractal_cards(&self, wide: bool) -> [LabCard; 4] {
        let route = self.fractal.route();
        let gpu = route == Some("Metal GPU");
        let refined = self.fractal.refined;
        [
            LabCard::new("Renderer")
                .icon(Icon::Cpu)
                .subtitle(format!("GPU up to {}×, then f64 CPU", mandelbrot::GPU_MAX_ZOOM))
                .badge(self.badge(if self.fractal.cpu_forced() { "CPU" } else { "Auto" }, gpu))
                .values([
                    ("route", route.unwrap_or("—").to_owned()),
                    ("frame", self.fractal.frame_size().map_or("—".into(), |[w, h]| format!("{w}×{h}"))),
                ]),
            LabCard::new("Iterations").icon(Icon::Repeat).subtitle("Limit grows with zoom").values([
                ("limit", self.fractal.limit().map_or("—".into(), |limit| limit.to_string())),
                ("zoom", zoom_factor(self.camera.zoom())),
            ]),
            LabCard::new("Frame")
                .icon(Icon::Frame)
                .subtitle("Whole frames, refined when settled")
                .badge(self.badge(if refined { "Refined" } else { "Interactive" }, refined))
                .values([
                    ("settle", format!("{} ms", mandelbrot::SETTLE.as_millis())),
                    ("blend", format!("{} ms", mandelbrot::SHARPEN_BLEND.as_millis())),
                ]),
            LabCard::new("Color")
                .icon(Icon::Palette)
                .subtitle(if wide {
                    "Display P3 wide SDR"
                } else {
                    "Mapped sRGB fallback"
                })
                .badge(self.badge(if wide { "Wide" } else { "Mapped" }, wide))
                .values([("space", "linear P3"), ("output", if wide { "P3" } else { "sRGB" })]),
        ]
    }

    /// World point at the center of the viewport.
    fn center(&self) -> WorldPoint {
        let viewport = self.viewport();
        self.camera.screen_to_world(WorldPoint::new(viewport.x / 2., viewport.y / 2.), viewport)
    }

    /// The viewport center as a point of the complex plane (see `render_cpu`'s mapping).
    fn complex_center(&self) -> String {
        let center = self.center();
        let (re, im) = (center.x / 300. - 0.5, center.y / 300.);
        // Enough decimals to tell neighboring pixels apart at this zoom.
        let digits = ((self.camera.zoom() * 300.).log10().ceil().max(0.) as usize + 1).clamp(4, 14);
        let sign = if im < 0. { '−' } else { '+' };
        format!("{} {sign} {:.digits$}i", signed(re, digits), im.abs())
    }

    /// `Soft` for an active or positive state, `Outline` otherwise.
    fn badge(&self, label: &'static str, active: bool) -> Badge {
        Badge::new(&self.look, crate::language::ui(label)).variant(if active {
            BadgeVariant::Soft
        } else {
            BadgeVariant::Outline
        })
    }
}

/// A count with thousands separators: `10,000`.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A zoom factor: `1.00×`, `64.0×`, `3.2e7×`.
fn zoom_factor(zoom: f64) -> String {
    match zoom {
        z if z < 10. => format!("{z:.2}×"),
        z if z < 10_000. => format!("{z:.1}×"),
        z => format!("{z:.1e}×"),
    }
}

/// A number with a typographic minus sign.
fn signed(value: f64, digits: usize) -> String {
    let text = format!("{:.digits$}", value.abs());
    if value < 0. && text.chars().any(|c| c.is_ascii_digit() && c != '0') {
        format!("−{text}")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::{grouped, signed, zoom_factor};

    #[::core::prelude::v1::test]
    fn values_format_for_reading() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(10_000), "10,000");
        assert_eq!(grouped(100_000), "100,000");
        assert_eq!(zoom_factor(1.), "1.00×");
        assert_eq!(zoom_factor(64.), "64.0×");
        assert_eq!(zoom_factor(3.2e7), "3.2e7×");
        assert_eq!(signed(-0.5, 4), "−0.5000");
        assert_eq!(signed(-0.00001, 4), "0.0000");
    }
}

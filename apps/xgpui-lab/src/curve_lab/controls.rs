//! The Radix controls and the `LabScreen` around the graph.
use crate::language::LabLabel as _;
use gpui::{Context, Entity, IntoElement, div, prelude::*, px};
use lucide_svg_static::Icon;
use xgpui_luma::controls::accordion::{AccordionContent, AccordionControl, AccordionItem, AccordionTrigger};
use xgpui_luma::controls::{button::Button, slider::Slider, switch::Switch};
use xgpui_luma_look_radix::{self as radix, Badge, BadgeVariant, Look};

use super::{FIT_TOLERANCE, TRACE_MAX, TRACE_STEPS, ZetaLab, fit_status, zeta::Trace};
use crate::lab_controls::{Choice, labels};
use crate::screen::{
    FormRow, Hero, LabCard, LabScreen, Param, ParametersPanel, TextRole, form_group, form_groups, labeled_control, text,
};

const SOURCE_WIDTHS: [f32; 4] = [0.75, 1., 2., 3.];
const TRACE_WIDTHS: [f32; 4] = [0.75, 1.25, 2., 3.];
const GRID_DETAIL: [f64; 3] = [0.2, 0.6, 1.5];
/// The timeline's stops: where "Pause at" jumps to.
pub(super) const STAGES: [(&str, f64); 3] = [("Straight grid", 0.), ("Zeta grid", 0.5), ("Full trace", 1.)];

const NOTE: &str = "Drag the timeline to scrub: straight grid → zeta grid → colored trace. Drag the graph to pan, and scroll or pinch to zoom; on macOS three-finger up or down zooms and two fingers pan. Drag the inset's vertical line, or use σ, to change the source line.";
const CREDITS: &str = "Numerical approximation: |z − 1| < 0.12 is excluded, and zeta is evaluated by Euler–Maclaurin summation, not at arbitrary precision. Fit error covers the supplied samples, not the continuous function between them. Grid detail only simplifies the background grid.";

const FEATURES: [(&str, &str); 6] = [
    (
        "Fitting",
        "Thousands of samples become hundreds of Bézier segments, with measured approximation error.",
    ),
    (
        "Source parameters",
        "Each segment keeps its source interval, so the source marker and the mapped trace stay synchronized through overlapping loops.",
    ),
    (
        "Measurement",
        "Arc length lets the tip move at a steady visual speed instead of speeding up and slowing down with the function.",
    ),
    (
        "Differential geometry",
        "The tangent and curvature circle reveal the curve's local direction and bend.",
    ),
    ("Clipping & painting", "Dense paths stay navigable through pan, zoom and changing stroke widths."),
    (
        "Diagnostics",
        "Sample error, tolerance status and segment-budget results make approximation quality assessable.",
    ),
];

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
pub(super) struct Controls {
    play: Entity<Button>,
    pub(super) features: Entity<AccordionControl>,
    pub(super) stages: Vec<Entity<Button>>,
    timeline: Slider,
    sigma: Slider,
    reset_sigma: Entity<Button>,
    pub(super) reset_view: Entity<Button>,
    path: Choice,
    motion: Choice,
    source_width: Choice,
    trace_width: Choice,
    grid_detail: Choice,
    overlay: Switch,
    inspector: Switch,
    guides: Switch,
    vertices: Switch,
    /// The label the play button shows, so a frame only rewrites it when it changes.
    play_label: &'static str,
}

impl Controls {
    pub(super) fn new(look: &Look, cx: &mut Context<ZetaLab>) -> Self {
        let lab = cx.entity().downgrade();
        let features = radix::accordion_builder(look, "zeta-features")
            .item(AccordionItem::new(
                "curves",
                AccordionTrigger::new(crate::language::ui("Why this shows off curves")),
                AccordionContent::custom(move |_, cx| {
                    lab.upgrade().map_or_else(|| div().into_any_element(), |lab| lab.read(cx).features_body())
                }),
            ))
            .spawn(cx);
        let play = button(look, cx, "play", "Pause", ZetaLab::toggle_playback);
        let stages = STAGES
            .iter()
            .enumerate()
            .map(|(index, (label, _))| {
                radix::Button::new(format!("zeta-stage-{index}"))
                    .look(look)
                    .outline()
                    .lab_label(*label)
                    .on_activate(cx, move |lab: &mut ZetaLab, cx| {
                        lab.pause_at(STAGES[index].1);
                        cx.notify();
                    })
                    .spawn(cx)
            })
            .collect();
        let timeline = radix::Slider::new("zeta-timeline")
            .look(look)
            .size(radix::SliderSize::One)
            .range(0. ..1.)
            .step(0.001)
            .value(0.)
            .on_value_changed(cx, |lab: &mut ZetaLab, _, value, cx| {
                lab.pause_at(f64::from(value));
                lab.synced_phase = f64::from(value);
                cx.notify();
            })
            .spawn(cx);
        let sigma = radix::Slider::new("zeta-sigma")
            .look(look)
            .size(radix::SliderSize::One)
            .range(0.1..0.9)
            .step(0.025)
            .value(0.5)
            .on_value_changed(cx, |lab: &mut ZetaLab, _, value, cx| {
                lab.set_sigma(f64::from(value));
                cx.notify();
            })
            .spawn(cx);
        let reset_sigma = button(look, cx, "reset-sigma", "Reset σ to ½", |lab| lab.set_sigma(0.5));
        let reset_view = button(look, cx, "reset-view", "Reset view", ZetaLab::reset_view);
        let mut choice =
            |id: &str, label: &str, options: &[&str], selected: usize, on_change: fn(&mut ZetaLab, usize)| {
                Choice::new(
                    format!("zeta-{id}"),
                    label,
                    look,
                    labels(options),
                    selected,
                    cx,
                    move |lab: &mut ZetaLab, index, cx| {
                        on_change(lab, index);
                        cx.notify();
                    },
                )
            };
        let path =
            choice("path", "Path", &["Fitted Béziers", "Original samples"], 0, |lab, index| lab.bezier = index == 0);
        let motion = choice("motion", "Motion", &["Steady visual speed", "Equal steps in t"], 0, |lab, index| {
            lab.set_constant_speed(index == 0);
        });
        let source_width =
            choice("source-width", "Inset line", &["0.75 px", "1 px", "2 px", "3 px"], 1, |lab, index| {
                lab.source_width = SOURCE_WIDTHS[index];
            });
        let trace_width = choice("trace-width", "Trace", &["0.75 px", "1.25 px", "2 px", "3 px"], 1, |lab, index| {
            lab.trace_width = TRACE_WIDTHS[index];
        });
        let grid_detail = choice("grid-detail", "Tolerance", &["0.2 px", "0.6 px", "1.5 px"], 1, |lab, index| {
            lab.tolerance = GRID_DETAIL[index];
        });
        let mut switch = |id: &str, label: &str, on: bool, set: fn(&mut ZetaLab, bool)| {
            radix::Switch::new(format!("zeta-{id}"))
                .look(look)
                .lab_label(label)
                .checked(on)
                .on_value_changed(cx, move |lab: &mut ZetaLab, on, cx| {
                    set(lab, on);
                    cx.notify();
                })
                .spawn(cx)
        };
        let overlay = switch("overlay", "Sample overlay", false, |lab, on| lab.compare = on);
        let inspector = switch("inspector", "Tangent + bend circle", true, |lab, on| lab.inspector = on);
        let guides = switch("guides", "Axis guides", true, |lab, on| lab.tip_guides = on);
        // Unlabeled: its form row names it.
        let vertices = radix::Switch::new("zeta-vertices")
            .look(look)
            .checked(false)
            .on_value_changed(cx, |lab: &mut ZetaLab, on, cx| {
                lab.dots = on;
                cx.notify();
            })
            .spawn(cx);
        Self {
            play,
            features,
            stages,
            timeline,
            sigma,
            reset_sigma,
            reset_view,
            path,
            motion,
            source_width,
            trace_width,
            grid_detail,
            overlay,
            inspector,
            guides,
            vertices,
            play_label: "Pause",
        }
    }
}

impl ZetaLab {
    /// Keep the controls in step with state changed by dragging the inset or the timeline, or by playback.
    pub(super) fn sync_controls(&mut self, cx: &mut Context<Self>) {
        let label = if self.playing {
            "Pause"
        } else if self.phase >= 1. {
            "Replay"
        } else {
            "Play"
        };
        if self.controls.play_label != label {
            self.controls.play_label = label;
            self.controls.play.update(cx, |button, cx| button.set_label(crate::language::ui(label), cx));
        }
        if (self.synced_phase - self.phase).abs() > 1e-9 {
            self.synced_phase = self.phase;
            let phase = self.phase;
            self.controls.timeline.update(cx, |slider, cx| slider.set_value(phase, cx));
        }
        let sigma = self.sigma;
        self.controls.sigma.update(cx, |slider, cx| slider.set_value(sigma, cx));
        let controls = &self.controls;
        controls.path.sync(labels(&["Fitted Béziers", "Original samples"]), usize::from(!self.bezier), cx);
        controls.motion.sync(
            labels(&["Steady visual speed", "Equal steps in t"]),
            usize::from(!self.constant_speed),
            cx,
        );
        let sync_switch = |switch: &Switch, on: bool, cx: &mut Context<Self>| {
            if *switch.read(cx).data() != on {
                switch.update(cx, |switch, cx| switch.set_data(on, cx));
            }
        };
        sync_switch(&controls.overlay, self.compare, cx);
        sync_switch(&controls.inspector, self.inspector, cx);
        sync_switch(&controls.guides, self.tip_guides, cx);
        sync_switch(&controls.vertices, self.dots, cx);
    }

    /// The transport under the graph: play, the timeline and the stops to pause at.
    fn transport(&self) -> impl IntoElement {
        let look = &self.look;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(self.controls.play.clone())
            .child(div().flex_1().min_w(px(200.)).child(self.controls.timeline.clone()))
            .child(text(look, TextRole::Label, "Pause at"))
            .children(self.controls.stages.iter().cloned())
    }

    /// The page around the graph.
    pub(super) fn screen(
        &self,
        plot: impl IntoElement,
        trace: &Trace,
        t: f64,
        s: f64,
        window: &gpui::Window,
    ) -> LabScreen {
        let look = &self.look;
        let choice = |choice: &Choice| labeled_control(look, choice.clone().into_element());
        let diagnostics = trace.fitted.fit.diagnostics();
        let total = trace.fitted.measured.length();
        let geometry = (self.phase >= 0.5).then(|| trace.fitted.measured.geometry_at(s)).flatten();
        let curvature = geometry.as_ref().and_then(|g| g.curvature);
        let met = diagnostics.tolerance_met;
        // The two full-width reference panels can take a screen by themselves.
        // Reserve half the window for the interactive graph and its timeline.
        let hero = Hero::viewport_with_footer(plot, self.transport(), window.viewport_size().height * 0.5);
        LabScreen::new("zeta", look.clone())
            .crumb("xgpui-curve", "Zeta Mapping")
            .title("Zeta Mapping")
            .lede("Watch a straight grid deform into ζ(z), then follow the critical line ζ(½ + it) as a fitted Bézier curve you can scrub, measure and inspect.")
            .hero(hero)
            .caption(format!(
                "ζ({:.3} + it) · t = {t:.1} / {TRACE_MAX:.0} · {} zeros detected along this source line · {:.0}% zoom",
                self.sigma,
                trace.zeros.len(),
                self.view.zoom() * 100.,
            ))
            .control(choice(&self.controls.path))
            .control(choice(&self.controls.motion))
            .control(self.controls.overlay.clone())
            .control(self.controls.inspector.clone())
            .control(self.controls.guides.clone())
            .action(self.controls.reset_sigma.clone())
            .action(self.controls.reset_view.clone())
            .cards([
                LabCard::new("Source line")
                    .icon(Icon::Target)
                    .subtitle("s = σ + it on the critical strip")
                    .values([
                        ("σ", format!("{:.3}", self.sigma)),
                        ("t", format!("{t:.1}")),
                        ("zeros", trace.zeros.len().to_string()),
                    ]),
                LabCard::new("Fit")
                    .icon(Icon::Gauge)
                    .subtitle("Béziers fit to the samples")
                    .badge(
                        Badge::new(look, crate::language::ui(fit_status(trace)))
                            .variant(if met { BadgeVariant::Soft } else { BadgeVariant::Outline }),
                    )
                    .values([
                        ("segments", diagnostics.segments.to_string()),
                        ("samples", (TRACE_STEPS + 1).to_string()),
                        ("tolerance", format!("{FIT_TOLERANCE}")),
                    ]),
                LabCard::new("Fit error")
                    .icon(Icon::Scan)
                    .subtitle("Paired samples, model units")
                    .values([
                        ("max", format!("{:.5}", diagnostics.max_sample_error)),
                        ("RMS", format!("{:.5}", diagnostics.rms_sample_error)),
                    ]),
                LabCard::new("Tip")
                    .icon(Icon::Frame)
                    .subtitle("Arc length and local bend")
                    .values([
                        ("arc length", format!("{total:.2}")),
                        ("κ", curvature.map_or("—".into(), |k| format!("{k:.3}"))),
                        ("radius", curvature.map_or("—".into(), |k| format!("{:.3}", 1. / k.abs()))),
                    ]),
            ])
            .section(
                crate::screen::panel_rows("zeta", look, vec![vec![self.settings_panel().into()]])
                    .child(div().debug_selector(|| "zeta-features-row".into()).child(self.controls.features.clone())),
            )
            .note(NOTE)
    }

    fn settings_panel(&self) -> ParametersPanel {
        let look = &self.look;
        let value = |text_: String| text(look, TextRole::Value, text_);
        ParametersPanel::new("Source line and drawing")
            .subtitle("σ chooses the line that is mapped; the rest tunes how it is drawn.")
            .params(
                [Param::new("σ", value(format!("{:.3}", self.sigma)), self.controls.sigma.clone()).range("0.1–0.9")],
            )
            .footer(form_groups([
                form_group(
                    look,
                    "Stroke",
                    [
                        FormRow::new(
                            self.controls.source_width.label(),
                            self.controls.source_width.selector.clone(),
                            self.source_width != 1.,
                        ),
                        FormRow::new(
                            self.controls.trace_width.label(),
                            self.controls.trace_width.selector.clone(),
                            self.trace_width != 1.25,
                        ),
                    ],
                ),
                form_group(
                    look,
                    "Background grid",
                    [
                        FormRow::new(
                            self.controls.grid_detail.label(),
                            self.controls.grid_detail.selector.clone(),
                            self.tolerance != 0.6,
                        ),
                        FormRow::new("Vertices", self.controls.vertices.clone(), self.dots),
                    ],
                ),
            ]))
    }

    fn features_body(&self) -> gpui::AnyElement {
        let look = &self.look;
        div()
            .debug_selector(|| "zeta-features-body".into())
            .flex()
            .flex_col()
            .gap_3()
            .child(text(
                look,
                TextRole::Caption,
                "xgpui-curve turns mathematical samples into curves you can measure, animate and inspect.",
            ))
            .children(FEATURES.iter().map(|(name, body)| {
                div().flex().flex_col().child(text(look, TextRole::Detail, *name)).child(text(
                    look,
                    TextRole::Caption,
                    *body,
                ))
            }))
            .child(text(look, TextRole::Fine, CREDITS))
            .into_any_element()
    }
}

/// An outlined Radix button that runs `action` on the lab.
fn button(look: &Look, cx: &mut Context<ZetaLab>, id: &str, label: &str, action: fn(&mut ZetaLab)) -> Entity<Button> {
    radix::Button::new(format!("zeta-{id}"))
        .look(look)
        .outline()
        .lab_label(label)
        .on_activate(cx, move |lab: &mut ZetaLab, cx| {
            action(lab);
            cx.notify();
        })
        .spawn(cx)
}

//! Functions & Easing: a draggable tone curve (monotone, linear or clamped Bézier) with its baked
//! LUT (clamped, or unclamped with held or linearly extrapolated ends), and animated CSS easing
//! functions. Ported from `xgpui-ext-lab`'s curve lab (`func.rs`).
use crate::language::LabLabel as _;
use std::{sync::Arc, time::Instant};

use gpui::{
    Bounds, Context, Entity, IntoElement, Pixels, Render, Window, canvas, div, fill, hsla, point, prelude::*, px, rgb,
    size,
};
use lucide_svg_static::Icon;
use xgpui_curve::{
    func::{Easing, Extrapolation, FunctionalCurve, LinearStop, LutOptions, StepPosition},
    geom::{Affine, BezPath, Point as P, Rect, clip_to_rect},
    gpui_paint,
};
use xgpui_luma::controls::button::Button;
use xgpui_luma_look_radix::{self as radix, Look};

use xgpui_luma::interaction::surface::{EditorSurface, SurfaceExt, SurfacePolicy};
use super::{
    camera::{Camera, kp},
    draw::{Area, area, dot, fit_rect, handle, line, stroke, stroke_in},
    palette,
};
use crate::lab_controls::{Choice, labels};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, TextRole, labeled_control, text};

/// Side of the square tone-curve editor, and height of the LUT strip under it, in pixels.
const EDITOR_SIZE: f32 = 440.;
const STRIP_HEIGHT: f32 = 22.;
/// Space kept clear inside the editor and the easing tiles, in pixels.
const PADDING: f32 = 14.;
/// Scene-referred input range shown by the unclamped LUT modes.
const RANGE: f64 = 1.5;
/// Entries in the baked LUT, and in the coarse LUT drawn as dots on the curve.
const LUT_SIZE: usize = 256;
const DOTS: usize = 17;
/// How close a press must be to pick a knot, in pixels, and the gap kept between knots.
const KNOT_HIT: f64 = 12.;
const KNOT_GAP: f64 = 0.01;
/// Seconds for one pass of the easing animation; the paused position.
const EASING_SECONDS: f64 = 1.6;
const PAUSED_PHASE: f64 = 0.6;
/// The easing tiles' model range: a square around 0..1 with room for the cubic-bezier's overshoot,
/// and the x range each easing is plotted over. Past 0 and 1 the ends continue along their slopes
/// and are clipped to the square.
const EASING_VIEW: Rect = Rect::new(-0.2, -0.2, 1.2, 1.2);
const EASING_PLOT: (f64, f64) = (-0.15, 1.15);
/// Side of each square easing tile, in pixels.
const EASING_SIZE: f32 = 220.;

const KNOTS: [(f64, f64); 5] = [(0., 0.05), (0.25, 0.18), (0.5, 0.62), (0.78, 0.8), (1., 0.97)];
const KINDS: [&str; 3] = ["Monotone (PCHIP)", "Linear", "Clamped Bézier"];
const LUT_MODES: [&str; 3] = ["Clamped 0–1", "Unclamped, hold ends", "Unclamped, extrapolate"];

const NOTE: &str = "Drag the knots. Drag the end knots inward (the black and white points) to see the unclamped LUT hold the ends or extrapolate along the end tangents; the orange lines mark 1.0, where a clamped LUT cuts off. Gold dots are a 17-entry LUT at the x each entry samples. Pan with two fingers, middle drag or Space-drag. Pinch or use the wheel to zoom.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Monotone,
    Linear,
    Bezier,
}

/// How the tone curve is baked into its LUT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LutMode {
    /// The knot range, clamped to 0..1.
    Clamped,
    /// 0..RANGE unclamped, holding the end values.
    Hold,
    /// 0..RANGE unclamped, extrapolating along the end tangents.
    Linear,
}

impl LutMode {
    const ALL: [Self; 3] = [Self::Clamped, Self::Hold, Self::Linear];

    /// Upper end of the plotted and sampled input, and output, range.
    fn range(self) -> f64 {
        if self == Self::Clamped { 1. } else { RANGE }
    }

    fn extrapolation(self) -> Extrapolation {
        if self == Self::Linear {
            Extrapolation::Linear
        } else {
            Extrapolation::Hold
        }
    }

    fn options(self) -> LutOptions {
        match self {
            Self::Clamped => LutOptions::default(),
            _ => LutOptions { extrapolation: self.extrapolation(), ..LutOptions::unclamped((0., RANGE)) },
        }
    }

    /// The input range the LUT samples.
    fn domain(self, curve: &FunctionalCurve) -> (f64, f64) {
        if self == Self::Clamped {
            curve.domain()
        } else {
            (0., RANGE)
        }
    }

    fn lut(self, curve: &FunctionalCurve, entries: usize) -> Vec<f32> {
        let mut lut = vec![0.; entries];
        curve.fill_lut_f32_with(&mut lut, self.options()).ok();
        lut
    }
}

/// The tone curve's knots and how they are joined. Free of any window, so it can be tested.
struct ToneCurve {
    /// Knots with x increasing, in 0..RANGE.
    knots: Vec<P>,
    kind: Kind,
    lut_mode: LutMode,
    drag: Option<usize>,
    view: Camera,
}

impl Default for ToneCurve {
    fn default() -> Self {
        Self {
            knots: KNOTS.iter().map(|&(x, y)| P::new(x, y)).collect(),
            kind: Kind::Monotone,
            lut_mode: LutMode::Clamped,
            drag: None,
            view: Camera::default(),
        }
    }
}

impl ToneCurve {
    fn curve(&self) -> Option<FunctionalCurve> {
        match self.kind {
            Kind::Monotone => FunctionalCurve::monotone(&self.knots).ok(),
            Kind::Linear => FunctionalCurve::linear(&self.knots).ok(),
            Kind::Bezier => {
                // Handles at thirds, aimed along the neighbors' chord (Catmull-Rom style).
                let k = &self.knots;
                let slope = |i: usize| {
                    let (a, b) = (k[i.saturating_sub(1)], k[(i + 1).min(k.len() - 1)]);
                    (b.y - a.y) / (b.x - a.x).max(1e-9)
                };
                let handles: Vec<_> = (0..k.len() - 1)
                    .map(|i| {
                        let h = (k[i + 1].x - k[i].x) / 3.;
                        (
                            P::new(k[i].x + h, k[i].y + h * slope(i)),
                            P::new(k[i + 1].x - h, k[i + 1].y - h * slope(i + 1)),
                        )
                    })
                    .collect();
                FunctionalCurve::bezier(k, &handles).ok()
            }
        }
    }

    /// Model (y up, 0..range) to window pixels for an editor at `bounds`, through the camera.
    fn transform(view: Camera, bounds: Bounds<Pixels>, range: f64) -> Affine {
        let flip = Affine::new([1., 0., 0., -1., 0., range]);
        view.around(bounds) * fit_rect(bounds, Rect::new(0., 0., range, range), PADDING) * flip
    }

    /// Press at `at`: picks the knot under it. A miss leaves the drag to pan.
    fn pick(&self, bounds: Bounds<Pixels>, at: gpui::Point<Pixels>) -> Option<usize> {
        let transform = Self::transform(self.view, bounds, self.lut_mode.range());
        self.knots.iter().position(|k| (transform * *k - kp(at)).hypot() <= KNOT_HIT)
    }

    /// Move the picked knot to `at`, between its neighbors and inside the plotted range. The end
    /// knots move inward too (black and white points), which leaves the curve to extrapolate.
    fn drag_to(&mut self, bounds: Bounds<Pixels>, at: gpui::Point<Pixels>) {
        let Some(i) = self.drag else { return };
        let range = self.lut_mode.range();
        let m = Self::transform(self.view, bounds, range).inverse() * kp(at);
        let k = &mut self.knots;
        let n = k.len();
        let (lo, hi) = match i {
            0 => (0., k[1].x - KNOT_GAP),
            _ if i == n - 1 => (k[n - 2].x + KNOT_GAP, range),
            _ => (k[i - 1].x + KNOT_GAP, k[i + 1].x - KNOT_GAP),
        };
        k[i] = P::new(m.x.clamp(lo, hi), m.y.clamp(0., range));
    }

    fn reset_knots(&mut self) {
        *self = Self { kind: self.kind, lut_mode: self.lut_mode, view: self.view, ..Self::default() };
    }
}

/// An easing's plot, clipped to its tile's square view.
fn easing_path(easing: &Easing) -> BezPath {
    clip_to_rect(&plot(|x| easing.eval(x), EASING_PLOT.0, EASING_PLOT.1), EASING_VIEW)
}

/// `f` sampled over `lo..hi` as a polyline.
fn plot(f: impl Fn(f64) -> f64, lo: f64, hi: f64) -> BezPath {
    let mut path = BezPath::new();
    for i in 0..=200 {
        let x = lo + (hi - lo) * f64::from(i) / 200.;
        let p = P::new(x, f(x));
        if i == 0 { path.move_to(p) } else { path.line_to(p) }
    }
    path
}

fn easings() -> [(&'static str, Easing); 8] {
    let stop = |output, input| LinearStop { output, input };
    [
        ("ease", Easing::EASE),
        ("ease-in", Easing::EASE_IN),
        ("ease-out", Easing::EASE_OUT),
        ("ease-in-out", Easing::EASE_IN_OUT),
        (
            "cubic-bezier(.5,-.5,.5,1.5)",
            Easing::cubic_bezier(0.5, -0.5, 0.5, 1.5).expect("valid control points"),
        ),
        ("steps(4, jump-end)", Easing::steps(4, StepPosition::JumpEnd).expect("four steps")),
        ("steps(4, jump-both)", Easing::steps(4, StepPosition::JumpBoth).expect("four steps")),
        (
            "linear(0, .9 30%, .7, 1)",
            Easing::linear_stops(&[stop(0., None), stop(0.9, Some(0.3)), stop(0.7, None), stop(1., None)])
                .expect("valid stops"),
        ),
    ]
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    kind: Choice,
    lut_mode: Choice,
    animate: crate::lab_controls::playback::Player,
    reset_knots: Entity<Button>,
    reset_view: Entity<Button>,
}

impl Controls {
    fn new(look: &Look, cx: &mut Context<FunctionsLab>) -> Self {
        let kind =
            Choice::new("functions-kind", "Curve", look, labels(&KINDS), 0, cx, |lab: &mut FunctionsLab, index, cx| {
                lab.tone.kind = [Kind::Monotone, Kind::Linear, Kind::Bezier][index];
                cx.notify();
            });
        let lut_mode = Choice::new(
            "functions-lut",
            "LUT",
            look,
            labels(&LUT_MODES),
            0,
            cx,
            |lab: &mut FunctionsLab, index, cx| {
                lab.tone.lut_mode = LutMode::ALL[index];
                cx.notify();
            },
        );
        let animate = crate::lab_controls::playback::Player::new("functions-animate", look, cx, |lab, cx| {
            lab.animate = !lab.animate;
            lab.started = Instant::now();
            cx.notify();
        });
        let mut button = |id: &str, label: &str, action: fn(&mut FunctionsLab)| {
            radix::Button::new(format!("functions-{id}"))
                .look(look)
                .outline()
                .lab_label(label)
                .on_activate(cx, move |lab: &mut FunctionsLab, cx| {
                    action(lab);
                    cx.notify();
                })
                .spawn(cx)
        };
        Self {
            kind,
            lut_mode,
            animate,
            reset_knots: button("reset-knots", "Reset knots", |lab| lab.tone.reset_knots()),
            reset_view: button("reset-view", "Reset view", |lab| lab.tone.view.reset()),
        }
    }
}

pub(crate) struct FunctionsLab {
    look: Arc<Look>,
    controls: Controls,
    tone: ToneCurve,
    animate: bool,
    started: Instant,
    /// Whether the page is shown: the animation only runs while it is.
    active: bool,
    area: Area,
    surface: EditorSurface<Self, usize>,
}

impl FunctionsLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        Self {
            controls: Controls::new(&look, cx),
            look,
            tone: ToneCurve::default(),
            animate: true,
            started: Instant::now(),
            active: false,
            area: area(),
            surface: SurfacePolicy::editor()
                .on_navigate_in(|lab: &mut Self, request, input| lab.tone.view.navigate(input.bounds, request))
                .hit_test(|lab, at| lab.tone.pick(lab.area.get(), at))
                .on_move_start(|lab, target, _, _| lab.tone.drag = Some(target))
                .on_drag(|lab, at, _| lab.tone.drag_to(lab.area.get(), at))
                .on_release(|lab, at, _| {
                    lab.tone.drag_to(lab.area.get(), at);
                    lab.tone.drag = None;
                })
                .on_cancel(|lab| lab.tone.drag = None)
                .bind(cx),
        }
    }

    fn plate(&self) -> gpui::Div {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        div().overflow_hidden().border_1().border_color(chrome.border).bg(rgb(palette::PLATE))
    }

    /// The tone-curve editor and its LUT strip.
    fn editor(&self, curve: Option<&FunctionalCurve>, cx: &mut Context<Self>) -> impl IntoElement {
        let record = self.area.clone();
        let (view, lut_mode, knots) = (self.tone.view, self.tone.lut_mode, self.tone.knots.clone());
        let range = lut_mode.range();
        let plotted = curve.map(|c| {
            let extrapolation = lut_mode.extrapolation();
            plot(|x| c.eval_with(x, extrapolation), 0., range)
        });
        // The coarse LUT's entries, at the x each one samples.
        let dots: Vec<P> = curve
            .map(|c| {
                let (lo, hi) = lut_mode.domain(c);
                let lut = lut_mode.lut(c, DOTS);
                (0..DOTS)
                    .map(|i| P::new(lo + (hi - lo) * i as f64 / (DOTS - 1) as f64, f64::from(lut[i])))
                    .collect()
            })
            .unwrap_or_default();
        let lut = curve.map(|c| lut_mode.lut(c, LUT_SIZE));
        let surface = gpui::div()
            .id("functions-editor")
            .relative()
            .surface(&self.surface, |lab| lab, cx)
            .debug_selector(|| "functions-editor".into())
            .size_full()
            .child(
                canvas(
                    move |bounds, _, _| record.set(bounds),
                    move |bounds, _, window, _| {
                        let t = ToneCurve::transform(view, bounds, range);
                        let quarters = (range * 4.).round() as usize;
                        for i in 1..quarters {
                            let g = i as f64 / 4.;
                            // The 1.0 lines mark where a clamped LUT would cut off.
                            let color = if i == 4 {
                                hsla(0.1, 0.9, 0.6, 0.5)
                            } else {
                                hsla(0., 0., 1., 0.08)
                            };
                            stroke(window, &line(t * P::new(g, 0.), t * P::new(g, range)), 1., color);
                            stroke(window, &line(t * P::new(0., g), t * P::new(range, g)), 1., color);
                        }
                        stroke(window, &line(t * P::new(0., 0.), t * P::new(range, range)), 1., hsla(0., 0., 1., 0.2));
                        if let Some(plotted) = &plotted {
                            gpui_paint::paint_contrasting_path(
                                window,
                                plotted,
                                t,
                                (4.5, hsla(0., 0., 0., 0.6)),
                                (2., hsla(0., 0., 1., 0.92)),
                            );
                        }
                        for d in &dots {
                            dot(window, t * *d, 2.5, rgb(palette::TIP));
                        }
                        for k in &knots {
                            handle(window, t * *k, 5., rgb(palette::SAMPLE));
                        }
                    },
                )
                .size_full(),
            );
        let strip = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let Some(lut) = &lut else { return };
                let w = f32::from(bounds.size.width) / lut.len() as f32;
                for (i, v) in lut.iter().enumerate() {
                    // Gray up to 1; kept highlights above 1 shade toward orange.
                    let over = ((*v - 1.) / (RANGE as f32 - 1.)).clamp(0., 1.);
                    let color = if *v > 1. {
                        hsla(0.08, over, 1. - 0.45 * over, 1.)
                    } else {
                        hsla(0., 0., v.max(0.), 1.)
                    };
                    let x = bounds.origin.x + px(i as f32 * w);
                    window.paint_quad(fill(
                        Bounds::new(point(x, bounds.origin.y), size(px(w + 0.5), bounds.size.height)),
                        color,
                    ));
                }
            },
        )
        .w_full()
        .h(px(STRIP_HEIGHT));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_shrink_0()
            .w(px(EDITOR_SIZE))
            .child(text(
                &self.look,
                TextRole::Label,
                LUT_MODES[LutMode::ALL.iter().position(|m| *m == lut_mode).unwrap_or(0)],
            ))
            .child(self.plate().w(px(EDITOR_SIZE)).h(px(EDITOR_SIZE)).child(surface))
            .child(strip)
    }

    /// The easing tiles: squares that wrap into the space beside the editor.
    fn easings(&self, phase: f64) -> impl IntoElement {
        div()
            .id("functions-easings")
            .debug_selector(|| "functions-easings".into())
            .flex_1()
            .min_w(px(EASING_SIZE))
            .flex()
            .flex_wrap()
            .gap_3()
            .children(easings().into_iter().map(|(label, easing)| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w(px(EASING_SIZE))
                    .child(text(&self.look, TextRole::Label, label))
                    .child(
                        self.plate().size(px(EASING_SIZE)).child(
                            canvas(
                                |_, _, _| (),
                                move |bounds, _, window, _| {
                                    let flip = Affine::new([1., 0., 0., -1., 0., EASING_VIEW.y0 + EASING_VIEW.y1]);
                                    let t = fit_rect(bounds, EASING_VIEW, PADDING) * flip;
                                    let guide = hsla(0., 0., 1., 0.15);
                                    stroke(window, &line(t * P::new(0., 0.), t * P::new(1., 0.)), 1., guide);
                                    stroke(window, &line(t * P::new(0., 1.), t * P::new(1., 1.)), 1., guide);
                                    stroke_in(window, &easing_path(&easing), t, 2., rgb(palette::SERIES));
                                    dot(window, t * P::new(phase, easing.eval(phase)), 4., rgb(palette::TIP));
                                },
                            )
                            .size_full(),
                        ),
                    )
            }))
    }

    fn screen(&self, curve: Option<&FunctionalCurve>, hero: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let tone = &self.tone;
        let lut = curve.map(|c| tone.lut_mode.lut(c, LUT_SIZE)).unwrap_or_default();
        let (lo, hi) = lut.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let domain = curve.map(|c| tone.lut_mode.domain(c));
        let slopes = curve.map(FunctionalCurve::end_slopes);
        let kind =
            KINDS[[Kind::Monotone, Kind::Linear, Kind::Bezier].iter().position(|k| *k == tone.kind).unwrap_or(0)];
        let choice = |choice: &Choice| labeled_control(look, choice.clone().into_element());
        LabScreen::new("functions", look.clone())
            .crumb("xgpui-curve", "Functions & Easing")
            .title("Functions & Easing")
            .lede("A tone curve you can drag, baked into a 256-entry LUT that is clamped to 0–1 or left unclamped with held or extrapolated ends, beside the CSS easing functions.")
            .hero(Hero::full(hero))
            .caption(format!("{kind} through {} knots · {:.0}% zoom", tone.knots.len(), tone.view.zoom() * 100.))
            .control(choice(&self.controls.kind))
            .control(choice(&self.controls.lut_mode))
            .action(self.controls.reset_knots.clone())
            .action(self.controls.reset_view.clone())
            .cards([
                LabCard::new("LUT").icon(Icon::Table).subtitle("fill_lut_f32_with").values([
                    ("entries", LUT_SIZE.to_string()),
                    ("input", domain.map_or("—".into(), |(lo, hi)| format!("{lo:.2}–{hi:.2}"))),
                    ("output", if lut.is_empty() { "—".into() } else { format!("{lo:.3}–{hi:.3}") }),
                ]),
                LabCard::new("Curve").icon(Icon::Spline).subtitle("FunctionalCurve").values([
                    ("knots", tone.knots.len().to_string()),
                    ("slope in", slopes.map_or("—".into(), |s| format!("{:.3}", s.0))),
                    ("slope out", slopes.map_or("—".into(), |s| format!("{:.3}", s.1))),
                ]),
            ])
            .note(NOTE)
    }
}

impl MiniApp for FunctionsLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        self.active = true;
        self.started = Instant::now();
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.controls.animate.leave(cx);
        self.active = false;
        EditorSurface::cancel_on(self, |lab| &lab.surface);
    }
}

impl Render for FunctionsLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let phase = if self.active && self.animate && !cx.reduce_motion() {
            window.request_animation_frame();
            (self.started.elapsed().as_secs_f64() / EASING_SECONDS).fract()
        } else {
            PAUSED_PHASE
        };
        let curve = self.tone.curve();
        let hero = div().flex().items_start().gap_4().child(self.editor(curve.as_ref(), cx)).child(self.easings(phase));
        self.screen(curve.as_ref(), hero).player(
            self.controls
                .animate
                .bar(self.animate && !cx.reduce_motion(), "Animate easing")
                .above()
                .stop()
                .enabled(!cx.reduce_motion()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(20.), px(40.)), size(px(EDITOR_SIZE), px(EDITOR_SIZE)))
    }

    fn at(tone: &ToneCurve, p: P) -> gpui::Point<Pixels> {
        let p = ToneCurve::transform(tone.view, bounds(), tone.lut_mode.range()) * p;
        point(px(p.x as f32), px(p.y as f32))
    }

    #[test]
    fn every_kind_builds_and_every_lut_mode_samples_its_range() {
        for kind in [Kind::Monotone, Kind::Linear, Kind::Bezier] {
            let tone = ToneCurve { kind, ..ToneCurve::default() };
            let curve = tone.curve().unwrap_or_else(|| panic!("{kind:?}"));
            for mode in LutMode::ALL {
                let lut = mode.lut(&curve, LUT_SIZE);
                assert_eq!(lut.len(), LUT_SIZE);
                let in_unit = lut.iter().all(|v| (0. ..=1.).contains(v));
                assert!(mode != LutMode::Clamped || in_unit, "{kind:?} {mode:?}: clamped stays in 0–1");
            }
        }
    }

    #[test]
    fn dragging_the_white_point_in_shows_the_three_lut_modes() {
        let mut tone = ToneCurve { lut_mode: LutMode::Linear, ..ToneCurve::default() };
        let last = tone.knots.len() - 1;
        tone.drag = tone.pick(bounds(), at(&tone, tone.knots[last]));
        assert!(tone.drag.is_some());
        tone.drag_to(bounds(), at(&tone, P::new(0.9, 1.)));
        assert!((tone.knots[last].x - 0.9).abs() < 1e-6 && (tone.knots[last].y - 1.).abs() < 1e-6);
        let curve = tone.curve().unwrap();
        let end = |mode: LutMode| *mode.lut(&curve, LUT_SIZE).last().unwrap();
        assert_eq!(end(LutMode::Hold), 1., "held at the white point");
        assert!(end(LutMode::Linear) > 1., "extrapolated past it");
        assert!(end(LutMode::Clamped) <= 1., "clamped");
    }

    #[test]
    fn knots_stay_ordered_and_inside_the_range() {
        let mut tone = ToneCurve::default();
        tone.drag = tone.pick(bounds(), at(&tone, tone.knots[2]));
        assert!(tone.drag.is_some());
        tone.drag_to(bounds(), at(&tone, P::new(5., -3.)));
        let k = &tone.knots;
        assert!(k.windows(2).all(|w| w[0].x < w[1].x), "x stays increasing");
        assert_eq!(k[2].y, 0., "y clamps to the range");
        assert!(tone.pick(bounds(), at(&tone, P::new(0.5, 0.95))).is_none(), "a miss picks nothing");
        tone.reset_knots();
        assert_eq!(tone.knots, KNOTS.map(|(x, y)| P::new(x, y)).to_vec());
    }

    #[test]
    fn every_easing_starts_at_zero_and_ends_at_one() {
        for (label, easing) in easings() {
            assert!((easing.eval(1.) - 1.).abs() < 1e-9, "{label}");
            let start = easing.eval(0.);
            assert!(start.abs() < 1e-9 || label.contains("jump-both"), "{label}: {start}");
        }
    }

    #[test]
    fn every_easing_stays_inside_its_square_tile() {
        assert_eq!(EASING_VIEW.width(), EASING_VIEW.height(), "the view is square, like the tile");
        for (label, easing) in easings() {
            let path = easing_path(&easing);
            assert!(!path.elements().is_empty(), "{label}");
            for element in path.elements() {
                if let xgpui_curve::geom::PathEl::MoveTo(p) | xgpui_curve::geom::PathEl::LineTo(p) = element {
                    let inside = EASING_VIEW.x0 <= p.x
                        && p.x <= EASING_VIEW.x1
                        && EASING_VIEW.y0 <= p.y
                        && p.y <= EASING_VIEW.y1;
                    assert!(inside, "{label}: {p:?}");
                }
            }
        }
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn the_page_animates_only_while_shown() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| FunctionsLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Functions & Easing", cx));
        cx.run_until_parked();
        for slot in ["functions-title", "functions-hero", "functions-cards", "functions-editor", "functions-easings"] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        cx.simulate_resize(gpui::size(px(1290.), px(900.)));
        cx.run_until_parked();
        for (running, title) in [(false, "Animate easing"), (true, "Stop")] {
            cx.executor().advance_clock(std::time::Duration::from_secs(3));
            cx.run_until_parked();
            let toggle = cx.debug_bounds("functions-animate").unwrap().center();
            assert!(toggle.y < px(900.), "the easing player is in view at {toggle:?}");
            cx.simulate_click(toggle, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                let page = lab.read(cx);
                assert_eq!(page.animate, running);
                assert_eq!(page.controls.animate.toggle().read(cx).data().label, title);
            });
        }
        let easings = cx.debug_bounds("functions-easings").unwrap();
        assert!(easings.size.width >= px(EASING_SIZE), "at least one square tile fits per row");
        lab.update(cx, |lab, cx| lab.leave(cx));
        cx.update(|_, cx| assert!(!lab.read(cx).active));
    }
}

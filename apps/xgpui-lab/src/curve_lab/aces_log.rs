//! ACES Log: the log encodings in `xgpui_color::log`, ACEScct and the 48-nit log2 shaper, plotted
//! over the scene-linear exposure range and around zero, where ACEScct's straight toe keeps
//! negative values. Hover either plot to read the encoded values and their round trip. Ported from
//! `xgpui-ext-lab`'s curve lab (`aces_log.rs`).
use std::sync::Arc;

use gpui::{
    Bounds, Context, Hsla, IntoElement, MouseMoveEvent, Pixels, Render, Window, canvas, div, fill, hsla, point,
    prelude::*, px, rgb,
};
use lucide_svg_static::Icon;
use xgpui_color::log::{ACESCCT_LINEAR_BREAK, Log2Shaper, acescct_decode, acescct_encode};
use xgpui_curve::geom::{Affine, BezPath, Point as P};
use xgpui_luma_look_radix::Look;

use super::{
    camera::kp,
    draw::{Area, area, dot, handle, stroke_in},
    palette,
};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, Legend, Mark, TextRole, text};

const SHAPER: Log2Shaper = Log2Shaper::ACES_48_NITS;
/// Scene-linear middle grey: 0 stops.
const GREY: f64 = 0.18;
/// Height of each plot, in pixels, and the space kept clear inside it.
const PLOT_HEIGHT: f32 = 360.;
const PADDING: f32 = 12.;
/// Samples per plotted curve.
const SAMPLES: usize = 600;

const NOTE: &str = "ACEScct is unclamped: it passes 1.0 at linear 222.9 (+10.3 stops) and its straight toe carries negative linear values (red) through and back. The log2 shaper clamps to 0 below −6.5 stops and is unclamped above +6.5. Both are LUT inputs, so a round trip should return the linear value.";

/// One plot: its data ranges and how x maps to scene-linear.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plot {
    x: (f64, f64),
    y: (f64, f64),
    /// x is stops around middle grey, rather than linear.
    stops: bool,
    /// Grid spacing along x.
    step: f64,
}

/// −12 to +12 stops around middle grey, grid every 2 stops.
const EXPOSURE: Plot = Plot { x: (-12., 12.), y: (-0.1, 1.6), stops: true, step: 2. };
/// Linear −0.02 to 0.03 around zero, grid every 0.01.
const TOE: Plot = Plot { x: (-0.02, 0.03), y: (-0.15, 0.45), stops: false, step: 0.01 };

impl Plot {
    fn linear(self, x: f64) -> f64 {
        if self.stops { GREY * x.exp2() } else { x }
    }

    fn x_of(self, linear: f64) -> f64 {
        if self.stops { (linear / GREY).log2() } else { linear }
    }

    /// Data space to window pixels, y up, filling `bounds` less the padding.
    fn transform(self, bounds: Bounds<Pixels>) -> Affine {
        let pad = f64::from(PADDING);
        let (left, top) = (f64::from(f32::from(bounds.left())) + pad, f64::from(f32::from(bounds.top())) + pad);
        let w = (f64::from(f32::from(bounds.size.width)) - 2. * pad).max(1.);
        let h = (f64::from(f32::from(bounds.size.height)) - 2. * pad).max(1.);
        let (sx, sy) = (w / (self.x.1 - self.x.0), h / (self.y.1 - self.y.0));
        Affine::new([sx, 0., 0., -sy, left - self.x.0 * sx, top + self.y.1 * sy])
    }

    /// The scene-linear value under the window point `at`, clamped to the plotted range.
    fn probe(self, bounds: Bounds<Pixels>, at: gpui::Point<Pixels>) -> f64 {
        let x = (self.transform(bounds).inverse() * kp(at)).x;
        self.linear(x.clamp(self.x.0, self.x.1))
    }

    fn sampled(self, f: impl Fn(f64) -> f64) -> BezPath {
        let mut path = BezPath::new();
        for i in 0..=SAMPLES {
            let x = self.x.0 + (self.x.1 - self.x.0) * i as f64 / SAMPLES as f64;
            let p = P::new(x, f(self.linear(x)));
            if i == 0 { path.move_to(p) } else { path.line_to(p) }
        }
        path
    }
}

/// One reading: the encoded value, and what decoding it gives back.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reading {
    encoded: f64,
    decoded: f64,
}

fn acescct(linear: f64) -> Reading {
    let encoded = acescct_encode(linear);
    Reading { encoded, decoded: acescct_decode(encoded) }
}

fn shaper(linear: f64) -> Reading {
    let encoded = SHAPER.encode(linear);
    Reading { encoded, decoded: SHAPER.decode(encoded) }
}

fn hex(color: u32) -> Hsla {
    rgb(color).into()
}

/// Paint one plot: grid, landmarks, both curves and the probe.
fn paint(plot: Plot, probe: Option<f64>, bounds: Bounds<Pixels>, window: &mut Window) {
    let t = plot.transform(bounds);
    // Axis-aligned rules as quads: crisp, and cheaper than stroked paths.
    let rule = |window: &mut Window, a: P, b: P, color: Hsla| {
        let (a, b) = (t * a, t * b);
        let corner = |x: f64, y: f64| point(px(x as f32), px(y as f32));
        window.paint_quad(fill(
            Bounds::from_corners(
                corner(a.x.min(b.x) - 0.5, a.y.min(b.y) - 0.5),
                corner(a.x.max(b.x) + 0.5, a.y.max(b.y) + 0.5),
            ),
            color,
        ));
    };
    let vline =
        |window: &mut Window, x: f64, color: Hsla| rule(window, P::new(x, plot.y.0), P::new(x, plot.y.1), color);
    let hline =
        |window: &mut Window, y: f64, color: Hsla| rule(window, P::new(plot.x.0, y), P::new(plot.x.1, y), color);
    let grid = hsla(0., 0., 1., 0.08);
    let axis = hsla(0., 0., 1., 0.35);
    let mut x = (plot.x.0 / plot.step).ceil() * plot.step;
    while x <= plot.x.1 + 1e-12 {
        vline(window, x, grid);
        x += plot.step;
    }
    for i in -1..=16 {
        hline(window, f64::from(i) * 0.1, grid);
    }
    hline(window, 0., axis);
    hline(window, 1., hex(palette::ACES_ONE));
    if plot.stops {
        vline(window, 0., axis);
        vline(window, plot.x_of(1.), hex(palette::ACES_ONE));
    } else {
        // Negative scene-linear values: only the ACEScct toe keeps them.
        let (a, b) = (t * P::new(plot.x.0, plot.y.1), t * P::new(0., plot.y.0));
        window.paint_quad(fill(
            Bounds::from_corners(point(px(a.x as f32), px(a.y as f32)), point(px(b.x as f32), px(b.y as f32))),
            hsla(0., 0.7, 0.5, 0.16),
        ));
        vline(window, 0., axis);
    }
    vline(window, plot.x_of(ACESCCT_LINEAR_BREAK), hex(palette::ACES_BREAK));
    stroke_in(window, &plot.sampled(|v| SHAPER.encode(v)), t, 2., rgb(palette::LOG2_SHAPER));
    stroke_in(window, &plot.sampled(acescct_encode), t, 2., rgb(palette::ACESCCT));
    let break_x = plot.x_of(ACESCCT_LINEAR_BREAK);
    handle(window, t * P::new(break_x, acescct_encode(ACESCCT_LINEAR_BREAK)), 3.5, rgb(palette::ACESCCT));
    if plot.stops {
        handle(window, t * P::new(0., acescct_encode(GREY)), 3.5, rgb(palette::ACESCCT));
        handle(window, t * P::new(0., SHAPER.encode(GREY)), 3.5, rgb(palette::LOG2_SHAPER));
    }
    if let Some(linear) = probe {
        let x = plot.x_of(linear);
        if x.is_finite() && (plot.x.0..=plot.x.1).contains(&x) {
            vline(window, x, hsla(0., 0., 1., 0.6));
            dot(window, t * P::new(x, acescct_encode(linear)), 4., rgb(palette::SAMPLE));
            dot(window, t * P::new(x, SHAPER.encode(linear)), 4., rgb(palette::SAMPLE));
        }
    }
}

pub(crate) struct AcesLogLab {
    look: Arc<Look>,
    /// Scene-linear value under the pointer, kept after it leaves so the cards stay readable.
    probe: Option<f64>,
    exposure_area: Area,
    toe_area: Area,
}

impl AcesLogLab {
    pub(crate) fn new(look: Arc<Look>, _cx: &mut Context<Self>) -> Self {
        Self { look, probe: None, exposure_area: area(), toe_area: area() }
    }

    /// One labeled plot that fills its share of the hero.
    fn plot(
        &self,
        id: &'static str,
        label: &'static str,
        plot: Plot,
        plot_area: &Area,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let (hover_area, record, probe) = (plot_area.clone(), plot_area.clone(), self.probe);
        div()
            .flex_1()
            .flex_basis(px(0.))
            .min_w(px(280.))
            .flex()
            .flex_col()
            .gap_1()
            .child(text(&self.look, TextRole::Label, label))
            .child(
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .w_full()
                    .h(px(PLOT_HEIGHT))
                    .overflow_hidden()
                    .border_1()
                    .border_color(chrome.border)
                    .bg(rgb(palette::PLATE))
                    .on_mouse_move(cx.listener(move |lab, event: &MouseMoveEvent, _, cx| {
                        let bounds = hover_area.get();
                        if bounds.contains(&event.position) {
                            lab.probe = Some(plot.probe(bounds, event.position));
                            cx.notify();
                        }
                    }))
                    .child(
                        canvas(
                            move |bounds, _, _| record.set(bounds),
                            move |bounds, _, window, _| paint(plot, probe, bounds, window),
                        )
                        .size_full(),
                    ),
            )
    }

    fn screen(&self, plots: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let legend = Legend::new()
            .item(Mark::Line(hex(palette::ACESCCT)), "ACEScct", "unclamped")
            .item(Mark::Line(hex(palette::LOG2_SHAPER)), "Log2 shaper", "48 nits, 0.18 ±6.5 stops")
            .marker(Mark::Line(hex(palette::ACES_ONE)), "Code value 1.0, linear 1.0")
            .marker(Mark::Line(hex(palette::ACES_BREAK)), "ACEScct break, linear 2⁻⁷");
        let value = |v: Option<f64>| v.map_or("—".into(), |v| format!("{v:.6}"));
        let probe = self.probe;
        let (cct, log2) = (probe.map(acescct), probe.map(shaper));
        let stops = probe.map_or("—".into(), |v| {
            if v > 0. {
                format!("{:+.2}", (v / GREY).log2())
            } else {
                "not positive".into()
            }
        });
        LabScreen::new("aces-log", look.clone())
            .crumb("xgpui-curve", "ACES Log")
            .title("ACES Log")
            .lede("ACEScct and the 48-nit log2 shaper from xgpui-color, the log encodings used as LUT inputs: across the exposure range, and around zero where only ACEScct keeps negative values.")
            .hero(Hero::with_legend(plots, legend))
            .caption(match probe {
                Some(v) => format!("Probe at linear {v:.6}"),
                None => "Hover a plot to read the encoded values and their round trip".to_owned(),
            })
            .cards([
                LabCard::new("Scene linear").icon(Icon::Sun).subtitle("Under the pointer").values([
                    ("linear", value(probe)),
                    ("stops from 0.18", stops),
                ]),
                LabCard::new("ACEScct").icon(Icon::ArrowRightLeft).subtitle("acescct_encode, then decode").values([
                    ("encoded", value(cct.map(|r| r.encoded))),
                    ("decoded", value(cct.map(|r| r.decoded))),
                ]),
                LabCard::new("Log2 shaper").icon(Icon::ArrowRightLeft).subtitle("Log2Shaper::ACES_48_NITS").values([
                    ("encoded", value(log2.map(|r| r.encoded))),
                    ("decoded", value(log2.map(|r| r.decoded))),
                ]),
            ])
            .note(NOTE)
    }
}

impl MiniApp for AcesLogLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {}
}

impl Render for AcesLogLab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (exposure_area, toe_area) = (self.exposure_area.clone(), self.toe_area.clone());
        let plots = div()
            .flex()
            .flex_wrap()
            .gap_4()
            .child(self.plot(
                "aces-log-exposure",
                "Exposure: −12 to +12 stops around 0.18",
                EXPOSURE,
                &exposure_area,
                cx,
            ))
            .child(self.plot("aces-log-toe", "Toe: linear −0.02 to 0.03", TOE, &toe_area, cx));
        self.screen(plots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(30.), px(50.)), size(px(600.), px(PLOT_HEIGHT)))
    }

    #[test]
    fn each_plot_fills_its_padded_bounds() {
        for plot in [EXPOSURE, TOE] {
            let t = plot.transform(bounds());
            let (min, max) = (t * P::new(plot.x.0, plot.y.1), t * P::new(plot.x.1, plot.y.0));
            let pad = f64::from(PADDING);
            assert!((min.x - (30. + pad)).abs() < 1e-9 && (min.y - (50. + pad)).abs() < 1e-9, "{plot:?}");
            assert!((max.x - (630. - pad)).abs() < 1e-9, "{plot:?}");
            assert!((max.y - (50. + f64::from(PLOT_HEIGHT) - pad)).abs() < 1e-9, "{plot:?}");
        }
    }

    #[test]
    fn the_probe_reads_the_linear_value_under_the_pointer() {
        let b = bounds();
        let at = |plot: Plot, x: f64| {
            let p = plot.transform(b) * P::new(x, 0.);
            point(px(p.x as f32), px(p.y as f32))
        };
        assert!((EXPOSURE.probe(b, at(EXPOSURE, 0.)) - GREY).abs() < 1e-4, "0 stops is middle grey");
        assert!((TOE.probe(b, at(TOE, -0.01)) + 0.01).abs() < 1e-6);
        let beyond = EXPOSURE.probe(b, point(px(5000.), px(100.)));
        assert!((beyond - EXPOSURE.linear(EXPOSURE.x.1)).abs() < 1e-9, "clamped to the plotted range");
    }

    #[test]
    fn acescct_round_trips_negatives_and_the_shaper_clamps_them() {
        for linear in [-0.015, -0.001, 0.0, ACESCCT_LINEAR_BREAK, GREY, 1., 200.] {
            assert!((acescct(linear).decoded - linear).abs() < 1e-9, "ACEScct round trip at {linear}");
        }
        assert_eq!(shaper(-0.01).encoded, 0., "the shaper maps negatives to 0");
        assert!((shaper(GREY).decoded - GREY).abs() < 1e-9);
        assert!(EXPOSURE.x_of(1.) > 0. && (EXPOSURE.linear(EXPOSURE.x_of(1.)) - 1.).abs() < 1e-12);
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn hovering_a_plot_sets_the_probe() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| AcesLogLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("ACES Log", cx));
        cx.run_until_parked();
        for slot in ["aces-log-title", "aces-log-hero", "aces-log-cards", "aces-log-exposure", "aces-log-toe"] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        let exposure = cx.debug_bounds("aces-log-exposure").unwrap();
        cx.simulate_mouse_move(exposure.center(), None, gpui::Modifiers::default());
        cx.update(|_, cx| {
            let probe = lab.read(cx).probe.expect("hovering sets the probe");
            assert!((probe - GREY).abs() < 0.01, "the middle of the exposure plot is about 0 stops: {probe}");
        });
    }
}

//! Series Curves: every `xgpui_curve::series` curve on the same samples, with an optional missing
//! sample, area fills and viewport clipping, then the closed curves on a radar outline. Ported
//! from `xgpui-ext-lab`'s curve lab (`series.rs`).
use std::{
    f64::consts::{FRAC_PI_2, TAU},
    sync::Arc,
};

use gpui::{Bounds, Context, IntoElement, Pixels, Render, Window, canvas, div, prelude::*, px, rgb, rgba};
use xgpui_curve::{
    geom::{BezPath, Point as P, Rect, rounded_rect_path},
    series::{Baseline, ClosedCurve, SeriesCurve, series_area, series_path, series_path_clipped, series_path_closed},
};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::prelude::HasPresenter as _;
use xgpui_luma_look_radix::{self as radix, Look};

use super::{
    draw::{dot, fill_in, fit_rect, stroke_in},
    palette,
};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabScreen, TextRole, text};

/// Each tile's design space, in model units. Tiles keep this 2:1 shape and fill their width.
const W: f64 = 300.;
const H: f64 = 150.;
/// Space kept clear inside each tile, in pixels.
const PADDING: f32 = 6.;
/// Tiles per row.
const COLUMNS: usize = 4;
/// The clip viewport, in model units.
const VIEWPORT: Rect = Rect::new(40., 30., W - 40., H - 30.);
/// The area fill's baseline, in model units.
const BASELINE: f64 = H - 8.;
/// The sample replaced by a gap when "Missing sample" is on, in the series and on the radar.
const GAP_SAMPLE: usize = 6;
const GAP_SPOKE: usize = 3;

const CURVES: [(&str, SeriesCurve); 12] = [
    ("Linear", SeriesCurve::Linear),
    ("Step", SeriesCurve::Step),
    ("Step before", SeriesCurve::StepBefore),
    ("Step after", SeriesCurve::StepAfter),
    ("Basis", SeriesCurve::Basis),
    ("Cardinal 0.5", SeriesCurve::Cardinal { tension: 0.5 }),
    ("Catmull-Rom α 0.5", SeriesCurve::CatmullRom { alpha: 0.5 }),
    ("Catmull-Rom α 1", SeriesCurve::CatmullRom { alpha: 1. }),
    ("Natural", SeriesCurve::Natural),
    ("Monotone X (PCHIP)", SeriesCurve::MonotoneX),
    ("Bundle β 0.6", SeriesCurve::Bundle { beta: 0.6 }),
    ("Monotone Y", SeriesCurve::MonotoneY),
];

const CLOSED: [(&str, ClosedCurve); 4] = [
    ("Linear closed", ClosedCurve::Linear),
    ("Basis closed", ClosedCurve::Basis),
    ("Cardinal closed 0.5", ClosedCurve::Cardinal { tension: 0.5 }),
    ("Catmull-Rom closed α 0.5", ClosedCurve::CatmullRom { alpha: 0.5 }),
];

const NOTE: &str = "Every tile draws the same twelve samples; Monotone Y turns them sideways because it needs increasing y. A missing sample is a NaN point: each curve starts a new run after it. Clipping cuts the path to the orange viewport, so the area fill is left unclipped to compare.";

/// The open series' samples, left to right. Monotone Y gets them as a sideways, increasing-y run.
fn samples(gap: bool, vertical: bool) -> Vec<P> {
    const YS: [f64; 12] = [118., 70., 92., 40., 46., 108., 120., 64., 22., 30., 84., 70.];
    let step = |span: f64| span / (YS.len() - 1) as f64;
    let mut points: Vec<P> = YS
        .iter()
        .enumerate()
        .map(|(i, &y)| {
            if vertical {
                P::new(60. + (y - 20.) * 1.8, 10. + i as f64 * step(H - 20.))
            } else {
                P::new(14. + i as f64 * step(W - 28.), y)
            }
        })
        .collect();
    if gap {
        points[GAP_SAMPLE] = P::new(f64::NAN, f64::NAN);
    }
    points
}

/// A radar outline: one value per spoke around the centre of the tile.
fn radar(gap: bool) -> Vec<P> {
    const VALUES: [f64; 8] = [0.9, 0.55, 0.75, 0.3, 0.85, 0.6, 0.95, 0.4];
    VALUES
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            if gap && i == GAP_SPOKE {
                return P::new(f64::NAN, f64::NAN);
            }
            let angle = i as f64 * TAU / VALUES.len() as f64 - FRAC_PI_2;
            let r = v * (H / 2. - 10.);
            P::new(W / 2. + r * angle.cos(), H / 2. + r * angle.sin())
        })
        .collect()
}

/// What the page draws. Every option is a switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Options {
    gap: bool,
    area: bool,
    clip: bool,
}

/// One tile's drawing.
#[derive(Clone, Copy)]
enum Tile {
    Open(SeriesCurve),
    Closed(ClosedCurve),
}

impl Tile {
    /// The tile's samples, its curve, and the area to fill if any.
    fn paths(self, options: Options) -> (Vec<P>, BezPath, Option<BezPath>) {
        match self {
            Self::Open(curve) => {
                let points = samples(options.gap, curve == SeriesCurve::MonotoneY);
                let path = if options.clip {
                    series_path_clipped(&points, curve, VIEWPORT)
                } else {
                    series_path(&points, curve)
                };
                // A sideways series has no horizontal baseline to fill to.
                let area = (options.area && curve != SeriesCurve::MonotoneY)
                    .then(|| series_area(&points, curve, Baseline::Constant(BASELINE)));
                (points, path, area)
            }
            Self::Closed(curve) => {
                let points = radar(options.gap);
                let path = series_path_closed(&points, curve);
                let area = options.area.then(|| path.clone());
                (points, path, area)
            }
        }
    }
}

fn paint(bounds: Bounds<Pixels>, tile: Tile, options: Options, window: &mut Window) {
    let transform = fit_rect(bounds, Rect::new(0., 0., W, H), PADDING);
    let (points, path, area) = tile.paths(options);
    if let Some(area) = area {
        fill_in(window, &area, transform, rgba((palette::SERIES_AREA << 8) | 0x55));
    }
    if options.clip && matches!(tile, Tile::Open(_)) {
        stroke_in(window, &rounded_rect_path(VIEWPORT, 0., 0.1), transform, 1., rgb(palette::VIEWPORT));
    }
    stroke_in(window, &path, transform, 2., rgb(palette::SERIES));
    for p in points.iter().filter(|p| p.x.is_finite()) {
        dot(window, transform * *p, 2.5, rgb(palette::SERIES_SAMPLE));
    }
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    gap: Switch,
    area: Switch,
    clip: Switch,
}

impl Controls {
    fn new(look: &Look, options: Options, cx: &mut Context<SeriesLab>) -> Self {
        let mut switch = |id: &str, label: &str, on: bool, set: fn(&mut Options, bool)| {
            radix::Switch::new(format!("series-{id}"))
                .look(look)
                .label(label)
                .checked(on)
                .on_value_changed(cx, move |lab: &mut SeriesLab, on, cx| {
                    set(&mut lab.options, on);
                    cx.notify();
                })
                .spawn(cx)
        };
        Self {
            gap: switch("gap", "Missing sample", options.gap, |o, on| o.gap = on),
            area: switch("area", "Area fill", options.area, |o, on| o.area = on),
            clip: switch("clip", "Clip to viewport", options.clip, |o, on| o.clip = on),
        }
    }
}

pub(crate) struct SeriesLab {
    look: Arc<Look>,
    controls: Controls,
    options: Options,
}

impl SeriesLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let options = Options::default();
        Self { controls: Controls::new(&look, options, cx), look, options }
    }

    /// A labeled tile that fills its share of the row at the design's aspect ratio.
    fn tile(&self, label: &'static str, tile: Tile) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let options = self.options;
        div()
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(text(&self.look, TextRole::Label, label))
            .child(
                div()
                    .w_full()
                    .aspect_ratio((W / H) as f32)
                    .overflow_hidden()
                    .border_1()
                    .border_color(chrome.border)
                    .bg(rgb(palette::PLATE))
                    .child(
                        canvas(|_, _, _| (), move |bounds, _, window, _| paint(bounds, tile, options, window))
                            .size_full(),
                    ),
            )
    }

    /// Tiles in rows of `COLUMNS`, so every tile has the same width.
    fn grid(&self, tiles: impl IntoIterator<Item = (&'static str, Tile)>) -> impl IntoElement {
        let tiles: Vec<_> = tiles.into_iter().collect();
        div().flex().flex_col().gap_3().children(tiles.chunks(COLUMNS).map(|row| {
            div()
                .flex()
                .gap_3()
                .children(row.iter().map(|&(label, tile)| self.tile(label, tile)))
                // Pad a short last row so its tiles keep the width of the others.
                .children((row.len()..COLUMNS).map(|_| div().flex_1().flex_basis(px(0.))))
        }))
    }

    fn screen(&self) -> LabScreen {
        let look = &self.look;
        let hero = div()
            .id("series-tiles")
            .debug_selector(|| "series-tiles".into())
            .flex()
            .flex_col()
            .gap_4()
            .child(self.grid(CURVES.map(|(label, curve)| (label, Tile::Open(curve)))))
            .child(self.grid(CLOSED.map(|(label, curve)| (label, Tile::Closed(curve)))));
        let options = self.options;
        let state = [(options.gap, "one sample missing"), (options.area, "area fill"), (options.clip, "clipped")]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect::<Vec<_>>();
        LabScreen::new("series", look.clone())
            .crumb("xgpui-curve", "Series Curves")
            .title("Series Curves")
            .lede("Every plot curve xgpui-curve draws, on the same samples: steps, splines, monotone and bundled curves, then the closed curves on a radar outline.")
            .hero(Hero::full(hero))
            .caption(format!(
                "{} open and {} closed curves{}",
                CURVES.len(),
                CLOSED.len(),
                if state.is_empty() { String::new() } else { format!(" · {}", state.join(", ")) }
            ))
            .control(self.controls.gap.clone())
            .control(self.controls.area.clone())
            .control(self.controls.clip.clone())
            .note(NOTE)
    }
}

impl MiniApp for SeriesLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {}
}

impl Render for SeriesLab {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.screen()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_sample_splits_every_open_curve_into_two_runs() {
        let gap = Options { gap: true, ..Options::default() };
        for (label, curve) in CURVES {
            let (_, whole, _) = Tile::Open(curve).paths(Options::default());
            let (_, split, _) = Tile::Open(curve).paths(gap);
            let runs = |path: &BezPath| {
                path.elements().iter().filter(|e| matches!(e, xgpui_curve::geom::PathEl::MoveTo(_))).count()
            };
            assert_eq!((runs(&whole), runs(&split)), (1, 2), "{label}");
        }
    }

    #[test]
    fn options_add_fills_and_clipping_where_they_apply() {
        let all = Options { gap: false, area: true, clip: true };
        for (label, curve) in CURVES {
            let (_, path, area) = Tile::Open(curve).paths(all);
            assert_eq!(area.is_some(), curve != SeriesCurve::MonotoneY, "{label}: sideways series have no fill");
            for element in path.elements() {
                if let xgpui_curve::geom::PathEl::MoveTo(p) | xgpui_curve::geom::PathEl::LineTo(p) = element {
                    let inside = VIEWPORT.x0 - 1e-6 <= p.x
                        && p.x <= VIEWPORT.x1 + 1e-6
                        && VIEWPORT.y0 - 1e-6 <= p.y
                        && p.y <= VIEWPORT.y1 + 1e-6;
                    assert!(inside, "{label}: {p:?} lies outside the clip viewport");
                }
            }
        }
        for (label, curve) in CLOSED {
            let (points, path, area) = Tile::Closed(curve).paths(all);
            assert_eq!(points.len(), 8, "{label}");
            assert!(!path.elements().is_empty() && area.is_some(), "{label}");
        }
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn tiles_fill_the_hero_width_in_rows_of_four() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| SeriesLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Series Curves", cx));
        cx.run_until_parked();
        for slot in ["series-title", "series-hero", "series-tiles"] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        let hero = cx.debug_bounds("series-hero").unwrap();
        let tiles = cx.debug_bounds("series-tiles").unwrap();
        assert!(tiles.size.width >= hero.size.width - px(1.), "the tiles span the hero");
    }
}

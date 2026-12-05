//! Contour Frames: tangent arrows and normal ticks sampled along open, closed and disconnected
//! paths with `MeasuredPath::frames_at_distance`, `frames_by_count` and `frames_by_spacing`, under
//! either `ContourPolicy`. Ported from `xgpui-ext-lab`'s curve lab (`frames.rs`).
use std::sync::Arc;

use gpui::{Bounds, Context, IntoElement, Pixels, Render, Window, canvas, div, prelude::*, px, rgb};
use lucide_svg_static::Icon;
use xgpui_curve::{
    CurveError,
    geom::{Affine, BezPath, Rect, Vec2},
    measure::{ContourPolicy, MeasuredPath, PathFrame},
};
use xgpui_luma::controls::slider::Slider;
use xgpui_luma_look_radix::{self as radix, Look};

use super::{
    draw::{control_bounds, fit_rect, handle, line, stroke, stroke_in},
    palette,
};
use crate::lab_controls::{Choice, labels};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, Param, ParametersPanel, TextRole, labeled_control, text};

/// Height of the canvas.
const CANVAS_HEIGHT: f32 = 460.;
/// Space kept clear around the paths, in pixels: room for the arrows and ticks at the edges.
const PADDING: f32 = 32.;
/// Arrow and tick lengths, in pixels.
const TANGENT_LENGTH: f64 = 24.;
const NORMAL_LENGTH: f64 = 13.;
/// Slider ranges, in model units.
const OFFSET_RANGE: (f32, f32) = (0., 900.);
const COUNT_RANGE: (f32, f32) = (1., 20.);
const SPACING_RANGE: (f32, f32) = (20., 300.);
/// Flattening accuracy for measuring the paths.
const ACCURACY: f64 = 1e-5;

const EXAMPLES: [&str; 3] = ["Open", "Closed", "Disconnected"];
const QUERIES: [&str; 3] = ["Distance", "Count", "Spacing"];
const POLICIES: [&str; 2] = ["Continuous", "Per contour"];

const NOTE: &str = "Distances are arc lengths in model units. Continuous measures one distance axis across every contour in order; Per contour restarts the query at each contour. A closed contour's seam is sampled at its start, never twice.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Example {
    Open,
    Closed,
    #[default]
    Disconnected,
}

impl Example {
    const ALL: [Self; 3] = [Self::Open, Self::Closed, Self::Disconnected];

    fn path(self) -> BezPath {
        let mut path = BezPath::new();
        match self {
            Self::Open => {
                path.move_to((110., 270.));
                path.curve_to((225., 85.), (285., 85.), (408., 215.));
                path.line_to((570., 115.));
                path.line_to((690., 275.));
            }
            Self::Closed => {
                path.move_to((200., 175.));
                path.curve_to((200., 45.), (555., 55.), (590., 145.));
                path.curve_to((680., 345.), (270., 365.), (200., 290.));
                path.close_path();
            }
            Self::Disconnected => {
                path.move_to((110., 130.));
                path.quad_to((235., 205.), (370., 100.));
                path.move_to((240., 275.));
                path.curve_to((370., 155.), (415., 345.), (570., 285.));
                path.line_to((690., 220.));
            }
        }
        path
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Query {
    Distance,
    Count,
    Spacing,
}

/// A slider in the Sampling panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Offset,
    Count,
    Spacing,
}

impl Query {
    /// The settings this query reads: its own value, then the start offset it begins from.
    fn fields(self) -> &'static [Field] {
        match self {
            Self::Distance => &[Field::Offset],
            Self::Count => &[Field::Count, Field::Offset],
            Self::Spacing => &[Field::Spacing, Field::Offset],
        }
    }
}

/// What the page samples. Every field is a control.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Settings {
    example: Example,
    query: Query,
    policy: ContourPolicy,
    /// The distance for `Distance`, and the start offset for the others.
    offset: f64,
    count: usize,
    spacing: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            example: Example::default(),
            query: Query::Spacing,
            policy: ContourPolicy::Continuous,
            offset: 0.,
            count: 5,
            spacing: 80.,
        }
    }
}

/// The measured path and the frames sampled on it.
struct Sampled {
    frames: Vec<PathFrame>,
    length: f64,
    contours: usize,
}

impl Settings {
    fn sample(self, path: &BezPath) -> Result<Sampled, CurveError> {
        let measured = MeasuredPath::new(path, ACCURACY)?;
        let frames = match self.query {
            Query::Distance => measured.frames_at_distance(self.offset, self.policy),
            Query::Count => measured.frames_by_count(self.count, self.offset, self.policy),
            Query::Spacing => measured.frames_by_spacing(self.spacing, self.offset, self.policy),
        }?;
        Ok(Sampled { frames, length: measured.length(), contours: measured.contour_count() })
    }

    /// The query as one phrase, for the caption.
    fn describe(self) -> String {
        let from = if self.offset > 0. {
            format!(" from {:.0}", self.offset)
        } else {
            String::new()
        };
        match self.query {
            Query::Distance => format!("at distance {:.0}", self.offset),
            Query::Count => format!("{} evenly{from}", self.count),
            Query::Spacing => format!("every {:.0}{from}", self.spacing),
        }
    }
}

/// Model space to canvas pixels. One frame holds every example, so switching keeps the scale.
fn transform(bounds: Bounds<Pixels>) -> Affine {
    let paths = Example::ALL.map(Example::path);
    let content = control_bounds(&paths).unwrap_or(Rect::new(0., 0., 1., 1.));
    fit_rect(bounds, content, PADDING)
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    example: Choice,
    query: Choice,
    policy: Choice,
    offset: Slider,
    count: Slider,
    spacing: Slider,
}

impl Controls {
    fn new(look: &Look, settings: Settings, cx: &mut Context<ContourFramesLab>) -> Self {
        let mut choice = |id: &str, label: &str, options: &[&str], selected: usize, set: fn(&mut Settings, usize)| {
            Choice::new(
                format!("contour-frames-{id}"),
                label,
                look,
                labels(options),
                selected,
                cx,
                move |lab: &mut ContourFramesLab, index, cx| {
                    set(&mut lab.settings, index);
                    cx.notify();
                },
            )
        };
        let example = choice("example", "Path", &EXAMPLES, settings.example as usize, |s, index| {
            s.example = Example::ALL[index];
        });
        let query = choice("query", "Query", &QUERIES, settings.query as usize, |s, index| {
            s.query = [Query::Distance, Query::Count, Query::Spacing][index];
        });
        let policy = choice(
            "policy",
            "Contours",
            &POLICIES,
            usize::from(settings.policy == ContourPolicy::PerContour),
            |s, index| {
                s.policy = if index == 1 {
                    ContourPolicy::PerContour
                } else {
                    ContourPolicy::Continuous
                }
            },
        );
        let mut slider = |id: &str, range: (f32, f32), step: f32, value: f64, set: fn(&mut Settings, f64)| {
            radix::Slider::new(format!("contour-frames-{id}"))
                .look(look)
                .size(radix::SliderSize::One)
                .range(range.0..range.1)
                .step(step)
                .value(value as f32)
                .on_value_changed(cx, move |lab: &mut ContourFramesLab, _, value, cx| {
                    set(&mut lab.settings, f64::from(value));
                    cx.notify();
                })
                .spawn(cx)
        };
        let offset = slider("offset", OFFSET_RANGE, 10., settings.offset, |s, v| s.offset = v);
        let count = slider("count", COUNT_RANGE, 1., settings.count as f64, |s, v| s.count = v.round() as usize);
        let spacing = slider("spacing", SPACING_RANGE, 10., settings.spacing, |s, v| s.spacing = v);
        Self { example, query, policy, offset, count, spacing }
    }
}

pub(crate) struct ContourFramesLab {
    look: Arc<Look>,
    controls: Controls,
    settings: Settings,
}

impl ContourFramesLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let settings = Settings::default();
        Self { controls: Controls::new(&look, settings, cx), look, settings }
    }

    /// The hero: the path on its plate with the sampled frames.
    fn canvas(&self, path: BezPath, frames: Vec<PathFrame>) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        div()
            .id("contour-frames-canvas")
            .debug_selector(|| "contour-frames-canvas".into())
            .w_full()
            .h(px(CANVAS_HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .bg(rgb(palette::PLATE))
            .child(canvas(|_, _, _| (), move |bounds, _, window, _| paint(bounds, &path, &frames, window)).size_full())
    }

    /// The sliders the current query reads, in order.
    fn sampling_panel(&self) -> ParametersPanel {
        let look = &self.look;
        let settings = self.settings;
        let params = settings.query.fields().iter().map(|field| {
            let (label, value, slider, range) = match field {
                Field::Offset => (
                    if settings.query == Query::Distance {
                        "Distance"
                    } else {
                        "Start offset"
                    },
                    format!("{:.0}", settings.offset),
                    &self.controls.offset,
                    OFFSET_RANGE,
                ),
                Field::Count => ("Count", settings.count.to_string(), &self.controls.count, COUNT_RANGE),
                Field::Spacing => {
                    ("Spacing", format!("{:.0}", settings.spacing), &self.controls.spacing, SPACING_RANGE)
                }
            };
            Param::new(label, text(look, TextRole::Value, value), slider.clone())
                .range(format!("{:.0}–{:.0}", range.0, range.1))
        });
        ParametersPanel::new("Sampling").subtitle("Model units along the path.").params(params)
    }

    fn screen(&self, sampled: Result<&Sampled, &CurveError>, hero: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let settings = self.settings;
        let policy = POLICIES[usize::from(settings.policy == ContourPolicy::PerContour)].to_lowercase();
        let frames = sampled.map_or(&[][..], |s| &s.frames[..]);
        let caption = format!("{} frames, {} · {policy}", frames.len(), settings.describe());
        let distance = |frame: Option<&PathFrame>| frame.map_or("—".into(), |f| format!("{:.1}", f.distance));
        let mut contours_hit: Vec<usize> = frames.iter().map(|f| f.geometry.location.contour).collect();
        contours_hit.dedup();
        let choice = |choice: &Choice| labeled_control(look, choice.clone().into_element());
        LabScreen::new("contour-frames", look.clone())
            .crumb("xgpui-curve", "Contour Frames")
            .title("Contour Frames")
            .lede("Sample tangent and normal frames along a path by distance, count or spacing. Green arrows follow the tangent; gold ticks point along the normal.")
            .hero(Hero::full(hero))
            .caption(caption)
            .notice(sampled.err().map(|error| format!("Could not sample frames: {error}")))
            .control(choice(&self.controls.example))
            .control(choice(&self.controls.query))
            .control(choice(&self.controls.policy))
            .cards([
                LabCard::new("Path").icon(Icon::Spline).subtitle("Measured by arc length").values([
                    ("contours", sampled.map_or("—".into(), |s| s.contours.to_string())),
                    ("length", sampled.map_or("—".into(), |s| format!("{:.1}", s.length))),
                ]),
                LabCard::new("Frames").icon(Icon::Ruler).subtitle("Distance along the whole path").values([
                    ("frames", frames.len().to_string()),
                    ("contours", contours_hit.len().to_string()),
                    ("first", distance(frames.first())),
                    ("last", distance(frames.last())),
                ]),
            ])
            .section_panel(self.sampling_panel())
            .note(NOTE)
    }
}

/// Paint the path, then each frame's normal tick, tangent arrow and point.
fn paint(bounds: Bounds<Pixels>, path: &BezPath, frames: &[PathFrame], window: &mut Window) {
    let transform = transform(bounds);
    stroke_in(window, path, transform, 2., rgb(palette::PATH));
    for frame in frames {
        let geometry = frame.geometry;
        let p = transform * geometry.location.point;
        if let Some(normal) = geometry.normal {
            stroke(window, &line(p, p + normal * NORMAL_LENGTH), 2., rgb(palette::NORMAL_TICK));
        }
        if let Some(tangent) = geometry.location.tangent {
            let tip = p + tangent * TANGENT_LENGTH;
            let back = tip - tangent * 7.;
            let wing = Vec2::new(-tangent.y, tangent.x) * 4.;
            let mut arrow = line(p, tip);
            arrow.move_to(back + wing);
            arrow.line_to(tip);
            arrow.line_to(back - wing);
            stroke(window, &arrow, 2., rgb(palette::TANGENT_ARROW));
        }
        handle(window, p, 3., rgb(palette::FRAME_POINT));
    }
}

impl MiniApp for ContourFramesLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {}
}

impl Render for ContourFramesLab {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let path = self.settings.example.path();
        let sampled = self.settings.sample(&path);
        let frames = sampled.as_ref().map_or_else(|_| Vec::new(), |s| s.frames.clone());
        let hero = self.canvas(path, frames);
        self.screen(sampled.as_ref(), hero)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};
    use xgpui_curve::geom::Point as P;

    #[test]
    fn each_query_and_contour_policy_samples_as_documented() {
        let disconnected = Example::Disconnected.path();
        let mut settings = Settings::default();
        let continuous = settings.sample(&disconnected).unwrap().frames;
        settings.policy = ContourPolicy::PerContour;
        let restarted = settings.sample(&disconnected).unwrap().frames;
        let second_start =
            |frames: &[PathFrame]| frames.iter().find(|f| f.geometry.location.contour == 1).unwrap().contour_distance;
        assert!(second_start(&continuous) > 0., "continuous spacing carries across the break");
        assert_eq!(second_start(&restarted), 0., "per contour restarts at each contour");

        settings.query = Query::Distance;
        settings.offset = 40.;
        let frames = settings.sample(&disconnected).unwrap().frames;
        assert_eq!(frames.len(), 2, "one frame per contour");
        assert!(frames.iter().all(|f| f.contour_distance == 40.));

        settings.query = Query::Count;
        settings.offset = 0.;
        let open = settings.sample(&Example::Open.path()).unwrap().frames;
        let closed = settings.sample(&Example::Closed.path()).unwrap().frames;
        assert_eq!(open.len(), settings.count);
        assert_eq!(closed.len(), settings.count);
        assert_eq!(open.last().unwrap().geometry.location.t, 1., "an open end is included");
        assert_ne!(
            closed.first().unwrap().geometry.location.point,
            closed.last().unwrap().geometry.location.point,
            "a closed seam is sampled once"
        );
    }

    #[test]
    fn every_example_fills_the_canvas_at_one_scale() {
        for (width, height) in [(1200., 460.), (500., 460.)] {
            let bounds = Bounds::new(point(px(0.), px(0.)), size(px(width), px(height)));
            let transform = transform(bounds);
            let paths = Example::ALL.map(Example::path);
            let b = control_bounds(&paths).unwrap();
            let (min, max) = (transform * P::new(b.x0, b.y0), transform * P::new(b.x1, b.y1));
            let (x0, y0, x1, y1) = (min.x, min.y, max.x, max.y);
            let pad = f64::from(PADDING);
            assert!(x0 >= pad - 1e-6 && y0 >= pad - 1e-6, "{width} × {height}");
            assert!(x1 <= f64::from(width) - pad + 1e-6 && y1 <= f64::from(height) - pad + 1e-6, "{width} × {height}");
            let fill = ((x1 - x0) / (f64::from(width) - 2. * pad)).max((y1 - y0) / (f64::from(height) - 2. * pad));
            assert!((fill - 1.).abs() < 1e-6, "{width} × {height}: the paths touch two sides of the padded canvas");
        }
    }

    #[test]
    fn each_query_shows_the_sliders_it_reads() {
        for (query, fields) in [
            (Query::Distance, &[Field::Offset][..]),
            (Query::Count, &[Field::Count, Field::Offset][..]),
            (Query::Spacing, &[Field::Spacing, Field::Offset][..]),
        ] {
            assert_eq!(query.fields(), fields, "{query:?}");
        }
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn the_page_renders_for_every_query() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| ContourFramesLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Contour Frames", cx));
        for query in [Query::Distance, Query::Count, Query::Spacing] {
            lab.update(cx, |lab, cx| {
                lab.settings.query = query;
                cx.notify();
            });
            cx.run_until_parked();
            for slot in ["contour-frames-title", "contour-frames-hero", "contour-frames-cards", "contour-frames-canvas"]
            {
                assert!(cx.debug_bounds(slot).is_some(), "{query:?}: {slot}");
            }
        }
    }
}

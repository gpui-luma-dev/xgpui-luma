//! Stroke Picking: one connector painted from its `StrokeFootprint`, the outline that pointer hit
//! tests use too, so the painted and the pickable area can be compared under caps, joins, dashes,
//! variable width and a nonuniform scale. Ported from `xgpui-ext-lab`'s curve lab
//! (`stroke_pick.rs`).
use std::sync::Arc;

use gpui::{Bounds, Context, IntoElement, MouseMoveEvent, Pixels, Point, Render, Window, canvas, div, prelude::*, px, rgb};
use lucide_svg_static::Icon;
use xgpui_curve::{
    CurveError,
    geom::{Affine, BezPath, Point as P, Rect, rounded_rect_path},
    gpui_paint,
    stroke::{Cap, Join, StrokeFootprint, StrokeProfile, StrokeSpace, StrokeStyle},
};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::prelude::HasPresenter as _;
use xgpui_luma_look_radix::{self as radix, Look};

use super::{
    camera::kp,
    draw::{Area, area, fit_rect, handle, stroke, stroke_in, union},
    palette,
};
use crate::lab_controls::{Choice, labels};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, labeled_control};

/// Space kept clear between the content and the canvas edge, in pixels.
const PADDING: f32 = 16.;
/// Height of the canvas.
const CANVAS_HEIGHT: f32 = 460.;
/// The vertical scale "Nonuniform scale" applies.
const SQUASH: f64 = 0.72;
/// Constant stroke width, in the width space's units.
const WIDTH: f64 = 28.;
/// The variable-width profile: `(fraction along the path, width)`.
const PROFILE: [(f64, f64); 3] = [(0., 8.), (0.6, 36.), (1., 18.)];
/// Dash and gap lengths, in model units.
const DASHES: [f64; 2] = [95., 40.];
const MITER_LIMIT: f64 = 4.;
/// Flattening tolerance for the footprint outline.
const TOLERANCE: f64 = 0.1;
const WIDTH_SPACES: [&str; 2] = ["Model units", "Logical pixels"];

const NOTE: &str = "Selection slop is zero, so a hit means the pointer is inside the painted area. In logical pixels the stroke keeps its width when the nonuniform scale squashes the path; in model units it squashes with it.";

/// What the page draws. Every option is a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Options {
    /// Width in logical pixels rather than model units.
    screen_width: bool,
    stretch: bool,
    dashed: bool,
    variable_width: bool,
    guides: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { screen_width: false, stretch: true, dashed: true, variable_width: false, guides: true }
    }
}

/// The connector: a cubic, then two lines, so it has caps at both ends and two joins.
fn connector() -> BezPath {
    let mut path = BezPath::new();
    path.move_to((95., 290.));
    path.curve_to((240., 295.), (210., 84.), (375., 115.));
    path.line_to((480., 270.));
    path.line_to((635., 145.));
    path
}

/// The shared outline that is both painted and hit-tested.
fn footprint(path: &BezPath, transform: Affine, options: Options) -> Result<StrokeFootprint, CurveError> {
    let mut style = StrokeStyle::new(WIDTH);
    style.start_cap = Cap::Square;
    style.end_cap = Cap::Round;
    style.join = Join::Miter(MITER_LIMIT);
    if options.dashed {
        style.dash_pattern = DASHES.to_vec();
    }
    let space = if options.screen_width {
        StrokeSpace::LogicalPixels
    } else {
        StrokeSpace::Model
    };
    if options.variable_width {
        let mut profile = StrokeProfile::new(PROFILE.to_vec())?;
        profile.start_cap = style.start_cap;
        profile.end_cap = style.end_cap;
        profile.join = style.join;
        StrokeFootprint::from_dashed_profile(path, &profile, &style.dash_pattern, 0., transform, space, TOLERANCE)
    } else {
        StrokeFootprint::new(path, &style, transform, space, TOLERANCE)
    }
}

/// The connector placed in a canvas.
struct Scene {
    transform: Affine,
    path: BezPath,
    footprint: StrokeFootprint,
}

impl Scene {
    fn new(bounds: Bounds<Pixels>, options: Options) -> Result<Self, CurveError> {
        // Fit the squashed connector's own extent, so it fills the canvas. The frame depends only
        // on the squash: it is the union of the undashed constant and variable-width footprints in
        // model units, so toggling dashes, width or width space never rescales the connector.
        let squash = Affine::scale_non_uniform(1., if options.stretch { SQUASH } else { 1. });
        let path = connector();
        let mut content: Option<Rect> = None;
        for variable_width in [false, true] {
            let frame = Options { screen_width: false, dashed: false, variable_width, ..options };
            if let Some(b) = footprint(&path, squash, frame)?.bounds() {
                content = Some(content.map_or(b, |c| union(c, b)));
            }
        }
        let content = content.unwrap_or(Rect::new(0., 0., 1., 1.));
        let transform = fit_rect(bounds, content, PADDING) * squash;
        let footprint = footprint(&path, transform, options)?;
        Ok(Self { transform, path, footprint })
    }

    /// Where `pointer` falls: outside the canvas, or a hit or miss at a model-space point.
    fn pick(&self, bounds: Bounds<Pixels>, pointer: Option<Point<Pixels>>) -> Pick {
        let Some(pointer) = pointer.filter(|p| bounds.contains(p)).map(kp) else {
            return Pick::Outside;
        };
        let model = self.transform.inverse() * pointer;
        if self.footprint.contains(pointer, 0.) {
            Pick::Hit(pointer, model)
        } else {
            Pick::Miss(pointer, model)
        }
    }
}

/// The pointer's hit test result. Hits and misses carry the window and the model point.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    Outside,
    Hit(P, P),
    Miss(P, P),
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    width_space: Choice,
    stretch: Switch,
    dashed: Switch,
    variable_width: Switch,
    guides: Switch,
}

impl Controls {
    fn new(look: &Look, options: Options, cx: &mut Context<StrokePickLab>) -> Self {
        let width_space = Choice::new(
            "stroke-pick-width-space",
            "Width",
            look,
            labels(&WIDTH_SPACES),
            usize::from(options.screen_width),
            cx,
            |lab: &mut StrokePickLab, index, cx| {
                lab.options.screen_width = index == 1;
                cx.notify();
            },
        );
        let mut switch = |id: &str, label: &str, on: bool, set: fn(&mut Options, bool)| {
            radix::Switch::new(format!("stroke-pick-{id}"))
                .look(look)
                .label(label)
                .checked(on)
                .on_value_changed(cx, move |lab: &mut StrokePickLab, on, cx| {
                    set(&mut lab.options, on);
                    cx.notify();
                })
                .spawn(cx)
        };
        Self {
            width_space,
            stretch: switch("stretch", "Nonuniform scale", options.stretch, |o, on| o.stretch = on),
            dashed: switch("dashed", "Dashes", options.dashed, |o, on| o.dashed = on),
            variable_width: switch("variable-width", "Variable width", options.variable_width, |o, on| {
                o.variable_width = on
            }),
            guides: switch("guides", "Bounds and centerline", options.guides, |o, on| o.guides = on),
        }
    }
}

pub(crate) struct StrokePickLab {
    look: Arc<Look>,
    controls: Controls,
    options: Options,
    /// The last pointer position over the canvas, in window pixels.
    pointer: Option<Point<Pixels>>,
    /// The canvas's bounds, recorded while painting.
    area: Area,
}

impl StrokePickLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let options = Options::default();
        Self { controls: Controls::new(&look, options, cx), look, options, pointer: None, area: area() }
    }

    /// The hero: the connector on its plate, tracking the pointer.
    fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let (options, pointer, record) = (self.options, self.pointer, self.area.clone());
        div()
            .id("stroke-pick-canvas")
            .debug_selector(|| "stroke-pick-canvas".into())
            .w_full()
            .h(px(CANVAS_HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .bg(rgb(palette::PLATE))
            .on_hover(cx.listener(|lab, hovered: &bool, _, cx| {
                if !hovered {
                    lab.pointer = None;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|lab, event: &MouseMoveEvent, _, cx| {
                lab.pointer = Some(event.position);
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, _, _| record.set(bounds),
                    move |bounds, _, window, _| paint(bounds, options, pointer, window),
                )
                .size_full(),
            )
    }

    fn screen(&self, scene: Result<&Scene, &CurveError>, pick: Pick, hero: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let options = self.options;
        let bounds = scene.ok().and_then(|scene| scene.footprint.bounds());
        let caption = match pick {
            Pick::Outside => "Move the pointer over the connector".to_owned(),
            Pick::Hit(..) => "Hit: the pointer is inside the footprint".to_owned(),
            Pick::Miss(..) => "Miss: the pointer is outside the footprint".to_owned(),
        };
        let caption = match bounds {
            Some(b) => format!("{caption} · footprint {:.0} × {:.0} px", b.width(), b.height()),
            None => caption,
        };
        let (state, model) = match pick {
            Pick::Outside => ("outside", None),
            Pick::Hit(_, model) => ("hit", Some(model)),
            Pick::Miss(_, model) => ("miss", Some(model)),
        };
        let coordinate = |value: Option<f64>| value.map_or("—".into(), |v| format!("{v:.1}"));
        let width = if options.variable_width {
            format!("{:.0}–{:.0}", PROFILE[0].1, PROFILE[1].1)
        } else {
            format!("{WIDTH:.0}")
        };
        LabScreen::new("stroke-pick", look.clone())
            .crumb("xgpui-curve", "Stroke Picking")
            .title("Stroke Picking")
            .lede("Move the pointer over the connector, its caps or a dash gap to compare the painted and the pickable area. Both come from one StrokeFootprint, so they cannot disagree.")
            .hero(Hero::full(hero))
            .caption(caption)
            .notice(scene.err().map(|error| format!("Could not build the stroke footprint: {error}")))
            .control(labeled_control(look, self.controls.width_space.clone().into_element()))
            .control(self.controls.stretch.clone())
            .control(self.controls.dashed.clone())
            .control(self.controls.variable_width.clone())
            .control(self.controls.guides.clone())
            .cards([
                LabCard::new("Pointer").icon(Icon::MousePointer).subtitle("Hit test with zero slop").values([
                    ("state", state.to_owned()),
                    ("x", coordinate(model.map(|p| p.x))),
                    ("y", coordinate(model.map(|p| p.y))),
                ]),
                LabCard::new("Footprint").icon(Icon::Scan).subtitle("Painted and picked from one outline").values([
                    ("width in", WIDTH_SPACES[usize::from(options.screen_width)].to_lowercase()),
                    ("bounds", bounds.map_or("—".into(), |b| format!("{:.0} × {:.0} px", b.width(), b.height()))),
                ]),
                LabCard::new("Stroke").icon(Icon::PenTool).subtitle("Caps, join and dashes").values([
                    ("width", width),
                    (
                        "dashes",
                        if options.dashed { format!("{:.0} / {:.0}", DASHES[0], DASHES[1]) } else { "none".into() },
                    ),
                    ("caps", "square · round".into()),
                    ("join", format!("miter {MITER_LIMIT:.0}")),
                ]),
            ])
            .note(NOTE)
    }
}

/// Paint the footprint, its guides and the pointer dot into `bounds`.
fn paint(bounds: Bounds<Pixels>, options: Options, pointer: Option<Point<Pixels>>, window: &mut Window) {
    let scene = match Scene::new(bounds, options) {
        Ok(scene) => scene,
        Err(error) => {
            log::error!("Could not build stroke footprint: {error}");
            return;
        }
    };
    let pick = scene.pick(bounds, pointer);
    let hit = matches!(pick, Pick::Hit(..));
    match gpui_paint::stroke_footprint_path(&scene.footprint) {
        Ok(Some(path)) => window.paint_path(path, rgb(if hit { palette::HIT } else { palette::FOOTPRINT })),
        Ok(None) => {}
        Err(error) => {
            log::error!("Could not tessellate stroke footprint: {error}");
            return;
        }
    }
    if options.guides {
        if let Some(b) = scene.footprint.bounds() {
            stroke(window, &rounded_rect_path(b, 0., TOLERANCE), 1., rgb(palette::BOUNDS));
        }
        stroke_in(window, &scene.path, scene.transform, 1., rgb(palette::CENTERLINE));
    }
    if let Pick::Hit(at, _) | Pick::Miss(at, _) = pick {
        handle(window, at, 4., rgb(if hit { palette::HIT } else { palette::MISS }));
    }
}

impl MiniApp for StrokePickLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        self.pointer = None;
    }
}

impl Render for StrokePickLab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = self.area.get();
        let scene = Scene::new(bounds, self.options);
        let pick = scene.as_ref().map_or(Pick::Outside, |scene| scene.pick(bounds, self.pointer));
        let hero = self.canvas(cx);
        self.screen(scene.as_ref(), pick, hero)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn options(screen_width: bool, dashed: bool, variable_width: bool) -> Options {
        Options { screen_width, stretch: true, dashed, variable_width, guides: true }
    }

    #[test]
    fn dashed_footprint_keeps_its_gaps_in_both_width_spaces() {
        let line = super::super::draw::line(P::new(0., 0.), P::new(400., 0.));
        let transform = Affine::scale_non_uniform(1., 0.5);
        for screen_width in [false, true] {
            let footprint = footprint(&line, transform, options(screen_width, true, false)).unwrap();
            let painted = gpui_paint::stroke_footprint_path(&footprint).unwrap().unwrap();
            assert!(!painted.vertices.is_empty());
            let bounds = footprint.bounds().unwrap();
            assert_eq!(f32::from(painted.bounds.origin.x), bounds.x0 as f32);
            assert_eq!(f32::from(painted.bounds.origin.y), bounds.y0 as f32);
            let contains = |x, y| footprint.contains(P::new(x, y), 0.);
            assert!(contains(40., 0.), "inside the first dash");
            assert!(!contains(115., 0.), "in the first gap");
            // 10 px off the centerline: inside a 28 px logical stroke, outside one squashed to 14 px.
            assert_eq!(contains(40., 10.), screen_width);
        }
    }

    #[test]
    fn every_option_combination_builds_a_paintable_footprint() {
        let transform = Affine::scale_non_uniform(1., SQUASH);
        for bits in 0..8u8 {
            let options = options(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let footprint = footprint(&connector(), transform, options).unwrap();
            let painted = gpui_paint::stroke_footprint_path(&footprint).unwrap().unwrap();
            assert!(!painted.vertices.is_empty(), "{options:?}");
            assert!(footprint.contains(transform * P::new(95., 290.), 0.), "start of {options:?}");
        }
    }

    #[test]
    fn the_connector_fills_wide_and_tall_canvases() {
        for (width, height) in [(1200., 460.), (500., 460.)] {
            let bounds = Bounds::new(point(px(0.), px(0.)), size(px(width), px(height)));
            for bits in 0..16u8 {
                let options =
                    Options { stretch: bits & 8 != 0, ..options(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0) };
                let b = Scene::new(bounds, options).unwrap().footprint.bounds().unwrap();
                let fill = (b.width() / f64::from(width)).max(b.height() / f64::from(height));
                assert!(fill > 0.75, "{width} × {height}, {options:?}: fills {fill:.2}");
                assert!(b.x0 >= 0. && b.y0 >= 0. && b.x1 <= f64::from(width) && b.y1 <= f64::from(height), "{b:?}");
            }
        }
    }

    #[test]
    fn only_the_scale_option_moves_the_connector() {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(1000.), px(460.)));
        for stretch in [false, true] {
            let base = Scene::new(bounds, Options { stretch, ..Options::default() }).unwrap().transform;
            for bits in 0..8u8 {
                let options = Options { stretch, ..options(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0) };
                assert_eq!(Scene::new(bounds, options).unwrap().transform, base, "{options:?}");
            }
        }
    }

    #[test]
    fn picks_report_hits_misses_and_the_model_point() {
        let bounds = Bounds::new(point(px(20.), px(40.)), size(px(740.), px(420.)));
        let scene = Scene::new(bounds, Options::default()).unwrap();
        let window = |model: P| {
            let p = scene.transform * model;
            Some(point(px(p.x as f32), px(p.y as f32)))
        };
        let Pick::Hit(_, model) = scene.pick(bounds, window(P::new(95., 290.))) else {
            panic!("the connector's start is a hit");
        };
        assert!((model.x - 95.).abs() < 1e-3 && (model.y - 290.).abs() < 1e-3);
        assert!(matches!(scene.pick(bounds, window(P::new(620., 300.))), Pick::Miss(..)));
        assert_eq!(scene.pick(bounds, Some(point(px(0.), px(0.)))), Pick::Outside);
        assert_eq!(scene.pick(bounds, None), Pick::Outside);
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn hovering_the_connector_hits_and_leaving_the_page_clears_the_pointer() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| StrokePickLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Stroke Picking", cx));
        cx.run_until_parked();
        for slot in [
            "stroke-pick-title",
            "stroke-pick-hero",
            "stroke-pick-controls",
            "stroke-pick-cards",
            "stroke-pick-canvas",
        ] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        let pick = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let lab = lab.read(cx);
                let bounds = lab.area.get();
                Scene::new(bounds, lab.options).unwrap().pick(bounds, lab.pointer)
            })
        };
        let start = cx.update(|_, cx| {
            let lab = lab.read(cx);
            let p = Scene::new(lab.area.get(), lab.options).unwrap().transform * P::new(95., 290.);
            point(px(p.x as f32), px(p.y as f32))
        });
        cx.simulate_mouse_move(start, None, gpui::Modifiers::default());
        assert!(matches!(pick(cx), Pick::Hit(..)), "the connector's start is pickable");
        lab.update(cx, |lab, cx| lab.leave(cx));
        assert_eq!(pick(cx), Pick::Outside);
    }
}

//! Shapes & Strokes: squircle corner smoothing against circular corners, padded arc sectors with
//! analytic hit testing, and freehand drawing fitted with Schneider's algorithm and outlined as a
//! tapered stroke. Ported from `xgpui-ext-lab`'s curve lab (`shapes.rs`).
use crate::language::LabLabel as _;
use std::{f64::consts::TAU, sync::Arc};

use gpui::{
    Bounds, Context, Entity, IntoElement, MouseMoveEvent, Pixels, Point, Render, Window, canvas, div, hsla, prelude::*,
    px, rgb,
};
use lucide_svg_static::Icon;
use xgpui_curve::{
    fit::{FitOptions, fit_cubic_path},
    geom::{Affine, BezPath, Point as P, Rect, rounded_rect_path},
    shape::{ArcShape, Squircle},
    stroke::{Cap, StrokeProfile},
    svg_path,
};
use xgpui_luma::controls::button::Button;
use xgpui_luma_look_radix::{self as radix, Look};

use xgpui_luma::interaction::surface::{Surface, SurfaceExt, SurfacePolicy};
use super::{
    camera::{Camera, kp},
    draw::{Area, area, dot, fill_in, fit_rect, stroke, stroke_in},
    palette,
};
use crate::lab_controls::{Choice, labels};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, TextRole, labeled_control, text};

/// Height of the squircle and sector tiles, and of the drawing canvas.
const TILE_HEIGHT: f32 = 280.;
const DRAW_HEIGHT: f32 = 420.;
/// The drawing canvas's design space, in model units, fitted into the canvas.
const DRAW: Rect = Rect::new(0., 0., 640., 360.);
/// Space kept clear inside the tiles and the drawing canvas, in pixels.
const PADDING: f32 = 20.;
/// Corner smoothing and radius choices. Radii are in pixels: the squircle is sized to its tile.
const SMOOTHING: [f64; 4] = [0., 0.3, 0.6, 1.];
const RADII: [f64; 4] = [24., 48., 80., 140.];
const STROKES: [&str; 2] = ["Tapered", "Constant"];
/// Each sector's share of the circle and its color.
const SECTORS: [(f64, u32); 4] = [(0.32, 0xff6b6b), (0.18, 0xffd166), (0.28, 0x4dd2a8), (0.22, 0x5aa9ff)];
/// Sector radii as fractions of the tile's half-size, and the hovered sector's outer radius.
const SECTOR_INNER: f64 = 0.5;
const SECTOR_OUTER: f64 = 0.92;
const SECTOR_LIFT: f64 = 1.;
const SECTOR_PAD: f64 = 0.04;
/// Fitting tolerance for the freehand stroke, in model units.
const FIT_TOLERANCE: f64 = 2.;
/// SVG path data shown, in characters.
const SVG_PREVIEW: usize = 200;

const NOTE: &str = "Drag on the drawing canvas to draw; releasing fits the points with Schneider's algorithm and outlines the result as a stroke. Pan with two fingers, middle drag or Space-drag. Pinch or use the wheel to zoom. Hovering a sector hit-tests it analytically, without its path.";

/// The scribble shown before anything is drawn.
fn scribble() -> Vec<P> {
    (0..120)
        .map(|i| {
            let t = f64::from(i) / 119.;
            P::new(60. + 520. * t, 180. + 110. * (t * TAU * 1.3).sin() * (1. - 0.5 * t))
        })
        .collect()
}

fn fit_points(points: &[P]) -> Option<BezPath> {
    fit_cubic_path(points, FitOptions { tolerance: FIT_TOLERANCE, ..Default::default() }).ok()
}

/// The arc sectors around the center of a tile at `bounds`, in window pixels.
fn sectors(bounds: Bounds<Pixels>) -> Vec<ArcShape> {
    let center = kp(bounds.center());
    let half = f64::from(f32::from(bounds.size.width.min(bounds.size.height))) / 2. - f64::from(PADDING);
    let mut start = 0.;
    SECTORS
        .iter()
        .map(|&(share, _)| {
            let end = start + share * TAU;
            let sector = ArcShape {
                pad_angle: SECTOR_PAD,
                ..ArcShape::new(center, half * SECTOR_INNER, half * SECTOR_OUTER, start, end)
            };
            start = end;
            sector
        })
        .collect()
}

/// The freehand drawing: its input points and the fitted path.
struct Drawing {
    points: Vec<P>,
    fitted: Option<BezPath>,
    active: bool,
    view: Camera,
}

impl Default for Drawing {
    fn default() -> Self {
        let points = scribble();
        Self { fitted: fit_points(&points), points, active: false, view: Camera::default() }
    }
}

impl Drawing {
    fn transform(view: Camera, bounds: Bounds<Pixels>) -> Affine {
        view.around(bounds) * fit_rect(bounds, DRAW, PADDING)
    }

    fn model(&self, bounds: Bounds<Pixels>, at: Point<Pixels>) -> P {
        Self::transform(self.view, bounds).inverse() * kp(at)
    }

    fn start(&mut self, at: P) {
        self.points = vec![at];
        self.fitted = None;
        self.active = true;
    }

    fn extend(&mut self, at: P) {
        if self.active {
            self.points.push(at);
        }
    }

    fn finish(&mut self) {
        if std::mem::take(&mut self.active) {
            self.fitted = fit_points(&self.points);
        }
    }

    fn clear(&mut self) {
        self.points.clear();
        self.fitted = None;
        self.active = false;
    }
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    smoothing: Choice,
    radius: Choice,
    stroke: Choice,
    clear: Entity<Button>,
    reset_view: Entity<Button>,
    reset: Entity<Button>,
}

impl Controls {
    fn new(look: &Look, lab: &Settings, cx: &mut Context<ShapesLab>) -> Self {
        let mut choice =
            |id: &str, label: &str, options: Vec<String>, selected: usize, set: fn(&mut Settings, usize)| {
                Choice::new(
                    format!("shapes-{id}"),
                    label,
                    look,
                    options,
                    selected,
                    cx,
                    move |lab: &mut ShapesLab, index, cx| {
                        set(&mut lab.settings, index);
                        cx.notify();
                    },
                )
            };
        let smoothing = choice(
            "smoothing",
            "Corner smoothing",
            SMOOTHING.iter().map(|s| format!("{s:.1}")).collect(),
            lab.smoothing,
            |s, index| s.smoothing = index,
        );
        let radius =
            choice("radius", "Radius", RADII.iter().map(|r| format!("{r:.0} px")).collect(), lab.radius, |s, index| {
                s.radius = index
            });
        let stroke =
            choice("stroke", "Stroke", labels(&STROKES), usize::from(!lab.taper), |s, index| s.taper = index == 0);
        let mut button = |id: &str, label: &str, action: fn(&mut ShapesLab)| {
            radix::Button::new(format!("shapes-{id}"))
                .look(look)
                .outline()
                .lab_label(label)
                .on_activate(cx, move |lab: &mut ShapesLab, cx| {
                    action(lab);
                    cx.notify();
                })
                .spawn(cx)
        };
        Self {
            smoothing,
            radius,
            stroke,
            clear: button("clear", "Clear drawing", |lab| lab.drawing.clear()),
            reset_view: button("reset-view", "Reset view", |lab| lab.drawing.view.reset()),
            reset: button("reset", "Reset to defaults", ShapesLab::reset),
        }
    }
}

/// The choices. Indices into `SMOOTHING` and `RADII`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Settings {
    smoothing: usize,
    radius: usize,
    taper: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { smoothing: 2, radius: 1, taper: true }
    }
}

impl Settings {
    fn profile(self) -> Option<StrokeProfile> {
        if self.taper {
            StrokeProfile::tapered(18., 0.25, 0.3)
        } else {
            StrokeProfile::constant(10.)
        }
        .ok()
        .map(|profile| profile.caps(Cap::Round))
    }
}

pub(crate) struct ShapesLab {
    look: Arc<Look>,
    controls: Controls,
    settings: Settings,
    drawing: Drawing,
    hovered: Option<usize>,
    sector_area: Area,
    draw_area: Area,
    surface: Surface<Self>,
}

impl ShapesLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let settings = Settings::default();
        Self {
            controls: Controls::new(&look, &settings, cx),
            look,
            settings,
            drawing: Drawing::default(),
            hovered: None,
            sector_area: area(),
            draw_area: area(),
            surface: SurfacePolicy::drawing()
                .on_navigate_in(|lab: &mut Self, request, input| lab.drawing.view.navigate(input.bounds, request))
                .on_stroke_start(|lab, at| lab.drawing.start(lab.drawing.model(lab.draw_area.get(), at)))
                .on_drag(|lab, at| lab.drawing.extend(lab.drawing.model(lab.draw_area.get(), at)))
                .on_release(|lab, _| lab.drawing.finish())
                .on_cancel(|lab| lab.drawing.finish())
                .bind(cx),
        }
    }

    /// Every choice, the drawing and the view back to how the page opens.
    fn reset(&mut self) {
        self.settings = Settings::default();
        self.drawing = Drawing::default();
        self.hovered = None;
    }

    /// Keep the choices in step with Reset to defaults.
    fn sync_controls(&self, cx: &mut Context<Self>) {
        let settings = self.settings;
        let controls = &self.controls;
        controls
            .smoothing
            .sync(SMOOTHING.iter().map(|s| format!("{s:.1}")).collect(), settings.smoothing, cx);
        controls.radius.sync(RADII.iter().map(|r| format!("{r:.0} px")).collect(), settings.radius, cx);
        controls.stroke.sync(labels(&STROKES), usize::from(!settings.taper), cx);
    }

    fn plate(&self) -> gpui::Div {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        div().overflow_hidden().border_1().border_color(chrome.border).bg(rgb(palette::PLATE))
    }

    fn labeled(&self, label: impl Into<gpui::SharedString>, tile: impl IntoElement) -> gpui::Div {
        div().flex().flex_col().gap_1().child(text(&self.look, TextRole::Label, label)).child(tile)
    }

    /// The squircle, sized to its tile, over circular corners of the same radius.
    fn squircle(&self) -> impl IntoElement {
        let (smoothing, radius) = (SMOOTHING[self.settings.smoothing], RADII[self.settings.radius]);
        self.labeled(
            "Squircle (fill) and circular corners (outline)",
            self.plate().w_full().h(px(TILE_HEIGHT)).child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let pad = f64::from(PADDING);
                        let rect = Rect::new(
                            f64::from(f32::from(bounds.left())) + pad,
                            f64::from(f32::from(bounds.top())) + pad,
                            f64::from(f32::from(bounds.right())) - pad,
                            f64::from(f32::from(bounds.bottom())) - pad,
                        );
                        let radius = radius.min(rect.width().min(rect.height()) / 2.);
                        if let Ok(squircle) = Squircle::new(rect, radius, smoothing) {
                            fill_in(window, &squircle.to_path(0.05), Affine::IDENTITY, rgb(palette::SQUIRCLE));
                        }
                        stroke(window, &rounded_rect_path(rect, radius, 0.05), 1.5, rgb(palette::VIEWPORT));
                    },
                )
                .size_full(),
            ),
        )
    }

    /// The sectors, lifting the hovered one.
    fn sectors(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (hovered, record) = (self.hovered, self.sector_area.clone());
        let label = match hovered {
            Some(i) => format!("Arc sectors · sector {} ({:.0}%)", i + 1, SECTORS[i].0 * 100.),
            None => "Arc sectors · hover to hit-test".to_owned(),
        };
        self.labeled(
            label,
            self.plate()
                .id("shapes-sectors")
                .w(px(TILE_HEIGHT))
                .h(px(TILE_HEIGHT))
                .on_hover(cx.listener(|lab, hovered: &bool, _, cx| {
                    if !hovered {
                        lab.hovered = None;
                        cx.notify();
                    }
                }))
                .on_mouse_move(cx.listener(|lab, event: &MouseMoveEvent, _, cx| {
                    let bounds = lab.sector_area.get();
                    let hovered = bounds
                        .contains(&event.position)
                        .then(|| sectors(bounds).iter().position(|s| s.contains(kp(event.position))))
                        .flatten();
                    if hovered != lab.hovered {
                        lab.hovered = hovered;
                        cx.notify();
                    }
                }))
                .child(
                    canvas(
                        move |bounds, _, _| record.set(bounds),
                        move |bounds, _, window, _| {
                            for (i, sector) in sectors(bounds).into_iter().enumerate() {
                                let sector = if hovered == Some(i) {
                                    ArcShape {
                                        outer_radius: sector.outer_radius / SECTOR_OUTER * SECTOR_LIFT,
                                        ..sector
                                    }
                                } else {
                                    sector
                                };
                                fill_in(window, &sector.to_path(0.05), Affine::IDENTITY, rgb(SECTORS[i].1));
                            }
                        },
                    )
                    .size_full(),
                ),
        )
    }

    /// The freehand canvas: draw with the left button, navigate otherwise.
    fn drawing_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let record = self.draw_area.clone();
        let points = self.drawing.points.clone();
        let fitted = self.drawing.fitted.clone();
        let outline = fitted.as_ref().zip(self.settings.profile()).and_then(|(f, p)| p.outline(f, 0.25).ok());
        let view = self.drawing.view;
        let surface = gpui::div()
            .id("shapes-drawing")
            .relative()
            .surface(&self.surface, |lab| lab, cx)
            .debug_selector(|| "shapes-drawing".into())
            .w_full()
            .h(px(DRAW_HEIGHT))
            .overflow_hidden()
            .bg(rgb(palette::PLATE))
            .child(
                canvas(
                    move |bounds, _, _| record.set(bounds),
                    move |bounds, _, window, _| {
                        let transform = Drawing::transform(view, bounds);
                        if let Some(outline) = &outline {
                            fill_in(window, outline, transform, rgb(palette::FREEHAND));
                        }
                        if let Some(fitted) = &fitted {
                            stroke_in(window, fitted, transform, 1., rgb(palette::SERIES));
                        }
                        for p in &points {
                            dot(window, transform * *p, 1.5, hsla(0.08, 0.95, 0.6, 0.8));
                        }
                    },
                )
                .size_full(),
            );
        let segments = self.drawing.fitted.as_ref().map_or(0, |f| f.segments().count());
        self.labeled(
            format!("Draw here · {} input points → {segments} cubic segments", self.drawing.points.len()),
            div()
                .border_1()
                .border_color({
                    use crate::theme::ColorVizLookExt as _;
                    self.look.chrome().border
                })
                .child(surface),
        )
    }

    fn screen(&self, hero: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let svg = self.drawing.fitted.as_ref().map(svg_path::to_svg).unwrap_or_default();
        let preview: String = svg.chars().take(SVG_PREVIEW).collect();
        let more = if svg.chars().count() > SVG_PREVIEW { "…" } else { "" };
        let segments = self.drawing.fitted.as_ref().map_or(0, |f| f.segments().count());
        let choice = |choice: &Choice| labeled_control(look, choice.clone().into_element());
        LabScreen::new("shapes", look.clone())
            .crumb("xgpui-curve", "Shapes & Strokes")
            .title("Shapes & Strokes")
            .lede("Squircles against circular corners, padded arc sectors that hit-test analytically, and freehand drawing fitted to Béziers and outlined as a tapered stroke.")
            .hero(Hero::full(hero))
            .caption(format!(
                "Smoothing {:.1} · radius {:.0} px · {} stroke",
                SMOOTHING[self.settings.smoothing],
                RADII[self.settings.radius],
                if self.settings.taper { "tapered" } else { "constant" }
            ))
            .control(choice(&self.controls.smoothing))
            .control(choice(&self.controls.radius))
            .control(choice(&self.controls.stroke))
            .action(self.controls.clear.clone())
            .action(self.controls.reset_view.clone())
            .action(self.controls.reset.clone())
            .cards([
                LabCard::new("Freehand fit").icon(Icon::PenTool).subtitle("Schneider's algorithm").values([
                    ("input points", self.drawing.points.len().to_string()),
                    ("segments", segments.to_string()),
                    ("tolerance", format!("{FIT_TOLERANCE}")),
                ]),
                LabCard::new("SVG path data").icon(Icon::Code).subtitle("svg_path::to_svg of the fit").values([
                    ("characters", svg.chars().count().to_string()),
                ]),
            ])
            .section(text(look, TextRole::Fine, if preview.is_empty() { "No path".into() } else { format!("{preview}{more}") }))
            .note(NOTE)
    }
}

impl MiniApp for ShapesLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        Surface::cancel_on(self, |lab| &lab.surface);
        self.hovered = None;
    }
}

impl Render for ShapesLab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_controls(cx);
        let hero = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().gap_4().child(div().flex_1().min_w_0().child(self.squircle())).child(self.sectors(cx)))
            .child(self.drawing_canvas(cx));
        self.screen(hero)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn drawing_fits_on_release_and_clear_empties_it() {
        let mut drawing = Drawing::default();
        assert!(drawing.fitted.is_some(), "the starting scribble is fitted");
        drawing.start(P::new(100., 200.));
        assert!(drawing.fitted.is_none());
        for i in 1..=40 {
            let t = f64::from(i) / 40.;
            drawing.extend(P::new(100. + 400. * t, 200. + 80. * (t * TAU).sin()));
        }
        drawing.finish();
        assert_eq!(drawing.points.len(), 41);
        let fitted = drawing.fitted.as_ref().expect("a stroke is fitted on release");
        assert!(fitted.segments().count() >= 1);
        drawing.extend(P::new(0., 0.));
        assert_eq!(drawing.points.len(), 41, "moves after release add nothing");
        drawing.clear();
        assert!(drawing.points.is_empty() && drawing.fitted.is_none());
    }

    #[test]
    fn sectors_hit_test_by_share_and_fill_their_tile() {
        let bounds = Bounds::new(point(px(10.), px(20.)), size(px(280.), px(280.)));
        let sectors = sectors(bounds);
        let shares: f64 = SECTORS.iter().map(|s| s.0).sum();
        assert!((shares - 1.).abs() < 1e-12);
        for (i, sector) in sectors.iter().enumerate() {
            assert!(sector.contains(sector.centroid()), "sector {i} contains its centroid");
            for (j, other) in sectors.iter().enumerate() {
                assert_eq!(other.contains(sector.centroid()), i == j, "sector {j} at sector {i}'s centroid");
            }
        }
        assert!(!sectors.iter().any(|s| s.contains(kp(bounds.center()))), "the hole is empty");
        let half = 140. - f64::from(PADDING);
        assert!((sectors[0].outer_radius - half * SECTOR_OUTER).abs() < 1e-9);
    }

    #[test]
    fn both_stroke_profiles_outline_the_fit() {
        let fitted = Drawing::default().fitted.unwrap();
        for taper in [true, false] {
            let profile = Settings { taper, ..Settings::default() }.profile().unwrap();
            assert!(!profile.outline(&fitted, 0.25).unwrap().elements().is_empty(), "taper {taper}");
        }
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn drawing_on_the_canvas_replaces_the_scribble() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| ShapesLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Shapes & Strokes", cx));
        cx.run_until_parked();
        for slot in ["shapes-title", "shapes-hero", "shapes-cards", "shapes-drawing"] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        let canvas = cx.debug_bounds("shapes-drawing").unwrap();
        let start = canvas.center();
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
        for i in 1..=20 {
            let at = start + point(px(i as f32 * 8.), px(((i as f32) * 0.5).sin() * 30.));
            cx.simulate_mouse_move(at, gpui::MouseButton::Left, gpui::Modifiers::default());
        }
        cx.simulate_mouse_up(start + point(px(160.), px(0.)), gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.update(|_, cx| {
            let drawing = &lab.read(cx).drawing;
            assert!(!drawing.active);
            assert_eq!(drawing.points.len(), 21, "the press and every drag point");
            assert!(drawing.fitted.is_some());
        });
        lab.update(cx, |lab, cx| {
            lab.settings = Settings { smoothing: 0, radius: 3, taper: false };
            lab.drawing.view.pan_by(30., 20.);
            cx.notify();
        });
        let reset = cx.update(|_, cx| lab.read(cx).controls.reset.clone());
        reset.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let lab = lab.read(cx);
            assert_eq!(lab.settings, Settings::default());
            assert_eq!(lab.drawing.points, scribble(), "the starting scribble is back");
            assert!(lab.drawing.view.zoom() == 1. && lab.drawing.view.around(canvas) == Affine::IDENTITY);
            let shown = |choice: &Choice| choice.selector.read(cx).selected_id().map(|id| id.to_string());
            assert_eq!(shown(&lab.controls.smoothing), Some(Settings::default().smoothing.to_string()));
            assert_eq!(shown(&lab.controls.radius), Some(Settings::default().radius.to_string()));
            assert_eq!(shown(&lab.controls.stroke), Some("0".to_owned()));
        });
    }
}

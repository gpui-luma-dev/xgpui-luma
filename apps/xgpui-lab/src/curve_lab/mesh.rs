//! Mesh Lattice: a 3 × 4 Hermite mesh gradient (`xgpui_shader::MeshGradient`) under its exact
//! curved wireframe from `xgpui_curve::mesh::MeshLattice`, with node dragging and cursor-exact wire
//! dragging. Ported from `xgpui-ext-lab`'s curve lab (`mesh.rs`).
pub(super) mod workshop;
use crate::language::LabLabel as _;
use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    Bounds, Context, Corners, CustomGeometry, Entity, IntoElement, Pixels, Point, Render, Window, canvas, hsla, point,
    prelude::*, px, rgb,
};
use lucide_svg_static::Icon;
use xgpui_curve::{
    geom::{Affine, BezPath, Point as P, Rect, Vec2},
    gpui_paint,
    mesh::{Axis, MeshControl, MeshLattice, Tangent},
};
use xgpui_luma::controls::{button::Button, switch::Switch};
use xgpui_luma_look_radix::{self as radix, Look};
use xgpui_shader::{ControlPoint, MeshGradient, MeshGrid};

use xgpui_luma::interaction::surface::{EditorSurface, SurfaceExt, SurfacePolicy};
use super::{
    camera::{Camera, kp},
    draw::{Area, area, dot, handle, line, stroke, unit},
    palette,
};
use crate::lab_controls::{Choice, labels};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, labeled_control};

const ROWS: usize = 3;
const COLS: usize = 4;
type Colors = [[f32; 3]; ROWS * COLS];
const COLORS: Colors = [
    [0.96, 0.32, 0.30],
    [1.0, 0.62, 0.20],
    [0.98, 0.85, 0.30],
    [0.55, 0.85, 0.40],
    [0.85, 0.25, 0.55],
    [0.95, 0.95, 0.95],
    [0.30, 0.75, 0.85],
    [0.25, 0.55, 0.95],
    [0.40, 0.20, 0.70],
    [0.20, 0.35, 0.85],
    [0.10, 0.65, 0.60],
    [0.15, 0.25, 0.45],
];
/// Triangles per patch side in the GPU mesh.
const SUBDIVISIONS: u32 = 32;
/// How close a press must be to pick a node, and a wire, in pixels.
const NODE_HIT: f64 = 14.;
const WIRE_HIT: f64 = 10.;
/// How far outside the canvas nodes may be dragged, in lattice units.
const NODE_SLACK: f64 = 0.1;
/// Largest mesh coordinate `MeshGrid` accepts, with a little headroom.
const MESH_LIMIT: f64 = 15.5;
const WIRES: [&str; 2] = ["Curved (exact edges)", "Straight"];

const NOTE: &str = "Drag a node, or drag a wire to bend both of its tangents so the wire follows the pointer. The curved wires are the exact patch edges the GPU mesh gradient renders; straight wires are what an editor without them shows. Pan by dragging empty space, using Space-drag, dragging with the middle button or scrolling with two fingers. Pinch or use the wheel to zoom.";

/// The starting lattice: a gently warped 3 × 4 grid.
fn initial() -> MeshLattice {
    let points = (0..ROWS)
        .flat_map(|r| (0..COLS).map(move |c| (r, c)))
        .map(|(r, c)| {
            let (u, v) = (0.08 + 0.84 * c as f64 / (COLS - 1) as f64, 0.08 + 0.84 * r as f64 / (ROWS - 1) as f64);
            P::new(u + 0.05 * (v * 6.).sin(), v + 0.06 * (u * 5.).cos())
        })
        .collect();
    MeshLattice::new(ROWS, COLS, points).expect("a 3 × 4 grid of finite points is a valid lattice")
}

/// The gradient's control points for `controls`, in the lattice's row-major order.
fn grid_for(controls: &[MeshControl], colors: Colors) -> Option<MeshGrid> {
    let points = controls
        .iter()
        .zip(colors)
        .map(|(c, color)| ControlPoint { position: c.position, u_tangent: c.u_tangent, v_tangent: c.v_tangent, color })
        .collect();
    MeshGrid::new(COLS as u32, ROWS as u32, points).ok()
}

/// The window rectangle to paint a zoomed gradient into, and `grid` remapped onto it.
///
/// Painting the whole zoomed rectangle overflows GPUI's custom-texture limits (16384 device pixels
/// per side, 256 MiB) once zoomed in. Paint only the visible crop instead and move the mesh
/// coordinates so the picture is unchanged. Deep zoom pushes off-screen nodes past `MeshGrid`'s ±16
/// range, so the crop grows around its center just enough to keep them inside. `None` when
/// nothing is visible.
fn crop(grid: &MeshGrid, zoomed: Rect, visible: Rect) -> Option<(Rect, Option<MeshGrid>)> {
    let inside = zoomed.intersect(visible);
    if inside.width() < 1. || inside.height() < 1. {
        return None;
    }
    if inside == zoomed {
        return Some((zoomed, None));
    }
    let (center, half) = (inside.center(), Vec2::new(inside.width(), inside.height()) / 2.);
    let size = Vec2::new(zoomed.width(), zoomed.height());
    let window = |p: [f32; 2]| zoomed.origin() + Vec2::new(f64::from(p[0]) * size.x, f64::from(p[1]) * size.y);
    // Grow factor per axis: positions satisfy |x - center| / (2 h k) + 0.5 <= LIMIT, tangents
    // satisfy |t| * size / (2 h k) <= LIMIT.
    let mut grow = Vec2::new(1., 1.);
    for p in grid.points() {
        let d = window(p.position) - center;
        for (k, d, h, s, t) in [
            (&mut grow.x, d.x, half.x, size.x, [p.u_tangent[0], p.v_tangent[0]]),
            (&mut grow.y, d.y, half.y, size.y, [p.u_tangent[1], p.v_tangent[1]]),
        ] {
            *k = k.max(d.abs() / (2. * h * (MESH_LIMIT - 0.5)));
            for t in t {
                *k = k.max(f64::from(t).abs() * s / (2. * h * MESH_LIMIT));
            }
        }
    }
    let half = Vec2::new(half.x * grow.x, half.y * grow.y);
    let rect = Rect::from_points(center - half, center + half);
    let points = grid
        .points()
        .iter()
        .map(|p| {
            let q = window(p.position);
            let scale = |t: [f32; 2]| {
                [(f64::from(t[0]) * size.x / rect.width()) as f32, (f64::from(t[1]) * size.y / rect.height()) as f32]
            };
            ControlPoint {
                position: [((q.x - rect.x0) / rect.width()) as f32, ((q.y - rect.y0) / rect.height()) as f32],
                u_tangent: scale(p.u_tangent),
                v_tangent: scale(p.v_tangent),
                color: p.color,
            }
        })
        .collect();
    let grid = MeshGrid::new(grid.width(), grid.height(), points).ok()?;
    Some((rect, Some(grid)))
}

/// A cached gradient and the input it was built from.
type Cached<K> = Rc<RefCell<Option<(K, Arc<MeshGradient>)>>>;

/// The last gradient, whole and cropped, so repaints of the same lattice and view reuse textures.
#[derive(Clone, Default)]
struct Gradients {
    full: Cached<Vec<MeshControl>>,
    cropped: Cached<MeshGrid>,
}

impl Gradients {
    fn full(&self, lattice: &MeshLattice) -> Option<Arc<MeshGradient>> {
        let controls = lattice.controls();
        let mut full = self.full.borrow_mut();
        if let Some((old, paint)) = &*full
            && *old == controls
        {
            return Some(paint.clone());
        }
        let paint = Arc::new(MeshGradient::new(grid_for(&controls, COLORS)?, SUBDIVISIONS).ok()?);
        *full = Some((controls, paint.clone()));
        Some(paint)
    }

    fn cropped(&self, full: &Arc<MeshGradient>, zoomed: Rect, visible: Rect) -> Option<(Rect, Arc<MeshGradient>)> {
        let (rect, grid) = crop(full.grid(), zoomed, visible)?;
        let Some(grid) = grid else {
            return Some((rect, full.clone()));
        };
        let mut cache = self.cropped.borrow_mut();
        if let Some((old, paint)) = &*cache
            && *old == grid
        {
            return Some((rect, paint.clone()));
        }
        let paint = Arc::new(full.with_grid(grid.clone()).ok()?);
        *cache = Some((grid, paint.clone()));
        Some((rect, paint))
    }
}

/// What a left drag is moving.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Node(usize, usize),
    /// A point at `t` on the wire leaving node (row, col) along `axis`, last at `last`.
    Wire {
        row: usize,
        col: usize,
        axis: Axis,
        t: f64,
        last: P,
    },
}

/// The lattice being edited and how it is viewed. Free of any window, so it can be tested.
struct Editor {
    lattice: MeshLattice,
    drag: Option<Drag>,
    view: Camera,
}

impl Default for Editor {
    fn default() -> Self {
        Self { lattice: initial(), drag: None, view: Camera::default() }
    }
}

impl Editor {
    /// Lattice space (0..1 of the canvas) to window pixels, through the camera.
    fn transform(view: Camera, bounds: Bounds<Pixels>) -> Affine {
        view.around(bounds) * unit(bounds)
    }

    /// Press at `at`: the nearest node within reach, else a wire. A miss leaves the drag to pan.
    fn pick(&self, bounds: Bounds<Pixels>, at: Point<Pixels>) -> Option<Drag> {
        let t = Self::transform(self.view, bounds);
        let m = t.inverse() * kp(at);
        let node = (0..ROWS)
            .flat_map(|r| (0..COLS).map(move |c| (r, c)))
            .map(|(r, c)| ((t * self.lattice.point(r, c) - kp(at)).hypot(), r, c))
            .filter(|(d, ..)| *d < NODE_HIT)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        // Wire reach in lattice units: the canvas's shorter side, zoomed.
        let scale = f64::from(f32::from(bounds.size.width.min(bounds.size.height))).max(1.) * self.view.zoom();
        match node {
            Some((_, r, c)) => Some(Drag::Node(r, c)),
            None => self.lattice.hit_edge(m, WIRE_HIT / scale).map(|hit| Drag::Wire {
                row: hit.row,
                col: hit.col,
                axis: hit.axis,
                t: hit.t,
                last: m,
            }),
        }
    }

    fn drag_to(&mut self, bounds: Bounds<Pixels>, at: Point<Pixels>) {
        let m = Self::transform(self.view, bounds).inverse() * kp(at);
        match self.drag {
            Some(Drag::Node(r, c)) => {
                let range = -NODE_SLACK..=1. + NODE_SLACK;
                let _ = self.lattice.set_point(
                    r,
                    c,
                    P::new(m.x.clamp(*range.start(), *range.end()), m.y.clamp(*range.start(), *range.end())),
                );
            }
            Some(Drag::Wire { row, col, axis, t, last }) => {
                let _ = self.lattice.drag_edge(row, col, axis, t, m - last);
                self.drag = Some(Drag::Wire { row, col, axis, t, last: m });
            }
            None => {}
        }
    }

    /// Nodes with at least one tangent set by dragging a wire.
    fn explicit_nodes(&self) -> usize {
        (0..ROWS)
            .flat_map(|r| (0..COLS).map(move |c| (r, c)))
            .filter(|&(r, c)| {
                [Axis::U, Axis::V].iter().any(|&a| matches!(self.lattice.tangent(r, c, a), Tangent::Explicit(_)))
            })
            .count()
    }

    fn reset_mesh(&mut self) {
        self.lattice = initial();
        self.drag = None;
    }
}

/// The wireframe: the exact curved patch edges, or straight lines between nodes.
fn wires(lattice: &MeshLattice, curved: bool) -> BezPath {
    if curved {
        return lattice.wireframe();
    }
    let mut path = BezPath::new();
    for r in 0..ROWS {
        for c in 0..COLS {
            if c + 1 < COLS {
                path.extend(line(lattice.point(r, c), lattice.point(r, c + 1)));
            }
            if r + 1 < ROWS {
                path.extend(line(lattice.point(r, c), lattice.point(r + 1, c)));
            }
        }
    }
    path
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    wires: Choice,
    tangents: Switch,
    reset_tangents: Entity<Button>,
    reset_mesh: Entity<Button>,
    reset_view: Entity<Button>,
}

impl Controls {
    fn new(look: &Look, cx: &mut Context<MeshLab>) -> Self {
        let wires = Choice::new("mesh-wires", "Wires", look, labels(&WIRES), 0, cx, |lab: &mut MeshLab, index, cx| {
            lab.curved = index == 0;
            cx.notify();
        });
        let tangents = radix::Switch::new("mesh-tangents")
            .look(look)
            .lab_label("Show tangents")
            .checked(false)
            .on_value_changed(cx, |lab: &mut MeshLab, on, cx| {
                lab.tangents = on;
                cx.notify();
            })
            .spawn(cx);
        let mut button = |id: &str, label: &str, action: fn(&mut MeshLab)| {
            radix::Button::new(format!("mesh-{id}"))
                .look(look)
                .outline()
                .lab_label(label)
                .on_activate(cx, move |lab: &mut MeshLab, cx| {
                    action(lab);
                    cx.notify();
                })
                .spawn(cx)
        };
        Self {
            wires,
            tangents,
            reset_tangents: button("reset-tangents", "Reset tangents", |lab| lab.editor.lattice.reset_tangents()),
            reset_mesh: button("reset-mesh", "Reset mesh", |lab| lab.editor.reset_mesh()),
            reset_view: button("reset-view", "Reset view", |lab| lab.editor.view.reset()),
        }
    }
}

pub(crate) struct MeshLab {
    look: Arc<Look>,
    controls: Controls,
    editor: Editor,
    curved: bool,
    tangents: bool,
    gradients: Gradients,
    area: Area,
    surface: EditorSurface<Self, Drag>,
}

impl MeshLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        Self {
            controls: Controls::new(&look, cx),
            look,
            editor: Editor::default(),
            curved: true,
            tangents: false,
            gradients: Gradients::default(),
            area: area(),
            surface: SurfacePolicy::editor()
                .on_navigate_in(|lab: &mut Self, request, input| lab.editor.view.navigate(input.bounds, request))
                .hit_test(|lab, at| lab.editor.pick(lab.area.get(), at))
                .on_move_start(|lab, target, _, _| lab.editor.drag = Some(target))
                .on_drag(|lab, at, _| lab.editor.drag_to(lab.area.get(), at))
                .on_release(|lab, at, _| {
                    lab.editor.drag_to(lab.area.get(), at);
                    lab.editor.drag = None;
                })
                .on_cancel(|lab| lab.editor.drag = None)
                .bind(cx),
        }
    }

    fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let record = self.area.clone();
        let gradient = self.gradients.full(&self.editor.lattice);
        let gradients = self.gradients.clone();
        let lattice = self.editor.lattice.clone();
        let (curved, tangents, view) = (self.curved, self.tangents, self.editor.view);
        gpui::div()
            .id("mesh-canvas")
            .relative()
            .surface(&self.surface, |lab| lab, cx)
            .debug_selector(|| "mesh-canvas".into())
            .size_full()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .bg(rgb(palette::PLATE))
            .child(
                canvas(
                    move |bounds, _, _| record.set(bounds),
                    move |bounds, _, window, _| {
                        let camera = view.around(bounds);
                        if let Some(full) = &gradient {
                            // The gradient fills its rectangle, so zoom the rectangle itself, but only
                            // paint the part that is on screen.
                            let corner = |p: P| point(px(p.x as f32), px(p.y as f32));
                            let zoomed =
                                Rect::from_points(camera * kp(bounds.origin), camera * kp(bounds.bottom_right()));
                            let visible = Rect::from_points(kp(bounds.origin), kp(bounds.bottom_right()));
                            if let Some((rect, content)) = gradients.cropped(full, zoomed, visible) {
                                window.paint_custom(
                                    CustomGeometry::RoundedRect {
                                        bounds: Bounds::from_corners(
                                            corner(rect.origin()),
                                            corner(P::new(rect.x1, rect.y1)),
                                        ),
                                        corner_radii: Corners::default(),
                                    },
                                    content,
                                );
                            }
                        }
                        paint_wires(Editor::transform(view, bounds), &lattice, curved, tangents, None, window);
                    },
                )
                .size_full(),
            )
    }

    fn screen(&self, hero: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let explicit = self.editor.explicit_nodes();
        LabScreen::new("mesh", look.clone())
            .crumb("xgpui-curve", "Mesh Lattice")
            .title("Mesh Lattice")
            .lede("A Hermite mesh gradient drawn on the GPU under the exact curved edges of its patches. Drag the nodes, or drag a wire to bend it through the pointer.")
            .hero(Hero::viewport(hero, None))
            .caption(format!(
                "{explicit} of {} nodes have explicit tangents · {:.0}% zoom",
                ROWS * COLS,
                self.editor.view.zoom() * 100.
            ))
            .control(labeled_control(look, self.controls.wires.clone().into_element()))
            .control(self.controls.tangents.clone())
            .action(self.controls.reset_tangents.clone())
            .action(self.controls.reset_mesh.clone())
            .action(self.controls.reset_view.clone())
            .cards([
                LabCard::new("Lattice").icon(Icon::Grid3x3).subtitle("MeshLattice").values([
                    ("nodes", format!("{ROWS} × {COLS}")),
                    ("patches", ((ROWS - 1) * (COLS - 1)).to_string()),
                    ("explicit tangents", explicit.to_string()),
                ]),
                LabCard::new("Gradient").icon(Icon::Blend).subtitle("xgpui-shader MeshGradient").values([
                    ("subdivisions", SUBDIVISIONS.to_string()),
                    ("wires", if self.curved { "curved" } else { "straight" }.to_owned()),
                ]),
            ])
            .note(NOTE)
    }
}

/// The wireframe, the tangent arms when shown, the nodes and the wire midpoints.
fn paint_wires(
    t: Affine,
    lattice: &MeshLattice,
    curved: bool,
    tangents: bool,
    nodes: Option<(&Colors, usize)>,
    window: &mut Window,
) {
    gpui_paint::paint_contrasting_path(
        window,
        &wires(lattice, curved),
        t,
        (if nodes.is_some() { 2. } else { 4. }, hsla(0., 0., 0., 0.6)),
        (if nodes.is_some() { 1. } else { 1.5 }, hsla(0., 0., 1., 0.92)),
    );
    for r in 0..ROWS {
        for c in 0..COLS {
            let p = lattice.point(r, c);
            if tangents {
                for (axis, color) in [(Axis::U, palette::TANGENT_U), (Axis::V, palette::TANGENT_V)] {
                    let arm: Vec2 = lattice.resolved_tangent(r, c, axis) / 3.;
                    let path = line(t * (p - arm), t * (p + arm));
                    stroke(window, &path, 4.5, hsla(0., 0., 0., 0.6));
                    stroke(window, &path, 2.5, rgb(color));
                    handle(window, t * (p + arm), 3., rgb(color));
                }
            }
            if let Some((colors, selected)) = nodes {
                let i = r * COLS + c;
                let [r, g, b] = colors[i];
                let radius = if selected == i { 10. } else { 6. };
                handle(window, t * p, radius, gpui::white());
                dot(window, t * p, radius - 2., gpui::Rgba { r, g, b, a: 1. });
            } else {
                handle(window, t * p, 5., rgb(palette::SAMPLE));
            }
        }
    }
    // Mark the midpoint of each wire to invite dragging.
    if curved && nodes.is_none() {
        for r in 0..ROWS {
            for c in 0..COLS {
                for axis in [Axis::U, Axis::V] {
                    if (axis == Axis::U && c + 1 < COLS) || (axis == Axis::V && r + 1 < ROWS) {
                        dot(window, t * lattice.edge(r, c, axis).eval(0.5), 2.5, hsla(0., 0., 1., 0.7));
                    }
                }
            }
        }
    }
}

impl MiniApp for MeshLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        EditorSurface::cancel_on(self, |lab| &lab.surface);
    }
}

impl Render for MeshLab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hero = self.canvas(cx);
        self.screen(hero)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(20.), px(40.)), size(px(1000.), px(560.)))
    }

    fn at(editor: &Editor, p: P) -> Point<Pixels> {
        let p = Editor::transform(editor.view, bounds()) * p;
        point(px(p.x as f32), px(p.y as f32))
    }

    #[test]
    fn deep_zoom_paints_a_bounded_crop_with_the_same_picture() {
        let grid = grid_for(&initial().controls(), COLORS).unwrap();
        let visible = Rect::new(40., 30., 1240., 830.);
        assert!(matches!(crop(&grid, visible, visible), Some((r, None)) if r == visible), "unzoomed paints as is");
        assert!(crop(&grid, Rect::new(2000., 2000., 2100., 2100.), visible).is_none(), "off screen paints nothing");
        for zoom in [2., 8., 32.] {
            for anchor in [(0., 0.), (0.5, 0.5), (1., 1.), (0.9, 0.1)] {
                let size = Vec2::new(visible.width() * zoom, visible.height() * zoom);
                let fixed = P::new(visible.x0 + anchor.0 * visible.width(), visible.y0 + anchor.1 * visible.height());
                let origin = fixed - Vec2::new(anchor.0 * size.x, anchor.1 * size.y);
                let zoomed = Rect::from_origin_size(origin, (size.x, size.y));
                let (rect, cropped) = crop(&grid, zoomed, visible).unwrap();
                let cropped = cropped.expect("zoomed in past the canvas");
                // Covers the screen, and stays far below the 16384 px texture limit on a 2x display.
                assert!(rect.contains(visible.origin()) && rect.contains(P::new(visible.x1 - 1e-6, visible.y1 - 1e-6)));
                assert!(rect.width() * 2. < 8192. && rect.height() * 2. < 8192., "{zoom} {anchor:?} {rect:?}");
                // Every node lands on the same window point.
                let at = |r: Rect, p: [f32; 2]| {
                    P::new(r.x0 + f64::from(p[0]) * r.width(), r.y0 + f64::from(p[1]) * r.height())
                };
                for (a, b) in grid.points().iter().zip(cropped.points()) {
                    assert!((at(zoomed, a.position) - at(rect, b.position)).hypot() < 0.05);
                }
            }
        }
    }

    #[test]
    fn dragging_a_node_moves_it_and_stays_near_the_canvas() {
        let mut editor = Editor::default();
        let node = editor.lattice.point(1, 2);
        editor.drag = editor.pick(bounds(), at(&editor, node));
        assert!(editor.drag.is_some());
        assert_eq!(editor.drag, Some(Drag::Node(1, 2)));
        editor.drag_to(bounds(), at(&editor, P::new(0.6, 0.4)));
        assert!((editor.lattice.point(1, 2) - P::new(0.6, 0.4)).hypot() < 1e-4);
        editor.drag_to(bounds(), at(&editor, P::new(5., -5.)));
        assert_eq!(editor.lattice.point(1, 2), P::new(1. + NODE_SLACK, -NODE_SLACK));
    }

    #[test]
    fn dragging_a_wire_bends_it_through_the_pointer_and_reset_straightens_it() {
        let mut editor = Editor::default();
        assert_eq!(editor.explicit_nodes(), 0);
        let mid = editor.lattice.edge(1, 1, Axis::U).eval(0.5);
        editor.drag = editor.pick(bounds(), at(&editor, mid));
        assert!(editor.drag.is_some());
        let Some(Drag::Wire { row: 1, col: 1, axis: Axis::U, t, .. }) = editor.drag else {
            panic!("the press picks the wire: {:?}", editor.drag);
        };
        // A small move: while neither tangent reaches the fold clamp, the solve is exact.
        let to = mid + Vec2::new(0., 0.01);
        editor.drag_to(bounds(), at(&editor, to));
        let reached = editor.lattice.edge(1, 1, Axis::U).eval(t);
        assert!((reached - to).hypot() < 1e-4, "the wire follows the pointer: {reached:?} for {to:?}");
        assert_eq!(editor.explicit_nodes(), 2, "both ends of the wire get explicit tangents");
        // A long pull clamps both tangents, so the wire stops short of the pointer but moves toward it.
        let far = mid + Vec2::new(0., 0.3);
        editor.drag_to(bounds(), at(&editor, far));
        let reached = editor.lattice.edge(1, 1, Axis::U).eval(t);
        assert!((reached - far).hypot() < (to - far).hypot(), "the wire keeps moving toward the pointer");
        editor.lattice.reset_tangents();
        assert_eq!(editor.explicit_nodes(), 0);
    }

    #[test]
    fn pressing_empty_space_picks_nothing() {
        let editor = Editor::default();
        assert!(editor.pick(bounds(), at(&editor, P::new(0.97, 0.5))).is_none());
        assert_eq!(editor.drag, None);
    }

    #[test]
    fn straight_and_curved_wires_cover_every_edge() {
        let lattice = initial();
        let edges = ROWS * (COLS - 1) + COLS * (ROWS - 1);
        let straight = wires(&lattice, false);
        let moves = straight.elements().iter().filter(|e| matches!(e, xgpui_curve::geom::PathEl::MoveTo(_))).count();
        assert_eq!(moves, edges);
        assert!(!wires(&lattice, true).elements().is_empty());
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn the_page_renders_and_the_canvas_fills_the_hero() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| MeshLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Mesh Lattice", cx));
        cx.run_until_parked();
        for slot in ["mesh-title", "mesh-hero", "mesh-cards", "mesh-canvas"] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        super::super::tests::check_curve_viewport(cx, "mesh-hero", "mesh-canvas");
    }
}

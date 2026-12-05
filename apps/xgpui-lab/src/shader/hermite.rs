//! The Mesh Brush Editor's model: an xgpui-shader Hermite mesh brush edited through its points, tangent
//! handles and curved patch edges (an xgpui-curve lattice). Every edit is limited to shapes the brush
//! can draw, using the same distortion bound the brush certifies, so the brush never goes blank.
use super::mesh::{Control, MeshTangent};
use xgpui_curve::geom::{BezPath, Point as KPoint, Vec2};
use xgpui_curve::mesh::{Axis, MeshLattice, Tangent};
use xgpui_shader::{Brush, BrushMeshPoint};

/// The brush certifies `‖I − J‖∞ ≤ 0.5` over each patch's Bézier hull
/// (`xgpui-shader` `brush/hermite.rs`); shapes beyond it are rejected.
pub(super) const DISTORTION_LIMIT: f64 = 0.5;
/// The lattice's own tangent clamp is left far out: the distortion limit is what bounds edits.
const NO_CLAMP: f64 = 1e6;
/// Bisection steps when an edit overshoots the limit.
const LIMIT_STEPS: usize = 14;
pub(super) const PRESETS: [&str; 4] = ["Wave", "Pinch", "Swirl", "Lens"];

/// What a press grabbed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Grab {
    /// A corner point, moved by the pointer's travel since `from`.
    Point { index: usize, from: KPoint, start: [f32; 2] },
    /// The selected point's U (axis 0) or V (axis 1) tangent handle, on the `sign` side.
    Handle { axis: usize, sign: f32 },
    /// A curved patch edge from node (row, col) along `axis`, grabbed at `t`.
    Wire { row: usize, col: usize, axis: Axis, t: f64, last: KPoint },
}

/// The mesh's points and the angle/length form of their tangents (kept separately so a zero
/// length keeps its angle).
#[derive(Clone, Debug, PartialEq)]
struct Shape {
    points: Vec<BrushMeshPoint>,
    tangents: Vec<[MeshTangent; 2]>,
}

impl Shape {
    fn new(points: Vec<BrushMeshPoint>) -> Self {
        let tangents = points
            .iter()
            .map(|p| [MeshTangent::from_vector(p.u_tangent), MeshTangent::from_vector(p.v_tangent)])
            .collect();
        Self { points, tangents }
    }

    /// Set point `i`'s tangent on `axis` from a vector, keeping the angle form in step.
    fn set_tangent(&mut self, i: usize, axis: usize, v: [f32; 2]) {
        if axis == 0 {
            self.points[i].u_tangent = v;
        } else {
            self.points[i].v_tangent = v;
        }
        self.tangents[i][axis] = MeshTangent::from_vector(v);
    }
}

pub(super) struct HermiteEditor {
    shape: Shape,
    pub side: u32,
    pub selected: usize,
    pub preset: u8,
    pub edited: bool,
    pub dirty: bool,
    /// The last edit stopped at the distortion limit.
    pub at_limit: bool,
    pub brush: Result<Brush, String>,
    pub grab: Option<Grab>,
}

impl HermiteEditor {
    pub fn new(preset: u8) -> Self {
        Self::with_side(preset, 2)
    }
    fn with_side(preset: u8, side: u32) -> Self {
        let shape = Shape::new(preset_points(preset, side));
        let brush = build(side, &shape.points);
        Self { shape, side, selected: 0, preset, edited: false, dirty: false, at_limit: false, brush, grab: None }
    }
    pub fn points(&self) -> &[BrushMeshPoint] {
        &self.shape.points
    }
    pub fn set_side(&mut self, side: u32) {
        let selected = self.selected.min((side * side - 1) as usize);
        *self = Self::with_side(self.preset, side);
        self.selected = selected;
    }
    pub fn load_preset(&mut self, preset: u8) {
        let selected = self.selected;
        *self = Self::with_side(preset, self.side);
        self.selected = selected;
    }
    pub fn reset_selected(&mut self) {
        let i = self.selected;
        let point = preset_points(self.preset, self.side)[i];
        self.edit(|shape, f| {
            let p = &mut shape.points[i];
            p.position = lerp2(p.position, point.position, f);
            p.color = point.color;
            let (u, v) = (lerp2(p.u_tangent, point.u_tangent, f), lerp2(p.v_tangent, point.v_tangent, f));
            shape.set_tangent(i, 0, u);
            shape.set_tangent(i, 1, v);
        });
    }

    /// The selected point's value for a numeric control.
    pub fn value(&self, control: Control) -> f32 {
        let p = self.shape.points[self.selected];
        let t = self.shape.tangents[self.selected];
        match control {
            Control::HermiteX => p.position[0],
            Control::HermiteY => p.position[1],
            Control::Red => p.color[0],
            Control::Green => p.color[1],
            Control::Blue => p.color[2],
            Control::HermiteUAngle => t[0].angle,
            Control::HermiteULength => t[0].length,
            Control::HermiteVAngle => t[1].angle,
            Control::HermiteVLength => t[1].length,
        }
    }
    /// Set the selected point's value, stopping at the distortion limit.
    pub fn set(&mut self, control: Control, value: f32) {
        let (min, max, _) = control.range();
        let (to, from) = (value.clamp(min, max), self.value(control));
        if to == from {
            return;
        }
        let i = self.selected;
        self.edit(move |shape, f| {
            let value = from + (to - from) * f;
            let p = &mut shape.points[i];
            match control {
                Control::HermiteX => p.position[0] = value,
                Control::HermiteY => p.position[1] = value,
                Control::Red => p.color[0] = value,
                Control::Green => p.color[1] = value,
                Control::Blue => p.color[2] = value,
                _ => {
                    let axis = usize::from(matches!(control, Control::HermiteVAngle | Control::HermiteVLength));
                    let t = &mut shape.tangents[i][axis];
                    if matches!(control, Control::HermiteUAngle | Control::HermiteVAngle) {
                        t.angle = value;
                    } else {
                        t.length = value;
                    }
                    let v = t.vector();
                    if axis == 0 {
                        p.u_tangent = v;
                    } else {
                        p.v_tangent = v;
                    }
                }
            }
        });
    }

    /// Apply `edit` at full strength, or at the largest fraction of it that stays within the
    /// distortion limit. `edit` receives the shape before the edit and a fraction in 0..=1.
    fn edit(&mut self, edit: impl Fn(&mut Shape, f32)) {
        let base = self.shape.clone();
        let before = distortion(&base.points, self.side);
        let accept = |shape: &Shape| {
            in_range(&shape.points) && {
                let d = distortion(&shape.points, self.side);
                d <= DISTORTION_LIMIT || d <= before
            }
        };
        let at = |f: f32| {
            let mut shape = base.clone();
            edit(&mut shape, f);
            shape
        };
        let full = at(1.);
        let (shape, limited) = if accept(&full) {
            (full, false)
        } else {
            let (mut lo, mut hi) = (0_f32, 1_f32);
            for _ in 0..LIMIT_STEPS {
                let mid = (lo + hi) / 2.;
                if accept(&at(mid)) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            (at(lo), true)
        };
        self.at_limit = limited;
        if shape != base {
            self.shape = shape;
            self.edited = true;
            self.dirty = true;
        }
    }

    /// The shape's distortion against the brush's limit, 0 for an undistorted grid.
    pub fn distortion(&self) -> f64 {
        distortion(&self.shape.points, self.side)
    }

    /// The points as an xgpui-curve lattice with their explicit tangents. Its edges are the exact
    /// patch boundaries the brush renders.
    fn lattice(&self) -> MeshLattice {
        let side = self.side as usize;
        let to = |v: [f32; 2]| Vec2::new(f64::from(v[0]), f64::from(v[1]));
        let positions = self.shape.points.iter().map(|p| kpoint(p.position)).collect();
        let mut lattice = MeshLattice::new(side, side, positions).expect("finite editor mesh");
        lattice.set_tangent_limit(NO_CLAMP).expect("positive limit");
        for (i, p) in self.shape.points.iter().enumerate() {
            let (row, col) = (i / side, i % side);
            for (axis, t) in [(Axis::U, p.u_tangent), (Axis::V, p.v_tangent)] {
                lattice.set_tangent(row, col, axis, Tangent::Explicit(to(t))).expect("finite tangent");
            }
        }
        lattice
    }
    /// Every patch edge, in normalized 0..1 coordinates.
    pub fn wireframe(&self) -> BezPath {
        self.lattice().wireframe()
    }
    /// The selected point's tangent handles: `(axis, sign, end)`. Each end is the Bézier control
    /// point next to the selected point, `position ± tangent / 3`, on the sides that have a patch.
    pub fn handles(&self) -> Vec<(usize, f32, KPoint)> {
        let side = self.side as usize;
        let (row, col) = (self.selected / side, self.selected % side);
        let p = self.shape.points[self.selected];
        let mut handles = Vec::new();
        for (axis, tangent, index) in [(0, p.u_tangent, col), (1, p.v_tangent, row)] {
            for sign in [1_f32, -1.] {
                let inside = if sign > 0. { index + 1 < side } else { index > 0 };
                if inside {
                    handles.push((
                        axis,
                        sign,
                        kpoint([p.position[0] + sign * tangent[0] / 3., p.position[1] + sign * tangent[1] / 3.]),
                    ));
                }
            }
        }
        handles
    }

    /// Grab what's under `at` (normalized), nearest first by kind: the selected point's handles,
    /// then points (selecting it), then edges. `size` is the surface in pixels; `reach` is how close
    /// a press must be, in pixels. Returns whether something was grabbed.
    pub fn press(&mut self, at: KPoint, size: (f64, f64), reach: f64) -> bool {
        let distance = |p: KPoint| ((p.x - at.x) * size.0).hypot((p.y - at.y) * size.1);
        let nearest = |candidates: Vec<(f64, Grab)>| {
            candidates
                .into_iter()
                .filter(|(d, _)| *d <= reach)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, g)| g)
        };
        let handles = self
            .handles()
            .into_iter()
            .map(|(axis, sign, end)| (distance(end), Grab::Handle { axis, sign }))
            .collect();
        let points = (self.shape.points.iter().enumerate())
            .map(|(index, p)| (distance(kpoint(p.position)), Grab::Point { index, from: at, start: p.position }))
            .collect();
        self.grab = nearest(handles).or_else(|| nearest(points)).or_else(|| {
            self.lattice().hit_edge(at, reach / size.0.min(size.1).max(1.)).map(|hit| Grab::Wire {
                row: hit.row,
                col: hit.col,
                axis: hit.axis,
                t: hit.t,
                last: at,
            })
        });
        if let Some(Grab::Point { index, .. }) = self.grab {
            self.selected = index;
        }
        self.grab.is_some()
    }

    /// Drag the grabbed point, handle or edge to `at` (normalized), stopping at the limit.
    pub fn drag(&mut self, at: KPoint) {
        let Some(grab) = self.grab else {
            return;
        };
        let i = self.selected;
        match grab {
            Grab::Point { index, from, start } => {
                let travel = at - from;
                self.edit(move |shape, f| {
                    shape.points[index].position = [
                        (f64::from(start[0]) + travel.x * f64::from(f)) as f32,
                        (f64::from(start[1]) + travel.y * f64::from(f)) as f32,
                    ];
                });
            }
            Grab::Handle { axis, sign } => {
                let to = [
                    (at.x as f32 - self.shape.points[i].position[0]) * 3. * sign,
                    (at.y as f32 - self.shape.points[i].position[1]) * 3. * sign,
                ];
                let from = if axis == 0 {
                    self.shape.points[i].u_tangent
                } else {
                    self.shape.points[i].v_tangent
                };
                self.edit(move |shape, f| shape.set_tangent(i, axis, lerp2(from, to, f)));
            }
            Grab::Wire { row, col, axis, t, last } => {
                let lattice = self.lattice();
                let side = self.side as usize;
                let end = match axis {
                    Axis::U => (row, col + 1),
                    Axis::V => (row + 1, col),
                };
                let slot = usize::from(axis == Axis::V);
                self.edit(move |shape, f| {
                    let mut bent = lattice.clone();
                    if bent.drag_edge(row, col, axis, t, (at - last) * f64::from(f)).is_err() {
                        return;
                    }
                    for (r, c) in [(row, col), end] {
                        let m = bent.resolved_tangent(r, c, axis);
                        shape.set_tangent(r * side + c, slot, [m.x as f32, m.y as f32]);
                    }
                });
                self.grab = Some(Grab::Wire { row, col, axis, t, last: at });
            }
        }
    }
    pub fn release(&mut self) {
        self.grab = None;
    }

    /// Coalesce input events into one brush rebuild per rendered frame.
    pub fn refresh(&mut self) {
        if self.dirty {
            self.brush = build(self.side, &self.shape.points);
            self.dirty = false;
        }
    }
}

fn build(side: u32, points: &[BrushMeshPoint]) -> Result<Brush, String> {
    Brush::hermite_mesh(side, side, points.to_vec()).map_err(|e| e.to_string())
}

fn kpoint(p: [f32; 2]) -> KPoint {
    KPoint::new(f64::from(p[0]), f64::from(p[1]))
}

fn lerp2(a: [f32; 2], b: [f32; 2], f: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}

/// The brush's other input limits: positions in 0..=1, tangents in -2..=2, colors in 0..=1.
fn in_range(points: &[BrushMeshPoint]) -> bool {
    points.iter().all(|p| {
        p.position.iter().all(|v| (0. ..=1.).contains(v))
            && p.u_tangent.iter().chain(&p.v_tangent).all(|v| (-2. ..=2.).contains(v))
            && p.color.iter().all(|v| (0. ..=1.).contains(v))
    })
}

/// The largest `‖I − J‖∞` hull bound over the mesh's patches, computed as `xgpui-shader`'s
/// `brush/hermite.rs` does: each zero-cross-derivative Hermite patch becomes a Bézier control net,
/// and its derivative controls bound the Jacobian's distance from the identity.
fn distortion(points: &[BrushMeshPoint], side: u32) -> f64 {
    let width = side as usize;
    let scale = f64::from(side - 1);
    let mut worst = 0_f64;
    for y in 0..width - 1 {
        for x in 0..width - 1 {
            let i = y * width + x;
            let patch = [points[i], points[i + 1], points[i + width], points[i + width + 1]];
            let mut bezier = [[[0_f64; 2]; 4]; 4];
            for (by, row) in bezier.iter_mut().enumerate() {
                for (bx, control) in row.iter_mut().enumerate() {
                    let p = patch[usize::from(bx >= 2) + usize::from(by >= 2) * 2];
                    let third = |k: usize| match k {
                        1 => 1. / 3.,
                        2 => -1. / 3.,
                        _ => 0.,
                    };
                    for (axis, value) in control.iter_mut().enumerate() {
                        *value = f64::from(p.position[axis])
                            + f64::from(p.u_tangent[axis]) * third(bx)
                            + f64::from(p.v_tangent[axis]) * third(by);
                    }
                }
            }
            let mut bounds = [[0_f64; 2]; 2];
            for (axis, bound) in bounds.iter_mut().enumerate() {
                let identity = |a: usize| if axis == a { 1. } else { 0. };
                for row in &bezier {
                    for x in 0..3 {
                        let derivative = 3. * (row[x + 1][axis] - row[x][axis]) * scale;
                        bound[0] = bound[0].max((derivative - identity(0)).abs());
                    }
                }
                for y in 0..3 {
                    for x in 0..4 {
                        let derivative = 3. * (bezier[y + 1][x][axis] - bezier[y][x][axis]) * scale;
                        bound[1] = bound[1].max((derivative - identity(1)).abs());
                    }
                }
            }
            worst = worst.max(bounds.iter().map(|b| b[0] + b[1]).fold(0., f64::max));
        }
    }
    worst
}

/// Rotate a tangent by `degrees`, clockwise on screen.
fn turn(v: [f32; 2], degrees: f32) -> [f32; 2] {
    let (s, c) = degrees.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// Visibly curved shapes the brush can draw: a regular grid, then bent by the preset.
fn preset_points(kind: u8, side: u32) -> Vec<BrushMeshPoint> {
    const CORNERS: [[f32; 4]; 4] = [[1., 0.05, 0.1, 1.], [0.05, 0.2, 1., 1.], [0., 0.9, 0.5, 1.], [1., 0.65, 0., 1.]];
    let n = side as usize;
    let step = 1. / (side - 1) as f32;
    let mut points: Vec<_> = (0..n * n)
        .map(|i| {
            let (row, col) = (i / n, i % n);
            let (x, y) = (col as f32 * step, row as f32 * step);
            // Bilinear corner colors, with the 3×3 center lifted toward white.
            let mut color = [0_f32; 4];
            for (c, corner) in CORNERS.iter().enumerate() {
                let w = if c % 2 == 1 { x } else { 1. - x } * if c / 2 == 1 { y } else { 1. - y };
                for k in 0..4 {
                    color[k] += corner[k] * w;
                }
            }
            if side == 3 && i == 4 {
                color = [0.95, 0.95, 0.9, 1.];
            }
            BrushMeshPoint::new([x, y], [step, 0.], [0., step], color)
        })
        .collect();
    for (i, p) in points.iter_mut().enumerate() {
        let (row, col) = ((i / n) as f32, (i % n) as f32);
        let alternate = |k: f32| if (k as usize).is_multiple_of(2) { 1. } else { -1. };
        match kind {
            // Rows ripple: U tangents tilt up and down along each row.
            0 => p.u_tangent = turn(p.u_tangent, 6. * alternate(col) * alternate(row)),
            // Columns pinch toward the middle.
            1 => {
                p.v_tangent = turn(
                    p.v_tangent,
                    5. * if col == 0. {
                        1.
                    } else if col as u32 == side - 1 {
                        -1.
                    } else {
                        0.
                    },
                )
            }
            // Everything turns a little the same way.
            2 => {
                p.u_tangent = turn(p.u_tangent, 9.);
                p.v_tangent = turn(p.v_tangent, -9.);
            }
            // Shorter tangents bow the edges.
            _ => {
                p.u_tangent = p.u_tangent.map(|v| v * 0.85);
                p.v_tangent = p.v_tangent.map(|v| v * 0.85);
            }
        }
    }
    points
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A point partway along the mesh's first curved edge, in normalized coordinates.
    pub(in crate::shader) fn on_first_wire(editor: &HermiteEditor) -> KPoint {
        use xgpui_curve::geom::PathSeg;
        let first = editor.wireframe().segments().next().expect("the mesh has edges");
        let PathSeg::Cubic(cubic) = first else {
            panic!("patch edges are cubic: {first:?}")
        };
        cubic.eval(0.4)
    }

    const SIZE: (f64, f64) = (600., 360.);

    #[test]
    fn every_preset_is_visibly_curved_and_drawable() {
        for side in [2, 3] {
            for preset in 0..PRESETS.len() as u8 {
                let editor = HermiteEditor::with_side(preset, side);
                let d = editor.distortion();
                assert!(
                    editor.brush.is_ok(),
                    "{side}×{side} {}: {:?}",
                    PRESETS[preset as usize],
                    editor.brush.as_ref().err()
                );
                assert!(
                    (0.1..=DISTORTION_LIMIT).contains(&d),
                    "{side}×{side} {}: distortion {d}",
                    PRESETS[preset as usize]
                );
            }
        }
    }

    #[test]
    fn the_lab_distortion_measure_agrees_with_what_the_brush_accepts() {
        // Turn one tangent further and further: the brush accepts exactly the shapes the measure
        // keeps within the limit (away from rounding at the boundary itself).
        for side in [2, 3] {
            for degrees in (0..=90).step_by(3) {
                let mut points = preset_points(0, side);
                points[0].u_tangent = turn(points[0].u_tangent, degrees as f32);
                let d = distortion(&points, side);
                if (d - DISTORTION_LIMIT).abs() < 1e-3 {
                    continue;
                }
                assert_eq!(
                    build(side, &points).is_ok(),
                    d <= DISTORTION_LIMIT,
                    "{side}×{side}, {degrees}°: distortion {d}"
                );
            }
        }
    }

    #[test]
    fn dragging_an_edge_bends_it_through_the_pointer_and_stops_at_the_limit() {
        let mut editor = HermiteEditor::new(0);
        let before = editor.points().to_vec();
        let grab = on_first_wire(&editor);
        assert!(!editor.press(grab + Vec2::new(0.3, 0.3), SIZE, 10.), "a press away from everything grabs nothing");
        assert!(editor.press(grab, SIZE, 6.), "a press on an edge grabs it");
        assert!(matches!(editor.grab, Some(Grab::Wire { .. })));
        let near = grab + Vec2::new(0.0, 0.01);
        editor.drag(near);
        assert!(!editor.at_limit, "a small bend is within the limit");
        assert!(editor.lattice().hit_edge(near, 1e-3).is_some(), "the bent edge passes through the pointer");
        let changed = (0..before.len()).filter(|&i| editor.points()[i] != before[i]).count();
        assert_eq!(changed, 2, "only the edge's two ends change");
        // A long drag stops at the limit instead of breaking the brush.
        editor.drag(grab + Vec2::new(0.0, 0.4));
        editor.release();
        editor.refresh();
        assert!(editor.at_limit, "the drag stopped at the limit");
        assert!(editor.distortion() <= DISTORTION_LIMIT && editor.distortion() > 0.45, "{}", editor.distortion());
        assert!(editor.brush.is_ok(), "the brush still draws");
    }

    #[test]
    fn pressing_a_point_selects_it_and_points_and_handles_move_with_the_pointer() {
        let mut editor = HermiteEditor::with_side(3, 3);
        let center = kpoint(editor.points()[4].position);
        assert!(editor.press(center, SIZE, 10.));
        assert_eq!(editor.selected, 4, "the center point is selected");
        editor.drag(center + Vec2::new(0.006, -0.003));
        let moved = editor.points()[4].position;
        assert!(!editor.at_limit);
        assert!(
            (f64::from(moved[0]) - (center.x + 0.006)).abs() < 1e-5
                && (f64::from(moved[1]) - (center.y - 0.003)).abs() < 1e-5
        );
        // Moving a point while its tangents stay put distorts its patches quickly; it stops at the limit.
        editor.drag(center + Vec2::new(0.2, 0.));
        editor.release();
        assert!(editor.at_limit && editor.distortion() <= DISTORTION_LIMIT);
        assert!(editor.points()[4].position[0] > moved[0], "it moved as far as the brush allows");
        // Back to the preset, so the handle has room.
        editor.load_preset(3);
        // The center has handles on both sides of both axes; dragging the +U one sets the tangent.
        assert_eq!(editor.handles().len(), 4);
        let (axis, sign, end) = editor.handles()[0];
        assert_eq!((axis, sign), (0, 1.));
        assert!(editor.press(end, SIZE, 6.));
        assert!(matches!(editor.grab, Some(Grab::Handle { axis: 0, sign: 1. })));
        let to = end + Vec2::new(0.003, 0.002);
        editor.drag(to);
        let p = editor.points()[4];
        let expected = [(to.x as f32 - p.position[0]) * 3., (to.y as f32 - p.position[1]) * 3.];
        assert!((p.u_tangent[0] - expected[0]).abs() < 1e-4 && (p.u_tangent[1] - expected[1]).abs() < 1e-4);
        assert_eq!(editor.value(Control::HermiteULength), MeshTangent::from_vector(p.u_tangent).length);
        // A corner has one handle per axis, toward its patch.
        editor.selected = 0;
        assert_eq!(editor.handles().iter().map(|h| (h.0, h.1)).collect::<Vec<_>>(), [(0, 1.), (1, 1.)]);
    }

    #[test]
    fn numeric_edits_stop_at_the_limit_and_reset_restores_the_preset() {
        let mut editor = HermiteEditor::new(2);
        editor.set(Control::HermiteUAngle, 170.);
        editor.refresh();
        assert!(editor.at_limit && editor.brush.is_ok(), "turning a tangent around stops at the limit");
        assert!(editor.value(Control::HermiteUAngle) < 170.);
        // A zero-length tangent collapses the patch; the edit stops at the limit instead.
        editor.set(Control::HermiteULength, 0.);
        assert!(editor.at_limit && editor.value(Control::HermiteULength) > 0.);
        editor.set(Control::Red, 0.25);
        assert_eq!(editor.points()[0].color[0], 0.25);
        editor.reset_selected();
        assert_eq!(editor.points()[0], preset_points(2, 2)[0]);
        editor.load_preset(1);
        assert!(!editor.edited);
        assert_eq!(editor.points(), preset_points(1, 2).as_slice());
    }
}

//! Node Editor: anchors, handles and segment dragging on an `xgpui_curve::node::NodePath`, with
//! every node mode (corner, smooth, symmetric, Catmull-Rom, natural and Hobby), shape-preserving
//! insertion and a curvature comb. Ported from `xgpui-ext-lab`'s curve lab (`nodes.rs`).
use crate::language::LabLabel as _;
use std::sync::Arc;

use gpui::{Bounds, Context, Entity, IntoElement, Pixels, Point, Render, Window, canvas, prelude::*, px, rgb};
use lucide_svg_static::Icon;
use xgpui_curve::{
    geom::{self, Affine, BezPath, Point as P, Rect},
    gpui_paint,
    node::{AutoSmooth, Node, NodeMode, NodePath, Side},
};
use xgpui_luma::controls::{button::Button, switch::Switch};
use xgpui_luma_look_radix::{self as radix, Look};

use xgpui_luma::interaction::surface::{EditorSurface, SurfaceExt, SurfacePolicy};
use super::{
    camera::{Camera, kp},
    draw::{Area, area, fit_rect, handle, line, stroke_in},
    palette,
};
use crate::lab_controls::{Choice, labels};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, labeled_control};

/// Height of the canvas.
const CANVAS_HEIGHT: f32 = 520.;
/// Space kept clear around the content, in pixels.
const PADDING: f32 = 24.;
/// The starting anchors, in model units.
const ANCHORS: [(f64, f64); 5] = [(110., 330.), (270., 180.), (450., 300.), (630., 170.), (790., 310.)];
/// The node selected at the start and after a reset.
const START_SELECTION: usize = 2;
/// Room around the starting anchors for handles and edits, in model units. The view is fitted to
/// the anchors plus this margin once, so editing never rescales it; pan and zoom move it.
const MARGIN: f64 = 90.;
/// How close a press must be to pick an anchor or handle, and a segment, in pixels.
const NODE_HIT: f64 = 12.;
const SEGMENT_HIT: f64 = 10.;
/// Curvature comb sampling and tooth length scale.
const COMB_SAMPLES: usize = 24;
const COMB_SCALE: f64 = 4000.;

const MODES: [(&str, NodeMode); 6] = [
    ("Corner", NodeMode::Corner),
    ("Smooth", NodeMode::Smooth),
    ("Symmetric", NodeMode::Symmetric),
    ("Catmull-Rom", NodeMode::Auto(AutoSmooth::CatmullRom { alpha: 0.5 })),
    ("Natural", NodeMode::Auto(AutoSmooth::Natural)),
    ("Hobby", NodeMode::Auto(AutoSmooth::Hobby)),
];

const NOTE: &str = "Drag an anchor, a handle of the selected node, or the curve itself. Double-click the curve to insert a node without changing its shape. Pan by dragging empty space, using Space-drag, dragging with the middle button or scrolling with two fingers. Pinch or use the wheel to zoom.";

fn mode_name(mode: NodeMode) -> &'static str {
    MODES.iter().find(|(_, m)| *m == mode).map_or("Other", |(name, _)| name)
}

fn mode_index(mode: NodeMode) -> Option<usize> {
    MODES.iter().position(|(_, m)| *m == mode)
}

/// The starting path: five Hobby nodes.
fn initial() -> NodePath {
    NodePath::new(ANCHORS.iter().map(|&(x, y)| Node::auto(P::new(x, y), AutoSmooth::Hobby)).collect(), false)
        .expect("five distinct anchors make a valid path")
}

/// The starting anchors plus the margin, in model units: what the view is fitted to.
fn content() -> Rect {
    let (x0, y0, x1, y1) = ANCHORS
        .iter()
        .fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY), |(x0, y0, x1, y1), &(x, y)| {
            (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
        });
    Rect::new(x0 - MARGIN, y0 - MARGIN, x1 + MARGIN, y1 + MARGIN)
}

/// Model units to window pixels for a canvas at `bounds`, through the camera.
fn transform(view: Camera, bounds: Bounds<Pixels>) -> Affine {
    view.around(bounds) * fit_rect(bounds, content(), PADDING)
}

/// What a left drag is moving.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Anchor(usize),
    Handle(usize, Side),
    /// A point on a segment, at parameter `t`, last seen at `last` in model units.
    Segment {
        index: usize,
        t: f64,
        last: P,
    },
}

/// The path being edited and how it is viewed. Free of any window, so it can be tested directly.
struct Editor {
    path: NodePath,
    selected: Option<usize>,
    drag: Option<Drag>,
    view: Camera,
}

impl Default for Editor {
    fn default() -> Self {
        Self { path: initial(), selected: Some(START_SELECTION), drag: None, view: Camera::default() }
    }
}

impl Editor {
    fn transform(&self, bounds: Bounds<Pixels>) -> Affine {
        transform(self.view, bounds)
    }

    fn pick(&self, bounds: Bounds<Pixels>, at: Point<Pixels>) -> Option<Drag> {
        let transform = self.transform(bounds);
        let scale = transform.as_coeffs()[0];
        let m = transform.inverse() * kp(at);
        let near = |p: P| (p - m).hypot() * scale <= NODE_HIT;
        // The selected node's handles first: they can sit on top of other anchors.
        if let Some(node) = self.selected.and_then(|i| self.path.nodes().get(i)) {
            for (side, h) in [(Side::In, node.handle_in), (Side::Out, node.handle_out)] {
                if h.is_some_and(near) {
                    return self.selected.map(|i| Drag::Handle(i, side));
                }
            }
        }
        if let Some(i) = self.path.nodes().iter().position(|n| near(n.anchor)) {
            return Some(Drag::Anchor(i));
        }
        if let Some(hit) = geom::nearest_on_path(&self.path.to_bezpath(), m)
            && hit.distance * scale <= SEGMENT_HIT
        {
            return Some(Drag::Segment { index: hit.segment, t: hit.t, last: m });
        }
        None
    }

    fn select(&mut self, target: Option<Drag>) {
        match target {
            Some(Drag::Anchor(i)) => self.selected = Some(i),
            None => self.selected = None,
            _ => {}
        }
    }

    fn begin_move(&mut self, target: Drag) {
        self.select(Some(target));
        self.drag = Some(target);
    }

    fn insert_at(&mut self, bounds: Bounds<Pixels>, at: Point<Pixels>) {
        match self.pick(bounds, at) {
            Some(Drag::Segment { index, t, .. }) => {
                if let Ok(i) = self.path.insert_at(index, t) {
                    self.selected = Some(i);
                }
            }
            target => self.select(target),
        }
    }

    /// Move what the press picked to `at`. Moves the path rejects are ignored.
    fn drag_to(&mut self, bounds: Bounds<Pixels>, at: Point<Pixels>) {
        let m = self.transform(bounds).inverse() * kp(at);
        match self.drag {
            Some(Drag::Anchor(i)) => {
                let _ = self.path.move_anchor(i, m);
            }
            Some(Drag::Handle(i, side)) => {
                let _ = self.path.move_handle(i, side, m);
            }
            Some(Drag::Segment { index, t, last }) => {
                let _ = self.path.drag_segment(index, t, m - last);
                self.drag = Some(Drag::Segment { index, t, last: m });
            }
            None => {}
        }
    }

    /// Set the selected node's mode, or every node's when none is selected.
    fn set_mode(&mut self, mode: NodeMode) {
        let nodes = match self.selected {
            Some(i) => i..i + 1,
            None => 0..self.path.nodes().len(),
        };
        for i in nodes {
            let _ = self.path.set_mode(i, mode);
        }
    }

    /// The mode the Mode control shows: the selected node's, or the one every node shares.
    fn shown_mode(&self) -> Option<NodeMode> {
        let nodes = self.path.nodes();
        match self.selected {
            Some(i) => nodes.get(i).map(|n| n.mode),
            None => nodes.first().map(|n| n.mode).filter(|mode| nodes.iter().all(|n| n.mode == *mode)),
        }
    }

    /// Delete the selected node, keeping at least two.
    fn delete_selected(&mut self) {
        if let Some(i) = self.selected
            && self.path.nodes().len() > 2
            && self.path.delete_node(i).is_ok()
        {
            self.selected = None;
        }
    }

    fn reset(&mut self) {
        let view = self.view;
        *self = Self { view, ..Self::default() };
    }
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    mode: Choice,
    closed: Switch,
    comb: Switch,
    delete: Entity<Button>,
    reset: Entity<Button>,
    reset_view: Entity<Button>,
}

impl Controls {
    fn new(look: &Look, editor: &Editor, comb: bool, cx: &mut Context<NodeEditorLab>) -> Self {
        let mode = Choice::new(
            "node-editor-mode",
            "Mode",
            look,
            labels(&MODES.map(|(name, _)| name)),
            editor.shown_mode().and_then(mode_index).unwrap_or(0),
            cx,
            |lab: &mut NodeEditorLab, index, cx| {
                lab.editor.set_mode(MODES[index].1);
                cx.notify();
            },
        );
        let mut switch = |id: &str, label: &str, on: bool, set: fn(&mut NodeEditorLab, bool)| {
            radix::Switch::new(format!("node-editor-{id}"))
                .look(look)
                .lab_label(label)
                .checked(on)
                .on_value_changed(cx, move |lab: &mut NodeEditorLab, on, cx| {
                    set(lab, on);
                    cx.notify();
                })
                .spawn(cx)
        };
        let closed = switch("closed", "Closed", editor.path.is_closed(), |lab, on| lab.editor.path.set_closed(on));
        let comb = switch("comb", "Curvature comb", comb, |lab, on| lab.comb = on);
        let mut button = |id: &str, label: &str, action: fn(&mut NodeEditorLab)| {
            radix::Button::new(format!("node-editor-{id}"))
                .look(look)
                .outline()
                .lab_label(label)
                .on_activate(cx, move |lab: &mut NodeEditorLab, cx| {
                    action(lab);
                    cx.notify();
                })
                .spawn(cx)
        };
        Self {
            mode,
            closed,
            comb,
            delete: button("delete", "Delete node", |lab| lab.editor.delete_selected()),
            reset: button("reset", "Reset path", |lab| lab.editor.reset()),
            reset_view: button("reset-view", "Reset view", |lab| lab.editor.view.reset()),
        }
    }
}

pub(crate) struct NodeEditorLab {
    look: Arc<Look>,
    controls: Controls,
    editor: Editor,
    comb: bool,
    /// The canvas's bounds, recorded while painting.
    area: Area,
    surface: EditorSurface<Self, Drag>,
}

impl NodeEditorLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let editor = Editor::default();
        let comb = true;
        Self {
            controls: Controls::new(&look, &editor, comb, cx),
            look,
            editor,
            comb,
            area: area(),
            surface: SurfacePolicy::editor()
                .on_navigate_in(|lab: &mut Self, request, input| lab.editor.view.navigate(input.bounds, request))
                .hit_test(|lab, at| lab.editor.pick(lab.area.get(), at))
                .on_select(|lab, target, _| lab.editor.select(target))
                .on_double_click(|lab, at| lab.editor.insert_at(lab.area.get(), at))
                .on_move_start(|lab, target, _, _| lab.editor.begin_move(target))
                .on_drag(|lab, at, _| lab.editor.drag_to(lab.area.get(), at))
                .on_release(|lab, at, _| {
                    lab.editor.drag_to(lab.area.get(), at);
                    lab.editor.drag = None;
                })
                .on_cancel(|lab| lab.editor.drag = None)
                .bind(cx),
        }
    }

    /// Keep the controls in step with edits made on the canvas and by Reset.
    fn sync_controls(&self, cx: &mut Context<Self>) {
        if let Some(index) = self.editor.shown_mode().and_then(mode_index) {
            self.controls.mode.sync(labels(&MODES.map(|(name, _)| name)), index, cx);
        }
        let closed = self.editor.path.is_closed();
        if *self.controls.closed.read(cx).data() != closed {
            self.controls.closed.update(cx, |switch, cx| switch.set_data(closed, cx));
        }
    }

    /// The hero: the editable path on its plate.
    fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let record = self.area.clone();
        let path = self.editor.path.clone();
        let (selected, comb) = (self.editor.selected, self.comb);
        let view = self.editor.view;
        gpui::div()
            .id("node-editor-canvas")
            .relative()
            .surface(&self.surface, |lab| lab, cx)
            .debug_selector(|| "node-editor-canvas".into())
            .w_full()
            .h(px(CANVAS_HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .bg(rgb(palette::PLATE))
            .child(
                canvas(
                    move |bounds, _, _| record.set(bounds),
                    move |bounds, _, window, _| paint(transform(view, bounds), &path, selected, comb, window),
                )
                .size_full(),
            )
    }

    fn screen(&self, hero: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let editor = &self.editor;
        let path = &editor.path;
        let node = editor.selected.and_then(|i| path.nodes().get(i));
        let caption = match editor.selected {
            Some(i) => format!("Node {i} selected · Mode applies to it"),
            None => "No node selected · Mode applies to every node".to_owned(),
        };
        let coordinate = |value: Option<f64>| value.map_or("—".into(), |v| format!("{v:.1}"));
        LabScreen::new("node-editor", look.clone())
            .crumb("xgpui-curve", "Node Editor")
            .title("Node Editor")
            .lede("Edit a node path with every continuity mode: corner, smooth and symmetric handles, and Catmull-Rom, natural and Hobby nodes that compute their own. The comb shows curvature along the path.")
            .hero(Hero::full(hero))
            .caption(format!("{caption} · {:.0}% zoom", editor.view.zoom() * 100.))
            .control(labeled_control(look, self.controls.mode.clone().into_element()))
            .control(self.controls.closed.clone())
            .control(self.controls.comb.clone())
            .action(self.controls.delete.clone())
            .action(self.controls.reset.clone())
            .action(self.controls.reset_view.clone())
            .cards([
                LabCard::new("Selection").icon(Icon::MousePointer).subtitle("The node Mode edits").values([
                    ("node", editor.selected.map_or("none".into(), |i| i.to_string())),
                    ("mode", node.map_or("—".into(), |n| mode_name(n.mode).to_owned())),
                    ("x", coordinate(node.map(|n| n.anchor.x))),
                    ("y", coordinate(node.map(|n| n.anchor.y))),
                ]),
                LabCard::new("Path").icon(Icon::Spline).subtitle("A NodePath of cubic segments").values([
                    ("nodes", path.nodes().len().to_string()),
                    ("segments", path.segment_count().to_string()),
                    ("closed", if path.is_closed() { "yes" } else { "no" }.to_owned()),
                ]),
            ])
            .note(NOTE)
    }
}

/// Paint the comb, the path, the selected node's handles and every anchor.
fn paint(transform: Affine, path: &NodePath, selected: Option<usize>, comb: bool, window: &mut Window) {
    if comb {
        let mut spine = BezPath::new();
        let mut hairs = BezPath::new();
        for (i, (p, tip)) in path.curvature_comb(COMB_SAMPLES, COMB_SCALE).into_iter().enumerate() {
            hairs.extend(line(p, tip));
            if i == 0 {
                spine.move_to(tip);
            } else {
                spine.line_to(tip);
            }
        }
        stroke_in(window, &hairs, transform, 1., gpui::hsla(0.55, 0.7, 0.6, 0.35));
        stroke_in(window, &spine, transform, 1., gpui::hsla(0.55, 0.8, 0.7, 0.8));
    }
    gpui_paint::paint_contrasting_path(
        window,
        &path.to_bezpath(),
        transform,
        (5., gpui::hsla(0., 0., 0., 0.6)),
        (2.5, gpui::hsla(0., 0., 1., 0.92)),
    );
    for (i, node) in path.nodes().iter().enumerate() {
        if Some(i) == selected {
            for h in [node.handle_in, node.handle_out].into_iter().flatten() {
                stroke_in(window, &line(node.anchor, h), transform, 1.5, rgb(palette::NODE_HANDLE));
                handle(window, transform * h, 4., rgb(palette::NODE_HANDLE));
            }
        }
        let color = match node.mode {
            NodeMode::Corner => palette::NODE_CORNER,
            NodeMode::Auto(_) => palette::NODE_AUTO,
            _ => palette::NODE_HANDLE,
        };
        handle(window, transform * node.anchor, if Some(i) == selected { 7. } else { 5. }, rgb(color));
    }
}

impl MiniApp for NodeEditorLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        EditorSurface::cancel_on(self, |lab| &lab.surface);
    }
}

impl Render for NodeEditorLab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_controls(cx);
        let hero = self.canvas(cx);
        self.screen(hero)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(30.), px(60.)), size(px(1000.), px(520.)))
    }

    /// The window point over the model point `p`.
    fn at(editor: &Editor, p: P) -> Point<Pixels> {
        let p = editor.transform(bounds()) * p;
        point(px(p.x as f32), px(p.y as f32))
    }

    #[test]
    fn pressing_an_anchor_selects_it_and_dragging_moves_it() {
        let mut editor = Editor::default();
        let anchor = editor.path.nodes()[1].anchor;
        editor.begin_move(editor.pick(bounds(), at(&editor, anchor)).unwrap());
        assert_eq!((editor.selected, editor.drag), (Some(1), Some(Drag::Anchor(1))));
        let to = anchor + geom::Vec2::new(30., -20.);
        editor.drag_to(bounds(), at(&editor, to));
        assert!((editor.path.nodes()[1].anchor - to).hypot() < 1e-3);
    }

    #[test]
    fn a_double_click_on_the_curve_inserts_a_node_where_it_was_pressed() {
        let mut editor = Editor::default();
        let on_curve = editor.path.segment(0).eval(0.5);
        let before = editor.path.nodes().len();
        editor.insert_at(bounds(), at(&editor, on_curve));
        assert_eq!(editor.path.nodes().len(), before + 1);
        let inserted = editor.selected.expect("the new node is selected");
        assert!((editor.path.nodes()[inserted].anchor - on_curve).hypot() < 1e-3);
        assert_eq!(editor.drag, None);
    }

    #[test]
    fn pressing_empty_space_deselects_and_leaves_the_drag_to_pan() {
        let mut editor = Editor::default();
        editor.select(editor.pick(bounds(), at(&editor, P::new(450., 60.))));
        assert_eq!((editor.selected, editor.drag), (None, None));
    }

    #[test]
    fn mode_applies_to_the_selection_or_to_every_node() {
        let mut editor = Editor::default();
        editor.set_mode(NodeMode::Corner);
        let modes = |editor: &Editor| editor.path.nodes().iter().map(|n| n.mode).collect::<Vec<_>>();
        assert_eq!(modes(&editor).iter().filter(|m| **m == NodeMode::Corner).count(), 1);
        assert_eq!(editor.shown_mode(), Some(NodeMode::Corner));
        editor.selected = None;
        assert_eq!(editor.shown_mode(), None, "mixed modes show none");
        editor.set_mode(NodeMode::Smooth);
        assert!(modes(&editor).iter().all(|m| *m == NodeMode::Smooth));
        assert_eq!(editor.shown_mode(), Some(NodeMode::Smooth));
    }

    #[test]
    fn delete_keeps_two_nodes_and_reset_keeps_the_view() {
        let mut editor = Editor::default();
        for _ in 0..10 {
            editor.selected = Some(0);
            editor.delete_selected();
        }
        assert_eq!(editor.path.nodes().len(), 2);
        editor.view.pan_by(40., 10.);
        let view = editor.view.around(bounds());
        editor.reset();
        assert_eq!(editor.path.nodes().len(), ANCHORS.len());
        assert_eq!(editor.selected, Some(START_SELECTION));
        assert_eq!(editor.view.around(bounds()), view);
    }

    #[test]
    fn the_starting_path_fills_the_canvas() {
        let (b, content) = (bounds(), content());
        let transform = transform(Camera::default(), b);
        let (min, max) = (transform * P::new(content.x0, content.y0), transform * P::new(content.x1, content.y1));
        let pad = f64::from(PADDING);
        let inner = (f64::from(f32::from(b.size.width)) - 2. * pad, f64::from(f32::from(b.size.height)) - 2. * pad);
        let fill = ((max.x - min.x) / inner.0).max((max.y - min.y) / inner.1);
        assert!((fill - 1.).abs() < 1e-6, "the content touches two sides of the padded canvas: {fill}");
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn the_page_renders_and_reset_reopens_the_path() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| NodeEditorLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Node Editor", cx));
        cx.run_until_parked();
        for slot in ["node-editor-title", "node-editor-hero", "node-editor-cards", "node-editor-canvas"] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        let (position, count) = cx.update(|_, cx| {
            let lab = lab.read(cx);
            let editor = &lab.editor;
            let p = editor.transform(lab.area.get()) * editor.path.segment(0).eval(0.5);
            (point(px(p.x as f32), px(p.y as f32)), editor.path.nodes().len())
        });
        cx.simulate_event(gpui::MouseDownEvent {
            position,
            button: gpui::MouseButton::Left,
            click_count: 2,
            ..Default::default()
        });
        cx.simulate_mouse_up(position, gpui::MouseButton::Left, Default::default());
        cx.update(|_, cx| {
            let lab = lab.read(cx);
            assert_eq!(lab.editor.path.nodes().len(), count + 1);
            assert!(lab.editor.drag.is_none() && !lab.surface.is_active());
        });
        lab.update(cx, |lab, cx| {
            lab.editor.path.set_closed(true);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.update(|_, cx| *lab.read(cx).controls.closed.read(cx).data()), "the switch follows the path");
        let reset = cx.update(|_, cx| lab.read(cx).controls.reset.clone());
        reset.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let lab = lab.read(cx);
            assert!(!lab.editor.path.is_closed());
            assert!(!*lab.controls.closed.read(cx).data(), "the switch follows the reset");
        });
    }
}

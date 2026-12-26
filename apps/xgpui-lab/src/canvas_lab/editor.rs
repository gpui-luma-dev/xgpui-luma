//! Shape Editor: a mixed-shape scene on the public `xgpui-canvas` and `xgpui-curve` APIs
//! (xgpui#384). Overlapping rectangles, a path with a real hole, a concave fill and an open curve
//! are picked by their actual geometry, grouped, moved with alignment snapping, locked, hidden and
//! re-centered, with an overview that follows geometry and appearance. Ported from
//! `xgpui-ext-lab`'s canvas lab (`editor.rs`).
use crate::language::LabLabel as _;
use std::{collections::BTreeSet, sync::Arc};

use gpui::{
    BorderStyle, Bounds, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Subscription, Window, canvas, div, fill, outline, point,
    prelude::*, px, rgb,
};
use lucide_svg_static::Icon;
use xgpui_canvas::{
    AlignmentGuide, Camera2D, Canvas as SpatialCanvas, GridPainter, GridStyle, Overview, PanGesture,
    Point as WorldPoint, Scene, SceneItem, WorldBounds,
};
use xgpui_curve::{
    geom::{Affine, BezPath, FillRule, Point as CurvePoint, fill_contains, stroke_contains},
    gpui_paint,
};
use xgpui_luma::controls::button::Button;
use xgpui_luma_look_radix::{self as radix, Look};

use super::{interaction, palette};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen};
use crate::theme::ColorVizLookExt as _;

const OVERVIEW_HEIGHT: f32 = 72.;
/// Stroke width of open curves, and how far from it a press still hits, in world units.
const STROKE_WIDTH: f64 = 8.;
/// Padding around fitted content, in pixels, and the camera's zoom limits.
const FIT_PADDING: f64 = 40.;
const ZOOM_LIMITS: (f64, f64) = (1e-6, 64.);
/// Snapping reaches this far, and looks for guides this far, in pixels.
const SNAP_DISTANCE: f64 = 6.;
const SNAP_SEARCH: f64 = 200.;
/// The colors Recolor alternates between, and a locked shape's opacity.
const RECOLOR: (u32, u32) = (0x58c9dc, 0xd09c45);
const LOCKED_OPACITY: f32 = 0.4;
const SELECTION: u32 = 0xffd479;

const NOTE: &str = "Drag a box to select shapes or Shift-click to group them. Drag a shape to move it. Hold Alt or Option to skip snapping. Pan with two fingers, middle drag or Space-drag. Pinch or use the wheel to zoom. Keys: F fit scene, S fit selection, C recolor, L lock, H hide, V show all, R rebuild index, 0 re-center, Esc cancel a move.";

#[derive(Clone)]
struct Object {
    name: &'static str,
    path: BezPath,
    /// The bounds `path` was drawn at; the scene item's bounds say where it is now.
    base: WorldBounds,
    fill: bool,
    color: u32,
    hidden: bool,
    locked: bool,
}

impl Object {
    fn offset(&self, bounds: WorldBounds) -> WorldPoint {
        WorldPoint::new(bounds.min.x - self.base.min.x, bounds.min.y - self.base.min.y)
    }

    /// Whether `world` hits the shape itself: its nonzero fill, or near its stroke.
    fn contains(&self, bounds: WorldBounds, world: WorldPoint) -> bool {
        let offset = self.offset(bounds);
        let p = CurvePoint::new(world.x - offset.x, world.y - offset.y);
        if self.fill {
            fill_contains(&self.path, p, FillRule::NonZero)
        } else {
            stroke_contains(&self.path, p, STROKE_WIDTH)
        }
    }
}

/// A move in progress: where it started and the moved shapes' original bounds.
struct Move {
    anchor: WorldPoint,
    originals: Vec<(usize, WorldBounds)>,
    group: WorldBounds,
}

fn union(a: WorldBounds, b: WorldBounds) -> WorldBounds {
    WorldBounds {
        min: WorldPoint::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
        max: WorldPoint::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
    }
}

fn object(name: &'static str, path: BezPath, fill: bool, color: u32) -> SceneItem<Object> {
    let inflate = if fill { 0. } else { STROKE_WIDTH / 2. };
    let rect = path.bounding_box().inflate(inflate, inflate);
    let bounds = WorldBounds { min: WorldPoint::new(rect.x0, rect.y0), max: WorldPoint::new(rect.x1, rect.y1) };
    SceneItem { bounds, data: Object { name, path, base: bounds, fill, color, hidden: false, locked: false } }
}

fn rectangle(x: f64, y: f64, w: f64, h: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((x, y));
    p.line_to((x + w, y));
    p.line_to((x + w, y + h));
    p.line_to((x, y + h));
    p.close_path();
    p
}

/// The five shapes, back to front.
fn make_scene() -> Scene<Object> {
    let mut ring = rectangle(150., 90., 240., 200.);
    // Opposite winding makes a real transparent hole under nonzero fill.
    ring.move_to((210., 140.));
    ring.line_to((210., 240.));
    ring.line_to((330., 240.));
    ring.line_to((330., 140.));
    ring.close_path();
    let mut curve = BezPath::new();
    curve.move_to((70., 320.));
    curve.curve_to((150., 160.), (340., 440.), (450., 270.));
    let mut concave = BezPath::new();
    concave.move_to((470., 70.));
    concave.line_to((650., 70.));
    concave.line_to((650., 130.));
    concave.line_to((530., 130.));
    concave.line_to((530., 250.));
    concave.line_to((470., 250.));
    concave.close_path();
    Scene::new([
        object("Background rectangle", rectangle(80., 100., 340., 200.), true, 0x3675b5),
        object("Holed path", ring, true, 0xd09c45),
        object("Open curve", curve, false, 0xf279b1),
        object("Concave path", concave, true, 0x6abf91),
        object("Overlapping rectangle", rectangle(380., 330., 210., 110.), true, 0x8b79da),
    ])
}

struct Marquee {
    start: WorldPoint,
    current: WorldPoint,
    prior: BTreeSet<usize>,
    additive: bool,
}

/// The scene, camera and selection. Free of any window, so it can be tested directly.
struct Editor {
    scene: Scene<Object>,
    camera: Camera2D,
    /// The canvas's bounds, recorded during prepaint.
    bounds: Bounds<Pixels>,
    pan: PanGesture,
    moving: Option<Move>,
    marquee: Option<Marquee>,
    selected: BTreeSet<usize>,
    guides: Vec<AlignmentGuide>,
    /// Follow canvas resizes until the user chooses a different view.
    fit_on_resize: bool,
    overview: Arc<Overview>,
    overview_key: (usize, u64, u64),
}

impl Default for Editor {
    fn default() -> Self {
        let scene = make_scene();
        let overview = Arc::new(Overview::new(&scene));
        let overview_key = scene.content_cache_key();
        Self {
            scene,
            camera: Camera2D::default(),
            bounds: Bounds::default(),
            pan: PanGesture::default(),
            moving: None,
            marquee: None,
            selected: BTreeSet::new(),
            guides: Vec::new(),
            fit_on_resize: true,
            overview,
            overview_key,
        }
    }
}

impl Editor {
    fn set_bounds(&mut self, bounds: Bounds<Pixels>) {
        let resized = self.bounds.size != bounds.size;
        self.bounds = bounds;
        if resized
            && self.fit_on_resize
            && self.moving.is_none()
            && self.marquee.is_none()
            && !self.pan.is_active()
            && bounds.size.width > px(0.)
            && bounds.size.height > px(0.)
        {
            self.fit(false);
        }
    }

    fn viewport(&self) -> WorldPoint {
        WorldPoint::new(f64::from(f32::from(self.bounds.size.width)), f64::from(f32::from(self.bounds.size.height)))
    }

    fn world(&self, p: Point<Pixels>) -> WorldPoint {
        let local = p - self.bounds.origin;
        self.camera.screen_to_world(
            WorldPoint::new(f64::from(f32::from(local.x)), f64::from(f32::from(local.y))),
            self.viewport(),
        )
    }

    /// The window point over `world`; tests press and drag through it.
    #[cfg(test)]
    fn screen(&self, world: WorldPoint) -> Point<Pixels> {
        let p = self.camera.world_to_screen(world, self.viewport());
        self.bounds.origin + point(px(p.x as f32), px(p.y as f32))
    }

    /// The front-most visible, unlocked shape whose geometry contains `p`.
    fn pick(&self, p: WorldPoint) -> Option<usize> {
        self.scene
            .hits_at(p)
            .find(|(_, item)| !item.data.hidden && !item.data.locked && item.data.contains(item.bounds, p))
            .map(|(i, _)| i)
    }

    /// Put back a move in progress and stop panning.
    fn cancel(&mut self) {
        if let Some(marquee) = self.marquee.take() {
            self.selected = marquee.prior;
        }
        if let Some(moving) = self.moving.take() {
            let restored = self.scene.set_bounds_many(moving.originals);
            debug_assert!(restored, "original bounds are valid");
        }
        self.pan.end();
        self.guides.clear();
    }

    /// Move every shape so the drawing is centered on the world origin, and look there.
    fn recenter(&mut self) {
        self.cancel();
        if let Some(bounds) = self.scene.items().iter().map(|item| item.bounds).reduce(union) {
            let delta =
                WorldPoint::new(-(bounds.min.x / 2. + bounds.max.x / 2.), -(bounds.min.y / 2. + bounds.max.y / 2.));
            // Translate every shape together, preserving relative placement and identity.
            let updates: Vec<_> =
                self.scene.items().iter().enumerate().map(|(i, item)| (i, item.bounds.translated(delta))).collect();
            self.scene.set_bounds_many(updates);
        }
        self.fit_on_resize = false;
        self.camera.center_on(WorldPoint::new(0., 0.));
    }

    fn zoom(&mut self, position: Point<Pixels>, factor: f64) {
        self.cancel();
        let viewport = self.viewport();
        let p = position - self.bounds.origin;
        let anchor = WorldPoint::new(p.x.as_f32().into(), p.y.as_f32().into());
        self.fit_on_resize = false;
        self.camera.zoom_at_with_limits(anchor, viewport, factor, ZOOM_LIMITS.0, ZOOM_LIMITS.1);
    }

    /// Fit the visible scene, or only the selection.
    fn fit(&mut self, selection: bool) {
        self.cancel();
        let bounds = self
            .scene
            .items()
            .iter()
            .enumerate()
            .filter(|(i, item)| !item.data.hidden && (!selection || self.selected.contains(i)))
            .map(|(_, item)| item.bounds)
            .reduce(union);
        if let Some(bounds) = bounds {
            self.fit_on_resize = !selection;
            self.camera
                .fit_bounds_with_limits(bounds, self.viewport(), FIT_PADDING, ZOOM_LIMITS.0, ZOOM_LIMITS.1);
        }
    }

    /// A left press: select (Shift toggles) and start moving, or start panning on empty space.
    fn down(&mut self, position: Point<Pixels>, shift: bool) {
        self.cancel();
        let world = self.world(position);
        if let Some(index) = self.pick(world) {
            if shift {
                if !self.selected.remove(&index) {
                    self.selected.insert(index);
                }
                return;
            }
            if !self.selected.contains(&index) {
                self.selected.clear();
                self.selected.insert(index);
            }
            let originals: Vec<_> = self
                .selected
                .iter()
                .copied()
                .filter(|i| !self.scene.items()[*i].data.locked && !self.scene.items()[*i].data.hidden)
                .map(|i| (i, self.scene.items()[i].bounds))
                .collect();
            if let Some(group) = originals.iter().map(|(_, b)| *b).reduce(union) {
                self.moving = Some(Move { anchor: world, originals, group });
            }
        } else {
            let prior = std::mem::take(&mut self.selected);
            if shift {
                self.selected.clone_from(&prior);
            }
            self.marquee = Some(Marquee { start: world, current: world, prior, additive: shift });
        }
    }

    fn start_pan(&mut self, at: Point<Pixels>) {
        self.cancel();
        self.pan.begin(WorldPoint::new(at.x.as_f32().into(), at.y.as_f32().into()));
    }

    /// Pointer movement with the button held: move the selection (snapping unless `free`) or pan.
    fn movement(&mut self, p: Point<Pixels>, free: bool) {
        let world = self.world(p);
        if let Some(marquee) = &mut self.marquee {
            marquee.current = world;
            self.selected.clear();
            if marquee.additive {
                self.selected.clone_from(&marquee.prior);
            }
            if world != marquee.start {
                let bounds = interaction::rectangle(marquee.start, world);
                self.selected.extend(
                    self.scene
                        .query_indexed(bounds)
                        .filter(|(_, item)| !item.data.hidden && !item.data.locked)
                        .map(|(index, _)| index),
                );
            }
        } else if let Some(moving) = &self.moving {
            let mut delta = WorldPoint::new(world.x - moving.anchor.x, world.y - moving.anchor.y);
            self.guides.clear();
            if !free {
                let selected = &self.selected;
                let items = self.scene.items();
                let snap = self.scene.snap_translation(
                    moving.group,
                    delta,
                    SNAP_DISTANCE / self.camera.zoom(),
                    SNAP_SEARCH / self.camera.zoom(),
                    |object| {
                        selected.iter().any(|i| std::ptr::eq(object, &items[*i].data)) || object.hidden || object.locked
                    },
                );
                delta = snap.delta;
                self.guides.extend(snap.x.into_iter().chain(snap.y));
            }
            let moved = moving.originals.iter().map(|(i, b)| (*i, b.translated(delta))).collect::<Vec<_>>();
            if !self.scene.set_bounds_many(moved) {
                self.guides.clear();
            }
        } else if let Some(delta) =
            self.pan.update(WorldPoint::new(f64::from(f32::from(p.x)), f64::from(f32::from(p.y))))
        {
            if delta.x != 0. || delta.y != 0. {
                self.fit_on_resize = false;
            }
            self.camera.pan_by(delta);
        }
    }

    /// Release: finish the move where the pointer is.
    fn up(&mut self, p: Point<Pixels>, free: bool) {
        if self.moving.is_some() || self.marquee.is_some() {
            self.movement(p, free);
            self.marquee = None;
        }
        self.moving = None;
        self.pan.end();
        self.guides.clear();
    }

    /// An edit to the selection: recolor, lock or hide; or show every hidden shape.
    fn edit(&mut self, action: Action) {
        self.cancel();
        if action == Action::ShowAll {
            for i in 0..self.scene.len() {
                if self.scene.items()[i].data.hidden {
                    self.scene.data_mut(i).expect("index in range").hidden = false;
                }
            }
            return;
        }
        for &i in &self.selected {
            let object = self.scene.data_mut(i).expect("selected shapes are in the scene");
            match action {
                Action::Recolor => {
                    object.color = if object.color == RECOLOR.0 {
                        RECOLOR.1
                    } else {
                        RECOLOR.0
                    }
                }
                Action::Lock => object.locked = !object.locked,
                Action::Hide => object.hidden = !object.hidden,
                _ => (),
            }
        }
    }

    fn run(&mut self, action: Action) {
        match action {
            Action::FitScene => self.fit(false),
            Action::FitSelection => self.fit(true),
            Action::Recenter => self.recenter(),
            Action::RebuildIndex => {
                self.cancel();
                self.scene.rebuild_index();
            }
            Action::Cancel => self.cancel(),
            Action::Recolor | Action::Lock | Action::Hide | Action::ShowAll => self.edit(action),
        }
    }

    /// Rebuild the overview when the shapes' geometry or appearance changed.
    fn refresh_overview(&mut self) {
        let key = self.scene.content_cache_key();
        if self.overview_key != key {
            self.overview = Arc::new(Overview::new(&self.scene));
            self.overview_key = key;
        }
    }
}

/// Every editing action, with its key and button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    FitScene,
    FitSelection,
    Recolor,
    Lock,
    Hide,
    ShowAll,
    RebuildIndex,
    Recenter,
    Cancel,
}

impl Action {
    /// The actions with buttons, in button order; Cancel is Escape only.
    const BUTTONS: [(Action, &'static str, &'static str); 8] = [
        (Action::FitScene, "fit-scene", "Fit scene (F)"),
        (Action::FitSelection, "fit-selection", "Fit selection (S)"),
        (Action::Recolor, "recolor", "Recolor (C)"),
        (Action::Lock, "lock", "Lock (L)"),
        (Action::Hide, "hide", "Hide (H)"),
        (Action::ShowAll, "show-all", "Show all (V)"),
        (Action::RebuildIndex, "rebuild-index", "Rebuild index (R)"),
        (Action::Recenter, "recenter", "Re-center (0)"),
    ];

    fn for_key(key: &str) -> Option<Self> {
        Some(match key {
            "f" => Self::FitScene,
            "s" => Self::FitSelection,
            "c" => Self::Recolor,
            "l" => Self::Lock,
            "h" => Self::Hide,
            "v" => Self::ShowAll,
            "r" => Self::RebuildIndex,
            "0" => Self::Recenter,
            "escape" => Self::Cancel,
            _ => return None,
        })
    }
}

pub(crate) struct ShapeEditor {
    look: Arc<Look>,
    editor: Editor,
    grid: GridPainter,
    focus: FocusHandle,
    buttons: Vec<Entity<Button>>,
    /// Cancels a move when focus or the window's activation is lost; registered on first render.
    observers: Vec<Subscription>,
}

impl ShapeEditor {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let buttons = Action::BUTTONS
            .iter()
            .map(|&(action, id, label)| {
                radix::Button::new(format!("shape-editor-{id}"))
                    .look(&look)
                    .outline()
                    .lab_label(label)
                    .on_activate(cx, move |this: &mut Self, cx| {
                        this.editor.run(action);
                        cx.notify();
                    })
                    .spawn(cx)
            })
            .collect();
        Self {
            look,
            editor: Editor::default(),
            grid: GridPainter::new().expect("shape editor grid"),
            focus: cx.focus_handle(),
            buttons,
            observers: Vec::new(),
        }
    }

    /// The canvas: shapes, selection outlines and snapping guides over the grid.
    fn canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.look.chrome();
        let editor = &self.editor;
        let viewport = editor.viewport();
        let camera = editor.camera;
        let objects: Vec<_> = editor
            .scene
            .visible_indexed(camera, viewport)
            .filter(|(_, v)| !v.item.data.hidden)
            .map(|(i, v)| (i, v.item.bounds, v.item.data.clone()))
            .collect();
        let marquee = editor.marquee.as_ref().map(|m| interaction::rectangle(m.start, m.current));
        let selected = editor.selected.clone();
        let guides = editor.guides.clone();
        let entity = cx.entity();
        div()
            .id("shape-editor-canvas")
            .debug_selector(|| "shape-editor-canvas".into())
            .relative()
            .w_full()
            .h_full()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .bg(rgb(palette::STAGE))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if let Some(action) = Action::for_key(event.keystroke.key.as_str()) {
                    this.editor.run(action);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    if crate::navigation::space_down(window, cx) {
                        this.editor.start_pan(event.position);
                    } else {
                        this.editor.down(event.position, event.modifiers.shift);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.editor.start_pan(event.position);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button.is_some_and(crate::navigation::pan_button) {
                    this.editor.movement(event.position, event.modifiers.alt);
                    cx.notify();
                } else {
                    this.editor.pan.end();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.editor.up(event.position, event.modifiers.alt);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.editor.up(event.position, event.modifiers.alt);
                    cx.notify();
                }),
            )
            .on_mouse_up(MouseButton::Middle, cx.listener(|this, _, _, _| this.editor.pan.end()))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(|this, _, _, _| this.editor.pan.end()))
            .map(|surface| {
                crate::navigation::bind(surface, cx, |this, motion, _| {
                    match motion {
                        crate::navigation::Motion::Pan(delta) => {
                            this.editor.cancel();
                            this.editor.fit_on_resize = false;
                            this.editor
                                .camera
                                .pan_by(WorldPoint::new(delta.x.as_f32().into(), delta.y.as_f32().into()));
                        }
                        crate::navigation::Motion::Zoom(at, factor) => this.editor.zoom(at, factor),
                    }
                    true
                })
            })
            .child(
                SpatialCanvas::new(camera, &self.grid, GridStyle::Lines).size_full().child(
                    canvas(
                        move |bounds, _, cx| {
                            entity.update(cx, |this, cx| {
                                if this.editor.bounds != bounds {
                                    this.editor.set_bounds(bounds);
                                    cx.notify();
                                }
                            });
                        },
                        move |bounds, _, window, _| {
                            let Some(matrix) = camera.world_to_screen_affine(viewport) else {
                                return;
                            };
                            let origin = (f64::from(f32::from(bounds.origin.x)), f64::from(f32::from(bounds.origin.y)));
                            let base = Affine::translate(origin) * Affine::new(matrix);
                            for (i, world, object) in &objects {
                                let offset = object.offset(*world);
                                let t = base * Affine::translate((offset.x, offset.y));
                                let path = if object.fill {
                                    gpui_paint::fill_path(&object.path, t)
                                } else {
                                    gpui_paint::stroke_path(&object.path, t, (STROKE_WIDTH * camera.zoom()) as f32)
                                };
                                if let Some(path) = path {
                                    let opacity = if object.locked { LOCKED_OPACITY } else { 1. };
                                    window
                                        .with_element_opacity(Some(opacity), |w| w.paint_path(path, rgb(object.color)));
                                }
                                if selected.contains(i) {
                                    let b = camera.world_bounds_to_screen(*world, viewport);
                                    let a = bounds.origin + point(px(b.min.x as f32), px(b.min.y as f32));
                                    let size =
                                        gpui::size(px((b.max.x - b.min.x) as f32), px((b.max.y - b.min.y) as f32));
                                    window.paint_quad(outline(
                                        Bounds::new(a, size),
                                        rgb(SELECTION),
                                        BorderStyle::default(),
                                    ));
                                }
                            }
                            interaction::paint_overlay(window, bounds, camera, marquee, &guides);
                        },
                    )
                    .size_full(),
                ),
            )
    }

    /// The bounds overview: every visible shape's box, in its current color.
    /// The bounds overview as a card in the bottom row, beside Selection and Scene: every visible
    /// shape's box in its current color.
    fn overview_card(&self) -> LabCard {
        let chrome = self.look.chrome();
        let overview = self.editor.overview.clone();
        let boxes: Vec<_> = self
            .editor
            .scene
            .items()
            .iter()
            .filter(|i| !i.data.hidden)
            .map(|i| (i.bounds, i.data.color))
            .collect();
        LabCard::new("Bounds overview").icon(Icon::Map).subtitle("Follows geometry and appearance").body(
            div()
                .debug_selector(|| "shape-editor-overview".into())
                .w_full()
                .h(px(OVERVIEW_HEIGHT))
                .p_1()
                .border_1()
                .border_color(chrome.border)
                .bg(rgb(palette::STAGE))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let size = WorldPoint::new(
                                f64::from(f32::from(bounds.size.width)),
                                f64::from(f32::from(bounds.size.height)),
                            );
                            for (world, color) in &boxes {
                                let a = overview.world_to_map(world.min, size);
                                let b = overview.world_to_map(world.max, size);
                                window.paint_quad(fill(
                                    Bounds::from_corners(
                                        bounds.origin + point(px(a.x as f32), px(a.y as f32)),
                                        bounds.origin + point(px(b.x as f32), px(b.y as f32)),
                                    ),
                                    rgb(*color),
                                ));
                            }
                        },
                    )
                    .size_full(),
                ),
        )
    }

    fn screen(&self, hero: impl IntoElement) -> LabScreen {
        let editor = &self.editor;
        let items = editor.scene.items();
        let names = editor.selected.iter().map(|i| items[*i].data.name).collect::<Vec<_>>().join(", ");
        let count = |test: fn(&Object) -> bool| items.iter().filter(|item| test(&item.data)).count().to_string();
        LabScreen::new("shape-editor", self.look.clone())
            .crumb("xgpui-canvas", "Shape Editor")
            .title("Shape Editor")
            .lede("Overlapping rectangles, a path with a real hole, a concave fill and an open curve, picked by their geometry rather than their boxes. Select, group, move with snapping, lock, hide and re-center.")
            .hero(Hero::viewport(hero, Some(self.toolbar().into_any_element())))
            .caption(format!(
                "{:.1}% zoom · {} selected{}",
                editor.camera.zoom() * 100.,
                editor.selected.len(),
                if names.is_empty() { String::new() } else { format!(" · {names}") }
            ))
            .cards([
                LabCard::new("Selection").icon(Icon::MousePointer).subtitle("Click, Shift-click to group").values([
                    ("shapes", editor.selected.len().to_string()),
                    ("moving", if editor.moving.is_some() { "yes" } else { "no" }.to_owned()),
                ]),
                LabCard::new("Scene").icon(Icon::Shapes).subtitle("xgpui-canvas Scene").values([
                    ("shapes", items.len().to_string()),
                    ("hidden", count(|o| o.hidden)),
                    ("locked", count(|o| o.locked)),
                ]),
                self.overview_card(),
            ])
            .note(NOTE)
    }

    /// The editing buttons, above the canvas so they stay in view with it on a laptop screen.
    fn toolbar(&self) -> impl IntoElement {
        div()
            .debug_selector(|| "shape-editor-toolbar".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .children(self.buttons.iter().cloned())
    }
}

impl MiniApp for ShapeEditor {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        self.editor.cancel();
    }

    fn ready_for_capture(&self, _cx: &gpui::App) -> bool {
        let viewport = self.editor.viewport();
        viewport.x > 0. && viewport.y > 0.
    }
}

impl Render for ShapeEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.observers.is_empty() {
            // A move in progress is put back when the editor loses focus or the window deactivates.
            self.observers.push(cx.on_blur(&self.focus, window, |this, _, cx| {
                this.editor.cancel();
                cx.notify();
            }));
            self.observers.push(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.editor.cancel();
                    cx.notify();
                }
            }));
        }
        self.editor.refresh_overview();
        let hero = self.canvas(cx);
        self.screen(hero)
    }
}

#[cfg(test)]
mod tests;

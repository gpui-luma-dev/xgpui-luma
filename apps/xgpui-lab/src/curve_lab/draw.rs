//! Painting helpers shared by the curve pages: markers, strokes and fitting a design space into a
//! canvas.
use std::{cell::Cell, rc::Rc};

use gpui::{Background, Bounds, Pixels, Window, fill, hsla, point, px, size};
use xgpui_curve::{
    geom::{Affine, BezPath, PathEl, Point as P, Rect},
    gpui_paint,
};

/// Bounds of a painted canvas, recorded during paint so pointer input can map back into it.
pub(super) type Area = Rc<Cell<Bounds<Pixels>>>;

pub(super) fn area() -> Area {
    Rc::new(Cell::new(Bounds::default()))
}

pub(super) fn dot(window: &mut Window, center: P, radius: f32, color: impl Into<Background>) {
    let r = px(radius);
    let center = point(px(center.x as f32), px(center.y as f32));
    window.paint_quad(fill(Bounds::centered_at(center, size(r * 2., r * 2.)), color).corner_radii(r));
}

/// A marker with a dark ring, readable on any background.
pub(super) fn handle(window: &mut Window, center: P, radius: f32, color: impl Into<Background>) {
    dot(window, center, radius + 2., hsla(0., 0., 0., 0.75));
    dot(window, center, radius, color);
}

/// Stroke `path`, already in window pixels, `width` pixels wide.
pub(super) fn stroke(window: &mut Window, path: &BezPath, width: f32, color: impl Into<Background>) {
    stroke_in(window, path, Affine::IDENTITY, width, color);
}

/// Stroke `path` mapped by `transform`, `width` pixels wide whatever the transform's scale.
pub(super) fn stroke_in(
    window: &mut Window,
    path: &BezPath,
    transform: Affine,
    width: f32,
    color: impl Into<Background>,
) {
    if let Some(path) = gpui_paint::stroke_path(path, transform, width) {
        window.paint_path(path, color);
    }
}

pub(super) fn line(a: P, b: P) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(a);
    path.line_to(b);
    path
}

/// Uniformly fit a `w × h` design space into `bounds`, centered.
pub(super) fn fit(bounds: Bounds<Pixels>, w: f64, h: f64) -> Affine {
    let (bx, by) = (f64::from(f32::from(bounds.origin.x)), f64::from(f32::from(bounds.origin.y)));
    let (bw, bh) = (f64::from(f32::from(bounds.size.width)), f64::from(f32::from(bounds.size.height)));
    let scale = (bw / w).min(bh / h).max(1e-6);
    Affine::new([scale, 0., 0., scale, bx + (bw - w * scale) / 2., by + (bh - h * scale) / 2.])
}

/// Uniformly fit `content` into `bounds`, keeping `padding` pixels clear on every side, centered.
pub(super) fn fit_rect(bounds: Bounds<Pixels>, content: Rect, padding: f32) -> Affine {
    let pad = px(padding);
    let inner = Bounds::new(
        bounds.origin + point(pad, pad),
        size((bounds.size.width - pad * 2.).max(px(1.)), (bounds.size.height - pad * 2.).max(px(1.))),
    );
    fit(inner, content.width().max(1e-6), content.height().max(1e-6)) * Affine::translate((-content.x0, -content.y0))
}

/// The smallest rect holding every point and control point of `paths`: a bound on the curves.
pub(super) fn control_bounds<'a>(paths: impl IntoIterator<Item = &'a BezPath>) -> Option<Rect> {
    paths
        .into_iter()
        .flat_map(|path| path.elements().iter())
        .flat_map(|element| match *element {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => vec![p],
            PathEl::QuadTo(a, p) => vec![a, p],
            PathEl::CurveTo(a, b, p) => vec![a, b, p],
            PathEl::ClosePath => vec![],
        })
        .map(|p| Rect::new(p.x, p.y, p.x, p.y))
        .reduce(union)
}

/// The smallest rect holding both `a` and `b`.
pub(super) fn union(a: Rect, b: Rect) -> Rect {
    Rect::new(a.x0.min(b.x0), a.y0.min(b.y0), a.x1.max(b.x1), a.y1.max(b.y1))
}

/// Fill `path` mapped by `transform`.
pub(super) fn fill_in(window: &mut Window, path: &BezPath, transform: Affine, color: impl Into<Background>) {
    if let Some(path) = gpui_paint::fill_path(path, transform) {
        window.paint_path(path, color);
    }
}

/// The unit square stretched onto `bounds`: 0..1 in x and y spans the canvas.
pub(super) fn unit(bounds: Bounds<Pixels>) -> Affine {
    let (x, y) = (f64::from(f32::from(bounds.origin.x)), f64::from(f32::from(bounds.origin.y)));
    let (w, h) = (f64::from(f32::from(bounds.size.width)), f64::from(f32::from(bounds.size.height)));
    Affine::new([w, 0., 0., h, x, y])
}

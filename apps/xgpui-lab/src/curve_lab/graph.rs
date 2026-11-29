//! Painting the graph (the deforming grid, the fitted trace, the guides and the axes) and the source
//! inset. The functions here only paint: they take a snapshot of the lab's state and draw it.
use std::{cell::Cell, rc::Rc};

use gpui::{Background, Bounds, Hsla, Pixels, SharedString, TextAlign, Window, App, fill, hsla, point, px, rgb, size};
use xgpui_curve::{
    geom::{Affine, BezPath, Point as P, Rect, circle_path, clip_to_rect},
    gpui_paint,
    measure::PathEffect,
};

use super::{
    camera::Camera,
    palette,
    zeta::{TRACE_MAX, TRACE_STEPS, Trace, Wire, paths, tick_step, tick_text},
};

/// Bounds of a painted canvas, recorded during paint so pointer input can map back into it.
pub(super) type Area = Rc<Cell<Bounds<Pixels>>>;

pub(super) fn area() -> Area {
    Rc::new(Cell::new(Bounds::default()))
}

/// Everything one frame of the graph needs.
pub(super) struct Frame {
    pub wires: Rc<Vec<Wire>>,
    pub trace: Rc<Trace>,
    pub view: Camera,
    /// Timeline position, 0 to 1: the grid deforms over the first half and the trace draws over the second.
    pub phase: f64,
    /// Source parameter and arc-length position of the drawing tip.
    pub t: f64,
    pub s: f64,
    pub tolerance: f64,
    pub dots: bool,
    pub bezier: bool,
    pub compare: bool,
    pub inspector: bool,
    pub tip_guides: bool,
    pub trace_width: f32,
    pub reduce_motion: bool,
    pub mono: SharedString,
}

/// The inset showing the source plane `s = σ + it`.
pub(super) struct Inset {
    pub sigma: f64,
    pub t: f64,
    pub phase: f64,
    pub source_width: f32,
    pub mono: SharedString,
}

fn dot(window: &mut Window, center: P, radius: f32, color: impl Into<Background>) {
    let r = px(radius);
    let center = point(px(center.x as f32), px(center.y as f32));
    window.paint_quad(fill(Bounds::centered_at(center, size(r * 2., r * 2.)), color).corner_radii(r));
}

/// A marker with a dark ring, readable on any background.
fn handle(window: &mut Window, center: P, radius: f32, color: impl Into<Background>) {
    dot(window, center, radius + 2., hsla(0., 0., 0., 0.75));
    dot(window, center, radius, color);
}

fn stroke(window: &mut Window, path: &BezPath, width: f32, color: impl Into<Background>) {
    if let Some(path) = gpui_paint::stroke_path(path, Affine::IDENTITY, width) {
        window.paint_path(path, color);
    }
}

fn line(a: P, b: P) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(a);
    path.line_to(b);
    path
}

/// Uniformly fit a `w × h` design space into `bounds`, centered.
fn fit(bounds: Bounds<Pixels>, w: f64, h: f64) -> Affine {
    let (bx, by) = (f64::from(f32::from(bounds.origin.x)), f64::from(f32::from(bounds.origin.y)));
    let (bw, bh) = (f64::from(f32::from(bounds.size.width)), f64::from(f32::from(bounds.size.height)));
    let scale = (bw / w).min(bh / h).max(1e-6);
    Affine::new([scale, 0., 0., scale, bx + (bw - w * scale) / 2., by + (bh - h * scale) / 2.])
}

fn rect_of(bounds: Bounds<Pixels>) -> Rect {
    Rect::new(
        f32::from(bounds.left()) as f64,
        f32::from(bounds.top()) as f64,
        f32::from(bounds.right()) as f64,
        f32::from(bounds.bottom()) as f64,
    )
}

/// A label on a plate, so the trace cannot obscure it.
fn label(
    text: String,
    at: P,
    centered: bool,
    font_size: Pixels,
    mono: &SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let mut style = window.text_style();
    style.color = rgb(palette::LABEL).into();
    style.font_family = mono.clone();
    let line = window.text_system().shape_line(text.clone().into(), font_size, &[style.to_run(text.len())], None);
    let height = font_size * 1.5;
    let origin = point(px(at.x as f32) - if centered { line.width / 2. } else { px(0.) }, px(at.y as f32));
    window.paint_quad(fill(
        Bounds::new(origin - point(px(2.), px(0.)), size(line.width + px(4.), height)),
        rgb(palette::PLATE),
    ));
    let _ = line.paint(origin, height, TextAlign::Left, None, window, cx);
}

/// Ticks and axis names use the lab's tick size; readouts at the tip are a step larger.
const TICK: f32 = 10.;
const READOUT: f32 = 12.;

pub(super) fn paint_plot(bounds: Bounds<Pixels>, frame: &Frame, window: &mut Window, cx: &mut App) {
    window.paint_quad(fill(bounds, rgb(palette::PLATE)));
    let t = frame.view.around(bounds) * fit(bounds, 900., 600.) * Affine::new([100., 0., 0., -100., 350., 300.]);
    let rect = rect_of(bounds);
    let model_a = t.inverse() * P::new(rect.x0, rect.y1);
    let model_b = t.inverse() * P::new(rect.x1, rect.y0);
    let scale = (t * P::new(1., 0.) - t * P::ZERO).hypot();
    let step = tick_step(scale);
    let xs = ((model_a.x / step).ceil() as i32)..=((model_b.x / step).floor() as i32);
    let ys = ((model_a.y / step).ceil() as i32)..=((model_b.y / step).floor() as i32);
    for i in xs.clone() {
        let x = i as f64 * step;
        stroke(window, &line(t * P::new(x, model_a.y), t * P::new(x, model_b.y)), 1., rgb(palette::GRID));
    }
    for i in ys.clone() {
        let y = i as f64 * step;
        stroke(window, &line(t * P::new(model_a.x, y), t * P::new(model_b.x, y)), 1., rgb(palette::GRID));
    }
    for axis in [
        line(t * P::new(0., model_a.y), t * P::new(0., model_b.y)),
        line(t * P::new(model_a.x, 0.), t * P::new(model_b.x, 0.)),
    ] {
        stroke(window, &clip_to_rect(&axis, rect), 1.5, rgb(palette::AXIS));
    }
    // The grid deforms over the first half of the timeline, then fades behind the trace.
    let fade = ((frame.phase - 0.5) * 10.).clamp(0., 1.);
    for wire in frame.wires.iter() {
        for points in paths(wire, (frame.phase * 2.).min(1.), t, frame.tolerance) {
            let mut path = BezPath::new();
            path.move_to(points[0]);
            for pt in &points[1..] {
                path.line_to(*pt);
            }
            stroke(
                window,
                &clip_to_rect(&path, rect),
                1.,
                hsla(wire.hue, (0.65 - 0.55 * fade) as f32, 0.73, (0.72 - 0.47 * fade) as f32),
            );
            if frame.dots {
                for pt in points {
                    if rect.contains(pt) {
                        dot(window, pt, 1.7, rgb(palette::SAMPLE));
                    }
                }
            }
        }
    }
    let trace = &frame.trace;
    let end = frame.t / TRACE_MAX * TRACE_STEPS as f64;
    if frame.bezier {
        for (i, span) in trace.fitted.spans.iter().enumerate() {
            if frame.s <= span.start {
                break;
            }
            let fraction = ((frame.s - span.start) / (span.end - span.start)).clamp(0., 1.);
            let partial;
            let path = if fraction >= 1. {
                &span.path
            } else {
                partial = span
                    .measured
                    .apply(&PathEffect::new().trim(0. ..fraction).expect("ordered trim"))
                    .expect("bounded trim");
                &partial
            };
            let hue = (0.16 + (trace.fitted.fit.segments()[i].parameter_range.start / TRACE_MAX) as f32 * 2.85) % 1.;
            stroke(window, &clip_to_rect(&(t * path), rect), frame.trace_width, hsla(hue, 0.7, 0.7, 1.));
        }
    }
    if !frame.bezier || frame.compare {
        for i in 0..(end.ceil() as usize).min(TRACE_STEPS) {
            let a = trace.points[i];
            let b = a + (trace.points[i + 1] - a) * (end - i as f64).min(1.);
            let color: Hsla = if frame.bezier {
                hsla(0., 0., 1., 0.3)
            } else {
                hsla((0.16 + i as f32 / TRACE_STEPS as f32 * 2.85) % 1., 0.7, 0.7, 1.)
            };
            stroke(
                window,
                &clip_to_rect(&line(t * a, t * b), rect),
                if frame.bezier { 0.75 } else { frame.trace_width },
                color,
            );
            if frame.compare && i % 32 == 0 && rect.contains(t * a) {
                dot(window, t * a, 1.5, rgb(palette::SAMPLE));
            }
        }
    }
    if frame.phase >= 0.5 {
        paint_tip(frame, t, rect, scale, window, cx);
    }
    // Labels are painted last so the trace cannot obscure them. When an axis leaves the viewport,
    // its scale stays at the nearest edge.
    if rect.width() >= 120. && rect.height() >= 80. {
        let zero = t * P::ZERO;
        let label_y = (zero.y + 6.).clamp(rect.y0 + 24., rect.y1 - 22.);
        let label_x = (zero.x + 7.).clamp(rect.x0 + 7., rect.x1 - 60.);
        let tick = px(TICK);
        for i in xs {
            let x = i as f64 * step;
            let at = t * P::new(x, 0.);
            if at.x > rect.x0 + 28. && at.x < rect.x1 - 75. {
                label(tick_text(x, step), P::new(at.x, label_y), true, tick, &frame.mono, window, cx);
            }
        }
        for i in ys {
            if i == 0 {
                continue;
            }
            let y = i as f64 * step;
            let at = t * P::new(0., y);
            if at.y > rect.y0 + 32. && at.y < rect.y1 - 24. {
                label(
                    format!("{}i", tick_text(y, step)),
                    P::new(label_x, at.y - 9.),
                    false,
                    tick,
                    &frame.mono,
                    window,
                    cx,
                );
            }
        }
        label("Re (x)".into(), P::new(rect.x1 - 62., label_y), false, tick, &frame.mono, window, cx);
        label("Im (y)".into(), P::new(label_x, rect.y0 + 7.), false, tick, &frame.mono, window, cx);
    }
}

/// The drawing tip with its tangent, bend circle, axis projections and zero pulse.
fn paint_tip(frame: &Frame, t: Affine, rect: Rect, scale: f64, window: &mut Window, cx: &mut App) {
    let trace = &frame.trace;
    let current = frame.t;
    let index = (current / TRACE_MAX * TRACE_STEPS as f64).floor() as usize;
    let a = trace.points[index.min(TRACE_STEPS)];
    let b = trace.points[(index + 1).min(TRACE_STEPS)];
    let fraction = (current / TRACE_MAX * TRACE_STEPS as f64).fract();
    let geometry = trace.fitted.measured.geometry_at(frame.s);
    let model_tip = if frame.bezier {
        geometry.as_ref().map(|g| g.location.point).unwrap_or(a)
    } else {
        a + (b - a) * fraction
    };
    let tip = t * model_tip;
    let readout = px(READOUT);
    if frame.inspector
        && let Some(geometry) = &geometry
    {
        let location = &geometry.location;
        if let Some(tangent) = location.tangent {
            let direction = (t * (location.point + tangent) - t * location.point).normalize();
            stroke(
                window,
                &clip_to_rect(&line(tip - direction * 42., tip + direction * 42.), rect),
                1.5,
                rgb(palette::TANGENT),
            );
            if let Some(k) = geometry.curvature {
                let radius = 1. / k.abs();
                if k.abs() > 1e-6
                    && radius * scale < 2000.
                    && let Some(normal) = geometry.normal
                {
                    let center = location.point + normal / k;
                    let circle = circle_path(center, radius, 0.25 / scale);
                    stroke(window, &clip_to_rect(&(t * &circle), rect), 1., hsla(0.8, 0.65, 0.75, 0.65));
                    stroke(
                        window,
                        &clip_to_rect(&line(t * location.point, t * center), rect),
                        1.,
                        hsla(0.8, 0.65, 0.75, 0.4),
                    );
                }
                label(
                    format!("κ = {k:.3} · radius = {radius:.3}"),
                    P::new(rect.x0 + 10., rect.y1 - 26.),
                    false,
                    readout,
                    &frame.mono,
                    window,
                    cx,
                );
            } else {
                label(
                    "Curvature undefined at stationary point".into(),
                    P::new(rect.x0 + 10., rect.y1 - 26.),
                    false,
                    readout,
                    &frame.mono,
                    window,
                    cx,
                );
            }
        }
    }
    if frame.tip_guides {
        let origin = t * P::ZERO;
        let mut guide = BezPath::new();
        guide.move_to(P::new(origin.x, tip.y));
        guide.line_to(tip);
        guide.line_to(P::new(tip.x, origin.y));
        stroke(window, &clip_to_rect(&guide, rect), 1., hsla(0.14, 0.65, 0.7, 0.55));
        // A small square corner makes the orthogonal projection readable without depending on the
        // curve's tangent.
        if (origin.x - tip.x).abs() > 10. && (origin.y - tip.y).abs() > 10. {
            let dx = (origin.x - tip.x).signum() * 7.;
            let dy = (origin.y - tip.y).signum() * 7.;
            let mut corner = BezPath::new();
            corner.move_to(P::new(tip.x + dx, tip.y));
            corner.line_to(P::new(tip.x + dx, tip.y + dy));
            corner.line_to(P::new(tip.x, tip.y + dy));
            stroke(window, &clip_to_rect(&corner, rect), 1., rgb(palette::TIP));
        }
    }
    if rect.contains(tip) {
        handle(window, tip, 4., rgb(palette::TIP));
    }
    if let Some(zero) = trace.zeros.iter().rev().find(|zero| **zero <= current) {
        let age = current - zero;
        let origin = t * P::ZERO;
        if age < 2. && rect.contains(origin) {
            let fade = (1. - age / 2.) as f32;
            let radius = if frame.reduce_motion { 8. } else { 8. + age as f32 * 14. };
            dot(window, origin, radius, hsla(0.14, 0.9, 0.6, fade * 0.25));
            dot(window, origin, 4., hsla(0.14, 0.9, 0.8, fade));
            label(
                format!("ζ = 0 · t ≈ {zero:.3}"),
                P::new(origin.x + 12., origin.y - 28.),
                false,
                readout,
                &frame.mono,
                window,
                cx,
            );
        }
    }
}

/// Where the inset's source line sits: its plot rectangle inside the inset's bounds.
pub(super) fn inset_plot(bounds: Bounds<Pixels>) -> (f64, f64, f64, f64) {
    let left = f32::from(bounds.left()) as f64 + 26.;
    let right = f32::from(bounds.right()) as f64 - 18.;
    let top = f32::from(bounds.top()) as f64 + 46.;
    let bottom = f32::from(bounds.bottom()) as f64 - 37.;
    (left, right, top, bottom)
}

pub(super) fn paint_inset(bounds: Bounds<Pixels>, inset: &Inset, window: &mut Window, cx: &mut App) {
    window.paint_quad(fill(bounds, rgb(palette::PLATE)));
    let (left, right, top, bottom) = inset_plot(bounds);
    let source_point = |x: f64, t: f64| P::new(left + (right - left) * x, bottom - (bottom - top) * t / TRACE_MAX);
    let tick = px(TICK);
    for i in 0..=4 {
        let x = i as f64 / 4.;
        stroke(window, &line(source_point(x, 0.), source_point(x, TRACE_MAX)), 1., rgb(palette::INSET_GRID));
        let v = i as f64 * 30.;
        stroke(window, &line(source_point(0., v), source_point(1., v)), 1., rgb(palette::INSET_GRID));
        label(
            format!("{v:.0}"),
            P::new(left - 24., source_point(0., v).y - 8.),
            false,
            tick,
            &inset.mono,
            window,
            cx,
        );
    }
    stroke(window, &line(source_point(0.5, 0.), source_point(0.5, TRACE_MAX)), 1., rgb(palette::INSET_CRITICAL));
    stroke(
        window,
        &line(source_point(inset.sigma, 0.), source_point(inset.sigma, TRACE_MAX)),
        inset.source_width,
        rgb(palette::SOURCE_LINE),
    );
    if inset.phase >= 0.5 {
        handle(window, source_point(inset.sigma, inset.t), 4., rgb(palette::TIP));
    }
    let readout = px(READOUT);
    label("Source s = σ + it".into(), P::new(left - 17., top - 39.), false, readout, &inset.mono, window, cx);
    label(
        format!("σ = {:.3}   t = {:.1}", inset.sigma, inset.t),
        P::new(left - 17., top - 20.),
        false,
        tick,
        &inset.mono,
        window,
        cx,
    );
    for (x, text) in [(0., "0"), (0.5, "½"), (1., "1")] {
        label(text.into(), P::new(source_point(x, 0.).x, bottom + 3.), true, tick, &inset.mono, window, cx);
    }
    label(
        "Drag line left / right".into(),
        P::new(left - 17., bottom + 20.),
        false,
        tick,
        &inset.mono,
        window,
        cx,
    );
}

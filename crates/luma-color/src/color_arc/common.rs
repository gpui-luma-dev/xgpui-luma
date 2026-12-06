#![allow(dead_code)]

use crate::style::Size;
use gpui::{Bounds, Pixels, Point, px};
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub(crate) struct ArcGeometry {
    pub center_x: f32,
    pub center_y: f32,
    pub outer_radius: f32,
    pub inner_radius: f32,
    pub track_radius: f32,
}

/// One end of the arc's band, beyond its start or end angle (#545): a half rounded rectangle as wide as the band and
/// reaching half its width past the angle, with its two far corners rounded. A radius of half the width is the
/// round end the arc always had; zero squares it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EndCap {
    /// Where the band's middle meets the end angle.
    pub center: (f32, f32),
    /// The unit direction out of the band, along it.
    pub outward: (f32, f32),
    /// The unit direction away from the arc's center.
    pub radial: (f32, f32),
    /// Half the band's width, and the far corners' radius (at most `half`).
    pub half: f32,
    pub radius: f32,
}

impl EndCap {
    /// The end at `turn` of a band centered on the circle of `track_radius` around `center`: `at_end` is the end
    /// angle (the band runs to it), otherwise the start angle (the band runs from it).
    pub(crate) fn new(center: (f32, f32), track_radius: f32, turn: f32, at_end: bool, width: f32, radius: f32) -> Self {
        let theta = turn_to_theta(turn.rem_euclid(1.0));
        let radial = (theta.cos(), theta.sin());
        let along = (-radial.1, radial.0);
        let half = (width * 0.5).max(0.0);
        Self {
            center: (center.0 + track_radius * radial.0, center.1 + track_radius * radial.1),
            outward: if at_end { along } else { (-along.0, -along.1) },
            radial,
            half,
            radius: radius.clamp(0.0, half),
        }
    }

    /// `point` in the cap's frame: how far past the end angle, and how far off the band's middle.
    fn local(&self, point: (f32, f32)) -> (f32, f32) {
        let d = (point.0 - self.center.0, point.1 - self.center.1);
        (d.0 * self.outward.0 + d.1 * self.outward.1, d.0 * self.radial.0 + d.1 * self.radial.1)
    }

    /// Whether `point` is in the cap (past the end angle, inside the rounded corners).
    pub(crate) fn contains(&self, point: (f32, f32)) -> bool {
        let (u, v) = self.local(point);
        if u < 0.0 || u > self.half || v.abs() > self.half {
            return false;
        }
        let corner = self.half - self.radius;
        let (cu, cv) = ((u - corner).max(0.0), (v.abs() - corner).max(0.0));
        cu * cu + cv * cv <= self.radius * self.radius + 1e-4
    }

    /// The cap's outline, starting `overlap` back inside the band so it joins the band without a seam; each
    /// rounded corner in `steps` segments.
    pub(crate) fn outline(&self, overlap: f32, steps: usize) -> Vec<(f32, f32)> {
        let (h, r) = (self.half, self.radius);
        let corner = h - r;
        let mut local = vec![(-overlap, -h), (corner, -h)];
        let steps = if r > 0.0 { steps.max(1) } else { 0 };
        // The far corner nearer the center (v < 0), then the outer one (v > 0).
        for i in 1..=steps {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            local.push((corner + r * a.cos(), -corner + r * a.sin()));
        }
        if steps == 0 {
            local.push((h, -h));
            local.push((h, h));
        } else {
            local.push((h, corner));
        }
        for i in 1..=steps {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            local.push((corner + r * a.cos(), corner + r * a.sin()));
        }
        local.push((-overlap, h));
        local
            .into_iter()
            .map(|(u, v)| {
                (
                    self.center.0 + u * self.outward.0 + v * self.radial.0,
                    self.center.1 + u * self.outward.1 + v * self.radial.1,
                )
            })
            .collect()
    }
}

pub(crate) fn size_px(size: Size) -> f32 {
    match size {
        Size::XSmall => 140.0,
        Size::Small => 180.0,
        Size::Medium => 220.0,
        Size::Large => 280.0,
        Size::Size(px) => px.as_f32(),
    }
}

pub(crate) fn normalize_turn(turn: f32) -> f32 {
    turn.rem_euclid(1.0)
}

pub(crate) fn start_turns(start_degrees: f32) -> f32 {
    normalize_turn(start_degrees / 360.0)
}

pub(crate) fn sweep_turns(sweep_degrees: f32) -> f32 {
    (sweep_degrees / 360.0).clamp(0.0, 1.0)
}

pub(crate) fn value_percent(value: f32, range: std::ops::Range<f32>) -> f32 {
    let range_span = range.end - range.start;
    if range_span.abs() <= f32::EPSILON {
        return 0.0;
    }

    ((value - range.start) / range_span).clamp(0.0, 1.0)
}

pub(crate) fn effective_position(
    value_percent: f32,
    interaction_position: Option<f32>,
    value_to_position: impl Fn(f32) -> f32,
    position_to_value: impl Fn(f32) -> f32,
) -> f32 {
    let mut resolved = value_to_position(value_percent);
    if let Some(position) = interaction_position {
        let mapped = position_to_value(position);
        if (mapped - value_percent).abs() <= 0.001 {
            resolved = position;
        }
    }
    resolved
}

pub(crate) fn value_from_position(
    position: f32,
    range: std::ops::Range<f32>,
    step: Option<f32>,
    position_to_value_percent: impl Fn(f32) -> f32,
) -> f32 {
    let range_span = range.end - range.start;
    let pct = position_to_value_percent(position);
    let mut value = range.start + range_span * pct;
    if let Some(step) = step {
        let step = step.abs();
        if step > f32::EPSILON {
            value = range.start + ((value - range.start) / step).round() * step;
        }
    }
    value.clamp(range.start.min(range.end), range.end.max(range.start))
}

pub(crate) fn arc_geometry(bounds: Bounds<Pixels>, arc_thickness: f32) -> Option<ArcGeometry> {
    if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
        return None;
    }

    let width: f32 = bounds.size.width.into();
    let height: f32 = bounds.size.height.into();
    let origin_x: f32 = bounds.origin.x.into();
    let origin_y: f32 = bounds.origin.y.into();
    let center_x = origin_x + width / 2.0;
    let center_y = origin_y + height / 2.0;
    let outer_radius = width.min(height) / 2.0;
    let inner_radius = (outer_radius - arc_thickness).max(0.0);
    let track_radius = (outer_radius - arc_thickness / 2.0).max(0.0);

    Some(ArcGeometry { center_x, center_y, outer_radius, inner_radius, track_radius })
}

pub(crate) fn pointer_to_turn(bounds: Bounds<Pixels>, pointer: Point<Pixels>) -> Option<f32> {
    let geometry = arc_geometry(bounds, 0.0)?;
    Some(pointer_to_turn_from_center(pointer, geometry.center_x, geometry.center_y))
}

fn pointer_to_turn_from_center(pointer: Point<Pixels>, center_x: f32, center_y: f32) -> f32 {
    let pointer_x: f32 = pointer.x.into();
    let pointer_y: f32 = pointer.y.into();
    let dx = pointer_x - center_x;
    let dy = pointer_y - center_y;
    let theta = dy.atan2(dx);
    let unit = (theta / TAU).rem_euclid(1.0);
    (0.25 + unit).rem_euclid(1.0)
}

pub(crate) fn turn_to_theta(turn: f32) -> f32 {
    (normalize_turn(turn) - 0.25) * TAU
}

fn angular_distance_turn(a: f32, b: f32) -> f32 {
    let delta = (normalize_turn(a) - normalize_turn(b)).abs();
    delta.min(1.0 - delta)
}

pub(crate) fn arc_contains_turn(turn: f32, arc_start_turn: f32, arc_sweep_turn: f32) -> bool {
    if arc_sweep_turn >= 1.0 {
        return true;
    }
    if arc_sweep_turn <= f32::EPSILON {
        return false;
    }
    let delta = (normalize_turn(turn) - normalize_turn(arc_start_turn)).rem_euclid(1.0);
    delta <= arc_sweep_turn
}

pub(crate) fn project_turn_to_arc(turn: f32, arc_start_turn: f32, arc_sweep_turn: f32) -> f32 {
    if arc_contains_turn(turn, arc_start_turn, arc_sweep_turn) {
        return normalize_turn(turn);
    }

    if arc_sweep_turn <= f32::EPSILON {
        return normalize_turn(arc_start_turn);
    }

    let start = normalize_turn(arc_start_turn);
    let end = normalize_turn(arc_start_turn + arc_sweep_turn);

    let to_start = angular_distance_turn(turn, start);
    let to_end = angular_distance_turn(turn, end);
    if to_start <= to_end { start } else { end }
}

pub(crate) fn turn_to_position(turn: f32, arc_start_turn: f32, arc_sweep_turn: f32) -> f32 {
    if arc_sweep_turn <= f32::EPSILON {
        return 0.0;
    }
    ((normalize_turn(turn) - normalize_turn(arc_start_turn)).rem_euclid(1.0) / arc_sweep_turn).clamp(0.0, 1.0)
}

pub(crate) fn position_to_turn(position: f32, arc_start_turn: f32, arc_sweep_turn: f32) -> f32 {
    (normalize_turn(arc_start_turn) + position.clamp(0.0, 1.0) * arc_sweep_turn).rem_euclid(1.0)
}

pub(crate) fn pointer_to_arc_position(
    bounds: Bounds<Pixels>,
    pointer: Point<Pixels>,
    arc_start_turn: f32,
    arc_sweep_turn: f32,
    reversed: bool,
) -> Option<f32> {
    if arc_sweep_turn <= f32::EPSILON {
        return None;
    }

    let turn = pointer_to_turn(bounds, pointer)?;
    let clamped_turn = project_turn_to_arc(turn, arc_start_turn, arc_sweep_turn);
    let mut position = turn_to_position(clamped_turn, arc_start_turn, arc_sweep_turn);
    if reversed {
        position = 1.0 - position;
    }
    Some(position)
}

pub(crate) fn thumb_top_left(geometry: ArcGeometry, turn: f32, thumb_size: f32) -> (f32, f32) {
    let theta = turn_to_theta(turn);
    let center_x = geometry.center_x + geometry.track_radius * theta.cos();
    let center_y = geometry.center_y + geometry.track_radius * theta.sin();
    let half = thumb_size / 2.0;
    (center_x - half, center_y - half)
}

pub(crate) fn pointer_in_thumb_box(pointer: Point<Pixels>, geometry: ArcGeometry, turn: f32, thumb_size: f32) -> bool {
    let theta = turn_to_theta(turn);
    let thumb_center_x = geometry.center_x + geometry.track_radius * theta.cos();
    let thumb_center_y = geometry.center_y + geometry.track_radius * theta.sin();
    let half = thumb_size / 2.0;
    let pointer_x: f32 = pointer.x.into();
    let pointer_y: f32 = pointer.y.into();
    pointer_x >= thumb_center_x - half
        && pointer_x <= thumb_center_x + half
        && pointer_y >= thumb_center_y - half
        && pointer_y <= thumb_center_y + half
}

pub(crate) fn pointer_hits_arc_target(
    pointer: Point<Pixels>,
    geometry: ArcGeometry,
    arc_start_turn: f32,
    arc_sweep_turn: f32,
    thumb_turn: f32,
    thumb_size: f32,
) -> bool {
    let pointer_x: f32 = pointer.x.into();
    let pointer_y: f32 = pointer.y.into();
    let dx = pointer_x - geometry.center_x;
    let dy = pointer_y - geometry.center_y;
    let radius = (dx * dx + dy * dy).sqrt();

    let on_ring = radius >= geometry.inner_radius && radius <= geometry.outer_radius;
    let turn = pointer_to_turn_from_center(pointer, geometry.center_x, geometry.center_y);
    let on_arc = on_ring && arc_contains_turn(turn, arc_start_turn, arc_sweep_turn);

    on_arc || pointer_in_thumb_box(pointer, geometry, thumb_turn, thumb_size)
}

#[cfg(test)]
mod end_cap_tests {
    use super::EndCap;

    #[test]
    fn an_end_cap_rounds_its_far_corners_by_its_radius() {
        // A band 20 wide on a circle of radius 100 around the origin, ending at the top (turn 0). The band runs
        // clockwise, so past its end is to the right; away from the center is up.
        let cap = |radius| EndCap::new((0.0, 0.0), 100.0, 0.0, true, 20.0, radius);
        let square = cap(0.0);
        assert!(square.center.0.abs() < 1e-4 && (square.center.1 + 100.0).abs() < 1e-4, "{:?}", square.center);
        assert!((square.outward.0 - 1.0).abs() < 1e-4 && (square.radial.1 + 1.0).abs() < 1e-4);
        // The start of the same band points the other way.
        assert!((EndCap::new((0.0, 0.0), 100.0, 0.0, false, 20.0, 0.0).outward.0 + 1.0).abs() < 1e-4);
        // (past the end, off the band's middle) → in the cap when square, at radius 4, and round?
        let cases = [
            ((5.0, 0.0), [true, true, true]),
            ((9.5, 9.5), [true, false, false]),
            ((9.0, -7.0), [true, true, false]),
            ((1.0, 9.0), [true, true, true]),
            ((-2.0, 0.0), [false, false, false]),
            ((11.0, 0.0), [false, false, false]),
        ];
        for ((past, off), expected) in cases {
            let point = (past, -100.0 - off);
            for (radius, inside) in [0.0, 4.0, 10.0].into_iter().zip(expected) {
                assert_eq!(cap(radius).contains(point), inside, "({past}, {off}) at radius {radius}");
            }
        }
        // A radius past half the band is round, and the outline has each corner's segments.
        assert_eq!(cap(30.0).radius, 10.0);
        assert_eq!(cap(4.0).outline(0.5, 4).len(), 2 + 4 + 1 + 4 + 1);
        assert_eq!(square.outline(0.5, 4).len(), 2 + 2 + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-5, "expected {a} ~= {b}, delta={}", (a - b).abs());
    }

    fn unit_bounds() -> Bounds<Pixels> {
        Bounds { origin: point(px(0.0), px(0.0)), size: size(px(100.0), px(100.0)) }
    }

    #[test]
    fn pointer_to_turn_maps_cardinal_directions() {
        let bounds = unit_bounds();
        let top = pointer_to_turn(bounds, point(px(50.0), px(0.0))).unwrap();
        let right = pointer_to_turn(bounds, point(px(100.0), px(50.0))).unwrap();
        let bottom = pointer_to_turn(bounds, point(px(50.0), px(100.0))).unwrap();
        let left = pointer_to_turn(bounds, point(px(0.0), px(50.0))).unwrap();

        approx_eq(top, 0.0);
        approx_eq(right, 0.25);
        approx_eq(bottom, 0.5);
        approx_eq(left, 0.75);
    }

    #[test]
    fn project_turn_to_arc_clamps_to_nearest_endpoint() {
        let start = 0.0;
        let sweep = 0.5;

        approx_eq(project_turn_to_arc(0.25, start, sweep), 0.25);
        approx_eq(project_turn_to_arc(0.75, start, sweep), 0.0);
        approx_eq(project_turn_to_arc(0.9, start, sweep), 0.0);
    }

    #[test]
    fn pointer_to_arc_position_respects_reversed() {
        let bounds = unit_bounds();
        let start = 0.0;
        let sweep = 0.5;

        let pos = pointer_to_arc_position(bounds, point(px(100.0), px(50.0)), start, sweep, false).unwrap();
        approx_eq(pos, 0.5);

        let reversed = pointer_to_arc_position(bounds, point(px(100.0), px(50.0)), start, sweep, true).unwrap();
        approx_eq(reversed, 0.5);
    }
}

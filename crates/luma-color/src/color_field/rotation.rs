//! Rotating a color field (#545): a turn of its whole picture about the center of its box.
//!
//! A field's domain and color model are defined in *field space*, the unit square `uv` the box maps onto. A
//! rotation sits between that space and the box (*screen space*): the pointer, the thumb, the arrow keys and every
//! painter move between the two with [`PlacedRotation::to_field`] and [`PlacedRotation::to_screen`], so the domain and
//! the model never know they are turned. Any domain can rotate, because the rotated picture is fitted from the
//! domain's own outline.
//!
//! The turn is a true rotation of the picture on screen, so it is made in pixels, not in `uv` (a box that isn't
//! square would shear the picture otherwise). Positive angles turn clockwise.

use super::domain::FieldDomain2D;

/// How far a field's picture is turned about its box's center, in degrees clockwise, always in `[0, 360)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldRotation {
    degrees: f32,
}

impl FieldRotation {
    /// No rotation.
    pub const NONE: Self = Self { degrees: 0.0 };

    /// A turn of `degrees` clockwise, wrapped into `[0, 360)`. A value that is not finite is no rotation.
    pub fn from_degrees(degrees: f32) -> Self {
        if !degrees.is_finite() {
            return Self::NONE;
        }
        let wrapped = degrees.rem_euclid(360.0);
        // `rem_euclid` of a tiny negative angle rounds up to exactly one turn.
        Self { degrees: if wrapped >= 360.0 { 0.0 } else { wrapped } }
    }

    /// The turn in degrees clockwise, in `[0, 360)`.
    pub fn degrees(self) -> f32 {
        self.degrees
    }

    /// Whether the picture is not turned at all.
    pub fn is_identity(self) -> bool {
        self.degrees == 0.0
    }

    /// This rotation for `domain` drawn in a box of `size` pixels (width, height): the turn, and the scale the
    /// turned picture shrinks by to stay inside the box. A box with no area has no rotation.
    pub(crate) fn placed(self, domain: &dyn FieldDomain2D, size: (f32, f32)) -> PlacedRotation {
        let (width, height) = size;
        if self.is_identity() || !(width > 0.0 && height > 0.0) {
            return PlacedRotation::IDENTITY;
        }
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        // The turned outline's reach from the center, in pixels, on each axis.
        let (mut reach_x, mut reach_y) = (0.0_f32, 0.0_f32);
        for (u, v) in domain.outline_points() {
            let (x, y) = ((u - 0.5) * width, (v - 0.5) * height);
            reach_x = reach_x.max((x * cos - y * sin).abs());
            reach_y = reach_y.max((x * sin + y * cos).abs());
        }
        let fit = |half_box: f32, reach: f32| {
            if reach > f32::EPSILON {
                half_box / reach
            } else {
                f32::INFINITY
            }
        };
        let scale = fit(width * 0.5, reach_x).min(fit(height * 0.5, reach_y)).min(1.0);
        PlacedRotation { cos, sin, scale, size, identity: false }
    }
}

/// A [`FieldRotation`] placed on a domain and a box: the maps between field space and screen space, both in
/// normalized `uv`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedRotation {
    cos: f32,
    sin: f32,
    /// The factor the turned picture is shrunk by (at most 1) to fit the box.
    scale: f32,
    /// The box in pixels.
    size: (f32, f32),
    identity: bool,
}

impl PlacedRotation {
    /// The map that changes nothing.
    pub(crate) const IDENTITY: Self = Self { cos: 1.0, sin: 0.0, scale: 1.0, size: (1.0, 1.0), identity: true };

    pub(crate) fn is_identity(&self) -> bool {
        self.identity
    }

    /// The point of the field's own picture that is drawn at `screen` (the box's `uv`).
    pub(crate) fn to_field(&self, screen: (f32, f32)) -> (f32, f32) {
        if self.identity {
            return screen;
        }
        let (width, height) = self.size;
        let (x, y) = ((screen.0 - 0.5) * width, (screen.1 - 0.5) * height);
        // Undo the turn, then the shrink.
        let (x, y) = ((x * self.cos + y * self.sin) / self.scale, (y * self.cos - x * self.sin) / self.scale);
        (x / width + 0.5, y / height + 0.5)
    }

    /// Where the field's `field` point is drawn in the box (its `uv`).
    pub(crate) fn to_screen(&self, field: (f32, f32)) -> (f32, f32) {
        if self.identity {
            return field;
        }
        let (width, height) = self.size;
        let (x, y) = ((field.0 - 0.5) * width * self.scale, (field.1 - 0.5) * height * self.scale);
        let (x, y) = (x * self.cos - y * self.sin, x * self.sin + y * self.cos);
        (x / width + 0.5, y / height + 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_field::{CircleDomain, RectDomain, TriangleDomain};

    const SQUARE: (f32, f32) = (200.0, 200.0);

    fn assert_near(actual: (f32, f32), expected: (f32, f32), context: &str) {
        assert!(
            (actual.0 - expected.0).abs() < 1e-4 && (actual.1 - expected.1).abs() < 1e-4,
            "{context}: {actual:?} vs {expected:?}"
        );
    }

    #[test]
    fn angles_wrap_into_one_turn_and_junk_is_no_rotation() {
        for (input, expected) in [
            (0.0, 0.0),
            (90.0, 90.0),
            (360.0, 0.0),
            (450.0, 90.0),
            (-90.0, 270.0),
            (-1e-9, 0.0),
            (f32::NAN, 0.0),
            (f32::INFINITY, 0.0),
        ] {
            assert_eq!(FieldRotation::from_degrees(input).degrees(), expected, "{input}");
        }
        assert!(FieldRotation::from_degrees(720.0).is_identity());
        assert!(!FieldRotation::from_degrees(1.0).is_identity());
    }

    #[test]
    fn a_quarter_turn_moves_each_corner_one_corner_clockwise() {
        let turned = FieldRotation::from_degrees(90.0).placed(&RectDomain, SQUARE);
        // The field's top-left is drawn top-right, its top-right bottom-right, and so on.
        for (field, screen) in [
            ((0.0, 0.0), (1.0, 0.0)),
            ((1.0, 0.0), (1.0, 1.0)),
            ((1.0, 1.0), (0.0, 1.0)),
            ((0.0, 1.0), (0.0, 0.0)),
            ((0.5, 0.5), (0.5, 0.5)),
        ] {
            assert_near(turned.to_screen(field), screen, "to_screen");
            assert_near(turned.to_field(screen), field, "to_field");
        }
    }

    #[test]
    fn the_two_maps_undo_each_other_at_any_angle_domain_and_box() {
        let domains: [(&str, Box<dyn FieldDomain2D>); 3] = [
            ("rect", Box::new(RectDomain)),
            ("triangle", Box::new(TriangleDomain::up())),
            ("circle", Box::new(CircleDomain)),
        ];
        for (name, domain) in &domains {
            for size in [SQUARE, (240.0, 180.0), (90.0, 300.0)] {
                for degrees in [1.0, 30.0, 45.0, 90.0, 133.0, 270.0, 359.0] {
                    let placed = FieldRotation::from_degrees(degrees).placed(domain.as_ref(), size);
                    for uv in [(0.0, 0.0), (0.3, 0.8), (0.5, 0.5), (1.0, 0.2)] {
                        assert_near(placed.to_screen(placed.to_field(uv)), uv, &format!("{name} {size:?} {degrees}°"));
                    }
                }
            }
        }
    }

    #[test]
    fn the_turned_picture_always_fits_its_box() {
        let domains: [(&str, Box<dyn FieldDomain2D>); 3] = [
            ("rect", Box::new(RectDomain)),
            ("triangle", Box::new(TriangleDomain::up())),
            ("circle", Box::new(CircleDomain)),
        ];
        for (name, domain) in &domains {
            for size in [SQUARE, (240.0, 180.0)] {
                for degrees in (0..360).step_by(15) {
                    let placed = FieldRotation::from_degrees(degrees as f32).placed(domain.as_ref(), size);
                    for point in domain.outline_points() {
                        let (u, v) = placed.to_screen(point);
                        assert!(
                            (-1e-3..=1.0 + 1e-3).contains(&u) && (-1e-3..=1.0 + 1e-3).contains(&v),
                            "{name} {size:?} {degrees}°: {point:?} is drawn at ({u}, {v})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_picture_shrinks_only_as_far_as_it_must() {
        /// A turned domain in a box, and the scale that just fits it.
        struct Fit {
            name: &'static str,
            domain: Box<dyn FieldDomain2D>,
            size: (f32, f32),
            degrees: f32,
            scale: f32,
        }
        let fit =
            |name, domain: Box<dyn FieldDomain2D>, size, degrees, scale| Fit { name, domain, size, degrees, scale };
        for case in [
            fit("square at 45°", Box::new(RectDomain), SQUARE, 45.0, std::f32::consts::FRAC_1_SQRT_2),
            fit("square at 90°", Box::new(RectDomain), SQUARE, 90.0, 1.0),
            fit("circle at 33°", Box::new(CircleDomain), SQUARE, 33.0, 1.0),
            fit("wide box at 90°", Box::new(RectDomain), (240.0, 120.0), 90.0, 0.5),
            fit("triangle at 180°", Box::new(TriangleDomain::up()), SQUARE, 180.0, 1.0),
        ] {
            let placed = FieldRotation::from_degrees(case.degrees).placed(case.domain.as_ref(), case.size);
            assert!((placed.scale - case.scale).abs() < 2e-3, "{}: {} vs {}", case.name, placed.scale, case.scale);
        }
    }

    #[test]
    fn no_rotation_and_an_empty_box_change_nothing() {
        for placed in [
            FieldRotation::NONE.placed(&RectDomain, SQUARE),
            FieldRotation::from_degrees(40.0).placed(&RectDomain, (0.0, 50.0)),
        ] {
            assert!(placed.is_identity());
            assert_eq!(placed.to_field((0.2, 0.7)), (0.2, 0.7));
            assert_eq!(placed.to_screen((0.2, 0.7)), (0.2, 0.7));
        }
    }
}

use std::f32::consts::{FRAC_PI_2, TAU};

use gpui::Hsla;

/// The dial, ring thickness and thumb size a ring draws with before its template resolves the `.lss`: the
/// `.lss`'s own base values.
const DEFAULT_DIAL_SIZE: f32 = 220.0;
const DEFAULT_RING_THICKNESS: f32 = 20.0;
const DEFAULT_THUMB_SIZE: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub struct ColorRingTrackContext {
    /// The dial's diameter in place of the `.lss` `dial_size`.
    pub dial_size: Option<f32>,
    /// The ring's thickness in place of the `.lss` `ring_thickness`.
    pub ring_thickness: Option<f32>,
    /// The thumb's diameter in place of the `.lss` `thumb_size`.
    pub thumb_size: Option<f32>,
    pub reversed: bool,
    pub range: std::ops::Range<f32>,
    pub rotation_degrees: f32,
    pub allow_inner_target: bool,
    pub ring_inner_border: bool,
    pub ring_outer_border: bool,
    /// Both edges' color in place of the `.lss` `outer_edge` and `inner_edge` borders.
    pub ring_border_color: Option<Hsla>,
}

impl Default for ColorRingTrackContext {
    fn default() -> Self {
        Self {
            dial_size: None,
            ring_thickness: None,
            thumb_size: None,
            reversed: false,
            range: 0.0..1.0,
            rotation_degrees: 0.0,
            allow_inner_target: false,
            ring_inner_border: true,
            ring_outer_border: true,
            ring_border_color: None,
        }
    }
}

impl ColorRingTrackContext {
    pub fn size_px(&self) -> f32 {
        self.dial_size.unwrap_or(DEFAULT_DIAL_SIZE).max(1.0)
    }

    pub fn ring_thickness_px(&self) -> f32 {
        self.ring_thickness.unwrap_or(DEFAULT_RING_THICKNESS).max(1.0)
    }

    pub fn thumb_size_px(&self) -> f32 {
        self.thumb_size.unwrap_or(DEFAULT_THUMB_SIZE).max(1.0)
    }

    pub fn rotation_turns(&self) -> f32 {
        self.rotation_degrees.rem_euclid(360.0) / 360.0
    }

    pub fn angle_range(&self) -> (f32, f32) {
        let start = self.rotation_turns() * TAU - FRAC_PI_2;
        (start, start + TAU)
    }
}

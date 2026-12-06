use std::f32::consts::TAU;

use gpui::Hsla;

use crate::style::active_color_control_theme;

/// The edge width the renderers draw before the template gives them the `.lss` one.
const DEFAULT_EDGE_WIDTH: f32 = 1.6;

use super::common::{start_turns, sweep_turns};

/// The dial, arc thickness and thumb size an arc draws with before its template resolves the `.lss`: the `.lss`'s
/// own base values.
const DEFAULT_DIAL_SIZE: f32 = 220.0;
const DEFAULT_ARC_THICKNESS: f32 = 20.0;
const DEFAULT_THUMB_SIZE: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub struct ColorArcTrackContext {
    pub start_degrees: f32,
    pub sweep_degrees: f32,
    /// The arc's thickness in place of the `.lss` `arc_thickness`.
    pub arc_thickness: Option<f32>,
    /// The dial's diameter in place of the `.lss` `dial_size`.
    pub dial_size: Option<f32>,
    pub reversed: bool,
    /// The thumb's diameter in place of the `.lss` `thumb_size`.
    pub thumb_size: Option<f32>,
    /// The edge's color in place of the `.lss` `edge` border; the template sets the resolved one.
    pub border_color: Option<Hsla>,
    /// The edge's width; the template sets the `.lss` `edge` border width.
    pub border_width: Option<f32>,
    /// The radius of the far corners of the band's ends in place of the `.lss` track `radius` (half the thickness
    /// is round, zero square); the template sets the resolved one.
    pub end_radius: Option<f32>,
    pub range: std::ops::Range<f32>,
}

impl Default for ColorArcTrackContext {
    fn default() -> Self {
        Self {
            start_degrees: 0.0,
            sweep_degrees: 180.0,
            arc_thickness: None,
            dial_size: None,
            reversed: false,
            thumb_size: None,
            border_color: None,
            border_width: None,
            end_radius: None,
            range: 0.0..1.0,
        }
    }
}

impl ColorArcTrackContext {
    pub fn start_turns(&self) -> f32 {
        start_turns(self.start_degrees)
    }

    pub fn sweep_turns(&self) -> f32 {
        sweep_turns(self.sweep_degrees)
    }

    pub fn dial_size_px(&self) -> f32 {
        self.dial_size.unwrap_or(DEFAULT_DIAL_SIZE).max(1.0)
    }

    pub fn arc_thickness_px(&self) -> f32 {
        self.arc_thickness.unwrap_or(DEFAULT_ARC_THICKNESS).max(1.0)
    }

    pub fn thumb_size_px(&self) -> f32 {
        self.thumb_size.unwrap_or(DEFAULT_THUMB_SIZE).max(1.0)
    }
}

impl ColorArcTrackContext {
    /// The radius of the far corners of the band's ends: round until the template resolves the `.lss`, and at
    /// most half the thickness.
    pub fn end_radius_px(&self) -> f32 {
        let half = self.arc_thickness_px() * 0.5;
        self.end_radius.unwrap_or(half).clamp(0.0, half)
    }

    /// The edge the renderers outline the arc with: its color (the active theme's border until the template
    /// resolves the `.lss`) and width.
    pub fn edge(&self) -> (Hsla, f32) {
        let color = self.border_color.unwrap_or_else(|| active_color_control_theme().border);
        (color, self.border_width.unwrap_or(DEFAULT_EDGE_WIDTH).max(0.0))
    }
}

pub fn arc_angle_range(start_degrees: f32, sweep_degrees: f32) -> (f32, f32) {
    let start_turn = start_degrees / 360.0;
    let end_turn = start_turn + sweep_degrees / 360.0;
    (turn_to_angle(start_turn), turn_to_angle(end_turn))
}

pub fn turn_to_angle(turn: f32) -> f32 {
    (turn - 0.25) * TAU
}

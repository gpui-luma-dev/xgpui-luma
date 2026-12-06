use gpui::{AbsoluteLength, CornersRefinement};

use xgpui_luma::controls::slider::SliderOrientation;

use super::types::{Axis, ColorInterpolation};

#[derive(Clone, Debug)]
pub struct ColorSliderTrackContext {
    pub range: std::ops::Range<f32>,
    pub reversed: bool,
    pub axis: Axis,
    pub interpolation: ColorInterpolation,
    pub corner_radii: CornersRefinement<AbsoluteLength>,
    pub theme_is_dark: bool,
}

impl ColorSliderTrackContext {
    /// Whether the painters lay the track's colors out against the screen's start (left, top): a horizontal track
    /// starts at the left and a vertical one at the bottom (a vertical slider's top is its largest value, as the
    /// pointer and the SDK's own templates have it), so only `reversed` flips a horizontal one and only it
    /// *un*-flips a vertical one. Looking up the color at a value is not about the screen, so it ignores this.
    pub fn paint_reversed(&self) -> bool {
        self.reversed != (self.axis == Axis::Vertical)
    }

    pub fn orientation(&self) -> SliderOrientation {
        match self.axis {
            Axis::Horizontal => SliderOrientation::Horizontal,
            Axis::Vertical => SliderOrientation::Vertical,
        }
    }
}

#[cfg(test)]
mod paint_tests {
    use super::*;

    fn context(axis: Axis, reversed: bool) -> ColorSliderTrackContext {
        ColorSliderTrackContext {
            range: 0.0..1.0,
            reversed,
            axis,
            interpolation: ColorInterpolation::Rgb,
            corner_radii: Default::default(),
            theme_is_dark: false,
        }
    }

    #[test]
    fn a_vertical_track_paints_against_the_screen_unless_reversed() {
        for (axis, reversed, paints_reversed) in [
            (Axis::Horizontal, false, false),
            (Axis::Horizontal, true, true),
            (Axis::Vertical, false, true),
            (Axis::Vertical, true, false),
        ] {
            assert_eq!(context(axis, reversed).paint_reversed(), paints_reversed, "{axis:?} reversed {reversed}");
        }
    }
}

pub fn axis_from_orientation(orientation: SliderOrientation) -> Axis {
    match orientation {
        SliderOrientation::Horizontal => Axis::Horizontal,
        SliderOrientation::Vertical => Axis::Vertical,
    }
}

pub fn value_at_position(context: &ColorSliderTrackContext, position: f32) -> f32 {
    if context.reversed {
        context.range.end - (context.range.end - context.range.start) * position
    } else {
        context.range.start + (context.range.end - context.range.start) * position
    }
}

pub fn display_position(context: &ColorSliderTrackContext, value: f32) -> f32 {
    let span = context.range.end - context.range.start;
    if span.abs() <= f32::EPSILON {
        return 0.0;
    }

    let mut position = ((value - context.range.start) / span).clamp(0.0, 1.0);
    if context.reversed {
        position = 1.0 - position;
    }
    position
}

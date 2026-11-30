//! Where a control's own label sits beside its face (the checkbox's box, the radio's circle, the switch's
//! track), and how the row mirrors in right to left. Like [`FocusAdorner`](super::focus_adorner::FocusAdorner)
//! it is a helper the template calls: it owns no state and no behavior, so hover, press, focus, disabled
//! and click stay on the control's root as they are.
//!
//! A label that stands apart from its control (a form's) is a different problem, and `form` owns it.

use gpui::{Div, IntoElement, Stateful, div, prelude::*, px};

use super::popup_placement::LayoutDirection;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelAdorner {
    /// Space between the face and the label.
    pub gap: f32,
    /// Shift that lines the label's baseline up with the face.
    pub baseline_shift: f32,
    /// The direction the row reads in: the face is at its start, the label after it.
    pub direction: LayoutDirection,
}

impl LabelAdorner {
    pub fn new(gap: f32, baseline_shift: f32, direction: LayoutDirection) -> Self {
        Self { gap: gap.max(0.0), baseline_shift, direction }
    }

    /// Lay `face` and `label` out on `row`: left to right the face comes first and the label follows it;
    /// right to left the row mirrors, so the face sits at the right and the label to its left.
    pub fn wrap(self, row: Stateful<Div>, face: impl IntoElement, label: impl IntoElement) -> Stateful<Div> {
        row.flex()
            .items_center()
            .when(self.direction == LayoutDirection::RightToLeft, |row| row.flex_row_reverse())
            .gap(px(self.gap))
            .child(face)
            .child(self.shifted(label))
    }

    /// `label` with the baseline shift applied.
    pub fn shifted(self, label: impl IntoElement) -> Div {
        div().mt(px(self.baseline_shift)).child(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_negative_gap_is_clamped_and_the_baseline_shift_is_kept() {
        let adorner = LabelAdorner::new(-4.0, -1.0, LayoutDirection::LeftToRight);
        assert_eq!((adorner.gap, adorner.baseline_shift), (0.0, -1.0));
    }
}

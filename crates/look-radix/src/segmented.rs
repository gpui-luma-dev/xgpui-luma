//! Segmented presentation for the SDK radio group; selection stays SDK-owned.

use xgpui_luma::controls::control_group::ControlGroupItemLike;
use xgpui_luma::controls::radio_group::RadioGroupTemplate;
use xgpui_luma::controls::segmented::{StyledSegmented, segmented_template};
use crate::Look;

/// Horizontal radio-group template with a shared track and selected segment.
/// Item templates supply content only; colors and geometry belong to the look (`style/segmented.lss`).
pub fn segmented_radio_template<T: ControlGroupItemLike + 'static>(look: &Look) -> RadioGroupTemplate<T> {
    segmented_template(styled_segmented(look))
}

/// The segmented choice from `.lss` (`style/segmented.lss`).
pub fn styled_segmented(look: &Look) -> StyledSegmented {
    StyledSegmented::new(xgpui_luma::style::StyleBinding::new("segmented", crate::textfield::live_source(look)))
}

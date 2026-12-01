//! The type scale of a card and of a sample's own text, in pixels.
//!
//! The lab's text roles are sized for the lab's own screens, so the cards set their own sizes and
//! keep each role's family and color. Samples take their sizes from here, so every card reads at the
//! same scale.
use gpui::{Div, FontWeight, SharedString, div, prelude::*, px, relative};
use xgpui_luma_look_radix::Look;

use crate::screen::{TextRole, text};

/// The card's title (the sample's name), in caps.
pub(crate) const CARD_TITLE: f32 = 9.;
/// The card's subtitle (what the sample needed to build), in caps.
pub(crate) const CARD_SUBTITLE: f32 = 8.;
/// The title of the control inside the card.
pub(crate) const TITLE: f32 = 12.;
/// The line under that title, and captions.
pub(crate) const SUBTITLE: f32 = 9.;
/// A small label above a value.
pub(crate) const FIELD_LABEL: f32 = 8.;
/// Every value and marker that goes with a control: ticks, stops, times, readouts of a field.
pub(crate) const FIELD_VALUE: f32 = 10.;
/// The one large readout of a sample (the size word on Steps, the mood word on Emoji).
pub(crate) const READOUT: f32 = 34.;

/// A text element in a role's family and color, at one of this scale's sizes and a weight, with a
/// tight line.
pub(crate) fn card_text(
    look: &Look,
    role: TextRole,
    size: f32,
    weight: FontWeight,
    content: impl Into<SharedString>,
) -> Div {
    text(look, role, content).text_size(px(size)).font_weight(weight).line_height(relative(1.2))
}

/// The title and subtitle a sample opens its body with, centered.
pub(crate) fn sample_header(look: &Look, title: &'static str, subtitle: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .child(card_text(look, TextRole::Section, TITLE, FontWeight::SEMIBOLD, title))
        .child(card_text(look, TextRole::Caption, SUBTITLE, FontWeight::NORMAL, subtitle))
}

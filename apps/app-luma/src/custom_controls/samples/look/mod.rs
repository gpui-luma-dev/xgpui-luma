//! The look samples: one live card for each control look this app specializes (`theme/look.rs`,
//! `theme/control_group.rs`). Each card is the control as the app draws it, in the current light or dark mode.
pub(crate) mod buttons;
pub(crate) mod choices;
pub(crate) mod collections;
pub(crate) mod fields;
pub(crate) mod pager;
pub(crate) mod tree_view;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, div};
use xgpui_luma_l10n::{L10nExt, Message};

use crate::custom_controls::kit::type_scale::sample_header;
use crate::custom_controls::kit::{Body, CardSize, Rung, Sample};
use crate::theme::Look;

/// A look sample: a card with the control's name and a line about it, over the control itself.
pub(crate) fn sample(
    name: fn() -> Message<'static>,
    subtitle: fn() -> Message<'static>,
    size: CardSize,
    content: impl Fn(&Look, &App) -> AnyElement + 'static,
) -> Sample {
    let body: Body = Box::new(move |look, cx| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .w_full()
            .child(sample_header(look, cx.tr_message(name()), cx.tr_message(subtitle())))
            .child(content(look, cx))
            .into_any_element()
    });
    Sample { name, rung: Rung::Look, size, body }
}

/// A row of controls, centered, with the card's usual spacing.
pub(crate) fn row() -> gpui::Div {
    div().flex().flex_wrap().items_center().justify_center().gap_3()
}

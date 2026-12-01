//! What a sample hands the gallery.
use gpui::{AnyElement, App};
use xgpui_luma_look_radix::Look;

use super::CardSize;

/// How far a sample goes beyond the SDK's default control. The lowest rung that works.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rung {
    Builder,
    Modifier,
    DomainTrack,
    Template,
}

impl Rung {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Builder => "Builder options",
            Self::Modifier => "Template modifier",
            Self::DomainTrack => "Domain track",
            Self::Template => "Full template",
        }
    }
}

/// What a card shows: built from the look on every render, so it follows the theme.
pub(crate) type Body = Box<dyn Fn(&Look, &App) -> AnyElement>;

/// One sample: its name, the rung it needed, the room it wants, and what it shows.
pub(crate) struct Sample {
    pub name: &'static str,
    pub rung: Rung,
    pub size: CardSize,
    pub body: Body,
}

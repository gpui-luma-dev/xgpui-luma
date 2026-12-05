//! The `LabScreen` frame every composition page shares: the control centered on a card,
//! its live color as the caption, and its event stream as the Events panel.

use std::sync::Arc;

use gpui::{App, Entity, Hsla, IntoElement, ParentElement, Styled, div, px};
use xgpui_luma_look_radix::Look;

use super::color_exposition_common::{format_compact_hsla, format_hex_color};
use super::event_stream::ControlEventStream;
use crate::screen::{Hero, LabScreen, card_surface};

pub(crate) fn controls_mono_font() -> gpui::SharedString {
    #[cfg(target_os = "macos")]
    {
        "Menlo".into()
    }
    #[cfg(target_os = "windows")]
    {
        "Consolas".into()
    }
    #[cfg(target_os = "linux")]
    {
        "DejaVu Sans Mono".into()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "monospace".into()
    }
}

/// Crumb, title and lede of a composition page, with its Events panel after everything else.
pub(super) fn composition_screen(
    id: &'static str,
    look: &Arc<Look>,
    page: &'static str,
    lede: &'static str,
    events: &Entity<ControlEventStream>,
    cx: &App,
) -> LabScreen {
    LabScreen::new(id, look.clone())
        .crumb("Compositions", page)
        .title(page)
        .lede(lede)
        .section_panel(events.read(cx).panel())
}

/// The composed control centered on a card surface up to `card_width` wide.
pub(super) fn control_hero(look: &Look, card_width: f32, control: impl IntoElement) -> Hero {
    Hero::fixed(card_surface(div(), look).flex().justify_center().child(control), px(card_width))
}

/// The live caption under a control: hex, then compact HSLA.
pub(super) fn color_caption(color: Hsla) -> String {
    format!("{} · {}", format_hex_color(color), format_compact_hsla(color))
}

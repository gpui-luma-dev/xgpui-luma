//! Inline content in a paragraph: `InlineIcon` SVGs, passive `InlineBadge` labels, and badges with
//! an action (chips). Icons and badges flow and wrap with the text, and selection copies a badge's
//! source text once.
use std::sync::Arc;

use gpui::{Context, IntoElement, Window, div, prelude::*, px, rgb, size};
use lucide_svg_static::Icon;
use xgpui_parley::{InlineBadge, InlineIcon, typeset};

use super::TypesetViewsLab;
use crate::screen::{Hero, LabCard, LabScreen};

gpui::actions!(
    parley_inline_chips,
    [
        /// The Public Beta chip was activated.
        ShowRelease
    ]
);

const ICON_SAMPLE: &str = "Changes saved. Sync again when the connection returns.";
const ICON_ANCHOR: &str = "Sync";
const BADGE_SAMPLE: &str = "Release דוח Public Beta is available.";
const BADGE_TEXT: &str = "Public Beta";
/// The badge fill, and the icon's stroke in place of Lucide's `currentColor`.
const BADGE_FILL: u32 = 0x365984;
const ICON_STROKE: &str = "#8fd3ff";
/// Narrow columns that make the samples wrap around the inline content.
const ICON_COLUMN: f32 = 190.;
const BADGE_COLUMN: f32 = 175.;
const ICON_SIZE: f32 = 24.;
/// The narrow icon sample's baseline, measured from the icon's top.
const ICON_BASELINE: f32 = 18.;
const SAMPLE_SIZE: f32 = 20.;

/// Lucide's refresh icon, stroked in a color visible on the plate.
fn refresh_svg() -> Arc<[u8]> {
    let svg = std::str::from_utf8(Icon::RefreshCw.svg_bytes()).expect("Lucide icons are UTF-8 SVG");
    svg.replace("currentColor", ICON_STROKE).into_bytes().into()
}

fn icon_sample(id: &'static str, baseline: Option<f32>) -> impl IntoElement {
    let anchor = ICON_SAMPLE.find(ICON_ANCHOR).expect("the sample names the anchor");
    let icon = InlineIcon::new(anchor, size(px(ICON_SIZE), px(ICON_SIZE)), refresh_svg());
    let icon = match baseline {
        Some(baseline) => icon.with_baseline(px(baseline)),
        None => icon,
    };
    typeset(ICON_SAMPLE)
        .with_inline_icons([icon])
        .expect("the icon sits on a character boundary")
        .selectable(id)
}

fn badge(action: bool) -> InlineBadge {
    let start = BADGE_SAMPLE.find(BADGE_TEXT).expect("the sample holds the badge text");
    let badge = InlineBadge::new(start..start + BADGE_TEXT.len(), rgb(BADGE_FILL));
    if action {
        badge.with_action("public-beta", ShowRelease)
    } else {
        badge
    }
}

fn badge_sample(id: &'static str, action: bool) -> impl IntoElement {
    typeset(BADGE_SAMPLE)
        .with_inline_badges([badge(action)])
        .expect("the badge lies on character boundaries")
        .selectable(id)
}

pub(super) fn icons(lab: &TypesetViewsLab) -> LabScreen {
    let hero = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(lab.specimen(
            "Bottom edge on the baseline",
            div().text_size(px(SAMPLE_SIZE)).child(icon_sample("inline-icon-baseline", None)),
        ))
        .child(lab.narrow_specimen(
            format!("Narrow column · baseline {ICON_BASELINE:.0} px from the top"),
            ICON_COLUMN,
            div().text_size(px(SAMPLE_SIZE)).child(icon_sample("inline-icon-wrapped", Some(ICON_BASELINE))),
        ));
    lab.screen(
        "parley-inline-icons",
        "Inline Icons",
        "InlineIcon places a passive SVG in flowing text. It wraps with its word and sits on the baseline, or at a baseline set from its top.",
    )
    .hero(Hero::full(hero.into_any_element()))
    .caption("Drag from the refresh icon to the end of the sentence and copy: the copied text begins with “Sync”")
    .note("An inline icon occupies the space of its anchor character but adds no text, so selection and copy see only the sentence.")
}

pub(super) fn badges(lab: &TypesetViewsLab) -> LabScreen {
    let hero = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(div().debug_selector(|| "inline-badge-wide".into()).child(
            lab.specimen("Wide", div().text_size(px(SAMPLE_SIZE)).child(badge_sample("inline-badge-wide", false))),
        ))
        .child(div().debug_selector(|| "inline-badge-wrapped".into()).child(lab.narrow_specimen(
            "Narrow column",
            BADGE_COLUMN,
            div().text_size(px(SAMPLE_SIZE)).child(badge_sample("inline-badge-wrapped", false)),
        )));
    lab.screen(
        "parley-inline-badges",
        "Inline Badges",
        "InlineBadge draws part of a paragraph's own text as a passive badge. The badge wraps with the paragraph, here inside mixed English and Hebrew.",
    )
    .hero(Hero::full(hero.into_any_element()))
    .caption("Drag backward across the narrow paragraph and copy: the badge contributes “Public Beta” once")
    .note("A badge is a range of the paragraph's text drawn on a fill, so it selects and copies as that text and keeps its place in bidirectional order.")
}

pub(super) fn chips(lab: &mut TypesetViewsLab, window: &mut Window, cx: &mut Context<TypesetViewsLab>) -> LabScreen {
    // The chip's action is dispatched from the focused element, so entering the page focuses it
    // once; after that, focus is the user's.
    if std::mem::take(&mut lab.focus_chips) {
        window.focus(&lab.chips_focus, cx);
    }
    let count = lab.activations;
    let hero = div()
        .id("inline-chips")
        .track_focus(&lab.chips_focus)
        .on_action(cx.listener(|lab, _: &ShowRelease, _, cx| {
            lab.activations += 1;
            cx.notify();
        }))
        .child(lab.narrow_specimen(
            "Narrow column",
            ICON_COLUMN,
            div().text_size(px(SAMPLE_SIZE)).child(badge_sample("inline-chip", true)),
        ));
    lab.screen(
        "parley-inline-chips",
        "Inline Chips",
        "InlineBadge::with_action turns a badge into a chip: it activates on click, or by keyboard after Tab, without taking selection drags away from the text.",
    )
    .hero(Hero::full(hero.into_any_element()))
    .caption("Click Public Beta, or press Tab and activate it with Enter or Space")
    .cards([LabCard::new("Chip").icon(lucide_svg_static::Icon::MousePointerClick).subtitle("ShowRelease actions").values([
        ("activations", count.to_string()),
    ])])
    .note("Drag from Public Beta to the end and copy: the selection includes the chip's text, and the activation count stays the same.")
}

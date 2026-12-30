//! Look Styles: one page per family of control looks this app specializes. Every card is a live
//! control drawn by `theme/look.rs` or `theme/control_group.rs`, so the pages double as a check of
//! each look in light and dark.
use std::sync::Arc;

use gpui::Context;
use xgpui_luma_l10n::Message;

use crate::custom_controls::kit::{Gallery, PageSpec, Sample};
use crate::custom_controls::samples::look::{buttons, choices, collections, fields, pager, tree_view};
use crate::language::messages::*;
use crate::theme::Look;

/// How a sample is built: from the look, its place on the page, and the gallery it belongs to.
type Build = fn(&Arc<Look>, usize, &mut Context<Gallery>) -> Sample;

fn spec(
    id: &'static str,
    title: fn() -> Message<'static>,
    lede: fn() -> Message<'static>,
    builds: &[Build],
    look: &Arc<Look>,
    cx: &mut Context<Gallery>,
) -> PageSpec {
    PageSpec {
        id,
        title,
        lede,
        samples: builds.iter().enumerate().map(|(index, build)| build(look, index, cx)).collect(),
        active: Some(0),
        attributed: false,
    }
}

pub(crate) fn buttons_page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    spec(
        "custom-controls-look-buttons",
        msg_cc_page_look_buttons,
        msg_cc_look_buttons_lede,
        &[buttons::button, buttons::ghost, buttons::ghost_icon],
        look,
        cx,
    )
}

pub(crate) fn choices_page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    spec(
        "custom-controls-look-choices",
        msg_cc_page_look_choices,
        msg_cc_look_choices_lede,
        &[choices::toggle_group, choices::toggle_multi, choices::switch, choices::checkbox, choices::tabs],
        look,
        cx,
    )
}

pub(crate) fn fields_page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    spec(
        "custom-controls-look-fields",
        msg_cc_page_look_fields,
        msg_cc_look_fields_lede,
        &[fields::text_field, fields::text_area, fields::selector, fields::slider],
        look,
        cx,
    )
}

pub(crate) fn collections_page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    spec(
        "custom-controls-look-collections",
        msg_cc_page_look_collections,
        msg_cc_look_collections_lede,
        &[collections::listbox, collections::accordion, collections::tooltip, collections::sidebar],
        look,
        cx,
    )
}

pub(crate) fn tree_page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    spec(
        "custom-controls-look-tree",
        msg_cc_page_look_tree,
        msg_cc_look_tree_lede,
        &[tree_view::tree_view],
        look,
        cx,
    )
}

pub(crate) fn pager_page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    spec(
        "custom-controls-look-pager",
        msg_cc_page_look_pager,
        msg_cc_look_pager_lede,
        &[pager::pager],
        look,
        cx,
    )
}

//! Custom Control Examples: how an app restyles an SDK control locally, without rewriting it.
//!
//! One page per control family; Slider Styles is the first. Every page is a grid of cards, and every
//! card holds one live sample. See `README.md` in this folder for where things live and how to add a
//! sample or a control family.
//!
//! - `kit/` is the framework: the card, the type scale, the backdrop and the gallery.
//! - `samples/<control>/<sample>/` is one folder per sample, with its body and any custom template.
//! - `pages/` lists each page's samples.
mod kit;
mod pages;
mod samples;

use std::sync::Arc;

use gpui::{AnyElement, Context, ParentElement, Styled, div, prelude::*, px};
use xgpui_luma_look_radix::Look;

use crate::theme::ColorVizLookExt;

/// The destination's page entity.
pub(crate) type Page = kit::Gallery;

/// Builds the destination's page: Slider Styles, the only one so far.
pub(crate) fn page(look: Arc<Look>, cx: &mut Context<Page>) -> Page {
    let spec = pages::slider_styles::page(&look, cx);
    kit::Gallery::new(look, spec)
}

/// The destination's sidebar: its heading and one row per page. Slider Styles is the only page so
/// far, so it is always the selected one.
pub(crate) fn sidebar(look: &Look) -> AnyElement {
    let chrome = look.chrome();
    div()
        .id("custom-controls-sidebar")
        .size_full()
        .overflow_y_scroll()
        .p(px(8.))
        .text_color(chrome.body_text)
        .child(
            div()
                .px_2()
                .py_3()
                .text_size(px(11.))
                .text_color(chrome.muted_text)
                .child("CUSTOM CONTROL EXAMPLES"),
        )
        .children(PAGES.iter().map(|page| div().px_2().py_1().rounded_md().bg(chrome.content_background).child(*page)))
        .into_any_element()
}

/// Whether `spec` names a page of this destination: `Slider Styles` or `Custom Control Examples/Slider Styles`.
pub(crate) fn is_page(spec: &str) -> bool {
    let page = spec.split_once('/').map_or(spec, |(section, page)| {
        if section.trim().eq_ignore_ascii_case("Custom Control Examples") {
            page
        } else {
            ""
        }
    });
    PAGES.iter().any(|name| name.eq_ignore_ascii_case(page.trim()))
}

/// The pages of this destination, in order.
const PAGES: [&str; 1] = ["Slider Styles"];

//! Slider Styles: eight looks for one Slider (issue #489, `docs/mockups/slider-styles-mockup.html`).
//!
//! The Radix look's `Slider` builder has no `.angular()`, `.template()` or `.domain_track()`, so the
//! samples that need those use the SDK's builder with the look's own template or theme (a finding
//! for #489).
use std::sync::Arc;

use gpui::Context;
use xgpui_luma_look_radix::Look;

use crate::custom_controls::kit::{Gallery, PageSpec, Sample};
use crate::custom_controls::samples::slider::{bubble, color, emoji, knob, range, scrubber, steps, vertical};

/// How a sample is built: from the look, its place on the page, and the gallery it belongs to.
type Build = fn(&Arc<Look>, usize, &mut Context<Gallery>) -> Sample;

pub(crate) fn page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    let builds: [Build; 8] = [
        range::sample,
        steps::sample,
        bubble::sample,
        vertical::sample,
        emoji::sample,
        color::sample,
        knob::sample,
        scrubber::sample,
    ];
    PageSpec {
        id: "custom-controls-slider-styles",
        title: "Slider Styles",
        lede: "Eight looks for one Slider, each made locally with the SDK's own hooks. Click a panel to activate it.",
        samples: builds.iter().enumerate().map(|(index, build)| build(look, index, cx)).collect(),
        active: Some(3),
        attributed: true,
    }
}

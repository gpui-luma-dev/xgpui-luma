//! Switch Styles: a switch with an icon in its track (issue #311).
//!
//! Switch styles: what content in a switch's track or thumb, a stylesheet and the radius options can do (#311).
use std::sync::Arc;

use gpui::Context;
use xgpui_luma_look_radix::Look;

use crate::custom_controls::kit::{Gallery, PageSpec, Sample};
use crate::custom_controls::samples::switch::{flat, labels, outline, radii, segmented, thumb_icon, track_icon};

/// How a sample is built: from the look, its place on the page, and the gallery it belongs to.
type Build = fn(&Arc<Look>, usize, &mut Context<Gallery>) -> Sample;

pub(crate) fn page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    let builds: [Build; 7] = [
        track_icon::sample,
        flat::sample,
        labels::sample,
        thumb_icon::sample,
        radii::sample,
        segmented::sample,
        outline::sample,
    ];
    PageSpec {
        id: "custom-controls-switch-styles",
        title: "Switch Styles",
        lede: "Seven ways to restyle one switch: icon and words in the track, an icon in the thumb, a recolor by state from a few lines of .lss, the radius options, a words-only segmented switch, and a transparent-track outline (#311).",
        samples: builds.iter().enumerate().map(|(index, build)| build(look, index, cx)).collect(),
        active: Some(0),
        attributed: false,
    }
}

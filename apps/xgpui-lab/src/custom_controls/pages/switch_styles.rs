//! Switch Styles: a switch with an icon in its track (issue #311).
//!
//! Content in a switch's track: the track sizes itself to fit it (#311).
use std::sync::Arc;

use gpui::Context;
use xgpui_luma_look_radix::Look;

use crate::custom_controls::kit::{Gallery, PageSpec, Sample};
use crate::custom_controls::samples::switch::track_icon;

/// How a sample is built: from the look, its place on the page, and the gallery it belongs to.
type Build = fn(&Arc<Look>, usize, &mut Context<Gallery>) -> Sample;

pub(crate) fn page(look: &Arc<Look>, cx: &mut Context<Gallery>) -> PageSpec {
    let builds: [Build; 1] = [track_icon::sample];
    PageSpec {
        id: "custom-controls-switch-styles",
        title: "Switch Styles",
        lede: "A sun or moon in a switch's track. The track grows to fit its content, so the icon needs no placing by hand (#311).",
        samples: builds.iter().enumerate().map(|(index, build)| build(look, index, cx)).collect(),
        active: Some(0),
        attributed: false,
    }
}

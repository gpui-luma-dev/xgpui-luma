//! Bitmap Strikes: Cozette's monochrome embedded bitmaps at its native 13-pixel strike and scaled
//! to 18 and 39 device pixels per em, with selection and copy on the enlarged sample.
use gpui::{IntoElement, div, prelude::*, px, rgb};
use xgpui_parley::typeset;

use super::TypesetViewsLab;
use crate::screen::{Hero, LabScreen};

const FAMILY: &str = "Cozette";
const PANGRAM: &str = "Sphinx of black quartz, judge my vow.";
const SELECTABLE: &str = "Agjpq 0123";
/// Device pixels per em, and each row's color.
const STRIKES: [(f32, u32, &str); 3] = [
    (13., 0xffffff, "native strike"),
    (18., 0xffce85, "fractional enlargement"),
    (39., 0x73e4bd, "drag to select and copy"),
];

/// Sizes are in device pixels, so they are divided by the window's scale factor.
pub(super) fn screen(lab: &TypesetViewsLab, scale_factor: f32) -> LabScreen {
    let rows = STRIKES.map(|(ppem, color, note)| {
        let sample = div().font_family(FAMILY).text_color(rgb(color)).text_size(px(ppem / scale_factor));
        let sample = if ppem > 30. {
            sample
                .debug_selector(|| "bitmap-strikes-enlarged".into())
                .child(typeset(SELECTABLE).selectable("bitmap-sample"))
        } else {
            sample.child(PANGRAM)
        };
        lab.specimen(format!("{ppem:.0} device pixels per em · {note}"), sample)
    });
    lab.screen(
        "parley-bitmap-strikes",
        "Bitmap Strikes",
        "Cozette carries only embedded monochrome bitmaps. At its native 13-pixel strike the glyphs are exact; other sizes scale the nearest strike.",
    )
    .hero(Hero::full(div().flex().flex_col().gap_4().children(rows).into_any_element()))
    .caption(format!("Scale factor {scale_factor:.2}: sizes are set in device pixels"))
    .note("The enlarged sample is typeset(), so drag across it to select and copy as with any other text.")
}

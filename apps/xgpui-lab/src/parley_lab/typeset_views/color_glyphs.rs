//! Color Glyphs: COLRv1 glyphs whose rings and gradient edges come from the font's CPAL palettes,
//! switched with `font_palette`, while the gradient centers and solid squares use the text color.
//! Plain GPUI text and `typeset()` render the same glyphs.
use gpui::{Context, IntoElement, div, prelude::*, px, rgb};
use xgpui_luma_look_radix::Look;
use xgpui_parley::typeset;

use super::TypesetViewsLab;
use crate::lab_controls::{Choice, labels};
use crate::screen::{Hero, LabScreen, labeled_control};

/// The COLRv1 Static Test Glyphs family, and three of its glyphs.
const FAMILY: &str = "COLRv1 Static Test Glyphs";
const SAMPLE: &str = "\u{f0e01}\u{f0b00}\u{f0b06}";
const PALETTES: [&str; 3] = ["Default", "Cool", "Warm"];
const GLYPH_SIZE: f32 = 68.;
/// The two rows' text colors.
const MINT: u32 = 0x68edbb;
const PINK: u32 = 0xfc87c4;

pub(super) fn palette_choice(look: &Look, cx: &mut Context<TypesetViewsLab>) -> Choice {
    Choice::new(
        "color-glyphs-palette",
        "Palette",
        look,
        labels(&PALETTES),
        0,
        cx,
        |lab: &mut TypesetViewsLab, index, cx| {
            lab.palette = index as u16;
            cx.notify();
        },
    )
}

fn glyphs(palette: u16, color: u32) -> gpui::Div {
    div().font_family(FAMILY).font_palette(palette).text_color(rgb(color)).text_size(px(GLYPH_SIZE))
}

pub(super) fn screen(lab: &TypesetViewsLab, _cx: &mut Context<TypesetViewsLab>) -> LabScreen {
    let palette = lab.palette;
    let hero = div()
        .debug_selector(move || format!("color-glyphs-palette-{palette}"))
        .flex()
        .flex_col()
        .gap_4()
        .child(lab.specimen("Plain GPUI text · mint foreground", glyphs(palette, MINT).child(SAMPLE)))
        .child(lab.specimen("typeset() · pink foreground", glyphs(palette, PINK).child(typeset(SAMPLE))));
    lab.screen(
        "parley-color-glyphs",
        "Color Glyphs",
        "COLRv1 glyphs drawn from the font's CPAL palettes. font_palette picks the palette; parts painted with the foreground follow each row's text color.",
    )
    .hero(Hero::full(hero.into_any_element()))
    .caption(format!("Palette {palette}: {}", PALETTES[usize::from(palette)]))
    .control(labeled_control(&lab.look, lab.palette_choice.clone().into_element()))
    .note("Switching palettes recolors the rings and the gradient edges. The gradient centers and the solid square use the text color, so they differ between the rows and stay put when the palette changes.")
}

//! Alignment: `ParagraphAlignment` start, center, end and justify, in English and Hebrew. Start and
//! end follow the text's direction, so the Hebrew column mirrors the English one.
use gpui::{IntoElement, div, prelude::*, px};
use xgpui_parley::{ParagraphAlignment, typeset};

use super::TypesetViewsLab;
use crate::screen::{Hero, LabScreen};

const ENGLISH: &str = "The first train leaves the station just after sunrise.\nPlatform four.";
const HEBREW: &str = "הרכבת הראשונה יוצאת מהתחנה קצת אחרי הזריחה.\nרציף ארבע.";
const ALIGNMENTS: [(&str, ParagraphAlignment); 4] = [
    ("Start", ParagraphAlignment::Start),
    ("Center", ParagraphAlignment::Center),
    ("End", ParagraphAlignment::End),
    ("Justify", ParagraphAlignment::Justify),
];
const SAMPLE_SIZE: f32 = 18.;

pub(super) fn screen(lab: &TypesetViewsLab) -> LabScreen {
    let rows = ALIGNMENTS.map(|(name, alignment)| {
        div().flex().gap_4().children([("English", ENGLISH), ("Hebrew", HEBREW)].map(|(language, sample)| {
            div()
                .flex_1()
                .flex_basis(px(0.))
                .min_w_0()
                .debug_selector(move || format!("alignment-{name}-{language}"))
                .child(lab.specimen(
                    format!("{name} · {language}"),
                    div().text_size(px(SAMPLE_SIZE)).child(typeset(sample).alignment(alignment)),
                ))
        }))
    });
    lab.screen(
        "parley-alignment",
        "Alignment",
        "ParagraphAlignment lays out each paragraph at its start, center or end, or justified. Start and end follow the writing direction, so Hebrew mirrors English.",
    )
    .hero(Hero::full(div().flex().flex_col().gap_4().children(rows).into_any_element()))
    .caption("Resize the window to compare line breaks")
    .note("Justify stretches soft-wrapped lines to both edges and keeps the last line of each paragraph at its start edge. A hard line break ends a paragraph, so “Platform four.” is a short last line in every column.")
}

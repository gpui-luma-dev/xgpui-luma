//! Run Styles: `ParagraphSpan` overrides inside one paragraph. A language span switches the
//! digits from Persian to Urdu forms; font-size spans enlarge two runs and wrap and select with
//! the rest of the paragraph.
use gpui::{IntoElement, div, prelude::*, px};
use xgpui_parley::{ParagraphSpan, TextLanguage, typeset};

use super::TypesetViewsLab;
use crate::screen::{Hero, LabScreen};

const DIGITS: &str = "۴۵۶۷";
const LOCALES: &str = "Persian  ۴۵۶۷     Urdu  ۴۵۶۷";
const DEPARTURES: &str = "Platform 12 departs in 8 minutes.\nCheck the departure board for updates.";
const PLATFORM: &str = "12";
const TIME: &str = "8 minutes";

fn language(tag: &str) -> TextLanguage {
    TextLanguage::parse(tag).expect("a valid BCP 47 tag")
}

/// The digits paragraph: Persian, with the second group in Urdu.
fn locales() -> impl IntoElement {
    let urdu = LOCALES.rfind(DIGITS).expect("the sample ends with the digits");
    typeset(LOCALES)
        .language(language("fa"))
        .with_spans([ParagraphSpan {
            range: urdu..urdu + DIGITS.len(),
            language: Some(language("ur")),
            font_size: None,
        }])
        .expect("the span lies on character boundaries")
        .selectable("run-styles-digits")
}

/// The departures paragraph with the platform and the time enlarged.
fn departures() -> impl IntoElement {
    let platform = DEPARTURES.find(PLATFORM).expect("the sample names the platform");
    let time = DEPARTURES.find(TIME).expect("the sample names the time");
    typeset(DEPARTURES)
        .with_spans([
            ParagraphSpan { range: platform..platform + PLATFORM.len(), font_size: Some(px(40.)), language: None },
            ParagraphSpan { range: time..time + TIME.len(), font_size: Some(px(27.)), language: None },
        ])
        .expect("the spans lie on character boundaries")
        .selectable("run-styles-departures")
}

pub(super) fn screen(lab: &TypesetViewsLab) -> LabScreen {
    let hero = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            lab.specimen("Language · the same digits in Persian, then Urdu", div().text_size(px(26.)).child(locales())),
        )
        .child(div().debug_selector(|| "run-styles-departures".into()).child(lab.specimen(
            "Font size · 40 px platform and 27 px time in 16 px text",
            div().text_size(px(16.)).child(departures()),
        )));
    lab.screen(
        "parley-run-styles",
        "Run Styles",
        "ParagraphSpan overrides the language or font size of a run inside one paragraph, which still wraps, selects and copies as one.",
    )
    .hero(Hero::full(hero.into_any_element()))
    .caption("Both digit groups hold the same four characters; only the span's language differs")
    .note("Persian and Urdu share the Extended Arabic-Indic digits but draw 4, 6 and 7 differently, so the language span changes the glyphs without changing the text. Resize the window or drag across the departure time to see larger runs wrap and select with the rest of the paragraph.")
}

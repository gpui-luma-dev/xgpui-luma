//! Luma-style labels on `typeset()`, following the page's direction and language: table cells
//! truncated at the end, start and middle, a mixed-style paragraph wrapped and truncated, a
//! wrapping tooltip and a two-line clamp. Every sample supports read-only drag selection and copy.
//! Adapted from the text lab's Paragraphs panel (`typeset_section`).
use gpui::{Div, HighlightStyle, IntoElement, StrikethroughStyle, UnderlineStyle, div, prelude::*, px, rgb};
use xgpui_parley::{TextLanguage, Typeset, typeset};

use super::{DIRECTIONS, LANGUAGES, ParagraphLab};
use crate::screen::{PanelShell, TextRole, text};

/// Control-label samples: Latin, Hebrew, Arabic and mixed with emoji.
pub(super) const CELLS: [&str; 4] = [
    "Quarterly revenue report for the northern region",
    "דוח הכנסות רבעוני לאזור הצפון והמרכז",
    "تقرير الإيرادات الفصلي للمنطقة الشمالية",
    "office אבג 123 مرحبا 🎉 — mixed cell label 😀",
];
/// How each column cuts its cells: the column's name and its selector suffix.
pub(super) const CUTS: [(&str, &str); 3] = [("End", "end"), ("Start", "start"), ("Middle", "middle")];
const CELL_WIDTH: f32 = 150.;
const TOOLTIP_WIDTH: f32 = 220.;
const STYLED_WIDTH: f32 = 360.;
const STYLED_CELL_WIDTH: f32 = 240.;
/// Mixed-style sample. Hebrew and Arabic come from regular-only Noto faces, so they get color,
/// background and underline but no weight or italic changes.
const STYLED: &str = "Search hits for report in שלום עולם and مرحبا: open the link. Old price 40 € now 32 €.";
const TOOLTIP: &str =
    "Tooltips wrap within a maximum width: שלום עולם 👋, مرحبا بالعالم 🌍, and Latin text share one paragraph ✅.";

fn style(configure: fn(&mut HighlightStyle)) -> HighlightStyle {
    let mut style = HighlightStyle::default();
    configure(&mut style);
    style
}

impl ParagraphLab {
    /// One `typeset()` element with the page's direction and language.
    fn typeset(&self, text: &'static str) -> Typeset {
        let element = typeset(text).direction(DIRECTIONS[self.direction].1);
        match LANGUAGES[self.language].1.and_then(|tag| TextLanguage::parse(tag).ok()) {
            Some(language) => element.language(language),
            None => element,
        }
    }

    /// [`STYLED`] with a highlight for each style `typeset()` supports.
    fn styled(&self) -> Typeset {
        let range = |word: &str| {
            let start = STYLED.find(word).expect("the styled sample holds the word");
            start..start + word.len()
        };
        self.typeset(STYLED).with_highlights([
            (range("hits"), style(|s| s.font_weight = Some(gpui::FontWeight::SEMIBOLD))),
            (
                range("report"),
                style(|s| {
                    s.background_color = Some(rgb(0xfde68a).into());
                    s.color = Some(rgb(0x111827).into());
                }),
            ),
            (range("שלום"), style(|s| s.color = Some(rgb(0x7dd3fc).into()))),
            (range("مرحبا"), style(|s| s.background_color = Some(rgb(0x14532d).into()))),
            (
                range("link"),
                style(|s| {
                    s.color = Some(rgb(0x93c5fd).into());
                    s.underline = Some(UnderlineStyle { thickness: px(1.), ..Default::default() });
                }),
            ),
            (
                range("40 €"),
                style(|s| {
                    s.color = Some(rgb(0x9ca3af).into());
                    s.strikethrough = Some(StrikethroughStyle { thickness: px(1.), ..Default::default() });
                }),
            ),
            (
                range("32 €"),
                style(|s| {
                    s.font_weight = Some(gpui::FontWeight::SEMIBOLD);
                    s.font_style = Some(gpui::FontStyle::Italic);
                }),
            ),
        ])
    }

    /// A sample box on the page's chrome.
    fn sample_box(&self) -> Div {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        div()
            .flex_none()
            .px_1()
            .border_1()
            .border_color(chrome.border)
            .bg(chrome.panel_background)
            .text_color(chrome.body_text)
            .font(super::font())
    }

    fn cell(&self, cut: &str, row: usize) -> impl IntoElement {
        let selector = format!("paragraph-cell-{row}-{cut}");
        let cell = self.sample_box().debug_selector(move || selector.clone()).w(px(CELL_WIDTH)).text_size(px(14.));
        let cell = match cut {
            "start" => cell.overflow_hidden().whitespace_nowrap().text_ellipsis_start(),
            "middle" => cell.overflow_hidden().whitespace_nowrap().text_ellipsis_middle(),
            _ => cell.truncate(),
        };
        let id: gpui::ElementId = (gpui::SharedString::from(format!("paragraph-select-{cut}")), row).into();
        cell.child(self.typeset(CELLS[row]).selectable(id))
    }

    /// The labels panel, below the editor.
    pub(super) fn labels_panel(&self) -> PanelShell {
        let look = &self.look;
        let header = |name: &str| {
            div().w(px(CELL_WIDTH)).flex_none().child(text(
                look,
                TextRole::Label,
                format!("Cut at the {}", name.to_lowercase()),
            ))
        };
        let table = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().flex().gap_2().children(CUTS.map(|(name, _)| header(name))))
            .children(
                (0..CELLS.len())
                    .map(|row| div().flex().items_start().gap_2().children(CUTS.map(|(_, cut)| self.cell(cut, row)))),
            );
        let styled = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_3()
            .child(
                self.sample_box()
                    .debug_selector(|| "paragraph-styled".into())
                    .max_w(px(STYLED_WIDTH))
                    .p_2()
                    .child(self.styled().selectable("paragraph-select-styled")),
            )
            .child(
                self.sample_box()
                    .debug_selector(|| "paragraph-styled-cell".into())
                    .w(px(STYLED_CELL_WIDTH))
                    .truncate()
                    .child(self.styled().selectable("paragraph-select-styled-cell")),
            );
        // Wrap instead of shrinking: typeset() reports a real min-content width and would
        // otherwise narrow first.
        let boxes = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_3()
            .child(
                self.sample_box()
                    .debug_selector(|| "paragraph-tooltip".into())
                    .max_w(px(TOOLTIP_WIDTH))
                    .p_2()
                    .text_size(px(15.))
                    .child(self.typeset(TOOLTIP).selectable("paragraph-select-tooltip")),
            )
            .child(
                self.sample_box()
                    .debug_selector(|| "paragraph-clamp".into())
                    .w(px(TOOLTIP_WIDTH))
                    .line_clamp(2)
                    .text_ellipsis()
                    .p_1()
                    .text_size(px(15.))
                    .child(self.typeset(TOOLTIP).selectable("paragraph-select-clamp")),
            );
        PanelShell::new("typeset() labels")
            .subtitle("Direction and Language apply here too. Drag across any sample to select it, then copy.")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(text(look, TextRole::Detail, "Table cells"))
                    .child(table)
                    .child(text(look, TextRole::Detail, "Mixed styles · wrapped, then truncated in a cell"))
                    .child(styled)
                    .child(text(look, TextRole::Detail, "Tooltip within a maximum width · two-line clamp"))
                    .child(boxes),
            )
    }
}

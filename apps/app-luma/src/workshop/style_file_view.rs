//! The style file view: a file's name, a legend, and its numbered, selectable lines with color swatches.
//! The inspector's Source and Palette views and the Look section's standard look page are this control.
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyElement, App, HighlightStyle, Hsla, StrikethroughStyle, Window, div, prelude::*, px};
use xgpui_luma::style::lss::{Color, Source};
use xgpui_parley::{TextDirection, typeset::typeset};

use super::pane_type;
use crate::theme::{ColorVizLookExt, Look, TypographyExt};

/// How one line of a style file is drawn.
#[derive(Clone, Copy, Default)]
pub(crate) struct LineMark {
    pub(crate) highlight: bool,
    pub(crate) strike: bool,
    pub(crate) dim: bool,
    pub(crate) swatch: Option<Hsla>,
}

/// A read-only style file. `id` names its scroll area and its text.
#[derive(IntoElement)]
pub(crate) struct StyleFileView {
    id: &'static str,
    look: Arc<Look>,
    file: Source,
    legend: Vec<AnyElement>,
    marks: HashMap<u32, LineMark>,
    unmarked: LineMark,
}

impl StyleFileView {
    pub(crate) fn new(id: &'static str, look: Arc<Look>, file: Source) -> Self {
        Self { id, look, file, legend: Vec::new(), marks: HashMap::new(), unmarked: LineMark::default() }
    }

    /// Shown at the end of the header, after the file's name.
    pub(crate) fn legend(mut self, legend: Vec<AnyElement>) -> Self {
        self.legend = legend;
        self
    }

    /// How to draw each marked line, by line number from 1.
    pub(crate) fn marks(mut self, marks: HashMap<u32, LineMark>) -> Self {
        self.marks = marks;
        self
    }

    /// How to draw the lines `marks` leaves out.
    pub(crate) fn unmarked(mut self, unmarked: LineMark) -> Self {
        self.unmarked = unmarked;
        self
    }
}

impl RenderOnce for StyleFileView {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { id, look, file, legend, marks, unmarked } = self;
        let look = &*look;
        let chrome = look.chrome();
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .typography_style(pane_type::body(look))
            .child(
                div()
                    .flex()
                    .gap(px(look.space(14.)))
                    .px(px(look.space(12.)))
                    .py(px(look.space(6.)))
                    .border_b_1()
                    .border_color(chrome.border)
                    .text_color(chrome.muted_text)
                    .child(
                        div().font_family(pane_type::MONO).text_color(chrome.title_text).child(file.name.to_string()),
                    )
                    .child(div().flex_1())
                    .children(legend),
            )
            .child(
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py(px(look.space(6.)))
                    .font_family(pane_type::MONO)
                    .child(numbered_lines(look, id, &file, &marks, unmarked)),
            )
    }
}

/// The numbered lines of a style file. The text is one selectable Parley paragraph, so a drag selects
/// across lines and copy keeps the line breaks; the numbers, swatches and highlight bars are rows of the
/// same height behind and beside it, so they stay out of the copied text.
fn numbered_lines(
    look: &Look,
    id: &'static str,
    file: &Source,
    marks: &HashMap<u32, LineMark>,
    unmarked: LineMark,
) -> AnyElement {
    const GUTTER: f32 = 46.;
    let chrome = look.chrome();
    let accent_soft = look.accent(4);
    let line_height = px(pane_type::body(look).line_height);
    let mark_of = |number: u32| marks.get(&number).copied().unwrap_or(unmarked);

    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let mut start = 0;
    for (index, text) in file.text.split('\n').enumerate() {
        let end = start + text.len();
        let mark = mark_of(index as u32 + 1);
        let comment = text.trim_start().starts_with("//");
        if start < end && (comment || mark.strike || mark.dim) {
            highlights.push((
                start..end,
                HighlightStyle {
                    color: Some(if comment { chrome.muted_text } else { chrome.body_text }),
                    strikethrough: mark.strike.then(StrikethroughStyle::default),
                    fade_out: mark.dim.then_some(0.55),
                    ..HighlightStyle::default()
                },
            ));
        }
        start = end + 1;
    }

    let rows = file.text.split('\n').enumerate().map(|(index, _)| {
        let number = index as u32 + 1;
        let mark = mark_of(number);
        div()
            .h(line_height)
            .flex()
            .items_center()
            .when(mark.highlight, |d| d.bg(accent_soft))
            .child(
                div()
                    .w(px(30.))
                    .flex_shrink_0()
                    .pr(px(look.space(10.)))
                    .text_right()
                    .text_color(chrome.muted_text)
                    .child(number.to_string()),
            )
            .child(div().w(px(16.)).flex_shrink_0().children(mark.swatch.map(|c| swatch(look, c))))
    });
    div()
        .relative()
        .line_height(line_height)
        .text_color(chrome.body_text)
        .whitespace_nowrap()
        .child(div().flex().flex_col().children(rows))
        .child(
            div().absolute().top_0().left(px(GUTTER)).right_0().child(
                typeset(file.text.to_string())
                    .direction(TextDirection::LeftToRight)
                    .with_highlights(highlights)
                    .selectable(id),
            ),
        )
        .into_any_element()
}

fn swatch(look: &Look, color: Hsla) -> AnyElement {
    div()
        .size(px(12.))
        .flex_shrink_0()
        .rounded(px(2.))
        .border_1()
        .border_color(look.chrome().border)
        .bg(color)
        .into_any_element()
}

/// The color of each line of `file` that gives one, by line number from 1: a literal (`oklch`, `gray`)
/// shows itself, and a `palette.…` reference shows the `palette` file's value in the light or dark mode.
pub(crate) fn line_colors(palette: &Source, file: &Source, dark: bool) -> HashMap<u32, Hsla> {
    let mut values = HashMap::new();
    let mut overrides = HashMap::new();
    for (_, in_dark, path, value) in assignments(&palette.text) {
        if let Some(color) = literal_color(value) {
            if in_dark { &mut overrides } else { &mut values }.insert(path, color);
        }
    }
    if dark {
        values.extend(overrides);
    }
    assignments(&file.text)
        .filter_map(|(line, _, _, value)| {
            let color = literal_color(value).or_else(|| values.get(value).copied())?;
            Some((line, color))
        })
        .collect()
}

/// Each `name = value` line of a style file: its number, whether it is in a `mode dark` block, its path
/// below `tokens` and the value without its comment.
fn assignments(text: &str) -> impl Iterator<Item = (u32, bool, String, &str)> {
    let mut blocks: Vec<&str> = Vec::new();
    text.lines().enumerate().filter_map(move |(index, line)| {
        let line = line.split("//").next().unwrap_or_default().trim();
        if let Some(block) = line.strip_suffix('{') {
            blocks.push(block.trim());
        } else if line == "}" {
            blocks.pop();
        }
        let (name, value) = line.split_once('=')?;
        let dark = blocks.contains(&"mode dark");
        let mut path: Vec<&str> =
            blocks.iter().copied().filter(|block| *block != "tokens" && *block != "mode dark").collect();
        path.push(name.trim());
        Some((index as u32 + 1, dark, path.join("."), value.trim()))
    })
}

/// `oklch(l, c, h[, alpha])` or `gray(lightness[, alpha])`.
fn literal_color(value: &str) -> Option<Hsla> {
    let (function, rest) = value.split_once('(')?;
    let arguments: Vec<f32> = rest
        .strip_suffix(')')?
        .split(',')
        .map(|argument| argument.trim().parse().ok())
        .collect::<Option<_>>()?;
    let color = match (function, arguments.as_slice()) {
        ("oklch", &[l, c, h]) => Color::oklch(l, c, h, 1.),
        ("oklch", &[l, c, h, alpha]) => Color::oklch(l, c, h, alpha),
        ("gray", &[l]) => Color::srgb(l / 100., l / 100., l / 100., 1.),
        ("gray", &[l, alpha]) => Color::srgb(l / 100., l / 100., l / 100., alpha),
        _ => return None,
    };
    Some(Hsla::from(color))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> Source {
        xgpui_luma::style::sources().into_iter().find(|source| &*source.name == name).unwrap()
    }

    #[test]
    fn every_color_line_of_the_shared_files_has_a_swatch() {
        let palette = file("sdk/theme/palette.lss");
        let literals =
            palette.text.lines().filter(|line| line.contains("= oklch(") || line.contains("= gray(")).count();
        assert_eq!(line_colors(&palette, &palette, false).len(), literals);
        // References take the palette's value in the mode shown.
        for name in ["sdk/infra/drag_drop/drag_preview.lss", "sdk/controls/display/color_chrome.lss"] {
            let source = file(name);
            let references = source.text.lines().filter(|line| line.contains("= palette.")).count();
            let (light, dark) = (line_colors(&palette, &source, false), line_colors(&palette, &source, true));
            assert_eq!((light.len(), dark.len()), (references, references), "{name}");
            assert_ne!(light, dark, "{name}");
        }
    }
}

//! Localization QA (gpui-luma-dev/xgpui#355): one settings screen in several locales, with every
//! text element checked after layout. Ported from `xgpui-ext-lab`'s text lab (`l10n.rs`).
//!
//! Checks, per text element:
//! - emergency wrap (informational): a row label breaks inside a segment too wide to fit;
//! - bad break: a line break that isn't a line-break opportunity according to ICU's
//!   complex-script line breaker (UAX #14 plus dictionaries for Thai, Khmer, Lao and Burmese);
//! - split cluster: a line break inside a grapheme cluster;
//! - overflow: a line wider than its box, measured by shaping the line.
//!
//! The panels are the specimen: plain GPUI text in a hand-built settings screen, laid out by
//! whatever the lab's plain text uses: Parley's paragraphs (`install_text_layout`), or GPUI's flat
//! lines under `--text-system=native`.
#[path = "l10n/locales.rs"]
mod locales;

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    fmt,
    rc::Rc,
    sync::Arc,
};

use gpui::{
    Bounds, Context, Pixels, Render, SharedString, StyledText, TextLayout, Window, canvas, div, prelude::*, px, rgb,
};
use lucide_svg_static::Icon;
use unicode_segmentation::UnicodeSegmentation;
use xgpui_luma_look_radix::{Badge, BadgeVariant, Look};

pub(crate) use locales::{LOCALES, Locale};

use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen};

/// Layout findings. Emergency wraps are informational.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Problem {
    EmergencyWrap,
    BadBreak,
    SplitCluster,
    Overflow,
}

impl Problem {
    pub(crate) fn is_error(self) -> bool {
        self != Self::EmergencyWrap
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Problem::EmergencyWrap => "emergency wrap",
            Problem::BadBreak => "bad break",
            Problem::SplitCluster => "split cluster",
            Problem::Overflow => "overflow",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    pub locale: &'static str,
    pub element: &'static str,
    pub problem: Problem,
    pub detail: String,
}

/// Line breaks in `wrapped` (lines joined by `\n`) that aren't allowed in
/// `text`, as (problem, byte offset in `text`). Returns nothing when the lines
/// don't rebuild `text`, as for truncated text.
pub(crate) fn check_breaks(text: &str, wrapped: &str, needs_wrap: impl Fn(&str) -> bool) -> Vec<(Problem, usize)> {
    let lines: Vec<&str> = wrapped.split('\n').collect();
    if lines.len() < 2 || lines.concat() != text {
        return Vec::new();
    }
    let allowed: BTreeSet<usize> =
        icu_segmenter::LineSegmenter::new_dictionary(Default::default()).segment_str(text).collect();
    let clusters: HashSet<usize> = text.grapheme_indices(true).map(|(ix, _)| ix).collect();
    let mut offset = 0;
    let mut problems = Vec::new();
    for line in &lines[..lines.len() - 1] {
        offset += line.len();
        if !clusters.contains(&offset) {
            problems.push((Problem::SplitCluster, offset));
        } else if !allowed.contains(&offset) {
            // ICU includes 0 and the end of the text. Only excuse a break
            // when the entire unbreakable segment cannot fit on a fresh line.
            let start = *allowed.range(..offset).next_back().unwrap();
            let end = *allowed.range(offset..).next().unwrap();
            let kind = if needs_wrap(text[start..end].trim_end()) {
                Problem::EmergencyWrap
            } else {
                Problem::BadBreak
            };
            problems.push((kind, offset));
        }
    }
    problems
}

/// A few characters on each side of `offset`, with a bar at the break.
pub(crate) fn excerpt(text: &str, offset: usize) -> String {
    let before: String = text[..offset].chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
    let after: String = text[offset..].chars().take(6).collect();
    format!("…{before} | {after}…")
}

/// The panel's checked text elements, by name.
const ELEMENTS: [&str; 8] = ["title", "row 1", "row 2", "row 3", "description", "button 1", "button 2", "path"];
const PANEL_WIDTH: Pixels = px(280.);
const BUTTON_WIDTH: Pixels = px(110.);
const FONT: &str = "IBM Plex Sans";
/// The specimen's own colors: a light settings screen, as in the source lab, so its problems read
/// the same in both lab themes.
const PANEL: u32 = 0xffffff;
const PANEL_TEXT: u32 = 0x111827;
const PANEL_MUTED: u32 = 0x6b7280;
const PANEL_BORDER: u32 = 0xd1d5db;
const ACCENT: u32 = 0x2563eb;
const BUTTON: u32 = 0xe5e7eb;
const PROBLEM: u32 = 0xdc2626;
const PROBLEM_TEXT: u32 = 0xb91c1c;
const PROBLEM_RULE: u32 = 0xfecaca;

const NOTE: &str = "Amber marks an emergency wrap when a word cannot fit its row. Red marks other breaks outside ICU boundaries, split character clusters and text that overflows its box.";

#[derive(Clone, Copy, PartialEq)]
enum Wrap {
    Truncate,
    Normal,
    Anywhere,
}

/// One text element drawn this frame, kept for the audit.
struct Checked {
    locale: &'static str,
    element: &'static str,
    text: &'static str,
    layout: TextLayout,
    font_size: Pixels,
    wrap: Wrap,
}

pub(crate) struct L10nLab {
    look: Arc<Look>,
    parley_shaping: bool,
    parley_layout: bool,
    checked: Vec<Checked>,
    /// Each panel's content box, recorded during prepaint.
    panels: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    findings: Vec<Finding>,
    audited: bool,
}

impl L10nLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        Self {
            look,
            parley_shaping: super::paragraph_api::typeset_installed(cx),
            parley_layout: false,
            checked: Vec::new(),
            panels: Rc::default(),
            findings: Vec::new(),
            audited: false,
        }
    }

    /// Check the text elements drawn last frame. Returns whether the findings changed.
    pub(crate) fn audit(&mut self, window: &mut Window) -> bool {
        let mut findings = Vec::new();
        for checked in &self.checked {
            let wrapped = checked.layout.wrapped_text();
            let bounds = checked.layout.bounds();
            let width = bounds.size.width;
            let mut style = window.text_style();
            style.font_family = FONT.into();
            let measure = |line: &str| {
                window
                    .text_system()
                    .shape_line(
                        SharedString::from(line.to_owned()),
                        checked.font_size,
                        &[style.to_run(line.len())],
                        None,
                    )
                    .width
            };
            if checked.wrap != Wrap::Truncate {
                for (problem, offset) in check_breaks(checked.text, &wrapped, |segment| {
                    checked.wrap == Wrap::Anywhere && measure(segment) > width
                }) {
                    findings.push(Finding {
                        locale: checked.locale,
                        element: checked.element,
                        problem,
                        detail: excerpt(checked.text, offset),
                    });
                }
            }
            // Text that grows past its panel, such as a word wider than the
            // panel, overlaps whatever is beside it.
            if let Some(panel) = self.panels.borrow().get(checked.locale) {
                let past = (bounds.right() - panel.right()).max(panel.left() - bounds.left());
                if past > px(1.) {
                    findings.push(Finding {
                        locale: checked.locale,
                        element: checked.element,
                        problem: Problem::Overflow,
                        detail: format!("extends {:.0}px past its panel", f32::from(past)),
                    });
                }
            }
            for (ix, line) in wrapped.split('\n').enumerate() {
                let line = line.trim_end();
                if line.is_empty() {
                    continue;
                }
                let advance = measure(line);
                if advance > width + px(1.) {
                    findings.push(Finding {
                        locale: checked.locale,
                        element: checked.element,
                        problem: Problem::Overflow,
                        detail: format!(
                            "line {} is {:.0}px in a {:.0}px box",
                            ix + 1,
                            f32::from(advance),
                            f32::from(width)
                        ),
                    });
                }
            }
        }
        // As in Line Layout, an empty selection probes whether the specimen
        // actually used the paragraph provider, independently of font shaping.
        let parley_layout = self.checked.first().is_some_and(|label| label.layout.selection_for_range(0..0).is_some());
        let changed = !self.audited || findings != self.findings || self.parley_layout != parley_layout;
        self.parley_layout = parley_layout;
        self.audited = true;
        self.findings = findings;
        changed
    }

    /// A checked plain text element.
    fn text(
        &mut self,
        locale: &'static str,
        element: &'static str,
        text: &'static str,
        font_size: Pixels,
        wrap: Wrap,
    ) -> StyledText {
        let styled = StyledText::new(text);
        self.checked
            .push(Checked { locale, element, text, layout: styled.layout().clone(), font_size, wrap });
        styled
    }

    /// One locale's settings screen, with its findings below it.
    fn panel(&mut self, locale: &'static Locale) -> gpui::Div {
        let tag = locale.tag;
        let row = || {
            let row = div().flex().gap_2();
            if locale.rtl {
                row.flex_row_reverse()
            } else {
                row.flex_row()
            }
        };
        let findings: Vec<Finding> = self.findings.iter().filter(|finding| finding.locale == tag).cloned().collect();
        let mut body = div().flex().flex_col().gap_2().child(div().text_size(px(18.)).child(self.text(
            tag,
            ELEMENTS[0],
            locale.title,
            px(18.),
            Wrap::Normal,
        )));
        for (ix, (label, value)) in locale.rows.iter().enumerate() {
            let label = self.text(tag, ELEMENTS[1 + ix], label, px(14.), Wrap::Anywhere);
            body = body.child(
                row()
                    .items_start()
                    .justify_between()
                    .child(div().flex_1().min_w_0().overflow_wrap_anywhere().child(label))
                    .child(div().flex_none().whitespace_nowrap().text_color(rgb(ACCENT)).child(*value)),
            );
        }
        body = body.child(div().text_size(px(13.)).text_color(rgb(PANEL_MUTED)).child(self.text(
            tag,
            ELEMENTS[4],
            locale.description,
            px(13.),
            Wrap::Normal,
        )));
        let mut buttons = row();
        for (ix, label) in locale.buttons.iter().enumerate() {
            let label = self.text(tag, ELEMENTS[5 + ix], label, px(14.), Wrap::Truncate);
            let primary = ix == 1;
            buttons = buttons.child(
                div()
                    .w(BUTTON_WIDTH)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(if primary { ACCENT } else { BUTTON }))
                    .text_color(rgb(if primary { PANEL } else { PANEL_TEXT }))
                    .truncate()
                    .child(label),
            );
        }
        body = body.child(buttons).child(
            div().text_size(px(12.)).text_color(rgb(PANEL_MUTED)).truncate().child(self.text(
                tag,
                ELEMENTS[7],
                locale.path,
                px(12.),
                Wrap::Truncate,
            )),
        );
        let errors = findings.iter().filter(|f| f.problem.is_error()).count();
        let ok = errors == 0;
        let panels = self.panels.clone();
        let mut panel = div()
            .debug_selector(move || format!("l10n-panel-{tag}"))
            .relative()
            .child(
                canvas(move |bounds, _, _| _ = panels.borrow_mut().insert(tag, bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .w(PANEL_WIDTH)
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_2()
            .border_color(rgb(if ok { PANEL_BORDER } else { PROBLEM }))
            .bg(rgb(PANEL))
            .text_color(rgb(PANEL_TEXT))
            .font_family(FONT)
            .text_size(px(14.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(11.))
                    .text_color(rgb(PANEL_MUTED))
                    .child(crate::language::display(format!("{tag} · {}", locale.name)))
                    .child(match errors {
                        0 => "no problems".to_owned(),
                        1 => "1 problem".to_owned(),
                        n => format!("{n} problems"),
                    }),
            )
            .child(body);
        if !findings.is_empty() {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(if ok { 0xfcd34d } else { PROBLEM_RULE }))
                    .text_size(px(11.))
                    .children(findings.into_iter().map(|finding| {
                        div()
                            .text_color(rgb(if finding.problem.is_error() {
                                PROBLEM_TEXT
                            } else {
                                0x92400e
                            }))
                            .child(crate::language::display(format!(
                                "{} · {}: {}",
                                finding.problem, finding.element, finding.detail
                            )))
                    })),
            );
        }
        panel
    }

    fn count(&self, problem: Problem) -> usize {
        self.findings.iter().filter(|finding| finding.problem == problem).count()
    }

    fn summary(&self) -> String {
        let mut locales: Vec<&str> =
            self.findings.iter().filter(|f| f.problem.is_error()).map(|finding| finding.locale).collect();
        locales.dedup();
        format!(
            "{}/{} locales flagged · Bad breaks {} · Split clusters {} · Overflows {} · Emergency wraps {}",
            locales.len(),
            LOCALES.len(),
            self.count(Problem::BadBreak),
            self.count(Problem::SplitCluster),
            self.count(Problem::Overflow),
            self.count(Problem::EmergencyWrap),
        )
    }

    /// How the lab's plain text is laid out, which is what the page checks.
    fn text_path(&self) -> &'static str {
        if !self.audited {
            "Checking the first layout…"
        } else if self.parley_layout {
            "Parley shaping · Parley paragraphs"
        } else if self.parley_shaping {
            "Parley shaping · GPUI lines"
        } else {
            "Native shaping · GPUI lines"
        }
    }
}

impl MiniApp for L10nLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        self.audited = false;
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {}

    fn ready_for_capture(&self, _cx: &gpui::App) -> bool {
        self.audited
    }
}

impl Render for L10nLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.checked.clear();
        let panels: Vec<_> = LOCALES.iter().map(|locale| self.panel(locale)).collect();
        // Check what this frame lays out once it has been drawn.
        cx.on_next_frame(window, |this, window, cx| {
            if this.audit(window) {
                cx.notify();
            }
        });
        let hero = div()
            .debug_selector(|| "l10n-panels".into())
            .flex()
            .flex_wrap()
            .gap_3()
            .items_start()
            .children(panels);
        LabScreen::new("parley-l10n", self.look.clone())
            .crumb("xgpui-parley", "Localization QA")
            .title("Localization QA")
            .title_actions(
                div().debug_selector(|| "l10n-text-path".into()).child(
                    Badge::new(&self.look, crate::language::ui(self.text_path())).variant(BadgeVariant::Soft),
                ),
            )
            .lede("Luma uses one text system for the whole app. Run just app-lab for Parley or just app-lab-nativetext for native text. XGPUI’s standalone Text Lab opens two windows. Only the Parley window lets you switch between GPUI lines and Parley paragraphs.")
            .hero(Hero::full(hero.into_any_element()))
            .caption(if self.audited { self.summary() } else { "Checking the first layout…".to_owned() })
            .cards([
                LabCard::new("Findings").icon(Icon::Languages).subtitle(self.text_path()).values([
                    ("bad breaks", self.count(Problem::BadBreak).to_string()),
                    ("split clusters", self.count(Problem::SplitCluster).to_string()),
                    ("overflows", self.count(Problem::Overflow).to_string()),
                    ("emergency wraps", self.count(Problem::EmergencyWrap).to_string()),
                ]),
            ])
            .note(NOTE)
            .credits("The translations are samples for testing layout. Thai, Khmer, Japanese and Devanagari use available system fonts.")
    }
}

#[cfg(test)]
mod tests;

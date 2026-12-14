//! Localization QA (gpui-luma-dev/xgpui#355): one settings screen in several locales, with every
//! text element checked after layout. Ported from `xgpui-ext-lab`'s text lab (`l10n.rs`).
//!
//! Checks, per text element:
//! - bad break: a line break that isn't a line-break opportunity according to ICU's
//!   complex-script line breaker (UAX #14 plus dictionaries for Thai, Khmer, Lao and Burmese);
//! - split cluster: a line break inside a grapheme cluster;
//! - overflow: a line wider than its box, measured by shaping the line.
//!
//! The panels are the specimen: plain GPUI text in a hand-built settings screen, laid out by
//! whatever the lab's plain text uses: Parley's paragraphs under `--text-system=parley`
//! (`install_text_layout`, luma#220), the platform's lines otherwise. Under Parley the page also
//! sets the app-wide base direction of plain text (`set_text_layout_direction`).
#[path = "l10n/locales.rs"]
mod locales;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fmt,
    rc::Rc,
    sync::Arc,
};

use gpui::{
    Bounds, Context, Pixels, Render, SharedString, StyledText, TextLayout, Window, canvas, div, prelude::*, px, rgb,
};
use lucide_svg_static::Icon;
use unicode_segmentation::UnicodeSegmentation;
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma_look_radix::Look;
use xgpui_parley::{BaseDir, TextLayoutDirection};

pub(crate) use locales::{LOCALES, Locale};

use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen};

/// The app-wide base direction of plain text, as the page's selector offers it.
const DIRECTIONS: [(&str, TextLayoutDirection); 4] = [
    ("Auto", TextLayoutDirection::Auto),
    ("Left to right", TextLayoutDirection::Fixed(BaseDir::Ltr)),
    ("Right to left", TextLayoutDirection::Fixed(BaseDir::Rtl)),
    ("Auto, else right to left", TextLayoutDirection::AutoOr(BaseDir::Rtl)),
];

/// A problem with one text element's layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Problem {
    BadBreak,
    SplitCluster,
    Overflow,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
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

/// Line breaks in `wrapped` (lines joined by `\n`) that aren't allowed in `text`, as (problem,
/// byte offset in `text`). Returns nothing when the lines don't rebuild `text`, as for truncated
/// text.
pub(crate) fn check_breaks(text: &str, wrapped: &str) -> Vec<(Problem, usize)> {
    let lines: Vec<&str> = wrapped.split('\n').collect();
    if lines.len() < 2 || lines.concat() != text {
        return Vec::new();
    }
    let allowed: HashSet<usize> =
        icu_segmenter::LineSegmenter::new_dictionary(Default::default()).segment_str(text).collect();
    let clusters: HashSet<usize> = text.grapheme_indices(true).map(|(ix, _)| ix).collect();
    let mut offset = 0;
    let mut problems = Vec::new();
    for line in &lines[..lines.len() - 1] {
        offset += line.len();
        if !clusters.contains(&offset) {
            problems.push((Problem::SplitCluster, offset));
        } else if !allowed.contains(&offset) {
            problems.push((Problem::BadBreak, offset));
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

const NOTE: &str = "Bad break: a line break where ICU's line breaker allows none. Split cluster: a break inside a character cluster. Overflow: a line wider than its box. The translations are samples for testing layout, not reviewed by native speakers.";

/// One text element drawn this frame, kept for the audit.
struct Checked {
    locale: &'static str,
    element: &'static str,
    text: &'static str,
    layout: TextLayout,
    font_size: Pixels,
    /// Wrapping text gets break checks; one-line text only the overflow check.
    wraps: bool,
}

pub(crate) struct L10nLab {
    look: Arc<Look>,
    /// Whether the lab's plain text is shaped by Parley (it lays out on GPUI's lines either way).
    parley_shaping: bool,
    checked: Vec<Checked>,
    /// Each panel's content box, recorded during prepaint.
    panels: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    findings: Vec<Finding>,
    audited: bool,
    /// The base-direction selector; it changes the whole app's plain text, so `leave` resets it.
    direction_choice: ControlGroup<ControlGroupItem>,
}

impl L10nLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let direction_choice = crate::lab_controls::toggle_group(&look, "l10n-direction", look.size())
            .horizontal()
            .single_required()
            .items(
                DIRECTIONS
                    .map(|(label, _)| label)
                    .iter()
                    .enumerate()
                    .map(|(index, label)| ControlGroupItem::new(index.to_string()).label(*label)),
            )
            .selected_ids([0.to_string()])
            .spawn(cx);
        cx.subscribe(&direction_choice, |this: &mut Self, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { selected_ids, .. } = event
                && let Some(index) = selected_ids.first().and_then(|id| id.parse::<usize>().ok())
            {
                this.set_direction(index, cx);
            }
        })
        .detach();
        Self {
            look,
            parley_shaping: super::paragraph_api::typeset_installed(cx),
            checked: Vec::new(),
            panels: Rc::default(),
            findings: Vec::new(),
            audited: false,
            direction_choice,
        }
    }

    /// Set the app's base direction for plain text and check the new layout. Only Parley's text layout
    /// honours it; the platform's lines ignore it.
    fn set_direction(&mut self, index: usize, cx: &mut Context<Self>) {
        xgpui_parley::set_text_layout_direction(DIRECTIONS[index].1, cx);
        self.audited = false;
        cx.notify();
    }

    /// Check the text elements drawn last frame. Returns whether the findings changed.
    pub(crate) fn audit(&mut self, window: &mut Window) -> bool {
        let mut findings = Vec::new();
        for checked in &self.checked {
            let wrapped = checked.layout.wrapped_text();
            if checked.wraps {
                for (problem, offset) in check_breaks(checked.text, &wrapped) {
                    findings.push(Finding {
                        locale: checked.locale,
                        element: checked.element,
                        problem,
                        detail: excerpt(checked.text, offset),
                    });
                }
            }
            // Text that grows past its panel, such as a word wider than the panel, overlaps
            // whatever is beside it.
            let bounds = checked.layout.bounds();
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
            let width = bounds.size.width;
            let mut style = window.text_style();
            style.font_family = FONT.into();
            for (ix, line) in wrapped.split('\n').enumerate() {
                let line = line.trim_end();
                if line.is_empty() {
                    continue;
                }
                let shaped = window.text_system().shape_line(
                    SharedString::from(line.to_owned()),
                    checked.font_size,
                    &[style.to_run(line.len())],
                    None,
                );
                if shaped.width > width + px(1.) {
                    findings.push(Finding {
                        locale: checked.locale,
                        element: checked.element,
                        problem: Problem::Overflow,
                        detail: format!(
                            "line {} is {:.0}px in a {:.0}px box",
                            ix + 1,
                            f32::from(shaped.width),
                            f32::from(width)
                        ),
                    });
                }
            }
        }
        self.audited = true;
        let changed = findings != self.findings;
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
        wraps: bool,
    ) -> StyledText {
        let styled = StyledText::new(text);
        self.checked
            .push(Checked { locale, element, text, layout: styled.layout().clone(), font_size, wraps });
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
        let problems: Vec<Finding> = self.findings.iter().filter(|finding| finding.locale == tag).cloned().collect();
        let mut body = div().flex().flex_col().gap_2().child(div().text_size(px(18.)).child(self.text(
            tag,
            ELEMENTS[0],
            locale.title,
            px(18.),
            true,
        )));
        for (ix, (label, value)) in locale.rows.iter().enumerate() {
            let label = self.text(tag, ELEMENTS[1 + ix], label, px(14.), true);
            body = body.child(
                row()
                    .items_start()
                    .justify_between()
                    .child(div().flex_1().min_w_0().child(label))
                    .child(div().flex_none().whitespace_nowrap().text_color(rgb(ACCENT)).child(*value)),
            );
        }
        body = body.child(div().text_size(px(13.)).text_color(rgb(PANEL_MUTED)).child(self.text(
            tag,
            ELEMENTS[4],
            locale.description,
            px(13.),
            true,
        )));
        let mut buttons = row();
        for (ix, label) in locale.buttons.iter().enumerate() {
            let label = self.text(tag, ELEMENTS[5 + ix], label, px(14.), false);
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
                false,
            )),
        );
        let ok = problems.is_empty();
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
                    .child(format!("{tag} · {}", locale.name))
                    .child(match problems.len() {
                        0 => "no problems".to_owned(),
                        1 => "1 problem".to_owned(),
                        n => format!("{n} problems"),
                    }),
            )
            .child(body);
        if !ok {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(PROBLEM_RULE))
                    .text_size(px(11.))
                    .text_color(rgb(PROBLEM_TEXT))
                    .children(
                        problems
                            .into_iter()
                            .map(|finding| format!("{} · {}: {}", finding.problem, finding.element, finding.detail)),
                    ),
            );
        }
        panel
    }

    fn count(&self, problem: Problem) -> usize {
        self.findings.iter().filter(|finding| finding.problem == problem).count()
    }

    fn summary(&self) -> String {
        let mut locales: Vec<&str> = self.findings.iter().map(|finding| finding.locale).collect();
        locales.dedup();
        format!(
            "{} problems in {} of {} locales: {} bad breaks, {} split clusters, {} overflows",
            self.findings.len(),
            locales.len(),
            LOCALES.len(),
            self.count(Problem::BadBreak),
            self.count(Problem::SplitCluster),
            self.count(Problem::Overflow),
        )
    }

    /// How the lab's plain text is laid out, which is what the page checks.
    fn text_path(&self) -> &'static str {
        if self.parley_shaping {
            "GPUI lines, shaped by Parley"
        } else {
            "GPUI lines on the platform's text system"
        }
    }
}

impl MiniApp for L10nLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        self.audited = false;
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        // The setting is app-wide, so it must not outlive the page.
        xgpui_parley::set_text_layout_direction(TextLayoutDirection::Auto, cx);
        self.direction_choice.update(cx, |group, cx| group.set_selected_ids([0.to_string()], cx));
    }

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
        // The selector sits above the panels it changes, where the first screen shows it.
        let hero = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(crate::screen::labeled_control(
                &self.look,
                div().flex().items_center().gap_2().child("Base direction").child(self.direction_choice.clone()),
            ))
            .child(hero);
        LabScreen::new("parley-l10n", self.look.clone())
            .crumb("xgpui-parley", "Localization QA")
            .title("Localization QA")
            .lede("One settings screen in eight locales, laid out by the lab's plain text and checked after layout for line breaks ICU forbids, breaks inside character clusters, and lines wider than their box.")
            .hero(Hero::full(hero.into_any_element()))
            .caption(if self.audited { self.summary() } else { "Checking the first layout…".to_owned() })
            .cards([
                LabCard::new("Findings").icon(Icon::Languages).subtitle(self.text_path()).values([
                    ("bad breaks", self.count(Problem::BadBreak).to_string()),
                    ("split clusters", self.count(Problem::SplitCluster).to_string()),
                    ("overflows", self.count(Problem::Overflow).to_string()),
                ]),
            ])
            .note(NOTE)
            .credits("Base direction sets plain text for the whole app and needs the Parley text layout (--text-system=parley); it resets when you leave the page. Thai, Khmer, Japanese and Devanagari use the system's fonts where it has them.")
    }
}

#[cfg(test)]
mod tests;

#[cfg(feature = "test-support")]
use std::{cell::RefCell, rc::Rc};

#[cfg(feature = "test-support")]
use gpui::{StyledText, TextLayout};
use gpui::{TestAppContext, TestDispatcher, VisualTestContext, size};
#[cfg(feature = "test-support")]
use xgpui_parley::{BaseDir, TextLayoutDirection};

use super::*;

/// The page's findings on the lab's Parley backend. `provider` lays plain text out with Parley's
/// paragraphs (`install_text_layout`), as the lab does under `--text-system=parley` since luma#220; without it plain
/// text uses GPUI's flat lines. The provider is installed only in this test's app.
fn findings(provider: bool) -> Vec<Finding> {
    let backend = crate::parley_lab::application_text_system().expect("the lab's Parley backend");
    let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
    cx.update(|cx| {
        xgpui_luma::init(cx).expect("initialize SDK");
        if provider {
            xgpui_parley::install_text_layout(backend, cx);
        } else {
            crate::parley_lab::paragraph_api::install_typeset(backend, cx);
        }
    });
    let window = cx.open_window(size(px(1300.), px(3000.)), |_, cx| L10nLab::new(crate::theme::default_look(), cx));
    let lab = window.root(&mut cx).unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    // The normal frame path: `VisualTestContext::draw` cannot paint the joined toggle group's deferred
    // focus outline.
    visual.simulate_resize(size(px(1300.), px(3000.)));
    visual.run_until_parked();
    visual.update(|window, cx| {
        lab.update(cx, |lab, _| {
            lab.audit(window);
            assert!(lab.audited);
            lab.findings.clone()
        })
    })
}

fn has(findings: &[Finding], locale: &str, problem: Problem) -> bool {
    findings.iter().any(|finding| finding.locale == locale && finding.problem == problem)
}

#[test]
fn check_breaks_follows_icu_line_breaks_and_clusters() {
    // English: a break after a space is allowed; inside a word it isn't.
    assert!(check_breaks("one two", "one \ntwo").is_empty());
    assert_eq!(check_breaks("one two", "on\ne two"), [(Problem::BadBreak, 2)]);
    // Thai: between the words ข้อมูล and ทั้งหมด is allowed; inside the syllable ทั้ง (after ทั้),
    // as GPUI's flat lines break it, isn't.
    let thai = "ข้อมูลทั้งหมด";
    let word = "ข้อมูล".len();
    assert!(check_breaks(thai, &format!("{}\n{}", &thai[..word], &thai[word..])).is_empty());
    let inside = word + "ทั้".len();
    assert_eq!(
        check_breaks(thai, &format!("{}\n{}", &thai[..inside], &thai[inside..])),
        [(Problem::BadBreak, inside)]
    );
    // A break between a base letter and its vowel sign splits a cluster.
    let khmer = "នៃ";
    let base = "ន".len();
    assert_eq!(
        check_breaks(khmer, &format!("{}\n{}", &khmer[..base], &khmer[base..])),
        [(Problem::SplitCluster, base)]
    );
    // Lines that don't rebuild the text (truncation) aren't checked.
    assert!(check_breaks("one two", "one…").is_empty());
    assert_eq!(excerpt("one two", 3), "…one |  two…");
}

#[test]
fn gpui_lines_break_thai_inside_words() {
    let findings = findings(false);
    // GPUI's line breaker has no dictionary for Thai.
    assert!(has(&findings, "th", Problem::BadBreak), "{findings:#?}");
    // The German compound gets an emergency break instead of overflowing.
    assert!(has(&findings, "de", Problem::BadBreak), "{findings:#?}");
    assert!(!has(&findings, "de", Problem::Overflow), "{findings:#?}");
}

#[test]
fn parley_paragraphs_break_every_locale_at_allowed_points() {
    let findings = findings(true);
    let breaks: Vec<_> = findings.iter().filter(|finding| finding.problem != Problem::Overflow).collect();
    assert!(breaks.is_empty(), "{breaks:#?}");
    // Parley doesn't break inside a word, so the German compound overflows.
    assert!(has(&findings, "de", Problem::Overflow), "{findings:#?}");
}

#[cfg(feature = "test-support")]
#[test]
fn the_page_renders_every_locale_and_reports_its_findings() {
    let backend = crate::parley_lab::application_text_system().unwrap();
    let mut app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        crate::parley_lab::paragraph_api::install_typeset(backend, cx);
    });
    let (lab, cx) = app.add_window_view(|_, cx| L10nLab::new(crate::theme::default_look(), cx));
    lab.update(cx, |lab, cx| lab.enter("Localization QA", cx));
    cx.run_until_parked();
    for slot in ["parley-l10n-title", "parley-l10n-hero", "parley-l10n-cards", "l10n-panels"] {
        assert!(cx.debug_bounds(slot).is_some(), "{slot}");
    }
    for locale in LOCALES {
        let name: &'static str = Box::leak(format!("l10n-panel-{}", locale.tag).into_boxed_str());
        assert!(cx.debug_bounds(name).is_some(), "{name}");
    }
    // The page audits from its next frame; here the test runs the same audit on the drawn layout.
    lab.update_in(cx, |lab, window, _| lab.audit(window));
    cx.update(|_, cx| {
        let lab = lab.read(cx);
        assert!(lab.audited);
        assert!(lab.parley_shaping);
        assert!(has(&lab.findings, "th", Problem::BadBreak), "the page reports what GPUI's lines do to Thai");
    });
}

/// The page's UI language sets the app's direction: an Arabic UI gives the SDK a right-to-left layout direction and plain
/// text a right-to-left base, so the English heading starts at the right edge; leaving the page resets both.
#[cfg(feature = "test-support")]
#[test]
fn the_ui_language_sets_the_apps_direction_and_resets_on_leave() {
    use xgpui_luma::infra::popup_placement::{LayoutDirection, layout_direction};
    let backend = crate::parley_lab::application_text_system().unwrap();
    let mut app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        xgpui_parley::install_text_layout(backend, cx);
    });
    let (lab, cx) = app.add_window_view(|_, cx| L10nLab::new(crate::theme::default_look(), cx));
    lab.update(cx, |lab, cx| lab.enter("Localization QA", cx));
    cx.simulate_resize(size(px(1300.), px(3000.)));
    cx.run_until_parked();
    // Where the first character of the English heading is drawn.
    let heading_x = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let lab = lab.read(cx);
            let heading = lab.checked.iter().find(|checked| checked.locale == "en").expect("the English heading");
            f32::from(heading.layout.position_for_index(0).expect("the heading is laid out").x)
        })
    };
    let english = heading_x(cx);
    cx.update(|_, cx| assert_eq!(layout_direction(cx), LayoutDirection::LeftToRight));

    // An Arabic UI: right-to-left layout direction, and the heading's first character at the right.
    let arabic = LOCALES.iter().position(|locale| locale.tag == "ar").unwrap();
    let group = lab.read_with(cx, |lab, _| lab.language_choice.clone());
    cx.update(|_, cx| crate::lab_controls::choose(&group, arabic, cx));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(layout_direction(cx), LayoutDirection::RightToLeft));
    assert!(heading_x(cx) > english + 50., "a right-to-left UI puts the first character at the right");

    // Leaving the page restores English, in the app and in the selector.
    lab.update(cx, |lab, cx| lab.leave(cx));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(layout_direction(cx), LayoutDirection::LeftToRight));
    assert_eq!(heading_x(cx), english);
    cx.update(|_, cx| assert_eq!(group.read(cx).selected_ids(), ["0"]));
}

#[cfg(feature = "test-support")]
/// A value and its unit as plain text, drawn on its own line.
struct ValueProbe {
    texts: Vec<&'static str>,
    layouts: Rc<RefCell<Vec<TextLayout>>>,
}

#[cfg(feature = "test-support")]
impl Render for ValueProbe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut layouts = self.layouts.borrow_mut();
        layouts.clear();
        div().w(px(400.)).flex().flex_col().children(self.texts.iter().map(|text| {
            let styled = StyledText::new(*text);
            layouts.push(styled.layout().clone());
            div().child(styled)
        }))
    }
}

#[cfg(feature = "test-support")]
/// Where the glyph at `byte` of `text` is drawn, from the left edge of its line.
fn glyph_x(layouts: &[TextLayout], line: usize, byte: usize) -> f32 {
    f32::from(layouts[line].position_for_index(byte).expect("laid out").x)
}

/// luma#220: a value with a unit ("536.6 us") in a right-to-left UI. Without an isolate the unit moves left of
/// the number ("us 536.6"); an LTR isolate (U+2066 ... U+2069) keeps the number first.
#[cfg(feature = "test-support")]
#[test]
fn a_value_and_its_unit_flip_under_right_to_left_unless_isolated() {
    const PLAIN: &str = "536.6 us";
    const ISOLATED: &str = "\u{2066}536.6 us\u{2069}";
    let backend = crate::parley_lab::application_text_system().unwrap();
    let mut app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
    app.update(|cx| {
        xgpui_parley::install_text_layout(backend, cx);
        xgpui_parley::set_text_layout_direction(TextLayoutDirection::Fixed(BaseDir::Rtl), cx);
    });
    let layouts = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| ValueProbe { texts: vec![PLAIN, ISOLATED], layouts: layouts.clone() });
    cx.simulate_resize(size(px(500.), px(200.)));
    cx.run_until_parked();
    let layouts = layouts.borrow();
    // "5" starts the number and "u" starts the unit; the isolate adds three bytes before the number.
    let (plain_number, plain_unit) = (glyph_x(&layouts, 0, 0), glyph_x(&layouts, 0, 6));
    assert!(
        plain_unit < plain_number,
        "plain text reads \"us 536.6\" under right to left: {plain_unit} vs {plain_number}"
    );
    let (isolated_number, isolated_unit) = (glyph_x(&layouts, 1, 3), glyph_x(&layouts, 1, 9));
    assert!(
        isolated_number < isolated_unit,
        "an LTR isolate keeps \"536.6 us\": {isolated_number} vs {isolated_unit}"
    );
}

#[cfg(feature = "test-support")]
/// Labels drawn as plain text, each also shaped as a flat line the way the SDK sizes tabs and menus.
struct WidthProbe {
    labels: Vec<&'static str>,
    layouts: Rc<RefCell<Vec<TextLayout>>>,
    shaped: Rc<RefCell<Vec<f32>>>,
}

#[cfg(feature = "test-support")]
impl Render for WidthProbe {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let (mut layouts, mut shaped) = (self.layouts.borrow_mut(), self.shaped.borrow_mut());
        layouts.clear();
        shaped.clear();
        div().flex().flex_col().items_start().children(self.labels.iter().map(|label| {
            let run = gpui::TextRun {
                len: label.len(),
                font: style.font(),
                color: gpui::transparent_black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            shaped.push(window.text_system().shape_line((*label).into(), font_size, &[run], None).width().as_f32());
            let styled = StyledText::new(*label);
            layouts.push(styled.layout().clone());
            div().child(styled)
        }))
    }
}

/// luma#220: the SDK sizes tabs and the autocomplete menu from `shape_line` widths, while the labels themselves
/// are plain text that Parley lays out. Parley's paragraph width is rounded up to a whole pixel, so a box sized to
/// the shaped width is up to a pixel narrower than its label. The same holds for English, so it is not
/// direction-specific.
#[cfg(feature = "test-support")]
#[test]
fn shape_line_widths_match_the_text_parley_paints() {
    let mut labels: Vec<&'static str> = vec![
        "Release \u{5d3}\u{5d5}\u{5d7} Public Beta",
        "Mixed \u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} 2026",
        "536.6 us",
        "caf\u{e9} \u{1f44d}\u{1f3fd} \u{1f1ee}\u{1f1f9} done",
    ];
    for locale in LOCALES {
        labels.push(locale.title);
        labels.extend(locale.rows.iter().map(|(label, _)| *label));
        labels.extend(locale.buttons);
    }
    let backend = crate::parley_lab::application_text_system().unwrap();
    let mut app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
    app.update(|cx| xgpui_parley::install_text_layout(backend, cx));
    let (layouts, shaped) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
    let probe = WidthProbe { labels: labels.clone(), layouts: layouts.clone(), shaped: shaped.clone() };
    let (_, cx) = app.add_window_view(|_, _| probe);
    cx.simulate_resize(size(px(1600.), px(2400.)));
    cx.run_until_parked();
    let (layouts, shaped) = (layouts.borrow(), shaped.borrow());
    let mut differing = Vec::new();
    for ((label, layout), shaped) in labels.iter().zip(layouts.iter()).zip(shaped.iter()) {
        let painted = f32::from(layout.bounds().size.width);
        // Never narrower than the shaped line, and at most a pixel wider: the width rounded up.
        if painted < shaped - 0.01 || painted > shaped + 1.0 + 0.01 {
            differing.push(format!("{label:?}: painted {painted:.2}px, shaped {shaped:.2}px"));
        }
    }
    assert!(
        differing.is_empty(),
        "{} of {} labels outside the rounding:\n{}",
        differing.len(),
        labels.len(),
        differing.join("\n")
    );
    // The rounding is real: some labels are wider painted than shaped, so a box sized from `shape_line` is too narrow.
    let wider = layouts
        .iter()
        .zip(shaped.iter())
        .filter(|(layout, shaped)| f32::from(layout.bounds().size.width) > **shaped + 0.05);
    assert!(wider.count() > labels.len() / 2, "painted widths are rounded up");
}

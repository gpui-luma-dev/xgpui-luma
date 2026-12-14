use std::{cell::RefCell, rc::Rc};

use gpui::{StyledText, TestAppContext, TestDispatcher, TextLayout, VisualTestContext, size};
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

/// The page's selector sets the app-wide base direction of plain text (`set_text_layout_direction`), so
/// the English heading starts at the right edge under right to left, and leaving the page resets it.
#[cfg(feature = "test-support")]
#[test]
fn the_direction_selector_flips_plain_text_and_resets_on_leave() {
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
    let auto = heading_x(cx);

    // Right to left: the heading's first character moves to the right edge of its line.
    let rtl = DIRECTIONS.iter().position(|(label, _)| *label == "Right to left").unwrap();
    let group = lab.read_with(cx, |lab, _| lab.direction_choice.clone());
    cx.update(|_, cx| crate::lab_controls::choose(&group, rtl, cx));
    cx.run_until_parked();
    assert!(heading_x(cx) > auto + 50., "right to left puts the first character at the right");

    // Leaving the page restores Auto, in the app and in the selector.
    lab.update(cx, |lab, cx| lab.leave(cx));
    cx.run_until_parked();
    assert_eq!(heading_x(cx), auto);
    cx.update(|_, cx| assert_eq!(group.read(cx).selected_ids(), ["0"]));
}

/// A value and its unit as plain text, drawn on its own line.
struct ValueProbe {
    texts: Vec<&'static str>,
    layouts: Rc<RefCell<Vec<TextLayout>>>,
}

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

use gpui::{TestAppContext, TestDispatcher, VisualTestContext, point, size};

use super::*;

/// The page's findings on the lab's Parley backend. `provider` lays plain text out with Parley's
/// paragraphs (`install_text_layout`), as the lab will after luma#220; without it plain text uses
/// GPUI's flat lines, as the lab does today. The provider is installed only in this test's app.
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
    visual.draw(point(px(0.), px(0.)), size(px(1300.), px(3000.)), |_, _| div().size_full().child(lab.clone()));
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

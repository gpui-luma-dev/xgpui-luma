use gpui::{TestAppContext, TestDispatcher, VisualTestContext, point, size};

use super::*;

/// The page's findings on the lab's Parley backend. `provider` lays plain text out with Parley's
/// paragraphs (`install_text_layout`), as the lab does; without it plain text uses GPUI's flat
/// lines. The provider is installed only in this test's app.
fn findings(provider: bool) -> Vec<Finding> {
    let backend = crate::parley_lab::application_text_system().expect("the lab's Parley backend");
    let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
    cx.update(|cx| {
        xgpui_luma::init(cx).expect("initialize SDK");
        crate::parley_lab::paragraph_api::install_typeset(backend.clone(), cx);
        if provider {
            xgpui_parley::install_text_layout(backend, cx);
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
            assert_eq!(
                lab.text_path(),
                if provider {
                    "Parley shaping · Parley paragraphs"
                } else {
                    "Parley shaping · GPUI lines"
                }
            );
            if provider {
                assert_eq!(
                    lab.summary(),
                    "0/8 locales flagged · Bad breaks 0 · Split clusters 0 · Overflows 0 · Emergency wraps 1"
                );
            }
            lab.findings.clone()
        })
    })
}

fn has(findings: &[Finding], locale: &str, problem: Problem) -> bool {
    findings.iter().any(|finding| finding.locale == locale && finding.problem == problem)
}

#[test]
fn check_breaks_follows_icu_line_breaks_and_clusters() {
    let strict = |text: &str, wrapped: &str| check_breaks(text, wrapped, |_| false);
    assert_eq!(check_breaks("one two", "on\ne two", |word| word == "one"), [(Problem::EmergencyWrap, 2)]);
    assert_eq!(check_breaks("one two", "one t\nwo", |word| word == "one"), [(Problem::BadBreak, 5)]);
    // English: a break after a space is allowed; inside a word it isn't.
    assert!(strict("one two", "one \ntwo").is_empty());
    assert_eq!(strict("one two", "on\ne two"), [(Problem::BadBreak, 2)]);
    // Thai: between the words ข้อมูล and ทั้งหมด is allowed; inside the
    // syllable ทั้ง (after ทั้), as GPUI's flat lines break it, isn't.
    let thai = "ข้อมูลทั้งหมด";
    let word = "ข้อมูล".len();
    assert!(strict(thai, &format!("{}\n{}", &thai[..word], &thai[word..])).is_empty());
    let inside = word + "ทั้".len();
    assert_eq!(strict(thai, &format!("{}\n{}", &thai[..inside], &thai[inside..])), [(Problem::BadBreak, inside)]);
    // A break between a base letter and its vowel sign splits a cluster.
    let khmer = "នៃ";
    let base = "ន".len();
    assert_eq!(
        check_breaks(khmer, &format!("{}\n{}", &khmer[..base], &khmer[base..]), |_| true),
        [(Problem::SplitCluster, base)]
    );
    // Lines that don't rebuild the text (truncation) aren't checked.
    assert!(strict("one two", "one…").is_empty());
    assert_eq!(excerpt("one two", 3), "…one |  two…");
}

#[test]
fn gpui_lines_break_thai_inside_words() {
    let findings = findings(false);
    // GPUI's line breaker has no dictionary for Thai.
    assert!(has(&findings, "th", Problem::BadBreak), "{findings:#?}");
    // The German compound gets an emergency break instead of overflowing.
    assert!(has(&findings, "de", Problem::EmergencyWrap), "{findings:#?}");
    assert!(!has(&findings, "de", Problem::Overflow), "{findings:#?}");
}

#[test]
fn parley_reports_only_the_necessary_emergency_wrap() {
    let findings = findings(true);
    assert!(!findings.iter().any(|f| f.problem.is_error()), "{findings:#?}");
    // The German compound is too long for its row, so it breaks inside the word
    // (`overflow_wrap_anywhere`) instead of overflowing. Nothing else is reported.
    assert!(
        matches!(
            findings.as_slice(),
            [Finding { locale: "de", element: "row 3", problem: Problem::EmergencyWrap, .. }]
        ),
        "{findings:#?}"
    );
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
    for slot in ["parley-l10n-title", "parley-l10n-hero", "parley-l10n-cards", "l10n-text-path", "l10n-panels"] {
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

use gpui::{TestAppContext, TestDispatcher};
use xgpui_luma::style::lss::PartId;

use super::page::FieldPage;
use super::status::{FieldLook, Status, Validity};

/// The properties a look sets on the face for a status, as `part.prop`, sorted.
fn painted(look: FieldLook, validity: Validity, focused: bool, enabled: bool) -> Vec<String> {
    let status = Status { required: false, validity };
    let mut set: Vec<String> = look
        .overrides(PartId::ROOT, status, focused, enabled)
        .iter()
        .map(|(part, prop, _)| format!("{part}.{prop}"))
        .collect();
    set.sort();
    set
}

#[test]
fn a_look_paints_status_and_focus_on_separate_channels() {
    use FieldLook::{Glow, Ring};
    use Validity::{Invalid, Pending, Valid};
    // (look, validity, focused, enabled, expected properties)
    let cases: [(FieldLook, Validity, bool, bool, &[&str]); 8] = [
        // Ring: a valid field uses the look's own ring and border.
        (Ring, Valid, true, true, &[]),
        // Ring: invalid recolors the border and tints the ring, whether or not it is focused.
        (Ring, Invalid, false, true, &["root.border", "root.focus_border"]),
        (Ring, Invalid, true, true, &["root.border", "root.focus_border"]),
        // Ring: pending recolors only the border.
        (Ring, Pending, false, true, &["root.border"]),
        // Glow: no ring; focus adds the border and the glow.
        (Glow, Valid, false, true, &["root.focus_border"]),
        (Glow, Valid, true, true, &["root.border", "root.focus_border", "root.shadow"]),
        (Glow, Invalid, true, true, &["root.border", "root.focus_border", "root.shadow"]),
        // A disabled field shows no ring in either look.
        (Glow, Invalid, true, false, &["root.focus_border"]),
    ];
    for (look, validity, focused, enabled, expected) in cases {
        assert_eq!(
            painted(look, validity, focused, enabled),
            expected,
            "{look:?} {validity:?} focused={focused} enabled={enabled}"
        );
    }
}

#[test]
fn the_live_check_runs_then_settles() {
    let backend = crate::parley_lab::Engine::new().unwrap().backend.clone();
    let mut app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend);
    app.update(|cx| xgpui_luma::init(cx).unwrap());
    let (page, cx) = app.add_window_view(|_, cx| FieldPage::new(crate::theme::default_look(), cx));
    cx.run_until_parked();
    let live = |cx: &mut gpui::VisualTestContext| page.read_with(cx, |page, cx| page.live_validity(0, cx));
    assert_eq!(live(cx), Validity::Invalid, "an empty required field starts invalid");
    for (value, settled) in [("Albert Einstein", Validity::Invalid), ("Marie Curie", Validity::Valid)] {
        page.update(cx, |page, cx| page.check(0, value.into(), cx));
        assert_eq!(live(cx), Validity::Pending, "{value}: a check is running");
        cx.executor().advance_clock(std::time::Duration::from_millis(800));
        cx.run_until_parked();
        assert_eq!(live(cx), settled, "{value}: the check settled");
    }
    // A newer check supersedes an older one that finishes later.
    page.update(cx, |page, cx| page.check(0, "Albert Einstein".into(), cx));
    page.update(cx, |page, cx| page.check(0, "Marie Curie".into(), cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(800));
    cx.run_until_parked();
    assert_eq!(live(cx), Validity::Valid, "only the latest check applies");
}

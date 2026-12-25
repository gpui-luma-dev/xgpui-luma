use gpui::{TestAppContext, TestDispatcher, VisualTestContext, px};

use super::*;

/// An app whose text system is the lab's Parley backend, with `typeset()` installed on that same
/// backend, as the lab runs by default.
fn parley_app() -> TestAppContext {
    let backend = crate::parley_lab::application_text_system().expect("the lab's Parley backend");
    let app = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend.clone());
    app.update(|cx| {
        xgpui_luma::init(cx).expect("initialize SDK");
        crate::parley_lab::paragraph_api::install_typeset(backend, cx);
    });
    app
}

fn parley_lab(app: &mut TestAppContext) -> (gpui::Entity<TypesetViewsLab>, &mut VisualTestContext) {
    app.add_window_view(|_, cx| TypesetViewsLab::new(crate::theme::default_look(), cx))
}

/// The `LabScreen` id each page uses.
fn screen_id(page: &str) -> String {
    format!("parley-{}", page.to_lowercase().replace(' ', "-"))
}

/// A debug selector built at run time; `debug_bounds` wants a static name.
fn selector(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}

#[test]
fn every_page_renders_on_the_parley_backend_without_the_fallback_notice() {
    let mut app = parley_app();
    let (lab, cx) = parley_lab(&mut app);
    for page in PAGES {
        lab.update(cx, |lab, cx| lab.enter(page, cx));
        cx.run_until_parked();
        let id = screen_id(page);
        for slot in ["title", "hero", "note"] {
            assert!(cx.debug_bounds(selector(format!("{id}-{slot}"))).is_some(), "{page}: {slot}");
        }
        assert!(cx.debug_bounds(selector(format!("{id}-notice"))).is_none(), "{page}: typeset() is installed");
    }
    cx.update(|_, cx| assert!(lab.read(cx).typeset_active));
}

#[test]
fn without_parley_the_pages_say_typeset_needs_it() {
    let mut app = TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
    let (lab, cx) = app.add_window_view(|_, cx| TypesetViewsLab::new(crate::theme::default_look(), cx));
    lab.update(cx, |lab, cx| lab.enter("Alignment", cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("parley-alignment-notice").is_some());
}

#[test]
fn alignment_lays_out_every_alignment_in_both_languages() {
    let mut app = parley_app();
    let (lab, cx) = parley_lab(&mut app);
    lab.update(cx, |lab, cx| lab.enter("Alignment", cx));
    cx.run_until_parked();
    for name in ["Start", "Center", "End", "Justify"] {
        let english = cx.debug_bounds(selector(format!("alignment-{name}-English"))).unwrap();
        let hebrew = cx.debug_bounds(selector(format!("alignment-{name}-Hebrew"))).unwrap();
        assert!(hebrew.left() > english.right(), "{name}: the columns sit side by side");
        assert!((english.size.width - hebrew.size.width).abs() < px(1.), "{name}: the columns share the row");
    }
}

#[test]
fn the_chip_page_takes_focus_once_and_counts_activations() {
    let mut app = parley_app();
    let (lab, cx) = parley_lab(&mut app);
    lab.update(cx, |lab, cx| lab.enter("Inline Chips", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        let lab = lab.read(cx);
        assert!(lab.chips_focus.is_focused(window), "entering the page focuses it");
        assert!(!lab.focus_chips, "and only once");
    });
    for expected in 1..=2 {
        cx.dispatch_action(inline::ShowRelease);
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(lab.read(cx).activations, expected));
    }
}

#[test]
fn the_palette_choice_switches_the_cpal_palette() {
    let mut app = parley_app();
    let (lab, cx) = parley_lab(&mut app);
    lab.update(cx, |lab, cx| lab.enter("Color Glyphs", cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("color-glyphs-palette-0").is_some());
    let choice = cx.update(|_, cx| lab.read(cx).palette_choice.clone());
    cx.update(|_, cx| choice.select(2, cx));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(lab.read(cx).palette, 2));
    assert!(cx.debug_bounds("color-glyphs-palette-2").is_some(), "the glyphs redraw with the warm palette");
}

#[test]
fn the_bundled_fonts_resolve_by_the_families_the_pages_name() {
    let mut app = parley_app();
    let (_lab, cx) = parley_lab(&mut app);
    cx.update(|window, _| {
        for family in ["COLRv1 Static Test Glyphs", "Cozette"] {
            let id = window.text_system().resolve_font(&gpui::font(family));
            let resolved = window.text_system().get_font_for_id(id).map(|font| font.family);
            assert_eq!(resolved.as_deref(), Some(family), "{family} is registered");
        }
    });
}

#[test]
fn bitmap_strikes_keep_three_dark_fields_in_both_themes() {
    use xgpui_luma::theme::ThemeMode;

    let mut app = parley_app();
    let (lab, cx) = parley_lab(&mut app);
    cx.simulate_resize(gpui::size(px(1000.), px(1200.)));
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        lab.update(cx, |lab, cx| {
            lab.look.set_mode(mode);
            lab.enter("Bitmap Strikes", cx);
        });
        cx.run_until_parked();
        cx.update(|window, _| {
            let plates = window.painted_quads();
            let dark = gpui::Background::from(gpui::rgb(0x111827));
            assert_eq!(plates.iter().filter(|q| q.background == dark).count(), 3, "{mode:?}");
        });
    }
}

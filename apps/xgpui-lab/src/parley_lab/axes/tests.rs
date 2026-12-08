use gpui::{TestAppContext, TestDispatcher, TextSystem, VisualTestContext, px};
use xgpui_luma::controls::slider::ThumbId;

use super::*;

/// A text system on the lab's Parley backend with Roboto Flex registered.
fn parley_text_system() -> Arc<TextSystem> {
    let backend = crate::parley_lab::application_text_system().expect("the lab's Parley backend");
    let system = Arc::new(TextSystem::new(backend));
    system.add_fonts(vec![FONT.into()]).expect("Roboto Flex registers");
    system
}

/// The page on a window whose text system is the lab's Parley backend.
fn page(app: &mut TestAppContext) -> (Entity<AxesLab>, &mut VisualTestContext) {
    app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
    app.add_window_view(|_, cx| AxesLab::new(crate::theme::default_look(), cx))
}

fn parley_app() -> TestAppContext {
    let backend = crate::parley_lab::application_text_system().expect("the lab's Parley backend");
    TestAppContext::build_with_text_system(TestDispatcher::new(0), None, backend)
}

fn specimen_width(window: &Window, font: Font) -> gpui::Pixels {
    let runs = [TextRun { len: SPECIMEN.len(), font, ..Default::default() }];
    window.text_system().layout_line(SPECIMEN, px(SPECIMEN_SIZE), &runs, None).width
}

#[test]
fn roboto_flex_reports_the_four_axes_the_page_edits() {
    let system = parley_text_system();
    let controls = Controls::for_text_system(&system).unwrap().expect("Parley applies explicit variations");
    let tags: Vec<_> = controls.axes.iter().map(|axis| axis.info.tag).collect();
    assert_eq!(tags, CONTROLS.map(|(tag, ..)| tag).to_vec());
    assert_eq!(controls.values, vec![400., 100., 0., 14.], "each axis starts at its default");
    assert!(!controls.font.variations.is_preview(), "the page opens on the exact default instance");
    let (axes, features) = inspect(&system);
    for tag in ["wght", "wdth", "slnt", "opsz"] {
        assert!(axes.contains(tag), "{tag} in {axes}");
    }
    assert!(features.contains("kern"), "GSUB/GPOS tags are listed: {features}");
}

#[test]
fn the_preview_limit_holds_the_previous_font_and_release_applies_exactly() {
    let system = parley_text_system();
    let full = Controls::for_text_system(&system).unwrap().unwrap();
    let mut controls = Controls::new(full.axes.iter().map(|axis| axis.info.clone()).collect(), 2).unwrap();
    controls.values[0] = 703.25;
    controls.preview();
    let previous = controls.font.clone();
    controls.values[1] = 51.25;
    controls.preview();
    assert!(controls.error.is_some(), "the third instance exceeds the limit of two");
    assert_eq!(controls.font, previous, "the last admitted preview is held");
    controls.commit();
    assert_eq!(controls.font.variations, controls.settings());
    assert!(!controls.font.variations.is_preview());
    assert_eq!(&controls.values[..2], &[703.25, 51.25]);
    controls.preset(0);
    assert_eq!(controls.values, vec![400., 100., 0., 14.]);
    assert!(controls.error.is_none());
}

#[test]
fn drags_preview_releases_apply_and_presets_move_the_sliders() {
    let mut app = parley_app();
    let (lab, cx) = page(&mut app);
    cx.run_until_parked();
    for slot in [
        "parley-axes-title",
        "parley-axes-hero",
        "parley-axes-cards",
        "axes-specimen",
        "axes-wrapping",
        "axes-inspection",
    ] {
        assert!(cx.debug_bounds(slot).is_some(), "{slot}");
    }
    let before = cx.update(|window, cx| specimen_width(window, lab.read(cx).controls.as_ref().unwrap().font.clone()));
    let thumb_id = ThumbId::next();
    lab.update(cx, |lab, cx| {
        lab.slider_event(0, &SliderEvent::DragStarted { thumb_id }, cx);
        lab.slider_event(0, &SliderEvent::ValueChanged { thumb_id, value: 650. }, cx);
        let controls = lab.controls.as_ref().unwrap();
        assert!(controls.font.variations.is_preview(), "a drag previews");
        lab.slider_event(0, &SliderEvent::DragEnded { thumb_id, value: 660. }, cx);
        let controls = lab.controls.as_ref().unwrap();
        assert_eq!(controls.values[0], 660.);
        assert!(!controls.font.variations.is_preview(), "releasing applies the exact value");
        assert!(lab.dragging.is_none());
        // A keyboard step arrives as a change outside a drag, and applies at once.
        lab.slider_event(1, &SliderEvent::ValueChanged { thumb_id, value: 120. }, cx);
        assert!(!lab.controls.as_ref().unwrap().font.variations.is_preview());
    });
    let wide = cx.update(|_, cx| lab.read(cx).widgets.as_ref().unwrap().presets[3].clone());
    wide.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
    cx.run_until_parked();
    cx.update(|window, cx| {
        let lab = lab.read(cx);
        let controls = lab.controls.as_ref().unwrap();
        assert_eq!(controls.values, vec![700., 150., -5., 72.]);
        let sliders: Vec<f32> = lab.widgets.as_ref().unwrap().sliders.iter().map(|s| s.read(cx).value()).collect();
        assert_eq!(sliders, controls.values, "the sliders follow the preset");
        assert!(specimen_width(window, controls.font.clone()) > before, "the wider instance lays out wider");
    });
}

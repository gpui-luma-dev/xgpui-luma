use std::time::{Duration, Instant};

use gpui::{MouseButton, MouseDownEvent, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};

use super::*;

fn page(app: &mut TestAppContext) -> (gpui::Entity<FlowersLab>, &mut VisualTestContext) {
    app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
    let (lab, cx) = app.add_window_view(|_, cx| FlowersLab::new(crate::theme::default_look(), cx));
    lab.update(cx, |lab, cx| lab.enter("Flowers Photo Comparison", cx));
    cx.run_until_parked();
    (lab, cx)
}

/// Wait for the worker thread's decoding and the loader's images.
fn prepared(lab: &gpui::Entity<FlowersLab>, cx: &mut VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        lab.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        if cx.update(|_, cx| lab.read(cx).ready_for_capture(cx)) {
            return;
        }
        assert!(Instant::now() < deadline, "Flowers preparation finished in time");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The window point at a fraction of the photo.
fn on_photo(cx: &mut VisualTestContext, fx: f32, fy: f32) -> Point<Pixels> {
    let photo = cx.debug_bounds("flowers-photo").expect("the photo");
    point(photo.origin.x + photo.size.width * fx, photo.origin.y + photo.size.height * fy)
}

#[test]
fn the_page_prepares_the_photo_and_inspects_the_default_pixel() {
    let mut app = TestAppContext::single();
    let (lab, cx) = page(&mut app);
    for slot in ["flowers-title", "flowers-hero", "flowers-controls", "flowers-cards", "flowers-photo"] {
        assert!(cx.debug_bounds(slot).is_some(), "{slot}");
    }
    prepared(&lab, cx);
    cx.update(|_, cx| {
        let lab = lab.read(cx);
        assert!(lab.error.is_none(), "{:?}", lab.error);
        assert!(lab.images.iter().all(Option::is_some), "every slot loaded");
        let analysis = lab.analysis.as_ref().expect("the photo was analyzed");
        assert!(analysis.outside[0] > analysis.outside[1] && analysis.outside[1] > analysis.outside[2]);
        let inspection = lab.inspection.as_ref().expect("the default pixel").as_ref().expect("inspects");
        assert!(!model::inside(inspection.before[1]), "the default pixel is outside Display P3");
        assert!(model::inside(inspection.before[2]), "and inside Rec.2020");
    });
}

#[test]
fn dragging_the_divider_moves_the_wipe_and_clicking_elsewhere_selects_a_pixel() {
    let mut app = TestAppContext::single();
    let (lab, cx) = page(&mut app);
    prepared(&lab, cx);
    // Grab the divider at the default 50% and drag it to a quarter.
    let grab = on_photo(cx, 0.5, 0.5);
    cx.simulate_mouse_down(grab, MouseButton::Left, Modifiers::default());
    let at = on_photo(cx, 0.25, 0.4);
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    let at = on_photo(cx, 0.25, 0.4);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| {
        let lab = lab.read(cx);
        assert!((lab.settings.wipe - 0.25).abs() < 0.01, "the wipe follows the drag: {}", lab.settings.wipe);
        assert_eq!(lab.settings.selected, DEFAULT_SELECTION, "dragging the wipe doesn't select");
        assert!(!lab.surface.is_active());
    });
    // Away from the divider, a click selects the pixel under it.
    let at = on_photo(cx, 0.75, 0.5);
    cx.simulate_click(at, Modifiers::default());
    cx.update(|_, cx| {
        let lab = lab.read(cx);
        let (x, y) = lab.settings.selected;
        assert!(
            (x as f32 - 0.75 * WIDTH as f32).abs() <= 2. && (y as f32 - 0.5 * HEIGHT as f32).abs() <= 2.,
            "({x}, {y})"
        );
        assert!((lab.settings.wipe - 0.25).abs() < 0.01, "selecting leaves the wipe alone");
        assert!(matches!(lab.inspection, Some(Ok(_))), "the inspector follows the selection");
    });
}

#[test]
fn storage_and_mapping_change_the_stored_value_of_an_out_of_gamut_pixel() {
    let mut app = TestAppContext::single();
    let (lab, cx) = page(&mut app);
    prepared(&lab, cx);
    let stored = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| lab.read(cx).inspection.as_ref().unwrap().as_ref().unwrap().stored)
    };
    let p3_reduce = stored(cx);
    lab.update(cx, |lab, cx| {
        lab.settings.mapping = 0;
        lab.reinspect();
        cx.notify();
    });
    let p3_clip = stored(cx);
    assert_ne!(p3_reduce, p3_clip, "the default pixel leaves P3, so the mapping matters");
    lab.update(cx, |lab, cx| {
        lab.settings.storage = 1;
        lab.reinspect();
        cx.notify();
    });
    let rec2020 = stored(cx);
    assert_ne!(rec2020, p3_clip, "Rec.2020 storage keeps the pixel unmapped");
}

#[test]
fn zooming_keeps_the_point_under_the_cursor_and_the_image_covers_the_view() {
    let view = Bounds::new(point(px(100.), px(50.)), size(px(800.), px(530.)));
    // At 1× the image is the view, wherever the center was asked to be.
    for center in [(0.5, 0.5), (0., 0.), (1., 0.3)] {
        assert_eq!(model::placement(view, 1., center), view, "{center:?}");
    }
    // (from zoom, from center, to zoom, cursor as view fractions)
    let cases = [
        (1., (0.5, 0.5), 2., (0.5, 0.5)),
        (1., (0.5, 0.5), 4., (0.3, 0.6)),
        (2., (0.4, 0.45), 3., (0.55, 0.5)),
        (8., (0.6, 0.3), 2., (0.5, 0.5)),
    ];
    for (zoom, center, to, (cx, cy)) in cases {
        let at = point(view.origin.x + view.size.width * cx, view.origin.y + view.size.height * cy);
        let before = model::fraction_at(view, zoom, center, at);
        let (zoom2, center2) = model::zoom_at(view, (zoom, center), to, at);
        let after = model::fraction_at(view, zoom2, center2, at);
        assert_eq!(zoom2, to);
        assert!((before.0 - after.0).abs() < 1e-4 && (before.1 - after.1).abs() < 1e-4, "{before:?} {after:?}");
        let image = model::placement(view, zoom2, center2);
        assert!(image.origin.x <= view.origin.x && image.bottom_right().x >= view.bottom_right().x);
        assert!(image.origin.y <= view.origin.y && image.bottom_right().y >= view.bottom_right().y);
    }
    // Zoom stays between fit and the maximum; near an edge the center clamps so the image covers.
    let corner = point(view.origin.x, view.origin.y);
    assert_eq!(model::zoom_at(view, (1., (0.5, 0.5)), 0.5, corner).0, 1.);
    assert_eq!(model::zoom_at(view, (1., (0.5, 0.5)), 100., corner).0, model::MAX_ZOOM);
    assert_eq!(model::clamp_center(4., (0., 1.)), (0.125, 0.875));
}

#[test]
fn the_wheel_zooms_a_drag_pans_without_selecting_and_a_double_click_resets() {
    let mut app = TestAppContext::single();
    let (lab, cx) = page(&mut app);
    prepared(&lab, cx);
    let at = on_photo(cx, 0.75, 0.5);
    cx.simulate_event(ScrollEvent { position: at, delta: ScrollDelta::Lines(point(0., 10.)), ..Default::default() });
    let (zoom, center) = cx.update(|_, cx| (lab.read(cx).settings.zoom, lab.read(cx).settings.center));
    assert!(zoom > 1.5, "the wheel zoomed in: {zoom}");
    assert!(center.0 > 0.5, "toward the cursor: {center:?}");
    // Drag away from the divider: the view pans and the selection stays.
    let from = on_photo(cx, 0.8, 0.5);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    let to = on_photo(cx, 0.9, 0.6);
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| {
        let lab = lab.read(cx);
        assert!(lab.settings.center.0 < center.0 && lab.settings.center.1 < center.1, "{:?}", lab.settings.center);
        assert_eq!(lab.settings.selected, DEFAULT_SELECTION, "a pan doesn't select");
        assert!(!lab.surface.is_active());
    });
    // A pinch zooms too; a double-click goes back to fit.
    lab.update(cx, |lab, _| lab.zoom_by(2., at));
    let at = on_photo(cx, 0.8, 0.8);
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| {
        let settings = lab.read(cx).settings;
        assert_eq!((settings.zoom, settings.center), (1., (0.5, 0.5)));
    });
}

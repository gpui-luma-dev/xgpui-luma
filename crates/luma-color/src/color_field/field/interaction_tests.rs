use super::state::{ColorFieldEvent, ColorFieldState};
use crate::color_field::{
    CircleDomain, ColorFieldModel2D, FieldDomain2D, PolygonDomain, RectDomain, SvAtHueModel, TriangleDomain,
};
use crate::color_slider::color_spec::Hsv;
use gpui::{
    prelude::*, Context, Entity, FocusHandle, Focusable, ScrollHandle, Render, Window, div, px, point, TestAppContext,
    VisualTestContext, Keystroke, KeyDownEvent, KeyUpEvent, Subscription, MouseMoveEvent, ScrollEvent, ScrollDelta,
};
use xgpui_luma::focus::LumaFocusScopeExt;
use xgpui_luma::interaction::PointerFocusPolicy;
use std::{cell::RefCell, rc::Rc, sync::Arc};

struct Page {
    field: Entity<ColorFieldState>,
    scope: FocusHandle,
    before: FocusHandle,
    after: FocusHandle,
    scroll: ScrollHandle,
    ancestor_keys: usize,
    block_bubble_pointer: bool,
    hue: Option<Entity<xgpui_luma::controls::slider::SliderControl>>,
    bubbled_moves: usize,
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("page")
            .w(px(300.0))
            .h(px(300.0))
            .luma_focus_scope(&self.scope)
            .on_key_down(cx.listener(|page, _, _, _| page.ancestor_keys += 1))
            .on_mouse_move(cx.listener(|page, _, _, cx| {
                page.bubbled_moves += 1;
                if page.block_bubble_pointer {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|page, _, _, cx| {
                    if page.block_bubble_pointer {
                        cx.stop_propagation();
                    }
                }),
            )
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(div().id("before").track_focus(&self.before).h(px(10.0)))
            .child(div().w(px(200.0)).h(px(200.0)).child(self.field.clone()))
            .child(div().id("after").track_focus(&self.after).h(px(10.0)))
            .when_some(self.hue.clone(), |root, hue| root.child(div().h(px(24.0)).w(px(200.0)).child(hue)))
            .child(div().h(px(1000.0)))
    }
}
fn initial() -> Hsv {
    Hsv { h: 120.0, s: 0.5, v: 0.5, a: 0.7 }
}
fn state() -> ColorFieldState {
    ColorFieldState::saturation_value_rect("field", initial(), 16.0).vector().samples_per_axis(8)
}
fn setup(
    app: &mut TestAppContext,
    state: ColorFieldState,
) -> (Entity<Page>, &mut VisualTestContext, Entity<ColorFieldState>) {
    let (page, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        xgpui_luma::focus::bind_default_focus_keys(cx);
        let before = cx.focus_handle().tab_stop(true);
        before.focus(window, cx);
        Page {
            field: cx.new(|_| state),
            scope: cx.focus_handle(),
            before,
            after: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            ancestor_keys: 0,
            block_bubble_pointer: false,
            hue: None,
            bubbled_moves: 0,
        }
    });
    cx.run_until_parked();
    let field = cx.update(|_, app| page.read(app).field.clone());
    (page, cx, field)
}
fn focus(field: &Entity<ColorFieldState>, cx: &mut VisualTestContext) {
    cx.update(|window, app| field.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
}
fn key(cx: &mut VisualTestContext, stroke: &'static str, down: bool) {
    let keystroke = Keystroke::parse(stroke).unwrap();
    if down {
        cx.simulate_event(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false });
    } else {
        cx.simulate_event(KeyUpEvent { keystroke });
    }
    cx.run_until_parked();
}
fn events(
    field: &Entity<ColorFieldState>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<ColorFieldEvent>>>, Subscription) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let sub = cx.update(|_, app| {
        app.subscribe(field, {
            let log = log.clone();
            move |_, event: &ColorFieldEvent, _| log.borrow_mut().push(event.clone())
        })
    });
    (log, sub)
}
fn changes(log: &[ColorFieldEvent]) -> usize {
    log.iter().filter(|e| matches!(e, ColorFieldEvent::ValueChanged(_))).count()
}
fn releases(log: &[ColorFieldEvent]) -> usize {
    log.iter().filter(|e| matches!(e, ColorFieldEvent::Commit(_))).count()
}

#[test]
fn arrows_repeat_shift_and_release_without_drag_events_or_ancestor_keys() {
    let mut app = TestAppContext::single();
    let (page, cx, field) = setup(&mut app, state());
    focus(&field, cx);
    let (log, _sub) = events(&field, cx);
    // Consumers commonly mirror Change back into the field; that must not end a gesture.
    let _mirror = cx.update(|_, app| {
        app.subscribe(&field, |field, event: &ColorFieldEvent, app| {
            if let ColorFieldEvent::ValueChanged(hsv) = event {
                field.update(app, |state, cx| state.set_hsv(*hsv, cx));
            }
        })
    });
    key(cx, "right", true);
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("right").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    key(cx, "shift-up", true);
    key(cx, "right", false);
    assert_eq!(releases(&log.borrow()), 0);
    key(cx, "up", false);
    assert_eq!(changes(&log.borrow()), 3);
    assert_eq!(releases(&log.borrow()), 1);
    assert!(
        !log.borrow()
            .iter()
            .any(|e| matches!(e, ColorFieldEvent::DragStarted { .. } | ColorFieldEvent::DragEnded { .. }))
    );
    cx.update(|_, app| {
        let hsv = field.read(app).hsv;
        assert!((hsv.s - 0.52).abs() < 0.00001);
        assert!((hsv.v - 0.6).abs() < 0.00001);
        assert_eq!((hsv.h, hsv.a), (120.0, 0.7));
        assert_eq!(page.read(app).ancestor_keys, 0);
    });
    key(cx, "cmd-right", true);
    cx.update(|_, app| assert_eq!(page.read(app).ancestor_keys, 1));
}

#[test]
fn tab_blur_disabled_and_tab_override_preserve_value_ownership() {
    let mut app = TestAppContext::single();
    let (page, cx, field) = setup(&mut app, state());
    key(cx, "right", true);
    cx.update(|_, app| assert_eq!(field.read(app).hsv, initial()));
    cx.simulate_keystrokes("tab");
    cx.update(|window, app| assert!(field.read(app).focus_handle(app).is_focused(window)));
    let (log, _sub) = events(&field, cx);
    key(cx, "right", true);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(releases(&log.borrow()), 1);
    cx.update(|window, app| assert!(page.read(app).after.is_focused(window)));
    cx.simulate_keystrokes("shift-tab");
    key(cx, "up", true);
    field.update(cx, |state, cx| state.set_enabled(false, cx));
    cx.run_until_parked();
    assert_eq!(releases(&log.borrow()), 2);
    cx.update(|window, app| {
        assert!(!field.read(app).focus_handle(app).is_focused(window));
        page.read(app).before.clone().focus(window, app);
    });
    cx.simulate_keystrokes("tab");
    cx.update(|window, app| assert!(page.read(app).after.is_focused(window)));
    let value = cx.update(|_, app| field.read(app).hsv);
    cx.simulate_click(point(px(20.0), px(40.0)), Default::default());
    key(cx, "right", true);
    cx.update(|_, app| assert_eq!(field.read(app).hsv, value));

    let mut app = TestAppContext::single();
    let (page, cx, _) = setup(&mut app, state().tab_stop(false));
    cx.simulate_keystrokes("tab");
    cx.update(|window, app| assert!(page.read(app).after.is_focused(window)));
}

#[test]
fn pointer_focus_override_and_wheel_preserve_mouse_lifecycle() {
    for policy in [PointerFocusPolicy::Focus, PointerFocusPolicy::Preserve] {
        let mut app = TestAppContext::single();
        let (page, cx, field) = setup(&mut app, state().pointer_focus_policy(policy));
        let (log, _sub) = events(&field, cx);
        cx.simulate_event(MouseMoveEvent { position: point(px(150.0), px(60.0)), ..Default::default() });
        cx.run_until_parked();
        cx.update(|window, app| {
            assert!(page.read(app).before.is_focused(window));
            assert_eq!(field.read(app).hsv, initial());
        });
        cx.simulate_click(point(px(150.0), px(60.0)), Default::default());
        cx.run_until_parked();
        cx.update(|window, app| {
            assert_eq!(field.read(app).focus_handle(app).is_focused(window), policy == PointerFocusPolicy::Focus);
            assert!((field.read(app).hsv.s - 0.75).abs() < 0.00001);
        });
        assert_eq!(releases(&log.borrow()), 1);
        assert_eq!(log.borrow().iter().filter(|e| matches!(e, ColorFieldEvent::DragStarted { .. })).count(), 1);
        assert_eq!(log.borrow().iter().filter(|e| matches!(e, ColorFieldEvent::DragEnded { .. })).count(), 1);
        let value = cx.update(|_, app| field.read(app).hsv);
        cx.simulate_event(ScrollEvent {
            position: point(px(100.0), px(100.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-30.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        cx.update(|_, app| {
            assert_eq!(field.read(app).hsv, value);
            assert_eq!(page.read(app).scroll.offset().y, px(-30.0));
        });
    }
}

#[test]
fn custom_steps_clamp_to_each_domain_and_boundary_does_not_emit_changes() {
    let domains: Vec<Arc<dyn crate::color_field::FieldDomain2D>> = vec![
        Arc::new(RectDomain),
        Arc::new(CircleDomain),
        Arc::new(TriangleDomain::up()),
        Arc::new(PolygonDomain::new(vec![(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)])),
    ];
    for domain in domains {
        let mut app = TestAppContext::single();
        let (_, cx, field) = setup(
            &mut app,
            ColorFieldState::new("shape", initial(), domain.clone(), Arc::new(SvAtHueModel))
                .vector()
                .samples_per_axis(8)
                .keyboard_steps(0.25, 1.0),
        );
        focus(&field, cx);
        key(cx, "right", true);
        key(cx, "right", false);
        cx.update(|_, app| assert!((field.read(app).hsv.s - 0.75).abs() < 0.00001));
        for stroke in ["shift-up", "shift-left", "shift-down", "shift-right"] {
            key(cx, stroke, true);
            key(cx, stroke, false);
            cx.update(|_, app| {
                let state = field.read(app);
                let uv = state.model.uv_from_hsv(&state.hsv);
                let clamped = domain.clamp_uv(uv);
                // Polygon hit testing excludes some boundary points; projection still permits them.
                assert!((uv.0 - clamped.0).abs() < 0.00001 && (uv.1 - clamped.1).abs() < 0.00001);
                assert_eq!((state.hsv.h, state.hsv.a), (120.0, 0.7));
            });
        }
    }
    let mut app = TestAppContext::single();
    let (_, cx, field) = setup(&mut app, state().keyboard_steps(f32::NAN, -1.0));
    field.update(cx, |state, cx| state.set_hsv(Hsv { s: 1.0, ..initial() }, cx));
    focus(&field, cx);
    let (log, _sub) = events(&field, cx);
    key(cx, "right", true);
    key(cx, "right", false);
    assert_eq!(changes(&log.borrow()), 0);
    assert_eq!(releases(&log.borrow()), 0);
    key(cx, "left", true);
    key(cx, "left", false);
    cx.update(|_, app| assert!((field.read(app).hsv.s - 0.99).abs() < 0.00001));
}

#[test]
fn wheel_model_moves_spatially_and_preserves_value_and_alpha() {
    let mut app = TestAppContext::single();
    let (_, cx, field) = setup(
        &mut app,
        ColorFieldState::hue_saturation_wheel("wheel", initial(), 16.0).vector().samples_per_axis(8),
    );
    focus(&field, cx);
    let before = cx.update(|_, app| {
        let state = field.read(app);
        state.model.uv_from_hsv(&state.hsv)
    });
    key(cx, "right", true);
    key(cx, "right", false);
    cx.update(|_, app| {
        let state = field.read(app);
        let after = state.model.uv_from_hsv(&state.hsv);
        assert!((after.0 - before.0 - 0.01).abs() < 0.00001);
        assert!((after.1 - before.1).abs() < 0.00001);
        assert_eq!((state.hsv.v, state.hsv.a), (initial().v, initial().a));
    });
}

#[test]
fn pointer_drag_tracks_outside_with_bubble_blocker_until_left_release() {
    use gpui::{MouseButton, MouseDownEvent, MouseUpEvent};
    let mut app = TestAppContext::single();
    let (page, cx, field) = setup(&mut app, state());
    page.update(cx, |page, cx| {
        page.block_bubble_pointer = true;
        cx.notify();
    });
    cx.run_until_parked();
    let (log, _subscription) = events(&field, cx);
    cx.simulate_event(MouseDownEvent {
        position: point(px(100.0), px(100.0)),
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    cx.run_until_parked();
    let outside = point(px(250.0), px(50.0));
    cx.simulate_event(MouseMoveEvent {
        position: outside,
        pressed_button: Some(MouseButton::Left),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.update(|_, app| {
        let state = field.read(app);
        assert!(state.is_interaction_active());
        assert_eq!(state.hsv.s, 1.0);
    });
    cx.simulate_event(MouseUpEvent { position: outside, button: MouseButton::Right, ..Default::default() });
    cx.run_until_parked();
    cx.update(|_, app| assert!(field.read(app).is_interaction_active()));
    cx.simulate_event(MouseUpEvent { position: outside, button: MouseButton::Left, ..Default::default() });
    cx.run_until_parked();
    let released = cx.update(|_, app| {
        assert!(!field.read(app).is_interaction_active());
        field.read(app).hsv
    });
    assert_eq!(releases(&log.borrow()), 1);
    cx.simulate_event(MouseMoveEvent { position: point(px(20.0), px(150.0)), ..Default::default() });
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(field.read(app).hsv, released));
}

#[test]
fn field_drag_over_hue_slider_owns_moves_and_release() {
    use gpui::{MouseButton, MouseDownEvent, MouseUpEvent};
    use crate::color_slider::ColorSliderBuilder;
    let mut app = TestAppContext::single();
    let (page, cx, field) = setup(&mut app, state());
    let hue = page.update(cx, |page, cx| {
        let hue = ColorSliderBuilder::hue("neighbor-hue", 120.0).spawn(cx);
        page.hue = Some(hue.clone());
        cx.notify();
        hue
    });
    cx.run_until_parked();
    cx.simulate_event(MouseDownEvent {
        position: point(px(100.0), px(100.0)),
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    cx.run_until_parked();
    let before = cx.update(|_, app| page.read(app).bubbled_moves);
    for x in [30.0, 100.0, 180.0] {
        cx.simulate_event(MouseMoveEvent {
            position: point(px(x), px(230.0)),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        });
        cx.run_until_parked();
        cx.update(|_, app| {
            assert!(field.read(app).is_interaction_active());
            assert_eq!(field.read(app).hsv.v, 0.0);
            assert_eq!(hue.read(app).value(), 120.0);
            assert_eq!(page.read(app).bubbled_moves, before);
        });
    }
    cx.simulate_event(MouseUpEvent {
        position: point(px(180.0), px(230.0)),
        button: MouseButton::Left,
        ..Default::default()
    });
    cx.run_until_parked();
    cx.update(|_, app| assert!(!field.read(app).is_interaction_active()));
    // A fresh press can now operate the neighboring hue slider normally.
    cx.simulate_event(MouseDownEvent {
        position: point(px(170.0), px(230.0)),
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    cx.simulate_event(MouseUpEvent {
        position: point(px(170.0), px(230.0)),
        button: MouseButton::Left,
        ..Default::default()
    });
    cx.run_until_parked();
    cx.update(|_, app| assert_ne!(hue.read(app).value(), 120.0));
}

/// A field reads `color_field.lss` (#545): the thumb size only with its own binding (else the size it was built
/// with), the rectangle's radius by its `shape`, pinned states in place of live ones, and focus as events.
#[test]
fn field_style_follows_its_binding_shape_pinned_states_and_focus() {
    use xgpui_luma::style::lss::{Overrides, PartId, Prop};
    use xgpui_luma::style::{PartRead, StyleBinding};
    use xgpui_luma::theme::InteractionState;

    let mut app = TestAppContext::single();
    let (_, cx, field) = setup(&mut app, ColorFieldState::saturation_value_rect("field", initial(), 22.0).vector());
    let (log, _subscription) = events(&field, cx);
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(field.read(app).drawn_thumb_size(), 22.0, "unbound: the built thumb size"));

    let binding = StyleBinding::sdk(super::state::COLOR_FIELD_STYLE).overrides(Overrides::new().set(
        PartId::ROOT,
        Prop::new("thumb_size"),
        30.0,
    ));
    field.update(cx, |field, cx| field.set_style_binding(Some(binding), cx));
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(field.read(app).drawn_thumb_size(), 30.0, "bound: the .lss thumb size"));

    cx.update(|_, app| {
        let field = field.read(app);
        let rest = field.resolve_style(InteractionState::default());
        assert_eq!(rest.part(PartId::new("field")).number_opt("radius"), Some(4.0), "a rectangle has corners");
        let width = |style: &xgpui_luma::style::lss::Resolved| style.part(PartId::new("thumb")).number("border_width");
        let hovered = field.resolve_style(InteractionState { hovered: true, ..Default::default() });
        assert!(width(&hovered) > width(&rest), "hover thickens the thumb's ring");
    });
    field.update(cx, |field, cx| {
        field.set_pinned_states(Some(InteractionState { disabled: true, ..Default::default() }), cx)
    });
    cx.update(|_, app| {
        let style = field.read(app).resolve_style(InteractionState::default());
        assert!(style.part(PartId::new("field")).opacity() < 1.0, "pinned disabled fades the field");
    });
    field.update(cx, |field, cx| field.set_pinned_states(None, cx));

    let wheel = ColorFieldState::hue_saturation_wheel("wheel", initial(), 16.0);
    let style = wheel.resolve_style(InteractionState::default());
    assert_eq!(style.part(PartId::new("field")).number_opt("radius"), None, "a wheel has no corners");

    focus(&field, cx);
    cx.run_until_parked();
    assert!(log.borrow().contains(&ColorFieldEvent::FocusChanged { focused: true }), "{:?}", log.borrow());
}

/// A turned field is the same field, picture, thumb, pointer and arrows together (#545): turned a quarter clockwise,
/// the field's top-left corner is drawn top-right.
#[test]
fn a_rotated_field_turns_its_pointer_thumb_and_arrows() {
    let mut app = TestAppContext::single();
    let (_, cx, field) = setup(&mut app, state().rotation(90.0));
    cx.run_until_parked();

    // The box is x 0..200, y 10..210. A press near its top-right corner is near the field's top-left: low
    // saturation, high value.
    cx.simulate_click(point(px(190.0), px(20.0)), Default::default());
    cx.run_until_parked();
    cx.update(|_, app| {
        let hsv = field.read(app).hsv;
        assert!((hsv.s - 0.05).abs() < 1e-3 && (hsv.v - 0.95).abs() < 1e-3, "{hsv:?}");
        let field = field.read(app);
        let (u, v) = field.thumb_uv(field.domain.as_ref(), field.model.as_ref());
        assert!(
            (u - 0.95).abs() < 1e-3 && (v - 0.05).abs() < 1e-3,
            "the thumb is drawn at the pressed point: {u} {v}"
        );
    });

    // Right on screen is up in the field (higher value), not along the field's own horizontal axis.
    field.update(cx, |field, cx| field.set_hsv(initial(), cx));
    focus(&field, cx);
    key(cx, "right", true);
    key(cx, "right", false);
    cx.update(|_, app| {
        let hsv = field.read(app).hsv;
        assert!((hsv.s - 0.5).abs() < 1e-4 && (hsv.v - 0.51).abs() < 1e-4, "{hsv:?}");
    });

    // Turned back to none, the same press is the old one.
    field.update(cx, |field, cx| field.set_rotation(0.0, cx));
    cx.simulate_click(point(px(150.0), px(60.0)), Default::default());
    cx.run_until_parked();
    cx.update(|_, app| assert!((field.read(app).hsv.s - 0.75).abs() < 1e-4));
}

/// The raster picture is turned like the field is: a quarter turn of the rectangle moves white to the top-right
/// corner, and of the wheel moves the color at its left to its top.
#[test]
fn the_raster_picture_follows_the_rotation() {
    use super::paint_raster::rasterize_domain_image;
    use crate::color_field::{FieldRotation, HueSaturationWheelModel};
    use gpui::size;

    let hsv = Hsv { h: 0.0, s: 1.0, v: 1.0, a: 1.0 };
    let pixel = |image: &gpui::RenderImage, x: usize, y: usize| -> [u8; 4] {
        let side = (image.size(0).width.0) as usize;
        let bytes = image.as_bytes(0).expect("pixels");
        let at = (y * side + x) * 4;
        [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
    };
    let image = |domain: &dyn FieldDomain2D, model: &dyn ColorFieldModel2D, degrees: f32| {
        rasterize_domain_image(size(px(100.0), px(100.0)), domain, model, hsv, 0, FieldRotation::from_degrees(degrees))
            .expect("an image")
    };

    // The field is drawn at 3× (300 px). Saturation/value at hue 0: its top-left is white, its bottom-left black.
    let turned = image(&RectDomain, &SvAtHueModel, 90.0);
    let near = |actual: [u8; 4], expected: [u8; 4]| actual.iter().zip(&expected).all(|(a, e)| a.abs_diff(*e) <= 12);
    assert!(
        near(pixel(&turned, 297, 2), [255, 255, 255, 255]),
        "white is top-right: {:?}",
        pixel(&turned, 297, 2)
    );
    assert!(near(pixel(&turned, 2, 2), [0, 0, 0, 255]), "black is top-left: {:?}", pixel(&turned, 2, 2));

    // The wheel's color at its left (75, 150) is drawn at its top (149, 75) after a quarter turn.
    let (still, turned) = (
        image(&CircleDomain, &HueSaturationWheelModel, 0.0),
        image(&CircleDomain, &HueSaturationWheelModel, 90.0),
    );
    let (was, now) = (pixel(&still, 75, 150), pixel(&turned, 149, 75));
    assert!(was.iter().zip(&now).all(|(a, b)| a.abs_diff(*b) <= 6), "{was:?} vs {now:?}");
    assert_ne!(pixel(&still, 149, 75), now, "the wheel's top is not the same color any more");
}

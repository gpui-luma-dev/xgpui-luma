use super::*;
use gpui::TestAppContext;

fn lab(app: &mut TestAppContext) -> (gpui::Entity<ZetaLab>, &mut gpui::VisualTestContext) {
    app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
    let (lab, cx) = app.add_window_view(|_, cx| ZetaLab::new(crate::theme::default_look(), cx));
    lab.update(cx, |lab, cx| lab.enter("Zeta Mapping", cx));
    cx.run_until_parked();
    (lab, cx)
}

#[test]
fn the_page_renders_every_lab_screen_slot_around_the_graph() {
    let mut app = TestAppContext::single();
    let (_, cx) = lab(&mut app);
    for slot in [
        "zeta-crumb",
        "zeta-title",
        "zeta-hero",
        "zeta-caption",
        "zeta-controls",
        "zeta-cards",
        "zeta-panel-wide",
        "zeta-panel-narrow",
        "zeta-note",
        "zeta-credits",
        "zeta-plot",
        "zeta-source",
    ] {
        assert!(cx.debug_bounds(slot).is_some(), "{slot}");
    }
    let plot = cx.debug_bounds("zeta-plot").unwrap();
    assert_eq!(plot.size.height, px(GRAPH_HEIGHT), "the graph is a fixed-height hero");
    let hero = cx.debug_bounds("zeta-hero").unwrap();
    assert!(plot.size.width >= hero.size.width - px(1.), "the graph spans the hero");
}

#[test]
fn scrubbing_pauses_and_the_stops_jump_to_their_phase() {
    let mut app = TestAppContext::single();
    let (lab, cx) = lab(&mut app);
    lab.update(cx, |lab, cx| {
        assert!(lab.playing);
        lab.pause_at(0.72);
        cx.notify();
    });
    cx.run_until_parked();
    lab.update(cx, |lab, _| assert!((lab.phase - 0.72).abs() < 1e-12 && !lab.playing));
    for (index, (_, phase)) in controls::STAGES.iter().enumerate() {
        let button = cx.update(|_, cx| lab.read(cx).controls.stages[index].clone());
        button.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
        cx.run_until_parked();
        lab.update(cx, |lab, _| assert_eq!((lab.phase, lab.playing), (*phase, false), "stop {index}"));
    }
    // Replaying from the end restarts the sequence.
    lab.update(cx, |lab, _| {
        lab.toggle_playback();
        assert!(lab.phase == 0. && lab.playing);
    });
}

#[test]
fn playback_advances_and_the_timeline_follows_without_echoing() {
    let mut app = TestAppContext::single();
    let (lab, cx) = lab(&mut app);
    lab.update(cx, |lab, cx| {
        lab.last = Some(Instant::now() - std::time::Duration::from_millis(100));
        cx.notify();
    });
    cx.run_until_parked();
    lab.update(cx, |lab, _| {
        assert!(lab.phase > 0., "the timeline advanced");
        assert!(lab.playing, "an echoed slider change must not pause playback");
        assert_eq!(lab.synced_phase, lab.phase, "synced {} phase {}", lab.synced_phase, lab.phase);
    });
}

#[test]
fn changing_sigma_keeps_the_source_parameter_in_both_motion_modes() {
    let mut app = TestAppContext::single();
    let (lab, cx) = lab(&mut app);
    for steady in [true, false] {
        lab.update(cx, |lab, cx| {
            lab.set_constant_speed(steady);
            lab.pause_at(0.8);
            cx.notify();
        });
        cx.run_until_parked();
        let before = lab.update(cx, |lab, _| lab.tip(lab.trace.as_ref().unwrap()).0);
        lab.update(cx, |lab, cx| {
            lab.set_sigma(0.6);
            cx.notify();
        });
        cx.run_until_parked();
        let after = lab.update(cx, |lab, _| lab.tip(lab.trace.as_ref().unwrap()).0);
        assert!((before - after).abs() < 1e-3, "steady={steady}: t {before} -> {after}");
        lab.update(cx, |lab, cx| {
            lab.set_sigma(0.5);
            cx.notify();
        });
        cx.run_until_parked();
    }
}

#[test]
fn leaving_stops_the_animation_and_it_stays_stopped_on_return() {
    let mut app = TestAppContext::single();
    let (lab, cx) = lab(&mut app);
    lab.update(cx, |lab, _| assert!(lab.playing));
    lab.update(cx, |lab, cx| lab.leave(cx));
    lab.update(cx, |lab, cx| {
        assert!(!lab.playing && !lab.active);
        lab.enter("Zeta Mapping", cx);
    });
    cx.run_until_parked();
    lab.update(cx, |lab, _| assert!(!lab.playing, "returning does not resume it"));
}

#[test]
fn the_page_asks_the_shell_for_three_finger_zoom() {
    let mut app = TestAppContext::single();
    let (lab, cx) = lab(&mut app);
    cx.update(|_, cx| assert!(lab.read(cx).presentation(cx).three_finger_zoom));
}

#[test]
fn the_pan_and_zoom_input_moves_the_view() {
    let mut app = TestAppContext::single();
    let (lab, cx) = lab(&mut app);
    let plot = cx.debug_bounds("zeta-plot").unwrap();
    let start = plot.center() - gpui::point(px(100.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(start + gpui::point(px(40.), px(10.)), MouseButton::Left, Default::default());
    cx.simulate_mouse_up(start + gpui::point(px(40.), px(10.)), MouseButton::Left, Default::default());
    lab.update(cx, |lab, _| assert!(lab.view.is_moved(), "dragging the graph pans it"));
    cx.simulate_event(gpui::PinchEvent {
        position: plot.center(),
        delta: 0.5,
        modifiers: Default::default(),
        phase: gpui::TouchPhase::Moved,
    });
    lab.update(cx, |lab, _| assert!(lab.view.zoom() > 1.4, "pinch zooms in: {}", lab.view.zoom()));
    let reset = cx.update(|_, cx| lab.read(cx).controls.reset_view.clone());
    reset.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
    lab.update(cx, |lab, _| assert!(!lab.view.is_moved()));
}

#[test]
fn dragging_the_inset_line_sets_sigma_in_steps() {
    let mut app = TestAppContext::single();
    let (lab, cx) = lab(&mut app);
    let inset = cx.debug_bounds("zeta-source").unwrap();
    let (left, right, ..) = graph::inset_plot(inset);
    let at = |fraction: f64| gpui::point(px((left + (right - left) * fraction) as f32), inset.center().y);
    cx.simulate_mouse_down(at(0.), MouseButton::Left, Default::default());
    cx.simulate_mouse_up(at(0.), MouseButton::Left, Default::default());
    lab.update(cx, |lab, _| assert!((lab.sigma - 0.1).abs() < 1e-9, "clamped at the left: {}", lab.sigma));
    cx.simulate_mouse_down(at(0.5), MouseButton::Left, Default::default());
    cx.simulate_mouse_up(at(0.5), MouseButton::Left, Default::default());
    lab.update(cx, |lab, _| {
        assert!(
            (lab.sigma * 40.).fract().abs() < 1e-9 || ((lab.sigma * 40.).fract() - 1.).abs() < 1e-9,
            "0.025 steps"
        );
        assert!((0.1..=0.9).contains(&lab.sigma));
    });
}

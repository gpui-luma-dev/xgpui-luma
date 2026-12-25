use super::*;
use gpui::TestAppContext;

pub(super) fn check_curve_viewport(cx: &mut gpui::VisualTestContext, hero: &'static str, canvas: &'static str) {
    for height in [700., 1300., 2300., 700.] {
        cx.simulate_resize(gpui::size(px(1050.), px(height)));
        cx.run_until_parked();
        let bounds = cx.debug_bounds(canvas).unwrap();
        assert_eq!(bounds, cx.debug_bounds(hero).unwrap());
        match height {
            700. => assert_eq!(bounds.size.height, px(400.)),
            2300. => assert_eq!(bounds.size.height, bounds.size.width),
            _ => assert!(bounds.size.height > px(400.) && bounds.size.height < bounds.size.width, "{bounds:?}"),
        }
    }
}

fn lab(app: &mut TestAppContext) -> (gpui::Entity<ZetaLab>, &mut gpui::VisualTestContext) {
    app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
    let (lab, cx) = app.add_window_view(|_, cx| ZetaLab::new(crate::theme::default_look(), cx));
    lab.update(cx, |lab, cx| lab.enter("Zeta Mapping", cx));
    cx.run_until_parked();
    (lab, cx)
}

#[test]
fn paused_zeta_review_frames_are_distinct_and_repeatable() -> anyhow::Result<()> {
    use gpui::{HeadlessAppContext, NoopTextSystem, size};
    use image::imageops::crop_imm;
    use xgpui_luma::theme::ThemeMode;

    let mut cx = HeadlessAppContext::with_platform(
        Arc::new(NoopTextSystem::new()),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.update(xgpui_luma::init)?;
    let look = crate::theme::default_look();
    let window = cx.open_window(size(px(1280.), px(900.)), |_, cx| {
        cx.new(|cx| {
            let mut lab = ZetaLab::new(Arc::clone(&look), cx);
            lab.enter("Zeta Mapping", cx);
            lab
        })
    })?;
    cx.simulate_window_scale_factor_change(window.into(), 1.);

    let mut plots = Vec::new();
    for (name, phase, sigma) in [
        ("grid", 0., 0.5),
        ("mapping", 0.25, 0.5),
        ("mapped", 0.5, 0.5),
        ("trace", 0.72, 0.5),
        ("complete", 1., 0.5),
        ("offset-line", 0.72, 0.7),
    ] {
        window.update(&mut cx, |lab, _, cx| {
            lab.set_sigma(sigma);
            // Interactive changes preserve t. The review specifies an absolute timeline position.
            lab.pending_t = None;
            lab.pause_at(phase);
            cx.notify();
        })?;
        let mut capture = |mode| -> anyhow::Result<_> {
            look.set_mode(mode);
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })?;
            let image = cx.capture_screenshot(window.into())?;
            let (plot, inset) = window.read_with(&cx, |lab, _| {
                assert_eq!((lab.phase, lab.sigma, lab.playing), (phase, sigma, false), "{name}");
                (lab.area.get(), lab.source_area.get())
            })?;
            // Exclude the source inset and controls so they cannot mask a frozen graph.
            let left = f32::from(plot.left()).ceil() as u32;
            let top = f32::from(plot.top()).ceil() as u32;
            let right = f32::from(inset.left() - px(2.)).floor() as u32;
            let bottom = f32::from(plot.bottom()).floor() as u32;
            anyhow::ensure!(
                left < right && top < bottom && right <= image.width() && bottom <= image.height(),
                "{name}: invalid plot or inset bounds"
            );
            Ok(crop_imm(&image, left, top, right - left, bottom - top).to_image())
        };
        let plot = capture(ThemeMode::Dark)?;
        assert!(plot.pixels().any(|p| p[0] > 120 && p[1] > 100), "{name}: missing foreground");
        // Only the trace passes through green. The wire grid uses red and yellow.
        let has_trace = plot.pixels().any(|p| p[1] > 110 && p[1] - 35 > p[0] && p[1] - 20 > p[2]);
        assert_eq!(has_trace, phase > 0.5, "{name}: trace visibility");
        assert!(!plots.contains(&plot), "{name}: graph repeated an earlier pose");
        anyhow::ensure!(plot == capture(ThemeMode::Light)?, "{name}: paused graph changed with theme");
        anyhow::ensure!(plot == capture(ThemeMode::Dark)?, "{name}: paused graph changed on redraw");
        plots.push(plot);
    }
    Ok(())
}

#[test]
fn the_page_renders_every_lab_screen_slot_around_the_graph() {
    let mut app = TestAppContext::single();
    let (page, cx) = lab(&mut app);
    for slot in [
        "zeta-crumb",
        "zeta-title",
        "zeta-hero",
        "zeta-caption",
        "zeta-controls",
        "zeta-cards",
        "zeta-row-0",
        "zeta-features-row",
        "zeta-note",
        "zeta-plot",
        "zeta-source",
    ] {
        assert!(cx.debug_bounds(slot).is_some(), "{slot}");
    }
    assert!(cx.debug_bounds("zeta-features-body").is_none());
    for height in [800., 1350., 1800., 3000., 800.] {
        cx.simulate_resize(gpui::size(px(1050.), px(height)));
        cx.run_until_parked();
        let plot = cx.debug_bounds("zeta-plot").unwrap();
        let hero = cx.debug_bounds("zeta-hero").unwrap();
        assert_eq!(plot.size.width, hero.size.width);
        assert!(hero.bottom() > plot.bottom(), "timeline stays under the graph");
        match height {
            800. => assert_eq!(plot.size.height, px(400.)),
            3000. => assert_eq!(plot.size.height, plot.size.width),
            _ => {
                assert!(hero.size.height >= px(height * 0.5));
                assert!(plot.size.height > px(400.) && plot.size.height < plot.size.width, "{plot:?}");
            }
        }
        let settings = cx.debug_bounds("zeta-row-0").unwrap();
        let features = cx.debug_bounds("zeta-features-row").unwrap();
        assert!(settings.bottom() < features.top());
        assert_eq!(settings.size.width, hero.size.width);
        assert_eq!(features.size.width, hero.size.width);
    }
    cx.simulate_resize(gpui::size(px(1050.), px(3000.)));
    cx.run_until_parked();
    // Inspect the settled content without waiting for the accordion transition.
    let features = cx.update(|_, cx| page.read(cx).controls.features.clone());
    features.update(cx, |accordion, cx| accordion.set_motion_enabled(false, cx));
    for expanded in [true, false] {
        let row = cx.debug_bounds("zeta-features-row").unwrap();
        cx.simulate_click(gpui::point(row.center().x, row.top() + px(16.)), Default::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("zeta-features-body").is_some(), expanded);
    }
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

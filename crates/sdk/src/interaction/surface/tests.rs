use super::*;
use crate::interaction::ScrollBoundaryPolicy;
use gpui::Modifiers;
use gpui::{
    Context, FocusHandle, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, Render, ScrollDelta,
    TestAppContext, Window, div, point, prelude::*,
};

#[derive(Debug, PartialEq)]
enum Action {
    Camera(Navigation),
    Select(Option<u32>, bool),
    Move(u32, Point<Pixels>, bool),
    Marquee(Point<Pixels>, bool),
    Draw(Point<Pixels>),
    Drag(Point<Pixels>, bool),
    Release(Point<Pixels>, bool),
    Cancel,
}

type Log = Vec<Action>;

struct Probe<T> {
    focus: FocusHandle,
    surface: Surface<Log, T>,
    events: Log,
    bubbled: usize,
}

impl<T: Copy + 'static> Probe<T> {
    fn new(window: &mut Window, cx: &mut Context<Self>, build: impl FnOnce(&mut gpui::App) -> Surface<Log, T>) -> Self {
        window.activate_window();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self { focus, surface: build(cx), events: Vec::new(), bubbled: 0 }
    }
}

fn camera(log: &mut Log, request: Navigation) -> bool {
    log.push(Action::Camera(request));
    false // camera at its limit
}

fn editor(window: &mut Window, cx: &mut Context<Probe<u32>>) -> Probe<u32> {
    Probe::new(window, cx, |cx| {
        SurfacePolicy::editor()
            .background_marquee()
            .on_navigate(camera)
            .hit_test(|_, at| (at.x < px(50.)).then_some(42))
            .on_select(|log, target, additive| log.push(Action::Select(target, additive)))
            .on_move_start(|log, id, at, additive| log.push(Action::Move(id, at, additive)))
            .on_marquee_start(|log, at, additive| log.push(Action::Marquee(at, additive)))
            .on_drag(|log, at, free| log.push(Action::Drag(at, free)))
            .on_release(|log, at, free| log.push(Action::Release(at, free)))
            .on_cancel(|log| log.push(Action::Cancel))
            .bind(cx)
    })
}

impl<T: Copy + 'static> Render for Probe<T> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("root")
            .size_full()
            .track_focus(&self.focus)
            .surface_scope(cx)
            .on_scroll(cx.listener(|this, _, _, _| this.bubbled += 1))
            .child(div().id("surface").size(px(100.)).surface(&self.surface, |view| &mut view.events, cx))
    }
}

#[test]
fn pan_owns_the_press_even_after_space_is_released_and_the_pointer_leaves() {
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(editor);
    cx.run_until_parked();
    let from = point(px(10.), px(10.));
    let outside = point(px(140.), px(60.));
    let modifiers = Modifiers::default();
    let keystroke = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    cx.simulate_mouse_down(from, MouseButton::Left, modifiers);
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.simulate_mouse_move(outside, MouseButton::Left, modifiers);
    cx.simulate_mouse_up(outside, MouseButton::Left, modifiers);
    view.update(cx, |probe, _| {
        assert!(!probe.surface.is_active());
        assert_eq!(probe.events, [Action::Camera(Navigation::Pan(outside - from))]);
    });
}

#[test]
fn switching_tools_cancels_once_and_pan_bypasses_editor_callbacks() {
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(editor);
    cx.run_until_parked();
    let from = point(px(10.), px(10.));
    let to = point(px(80.), px(60.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    view.update(cx, |probe, _| {
        probe.surface.set_tool(SurfaceTool::Select, &mut probe.events);
        assert!(probe.surface.is_active());
        probe.surface.set_tool(SurfaceTool::Pan, &mut probe.events);
        assert!(!probe.surface.is_active());
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.simulate_click(from, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::shift());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::shift());
    view.update(cx, |probe, _| {
        assert_eq!(probe.surface.tool(), Some(SurfaceTool::Pan));
        assert_eq!(
            probe.events,
            [
                Action::Move(42, from, false),
                Action::Drag(to, false),
                Action::Cancel,
                Action::Camera(Navigation::Pan(to - from)),
            ]
        );
    });
}

#[test]
fn click_is_distinct_from_edit_and_escape_or_blur_cancels_once() {
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(editor);
    cx.run_until_parked();
    let from = point(px(10.), px(10.));
    let to = point(px(80.), px(60.));
    let modifiers = Modifiers::default();
    cx.simulate_mouse_down(from, MouseButton::Left, modifiers);
    cx.simulate_mouse_up(from + point(px(1.), px(1.)), MouseButton::Left, modifiers);
    cx.simulate_mouse_down(from, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(to, MouseButton::Left, modifiers);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
    cx.simulate_mouse_down(to, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(from, MouseButton::Left, modifiers);
    cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
    cx.run_until_parked();
    cx.simulate_mouse_up(from, MouseButton::Left, modifiers);
    view.update(cx, |probe, _| {
        assert!(!probe.surface.is_active());
        assert_eq!(
            probe.events,
            [
                Action::Select(Some(42), false),
                Action::Move(42, from, false),
                Action::Drag(to, false),
                Action::Cancel,
                Action::Marquee(to, false),
                Action::Drag(from, false),
                Action::Cancel,
            ]
        );
    });
}

#[test]
fn drawing_starts_on_press_and_deactivation_clears_the_stroke_and_space() {
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(|window, cx| {
        Probe::new(window, cx, |cx| {
            SurfacePolicy::drawing()
                .on_stroke_start(|log: &mut Log, at| log.push(Action::Draw(at)))
                .on_cancel(|log| log.push(Action::Cancel))
                .bind(cx)
        })
    });
    cx.run_until_parked();
    let position = point(px(10.), px(10.));
    let modifiers = Modifiers::default();
    cx.simulate_mouse_down(position, MouseButton::Left, modifiers);
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("space").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.run_until_parked();
    assert!(cx.update(|window, cx| space_held(window, cx)));
    cx.deactivate_window();
    cx.run_until_parked();
    assert!(!cx.update(|window, cx| space_held(window, cx)));
    view.update(cx, |probe, _| {
        assert!(!probe.surface.is_active());
        assert_eq!(probe.events, [Action::Draw(position), Action::Cancel]);
    });
}

#[test]
fn preferences_and_containment_apply_to_real_scroll_events() {
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(|window, cx| {
        Probe::new(window, cx, |cx| {
            SurfacePolicy::viewer().on_navigate(camera).scroll_boundary(ScrollBoundaryPolicy::Chain).bind(cx)
        })
    });
    cx.run_until_parked();
    let at = point(px(20.), px(10.));
    let center = point(px(50.), px(50.));
    let delta = point(px(0.), px(24.));
    let wheel = ScrollEvent { position: at, delta: ScrollDelta::Lines(point(0., 1.)), ..Default::default() };
    let precise = ScrollEvent { delta: ScrollDelta::Pixels(delta), ..wheel };
    let zoom = |anchor| Action::Camera(Navigation::Zoom { anchor, factor: 0.12_f64.exp() });
    cx.simulate_event(precise.clone());
    cx.simulate_event(wheel.clone());
    for modifiers in [
        Modifiers { control: true, ..Default::default() },
        Modifiers { platform: true, ..Default::default() },
    ] {
        cx.simulate_event(ScrollEvent { modifiers, ..precise });
    }
    view.update(cx, |probe, _| {
        assert_eq!(probe.bubbled, 4);
        assert_eq!(probe.events, [Action::Camera(Navigation::Pan(delta)), zoom(at), zoom(at), zoom(at)]);
        probe
            .surface
            .set_preferences(SurfacePreferences { scroll: ScrollPreference::Zoom, zoom_anchor: ZoomAnchor::Center });
    });
    cx.simulate_event(precise);
    view.update(cx, |probe, _| {
        assert_eq!(probe.bubbled, 5);
        assert_eq!(probe.events.last(), Some(&zoom(center)));
    });
}

#[test]
fn modifiers_are_sampled_at_press_for_selection_and_live_for_movement() {
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(editor);
    cx.run_until_parked();
    let from = point(px(10.), px(10.));
    let to = point(px(80.), px(60.));
    cx.simulate_click(to, Modifiers::shift());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::shift());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::alt());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.simulate_event(ScrollEvent { position: from, delta: ScrollDelta::Lines(point(0., 1.)), ..Default::default() });
    view.update(cx, |probe, _| {
        assert_eq!(probe.bubbled, 0, "default policy contains scroll at a camera limit");
        assert_eq!(
            &probe.events[..4],
            [
                Action::Select(None, true),
                Action::Move(42, from, true),
                Action::Drag(to, true),
                Action::Release(to, false),
            ]
        );
    });
}

#[test]
fn custom_modifiers_and_explicit_cancellation_use_the_bound_model() {
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(|window, cx| {
        Probe::new(window, cx, |cx| {
            SurfacePolicy::editor()
                .background_marquee()
                .modifiers(|keys| keys.control, |keys| keys.shift)
                .hit_test(|_, _| None::<u32>)
                .on_marquee_start(|log: &mut Log, at, additive| log.push(Action::Marquee(at, additive)))
                .on_drag(|log, at, free| log.push(Action::Drag(at, free)))
                .on_release(|log, at, free| log.push(Action::Release(at, free)))
                .on_cancel(|log| log.push(Action::Cancel))
                .bind(cx)
        })
    });
    cx.run_until_parked();
    let from = point(px(10.), px(10.));
    let to = point(px(80.), px(60.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::control());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::shift());
    view.update(cx, |probe, _| {
        probe.surface.cancel(&mut probe.events);
        probe.surface.cancel(&mut probe.events);
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    view.update(cx, |probe, _| {
        assert!(!probe.surface.is_active());
        assert_eq!(probe.events, [Action::Marquee(from, true), Action::Drag(to, true), Action::Cancel]);
    });
}

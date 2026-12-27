use super::*;
use luma_shell_common::window::open_shell_window;
use xgpui_luma::controls::resizable_panels::ResizablePanelsEvent;
use gpui::{MouseButton, MouseDownEvent, TestAppContext, point};

fn open_shell(app: &mut TestAppContext) -> (gpui::Entity<ChatShell>, gpui::VisualTestContext) {
    let (window, view) = app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        xgpui_luma::focus::bind_default_focus_keys(cx);
        open_shell_window(cx, gpui::WindowOptions::default(), "Shell: Chat", |window, cx| {
            ChatShell::new(window, cx, ShellThemeChoice::Default)
        })
        .unwrap()
    });
    let cx = gpui::VisualTestContext::from_window(window.into(), app);
    cx.run_until_parked();
    (view, cx)
}

#[test]
fn sidebar_restores_dragged_width_and_history_controls_after_either_collapse() {
    let mut app = TestAppContext::single();
    let (view, mut visual) = open_shell(&mut app);
    let cx = &mut visual;
    let start = point(cx.debug_bounds("chat-workspace").unwrap().left(), px(120.));
    let end = start + point(px(40.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    cx.run_until_parked();
    let open = cx.debug_bounds("chat-workspace").unwrap();
    assert!(open.left() > start.x);
    let toggle = cx.debug_bounds("chat-toggle").unwrap();
    let history = cx.debug_bounds("chat-forward").unwrap();
    assert!((history.right() - open.left() + px(8.)).abs() <= px(1.));
    let animated = std::rc::Rc::new(std::cell::Cell::new(false));
    let _subscription = cx.update(|_, cx| {
        let panels = view.read(cx).left.panels.clone();
        let animated = animated.clone();
        cx.subscribe(&panels, move |_, event: &ResizablePanelsEvent, _| {
            if let ResizablePanelsEvent::SizesChanged { sizes_px } = event
                && sizes_px[0] > 0.
                && sizes_px[0] < open.left().as_f32()
            {
                animated.set(true);
            }
        })
    });
    for double_click in [false, true] {
        if double_click {
            let seam = point(open.left(), start.y);
            cx.simulate_event(MouseDownEvent {
                position: seam,
                button: MouseButton::Left,
                click_count: 2,
                ..Default::default()
            });
            cx.simulate_mouse_up(seam, MouseButton::Left, Default::default());
        } else {
            cx.simulate_click(toggle.center(), Default::default());
        }
        cx.run_until_parked();
        assert!(animated.replace(false), "closing should render intermediate widths");
        let closed = cx.debug_bounds("chat-workspace").unwrap();
        assert_eq!(closed.left(), px(0.));
        let back = cx.debug_bounds("chat-back").unwrap();
        assert_eq!(toggle.right(), back.left());
        assert_eq!(back.right(), cx.debug_bounds("chat-forward").unwrap().left());
        assert_eq!(closed.right(), open.right());
        assert_eq!(cx.debug_bounds("chat-toggle").unwrap(), toggle);
        assert!(cx.debug_bounds("chat-forward").unwrap().left() < history.left());
        cx.simulate_click(toggle.center(), Default::default());
        cx.run_until_parked();
        assert!(animated.replace(false), "opening should render intermediate widths");
        assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), open);
        assert_eq!(cx.debug_bounds("chat-forward").unwrap(), history);
    }
}

#[test]
fn hover_preview_closes_on_selection_or_pointer_exit_unless_pinned() {
    let mut app = TestAppContext::single();
    let (_, mut visual) = open_shell(&mut app);
    let cx = &mut visual;
    let toggle = cx.debug_bounds("chat-toggle").unwrap().center();
    let open = cx.debug_bounds("chat-workspace").unwrap();
    let row = cx.debug_bounds("sidebar-row-review").unwrap().center();
    // Closing with the pointer still on the toggle must not reopen the sidebar.
    cx.simulate_mouse_move(toggle, None, Default::default());
    cx.simulate_click(toggle, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap().left(), px(0.));
    cx.simulate_mouse_move(open.center(), None, Default::default());
    cx.simulate_mouse_move(toggle, None, Default::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(point(toggle.x, row.y), None, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), open);
    // Going back up to the toggle from a row keeps the preview.
    cx.simulate_mouse_move(row, None, Default::default());
    cx.simulate_mouse_move(toggle, None, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), open);
    cx.simulate_mouse_move(row, None, Default::default());
    cx.simulate_click(row, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap().left(), px(0.));
    for y in [row.y, toggle.y] {
        cx.simulate_mouse_move(toggle, None, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(point(open.left() - px(2.), y), None, Default::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), open);
        cx.simulate_mouse_move(point(open.left() + px(2.), y), None, Default::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("chat-workspace").unwrap().left(), px(0.));
    }

    // Clicking the hover target pins the sidebar through subsequent selections.
    cx.simulate_mouse_move(toggle, None, Default::default());
    cx.run_until_parked();
    cx.simulate_click(toggle, Default::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(open.center(), None, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), open);
    cx.simulate_click(row, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), open);
}

#[test]
fn inspector_previews_pins_and_restores_independently() {
    let mut app = TestAppContext::single();
    let (_, mut visual) = open_shell(&mut app);
    let cx = &mut visual;
    let toggle = cx.debug_bounds("chat-inspector").unwrap().center();
    let left = cx.debug_bounds("chat-toggle").unwrap().center();
    let closed = cx.debug_bounds("chat-workspace").unwrap();
    assert!(closed.right() > toggle.x);
    for select in [true, false] {
        cx.simulate_mouse_move(toggle, None, Default::default());
        cx.run_until_parked();
        let open = cx.debug_bounds("chat-workspace").unwrap();
        assert_eq!(open.left(), closed.left());
        assert_eq!(closed.right() - open.right(), px(280.));
        let row = cx.debug_bounds("sidebar-row-files").unwrap().center();
        cx.simulate_mouse_move(row, None, Default::default());
        if select {
            cx.simulate_click(row, Default::default());
        } else {
            cx.simulate_mouse_move(point(open.right() - px(2.), row.y), None, Default::default());
        }
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), closed);
    }
    cx.simulate_mouse_move(toggle, None, Default::default());
    cx.run_until_parked();
    cx.simulate_click(toggle, Default::default());
    cx.simulate_mouse_move(closed.center(), None, Default::default());
    cx.run_until_parked();
    let open = cx.debug_bounds("chat-workspace").unwrap();
    assert!(open.right() < toggle.x);
    let start = point(open.right(), px(120.));
    let end = start - point(px(40.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    cx.run_until_parked();
    let resized = cx.debug_bounds("chat-workspace").unwrap();
    assert!(resized.right() < open.right());
    let seam = point(resized.right(), start.y);
    cx.simulate_event(MouseDownEvent {
        position: seam,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_mouse_up(seam, MouseButton::Left, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), closed);
    cx.simulate_click(toggle, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), resized);
    cx.simulate_click(left, Default::default());
    cx.run_until_parked();
    let right_only = cx.debug_bounds("chat-workspace").unwrap();
    assert_eq!(right_only.left(), px(0.));
    assert_eq!(right_only.right(), resized.right());
    cx.simulate_click(toggle, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("chat-workspace").unwrap().right(), closed.right());
}

#[test]
fn title_bar_switches_modes_without_moving_pinned_panels() {
    let mut app = TestAppContext::single();
    let (view, mut visual) = open_shell(&mut app);
    let cx = &mut visual;
    let inspector = cx.debug_bounds("chat-inspector").unwrap().center();
    cx.simulate_click(inspector, Default::default());
    cx.run_until_parked();
    let bounds = cx.debug_bounds("chat-workspace").unwrap();
    let dark = cx.update(|_, cx| view.read(cx).look.chrome().content_background);
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        let theme = cx.debug_bounds("chat-theme").unwrap();
        let inspector = cx.debug_bounds("chat-inspector").unwrap();
        for id in ["chat-toggle-icon", "chat-back-icon", "chat-forward-icon", "chat-theme-icon", "chat-inspector-icon"]
        {
            let icon = cx.debug_bounds(id).unwrap();
            let button = cx.debug_bounds(id.trim_end_matches("-icon")).unwrap();
            assert_eq!(icon.center(), button.center(), "{id}");
            assert_eq!(icon.size, gpui::size(px(18.), px(18.)), "{id}");
            assert_eq!(icon.center().y, theme.center().y, "{id}");
        }
        assert_eq!(theme.size, inspector.size);
        assert_eq!(theme.center().y, inspector.center().y);
        assert_eq!(inspector.left() - theme.right(), px(4.));
        cx.simulate_click(theme.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.look.mode(), mode);
            assert_eq!(shell.look.chrome().content_background == dark, mode == ThemeMode::Dark);
        });
        assert_eq!(cx.debug_bounds("chat-workspace").unwrap(), bounds);
    }
}

#[test]
fn shell_window_owns_the_title_bar() {
    let mut app = TestAppContext::single();
    let (_view, mut visual) = open_shell(&mut app);
    let cx = &mut visual;
    cx.update(|window, _| assert!(window.root::<xgpui_shell::ShellWindow>().flatten().is_some()));
    assert!(cx.debug_bounds("title-bar-row").is_none(), "the SDK TitleBar must not return");
    let row = cx.debug_bounds("shell-titlebar-bounds").expect("the shell draws the title bar");
    for face in ["chat-toggle-face", "chat-back-face", "chat-forward-face", "chat-theme-face"] {
        let center = cx.debug_bounds(face).unwrap().center().y;
        assert!((center - row.center().y).abs() <= px(1.), "{face} is off center: {center} in {row:?}");
    }

    // Walk the window by Tab alone; focus must not get stuck on a title bar control.
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
    for stop in 0..24 {
        let before = cx.update(|window, cx| window.focused(cx)).expect("tab stop");
        cx.simulate_keystrokes("tab");
        let after = cx.update(|window, cx| window.focused(cx)).expect("next tab stop");
        assert!(before != after, "Tab is dead at stop {stop}");
    }
}

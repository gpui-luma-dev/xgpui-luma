use super::*;
use super::titlebar::{CLOSED_TITLEBAR_WIDTH, titlebar_compartment_width};
use luma_shell_common::window::open_shell_window;
use gpui::{MouseButton, MouseDownEvent, TestAppContext, VisualTestContext, point};

fn assert_aligned(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let separator = cx.debug_bounds("shell-2026-separator").unwrap();
    let workspace = cx.debug_bounds("shell-2026-workspace").unwrap();
    assert!(
        (separator.origin.x - workspace.origin.x).abs() <= px(1.0),
        "separator {separator:?}, workspace {workspace:?}"
    );
    assert_eq!(cx.debug_bounds("shell-2026-sidebar-fill").unwrap().right(), workspace.left());
    let row = cx.debug_bounds("shell-titlebar-bounds").expect("the shell draws the title bar");
    assert!(cx.debug_bounds("title-bar-row").is_none(), "the SDK TitleBar must not return");
    for face in [
        "shell-2026-toggle-sidebar-face",
        "shell-2026-back-face",
        "shell-2026-forward-face",
        "shell-2026-theme-face",
    ] {
        let center = cx.debug_bounds(face).unwrap().center().y;
        assert!((center - row.center().y).abs() <= px(1.), "{face} is off center: {center} in {row:?}");
    }
    assert!(separator.bottom() < workspace.top(), "the two separators must remain disconnected");
    assert_eq!(cx.debug_bounds("shell-2026-rail-bounds").unwrap().size.width, RAIL_WIDTH);
    assert_eq!(cx.debug_bounds("shell-2026-rail-bounds").unwrap().top(), row.bottom());
}

#[test]
fn rendered_separator_tracks_drag_and_restores_from_both_collapse_paths() {
    let app = TestAppContext::single();
    let (window, view) = app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        open_shell_window(cx, gpui::WindowOptions::default(), "shell-2026", |window, cx| {
            Shell2026App::new(window, cx, ShellThemeChoice::Default)
        })
        .unwrap()
    });
    let mut visual = VisualTestContext::from_window(window.into(), &app);
    let cx = &mut visual;
    assert_aligned(cx);
    let workspace = cx.debug_bounds("shell-2026-workspace").unwrap();
    let start = point(workspace.left(), workspace.top() + px(100.0));
    let end = start + point(px(60.0), px(0.0));
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    assert_aligned(cx);
    let resized_width = cx.update(|_, cx| view.read(cx).sidebar_width);
    assert!(resized_width > INITIAL_SIDEBAR_WIDTH, "drag must resize the sidebar");
    let samples = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let panels = view.read(cx).panels.clone();
        let samples = samples.clone();
        cx.subscribe(&panels, move |_, event: &ResizablePanelsEvent, _| {
            if let ResizablePanelsEvent::SizesChanged { sizes_px } = event {
                samples.borrow_mut().push(sizes_px[0]);
            }
        })
    });
    let toggle = cx.debug_bounds("shell-2026-toggle-sidebar").unwrap().center();
    cx.simulate_click(toggle, Default::default());
    cx.run_until_parked();
    assert!(
        samples.borrow().iter().any(|&width| width > 0.0 && width < resized_width.as_f32()),
        "collapse must publish intermediate animated widths"
    );
    // The title bar content starts past any native controls.
    let origin = cx.debug_bounds("shell-example-title-bar").unwrap().left();
    let closed_separator = cx.debug_bounds("shell-2026-separator").unwrap();
    assert_eq!(closed_separator.left(), origin + CLOSED_TITLEBAR_WIDTH - px(1.0));
    assert_eq!(cx.debug_bounds("shell-2026-workspace").unwrap().left(), RAIL_WIDTH + CANVAS_BORDER);
    assert_eq!(cx.debug_bounds("shell-2026-rail-bounds").unwrap().size.width, RAIL_WIDTH);
    cx.simulate_click(toggle, Default::default());
    cx.run_until_parked();
    assert_aligned(cx);
    assert_eq!(cx.update(|_, cx| view.read(cx).sidebar_width), resized_width);

    let workspace = cx.debug_bounds("shell-2026-workspace").unwrap();
    let seam = point(workspace.left(), workspace.top() + px(100.0));
    samples.borrow_mut().clear();
    cx.simulate_event(MouseDownEvent {
        position: seam,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_mouse_up(seam, MouseButton::Left, Default::default());
    assert!(
        samples.borrow().iter().any(|&width| width > 0.0 && width < resized_width.as_f32()),
        "double-click collapse must also animate"
    );
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("shell-2026-separator").unwrap(), closed_separator);
    cx.simulate_click(toggle, Default::default());
    cx.run_until_parked();
    assert_aligned(cx);
    assert_eq!(cx.update(|_, cx| view.read(cx).sidebar_width), resized_width);
}

#[test]
fn separator_tracks_the_body_seam_including_native_and_fullscreen_insets() {
    for origin in [px(12.0), px(80.0), px(92.0)] {
        for width in [px(200.0), px(260.0), px(379.5), px(480.0)] {
            let separator_x = origin + titlebar_compartment_width(width, origin) - px(1.0);
            assert_eq!(separator_x, RAIL_WIDTH + CANVAS_BORDER + width);
        }
    }
}

#[test]
fn closed_separator_has_a_fixed_position_after_the_navigation_controls() {
    assert_eq!(titlebar_compartment_width(px(0.0), px(80.0)), CLOSED_TITLEBAR_WIDTH);
    assert_eq!(titlebar_compartment_width(px(0.0), px(92.0)), CLOSED_TITLEBAR_WIDTH);
}

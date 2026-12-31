use std::time::Duration;
use crate::language::{text, messages::*};
use super::*;
use gpui::TestAppContext;
use xgpui_luma_l10n::{self as l10n, L10nExt};

fn open(app: &mut TestAppContext) -> (Entity<LumaApp>, gpui::VisualTestContext) {
    let (window, view) = app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        xgpui_luma::key_handling::bind_default_control_keys(cx);
        xgpui_luma::focus::bind_default_focus_keys(cx);
        crate::language::install_messages(cx).unwrap();
        super::workspace::init(cx);
        super::titlebar::open_shell_window(cx).unwrap()
    });
    let mut cx = gpui::VisualTestContext::from_window(window.into(), app);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (view, cx)
}

fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let row = cx.debug_bounds(selector).unwrap_or_else(|| panic!("missing {selector}"));
    cx.simulate_click(row.center(), Default::default());
    cx.run_until_parked();
}

#[test]
fn theme_button_updates_only_the_current_window_appearance() {
    use xgpui_shell::ShellWindowAppearance;
    let mut app = TestAppContext::single();
    let (_, mut cx) = open(&mut app);
    let initial = cx.update(|window, cx| window.shell_appearance_override(cx).unwrap());
    let app_appearance = cx.update(|_, cx| cx.window_appearance());
    click(&mut cx, "shell-theme");
    cx.update(|window, cx| {
        assert_ne!(window.shell_appearance_override(cx).unwrap(), initial);
        assert_eq!(cx.window_appearance(), app_appearance);
    });
}

#[test]
fn sections_share_one_sidebar_and_settings_opens_visual_style() {
    let mut app = TestAppContext::single();
    let (view, mut visual) = open(&mut app);
    let cx = &mut visual;
    let workspace = cx.debug_bounds("shell-workspace").unwrap();
    assert_eq!(workspace.left(), SIDEBAR_WIDTH);
    click(cx, "sidebar-row-control-button");
    cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Control("button")));
    click(cx, "sidebar-row-shell-controls");
    click(cx, "sidebar-row-shell-custom");
    click(cx, "sidebar-row-control-shadow-button");
    cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Control("shadow-button")));
    assert!(cx.debug_bounds("workshop-shadow-stage").is_some());
    click(cx, "sidebar-row-custom-1");
    cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Custom(1)));
    assert!(cx.debug_bounds("sidebar-row-look-0").is_none());
    click(cx, "sidebar-row-shell-custom");
    assert!(cx.debug_bounds("sidebar-row-control-shadow-button").is_none());
    click(cx, "sidebar-row-shell-look");
    for (index, row) in ["sidebar-row-look-0", "sidebar-row-look-1", "sidebar-row-look-2", "sidebar-row-look-3"]
        .into_iter()
        .enumerate()
    {
        click(cx, row);
        cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Custom(3 + index)));
    }
    click(cx, "sidebar-row-shell-color");
    click(cx, "sidebar-row-composition-picker");
    cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Composition("picker")));
    click(cx, "sidebar-row-shell-settings");
    assert!(cx.debug_bounds("visual-style").is_some());
    assert_eq!(cx.debug_bounds("shell-workspace").unwrap(), workspace);
    click(cx, "sidebar-row-shell-controls");
    click(cx, "sidebar-row-control-accordion");
    cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Control("accordion")));
}

#[test]
fn sidebar_preview_dismisses_on_exit_or_selection_and_can_be_pinned() {
    let mut app = TestAppContext::single();
    let (_, mut visual) = open(&mut app);
    let cx = &mut visual;
    let toggle = cx.debug_bounds("shell-toggle-sidebar").unwrap().center();
    let outside = cx.debug_bounds("shell-workspace").unwrap().center();
    click(cx, "shell-toggle-sidebar");
    for action in ["exit", "select", "pin"] {
        let closed = cx.debug_bounds("shell-workspace").unwrap();
        assert_eq!(closed.left(), px(0.));
        cx.simulate_mouse_move(outside, None, Default::default());
        cx.simulate_mouse_move(toggle, None, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("sidebar-row-shell-settings").is_none());
        cx.executor().advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("shell-workspace").unwrap(), closed);
        assert!(cx.debug_bounds("sidebar-row-shell-settings").is_some());
        // Small pointer movements over the titlebar toggle must not dismiss its preview.
        cx.simulate_mouse_move(toggle + gpui::point(px(1.), px(0.)), None, Default::default());
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(350));
        cx.run_until_parked();
        assert!(cx.debug_bounds("sidebar-row-shell-settings").is_some(), "still hovering the toggle");
        match action {
            "select" => {
                let row = cx.debug_bounds("sidebar-row-shell-settings").unwrap().center();
                cx.simulate_mouse_move(row, None, Default::default());
                cx.run_until_parked();
                cx.executor().advance_clock(Duration::from_millis(350));
                cx.run_until_parked();
                assert!(cx.debug_bounds("sidebar-row-shell-settings").is_some(), "inside preview");
                click(cx, "sidebar-row-shell-settings");
                assert!(cx.debug_bounds("sidebar-row-shell-settings").is_none());
            }
            "pin" => click(cx, "shell-toggle-sidebar"),
            _ => {}
        }
        cx.simulate_mouse_move(outside, None, Default::default());
        cx.run_until_parked();
        if action == "exit" {
            assert!(cx.debug_bounds("sidebar-row-shell-settings").is_some());
        }
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("sidebar-row-shell-settings").is_some(), action == "pin");
    }
    assert_eq!(cx.debug_bounds("shell-workspace").unwrap().left(), SIDEBAR_WIDTH);
    assert!(cx.debug_bounds("visual-style").is_some());
}

#[test]
fn sidebar_switches_pages_by_keyboard_and_follows_the_locale() {
    let mut app = TestAppContext::single();
    let (view, mut visual) = open(&mut app);
    let cx = &mut visual;
    click(cx, "sidebar-row-control-button");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    cx.update(|_, cx| assert_ne!(view.read(cx).page, Page::Control("button")));
    cx.simulate_keystrokes("up enter");
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(view.read(cx).page, Page::Control("button")));
    cx.update(|_, cx| {
        let label = text(msg_nav_control_workshop);
        assert_eq!(label.resolve(cx).as_ref(), "Controls");
        assert!(l10n::set_locale("ar".parse().unwrap(), cx));
        assert_eq!(label.resolve(cx).as_ref(), cx.tr_message(msg_nav_control_workshop()).as_ref());
        assert_ne!(label.resolve(cx).as_ref(), "Controls");
    });
    cx.run_until_parked();

    // The title bar's toggle goes round the languages.
    cx.update(|_, cx| {
        let code = text(msg_titlebar_language_code);
        assert_eq!(code.resolve(cx).as_ref(), "AR");
        for next in ["HE", "FR", "中", "DE", "EN", "AR"] {
            crate::language::toggle_language(cx);
            assert_eq!(code.resolve(cx).as_ref(), next);
        }
    });
    cx.run_until_parked();
}

#[test]
fn shell_window_owns_the_title_bar_and_its_controls() {
    let mut app = TestAppContext::single();
    app.set_platform_info(gpui::PlatformInfo {
        os: gpui::OperatingSystem::Linux,
        target: gpui::PlatformTarget::Native,
    });
    let (_view, mut cx) = open(&mut app);
    cx.update(|window, _| {
        assert!(window.root::<xgpui_shell::ShellWindow>().flatten().is_some());
        assert_eq!(window.window_decorations(), gpui::Decorations::Server);
    });
    // With compositor decorations neither the shell nor the app adds window controls.
    assert!(cx.debug_bounds("shell-control-close").is_none());
    let row = cx.debug_bounds("shell-titlebar-bounds").expect("the shell draws the title bar");
    assert_eq!(cx.debug_bounds("shell-workspace").unwrap().top(), row.bottom());
    for face in ["shell-toggle-sidebar-face", "shell-language-face", "shell-theme-face"] {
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

#[test]
fn pages_pan_with_the_middle_button_or_space_and_reset_from_the_keyboard() {
    let mut app = TestAppContext::single();
    let (view, mut cx) = open(&mut app);
    cx.update(|_, cx| view.update(cx, |app, cx| app.show(Page::Settings, cx)));
    cx.run_until_parked();
    let page = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workspace-page").expect("pannable page");
    let origin = page(&mut cx).origin;
    let start = page(&mut cx).center();
    let by = gpui::point(px(40.), px(25.));
    let drag = |cx: &mut gpui::VisualTestContext, button: gpui::MouseButton| {
        cx.simulate_mouse_down(start, button, Default::default());
        cx.simulate_mouse_move(start + by, button, Default::default());
        cx.simulate_mouse_up(start + by, button, Default::default());
        cx.run_until_parked();
    };
    let reset = |cx: &mut gpui::VisualTestContext| {
        cx.simulate_keystrokes(super::workspace::KEYS[0]);
        cx.run_until_parked();
    };

    drag(&mut cx, gpui::MouseButton::Left);
    assert_eq!(page(&mut cx).origin, origin, "a plain left drag does not pan");
    drag(&mut cx, gpui::MouseButton::Middle);
    assert_eq!(page(&mut cx).origin, origin + by);
    reset(&mut cx);
    assert_eq!(page(&mut cx).origin, origin);

    let space = gpui::Keystroke::parse("space").unwrap();
    cx.simulate_keystrokes("space");
    drag(&mut cx, gpui::MouseButton::Left);
    assert_eq!(page(&mut cx).origin, origin + by, "Space-drag pans");
    cx.simulate_event(gpui::KeyUpEvent { keystroke: space });
    reset(&mut cx);
    drag(&mut cx, gpui::MouseButton::Left);
    assert_eq!(page(&mut cx).origin, origin, "releasing Space ends the pan mode");
}

#[test]
fn settings_lists_the_input_actions() {
    let mut app = TestAppContext::single();
    let (view, mut cx) = open(&mut app);
    cx.update(|_, cx| view.update(cx, |app, cx| app.show(Page::Settings, cx)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-input").is_some());
}

#[test]
fn the_control_stage_zooms_and_resets_from_the_keyboard() {
    let mut app = TestAppContext::single();
    let (view, mut cx) = open(&mut app);
    cx.update(|_, cx| view.update(cx, |app, cx| app.show(Page::Control("button"), cx)));
    cx.run_until_parked();
    let width = |cx: &mut gpui::VisualTestContext| {
        cx.debug_bounds("workshop-surface-control").expect("stage control").size.width
    };
    let actual = width(&mut cx);
    let [reset, zoom_in, zoom_out] = super::workspace::KEYS;
    let press = |cx: &mut gpui::VisualTestContext, key: &str| {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
    };

    press(&mut cx, zoom_in);
    press(&mut cx, zoom_in);
    assert!(width(&mut cx) > actual);
    press(&mut cx, zoom_out);
    press(&mut cx, reset);
    assert_eq!(width(&mut cx), actual);
}

#[test]
fn button_appearance_uses_workspace_zoom_shortcuts() {
    let mut app = TestAppContext::single();
    let (view, mut cx) = open(&mut app);
    cx.update(|_, cx| view.update(cx, |app, cx| app.show(Page::Control("shadow-button"), cx)));
    cx.run_until_parked();
    let bounds = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-shadow-demo-face").unwrap();
    let actual = bounds(&mut cx);
    let [reset, zoom_in, zoom_out] = super::workspace::KEYS;
    for (key, factor) in [(zoom_in, 1.25), (zoom_out, 1.), (zoom_in, 1.25), (reset, 1.)] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert_eq!(bounds(&mut cx).size.height, actual.size.height * factor);
    }
    assert_eq!(bounds(&mut cx), actual);
}

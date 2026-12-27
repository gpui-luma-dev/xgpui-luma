use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use luma_shell_common::{ShellThemeChoice, window::open_shell_window};

use crate::app::DetachedShellApp;

pub fn open(cx: &mut App, theme_choice: ShellThemeChoice) -> anyhow::Result<()> {
    let bounds = Bounds::centered(None, size(px(1350.0), px(900.0)), cx);

    open_shell_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions::default()),
            #[cfg(target_os = "macos")]
            window_background: gpui::WindowBackgroundAppearance::Blurred,
            ..Default::default()
        },
        "Shell: Detached",
        |window, cx| DetachedShellApp::new(window, cx, theme_choice),
    )?;

    cx.activate(true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_in_a_shell_window() {
        let app = gpui::TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            open(cx, ShellThemeChoice::Default).unwrap();
        });
        app.run_until_parked();
        let window = app.update(|cx| cx.windows()[0]);
        let mut cx = gpui::VisualTestContext::from_window(window, &app);
        cx.update(|window, _| assert!(window.root::<xgpui_shell::ShellWindow>().flatten().is_some()));
        assert!(cx.debug_bounds("title-bar-row").is_none(), "the SDK TitleBar must not return");
        assert!(cx.debug_bounds("shell-titlebar-bounds").is_some(), "the shell draws the title bar");
    }
}

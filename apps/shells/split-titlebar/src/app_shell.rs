use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px, size};
use luma_shell_common::ShellThemeChoice;
use xgpui_shell::{ShellApp, ShellOptions};

use crate::app::SplitTitlebarShellApp;

pub fn open(cx: &mut App, theme_choice: ShellThemeChoice) -> anyhow::Result<()> {
    let bounds = Bounds::centered(None, size(px(1350.0), px(900.0)), cx);

    // No shell title bar content: the columns run to the top of the window.
    cx.open_shell_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Shell: Split Titlebar".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(9.), px(9.))),
            }),
            app_owns_titlebar_drag: true,
            #[cfg(target_os = "macos")]
            window_background: gpui::WindowBackgroundAppearance::Blurred,
            ..Default::default()
        },
        ShellOptions::default(),
        |window, cx| cx.new(|cx| SplitTitlebarShellApp::new(window, cx, theme_choice)),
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
        assert!(cx.debug_bounds("shell-titlebar-bounds").is_none(), "the columns own the top strip");
    }
}

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use luma_shell_common::{ShellThemeChoice, window::open_shell_window};

use crate::app::Shell2026App;

pub fn open(cx: &mut App, theme_choice: ShellThemeChoice) -> anyhow::Result<()> {
    let bounds = Bounds::centered(None, size(px(1350.0), px(900.0)), cx);

    open_shell_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(720.0), px(480.0))),
            titlebar: Some(TitlebarOptions::default()),
            #[cfg(target_os = "macos")]
            window_background: gpui::WindowBackgroundAppearance::Blurred,
            ..Default::default()
        },
        "shell-2026",
        |window, cx| Shell2026App::new(window, cx, theme_choice),
    )?;

    cx.activate(true);
    Ok(())
}

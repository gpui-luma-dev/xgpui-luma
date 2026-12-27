use gpui::{App, AppContext, Bounds, WindowBounds, WindowHandle, WindowOptions, px, size};
use xgpui_luma::shell::TitleBar;
use xgpui_shell::{ShellApp, ShellOptions, ShellWindow, ShellWindowTitle};

use crate::app::NeumorphicDemoApp;

pub fn open(cx: &mut App) -> anyhow::Result<()> {
    open_window(cx)?;
    cx.activate(true);
    Ok(())
}

fn open_window(cx: &mut App) -> anyhow::Result<WindowHandle<ShellWindow>> {
    let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitleBar::title_bar_options()),
        // No custom TitleBar is rendered; let the OS handle title bar dragging.
        app_owns_titlebar_drag: false,
        #[cfg(target_os = "macos")]
        window_background: gpui::WindowBackgroundAppearance::Blurred,
        ..Default::default()
    };
    cx.open_shell_window(options, ShellOptions::default(), |window, cx| {
        window.set_shell_title("Neumorphic Demo");
        cx.new(|cx| NeumorphicDemoApp::new(window, cx))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn opens_in_a_shell_window() {
        let app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let handle = app.update(|cx| open_window(cx).unwrap());
        let mut cx = gpui::VisualTestContext::from_window(handle.into(), &app);
        cx.run_until_parked();
        cx.update(|window, _| assert!(window.root::<ShellWindow>().flatten().is_some()));
    }
}

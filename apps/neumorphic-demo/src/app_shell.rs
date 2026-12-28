use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, point, px, size};
use xgpui_luma::theme::stylesheet::ShellGeometry;
use xgpui_shell::{ShellApp, ShellOptions, ShellWindow, ShellWindowTitle};

use crate::app::NeumorphicDemoApp;

pub fn open(cx: &mut App) -> anyhow::Result<()> {
    open_window(cx)?;
    cx.activate(true);
    Ok(())
}

fn open_window(cx: &mut App) -> anyhow::Result<WindowHandle<ShellWindow>> {
    let options = window_options(cx);
    cx.open_shell_window(options, ShellOptions::default(), |window, cx| {
        window.set_shell_title("Neumorphic Demo");
        cx.new(|cx| NeumorphicDemoApp::new(window, cx))
    })
}

fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);

    let inset = px(ShellGeometry::sdk().traffic_light_inset);
    WindowOptions {
        // Without a shell header, Linux defaults to server decorations.
        #[cfg(target_os = "linux")]
        window_decorations: Some(gpui::WindowDecorations::Client),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            traffic_light_position: Some(point(inset, inset)),
            ..Default::default()
        }),
        #[cfg(target_os = "macos")]
        window_background: gpui::WindowBackgroundAppearance::Blurred,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn opens_in_a_shell_window() {
        let app = TestAppContext::single();
        app.update(|cx| {
            assert_eq!(
                window_options(cx).window_decorations,
                cfg!(target_os = "linux").then_some(gpui::WindowDecorations::Client)
            );
        });
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let handle = app.update(|cx| open_window(cx).unwrap());
        let mut cx = gpui::VisualTestContext::from_window(handle.into(), &app);
        cx.run_until_parked();
        cx.update(|window, _| assert!(window.root::<ShellWindow>().flatten().is_some()));
    }
}

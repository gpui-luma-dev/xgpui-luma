use gpui::{
    App, AppContext, Bounds, Context, Entity, Hsla, IntoElement, Render, Rgba, Window, WindowBounds, WindowHandle,
    WindowOptions, div, prelude::*, px, size,
};
use xgpui_luma::shell::LumaWindowExt;
use xgpui_shell::{ShellColors, ShellOptions, ShellWindow, ShellWindowTitle};

use crate::app::RadixStudioApp;

pub fn open(cx: &mut App) -> anyhow::Result<()> {
    open_window(cx)?;
    cx.activate(true);
    Ok(())
}

/// The headless shell test uses this same composition.
fn open_window(cx: &mut App) -> anyhow::Result<(WindowHandle<ShellWindow>, Entity<RadixStudioApp>)> {
    let bounds = Bounds::centered(None, size(px(1300.0), px(800.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        #[cfg(target_os = "macos")]
        window_background: gpui::WindowBackgroundAppearance::Blurred,
        ..Default::default()
    };
    let mut content = None;
    let handle = cx.open_luma_window_with_titlebar(options, ShellOptions::default(), |window, cx| {
        window.set_shell_title("Radix Studio");
        let app = cx.new(|cx| RadixStudioApp::new(window, cx));
        content = Some(app.clone());
        let header = cx.new(|cx| StudioTitleBar::new(app.clone(), window, cx));
        (header, app)
    })?;
    // The shell invokes its content builder synchronously on successful open.
    let app = content.ok_or_else(|| anyhow::anyhow!("shell did not construct Radix Studio"))?;
    let [background, text, border] = app.read(cx).title_bar_colors();
    handle.update(cx, |shell, _, cx| shell.set_options(shell_options(background, text, border), cx))?;
    Ok((handle, app))
}

/// The shell paints the whole header, including the native-control insets, in the studio's colors.
fn shell_options(background: Hsla, text: Hsla, border: Hsla) -> ShellOptions {
    ShellOptions {
        colors: Some(ShellColors {
            header: srgb(background),
            text: srgb(text),
            border: srgb(background.blend(border)),
            hover: srgb(background.blend(text.opacity(0.1))),
        }),
        ..Default::default()
    }
}

fn srgb(color: Hsla) -> u32 {
    let color = Rgba::from(color);
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

/// Radix Studio's title bar content. Window controls belong to the shell.
struct StudioTitleBar {
    app: Entity<RadixStudioApp>,
}

impl StudioTitleBar {
    fn new(app: Entity<RadixStudioApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Recolor the shell in the same frame as the studio when its theme changes.
        cx.observe_in(&app, window, |_, app, window, cx| {
            let [background, text, border] = app.read(cx).title_bar_colors();
            let options = shell_options(background, text, border);
            if let Some(shell) = window.root::<ShellWindow>().flatten() {
                shell.update(cx, |shell, cx| shell.set_options(options, cx));
            }
            cx.notify();
        })
        .detach();
        Self { app }
    }
}

impl Render for StudioTitleBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.app.read(cx).title_bar())
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn opens_in_a_shell_window() {
        let app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
        });
        let (handle, _) = app.update(|cx| open_window(cx).unwrap());
        let mut cx = gpui::VisualTestContext::from_window(handle.into(), &app);
        cx.run_until_parked();
        let title = cx.debug_bounds("radix-studio-titlebar").expect("title bar content");
        let shell = cx.debug_bounds("shell-titlebar-bounds").expect("shell title bar");
        assert!(shell.contains(&title.center()));
    }
}

use gpui::{
    App, AppContext, Bounds, Context, IntoElement, Render, Window, WindowBounds, WindowHandle, WindowOptions, div,
    hsla, prelude::*, px, size,
};
use crate::theme::TypographyExt;
use xgpui_luma::shell::LumaWindowExt;
use xgpui_shell::{ShellColors, ShellDragRegion, ShellOptions, ShellWindow, ShellWindowTitle};

use crate::app::PlotVizApp;

pub(crate) fn open(cx: &mut App) -> anyhow::Result<()> {
    open_window(cx)?;
    cx.activate(true);
    Ok(())
}

/// The shell owns the frame and window controls; the headless test uses this same composition.
fn open_window(cx: &mut App) -> anyhow::Result<WindowHandle<ShellWindow>> {
    let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(720.0), px(480.0))),
        #[cfg(target_os = "macos")]
        window_background: gpui::WindowBackgroundAppearance::Blurred,
        ..Default::default()
    };
    // The title bar stays dark regardless of the content theme.
    let shell = ShellOptions {
        colors: Some(ShellColors { header: 0x383838, text: 0xffffff, border: 0x444444, hover: 0x4c4c4c }),
        ..Default::default()
    };
    cx.open_luma_window_with_titlebar(options, shell, |window, cx| {
        window.set_shell_title("Plot Viz");
        (cx.new(|_| PlotTitleBar), cx.new(PlotVizApp::new))
    })
}

struct PlotTitleBar;

impl Render for PlotTitleBar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .debug_selector(|| "plot-viz-title-bar".into())
            .size_full()
            .flex()
            .items_center()
            .text_color(hsla(0.0, 0.0, 1.0, 1.0))
            .font_family(crate::theme::typography().font.sans.family)
            .child(ShellDragRegion::new(
                "plot-viz-title-drag",
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .px_4()
                    .typography_style(crate::theme::typography().text.label)
                    .child("Plot Viz"),
            ))
    }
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
        let title = cx.debug_bounds("plot-viz-title-bar").expect("title bar content");
        let shell = cx.debug_bounds("shell-titlebar-bounds").expect("shell title bar");
        assert!(shell.contains(&title.center()));
    }
}

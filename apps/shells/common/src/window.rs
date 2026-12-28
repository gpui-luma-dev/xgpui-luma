//! Shell window setup for the examples: `xgpui-shell` owns the frame and window controls, and each
//! example supplies its title bar content and colors.
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Hsla, IntoElement, Pixels, Render, Rgba, Window,
    WindowHandle, WindowOptions, canvas, div, prelude::*, px,
};
use xgpui_luma::focus::LumaFocusScopeExt;
use xgpui_luma::shell::LumaWindowExt;
use xgpui_shell::{ShellColors, ShellDragRegion, ShellOptions, ShellWindow, ShellWindowTitle};

/// The colors the shell paints the title bar with, including the native-control insets.
pub struct TitleBarColors {
    pub background: Hsla,
    pub text: Hsla,
    /// Matching `background` gives a seamless title bar.
    pub border: Hsla,
}

/// An example that composes its own title bar content.
pub trait ShellExample: Render + Sized {
    fn title_bar_colors(&self) -> TitleBarColors;

    /// Title bar content. `origin` is its left edge in the window, past any native or shell
    /// controls. Put text and empty space in a [`title_drag_region`] and controls beside it.
    fn title_bar(&self, origin: Pixels, window: &Window) -> AnyElement;
}

/// A drag surface that fills the space between title bar controls.
pub fn title_drag_region(content: impl IntoElement) -> ShellDragRegion {
    ShellDragRegion::new("shell-example-drag", div().size_full().flex().items_center().child(content))
}

/// Open an example in a shell window.
pub fn open_shell_window<A: ShellExample>(
    cx: &mut App,
    options: WindowOptions,
    title: &str,
    build: impl FnOnce(&mut Window, &mut Context<A>) -> A,
) -> anyhow::Result<(WindowHandle<ShellWindow>, Entity<A>)> {
    let mut content = None;
    let handle = cx.open_luma_window_with_titlebar(options, ShellOptions::default(), |window, cx| {
        window.set_shell_title(title);
        let app = cx.new(|cx| build(window, cx));
        content = Some(app.clone());
        let header = cx.new(|cx| TitleBarView::new(app.clone(), window, cx));
        (header, app)
    })?;
    // The shell invokes its content builder synchronously on successful open.
    let app = content.ok_or_else(|| anyhow::anyhow!("shell did not construct the example"))?;
    let options = shell_options(app.read(cx).title_bar_colors());
    handle.update(cx, |shell, _, cx| shell.set_options(options, cx))?;
    Ok((handle, app))
}

fn shell_options(colors: TitleBarColors) -> ShellOptions {
    let TitleBarColors { background, text, border } = colors;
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

struct TitleBarView<A> {
    app: Entity<A>,
    origin: Pixels,
    /// The header is outside the example's focus scope, so it needs its own for Tab to work.
    focus_scope: FocusHandle,
}

impl<A: ShellExample> TitleBarView<A> {
    fn new(app: Entity<A>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Recolor the shell in the same frame as the example when its theme changes.
        cx.observe_in(&app, window, |_, app, window, cx| {
            let options = shell_options(app.read(cx).title_bar_colors());
            if let Some(shell) = window.root::<ShellWindow>().flatten() {
                shell.update(cx, |shell, cx| shell.set_options(options, cx));
            }
            cx.notify();
        })
        .detach();
        Self { app, origin: px(0.), focus_scope: cx.focus_handle() }
    }
}

impl<A: ShellExample> Render for TitleBarView<A> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = cx.entity();
        // Controls on the left (macOS traffic lights or client-frame buttons) shift the content.
        let measure = canvas(
            move |bounds, window, cx| {
                if header.read(cx).origin != bounds.left() {
                    window.defer(cx, move |_, cx| {
                        header.update(cx, |header, cx| {
                            header.origin = bounds.left();
                            cx.notify();
                        });
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .debug_selector(|| "shell-example-title-bar".into())
            .size_full()
            .luma_focus_scope(&self.focus_scope)
            .relative()
            .child(measure)
            .child(self.app.read(cx).title_bar(self.origin, window))
    }
}

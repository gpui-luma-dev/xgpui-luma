use gpui::{App, Entity, Render, Window, WindowDecorations, WindowHandle, WindowOptions};
use xgpui_shell::{ShellApp, ShellOptions, ShellWindow};

/// Opens Luma app windows using the shared desktop shell.
///
/// Linux defaults to client-side decorations so window controls can share the
/// app's title bar. Explicit decoration requests and other platforms' defaults
/// are preserved. The compositor decides which decorations are actually used.
///
/// ```no_run
/// use gpui::{App, AppContext, EmptyView, WindowOptions};
/// use luma_app_common::LumaWindowExt;
///
/// fn open(cx: &mut App) -> anyhow::Result<()> {
///     let options = WindowOptions { is_resizable: false, ..Default::default() };
///     cx.open_luma_window(options, Default::default(), |_, cx| cx.new(|_| EmptyView))?;
///     Ok(())
/// }
/// ```
pub trait LumaWindowExt: ShellApp {
    /// Open a window with the shell's standard frame and the supplied content.
    fn open_luma_window<V: Render + 'static>(
        &mut self,
        options: WindowOptions,
        shell: ShellOptions,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> anyhow::Result<WindowHandle<ShellWindow>> {
        self.open_shell_window(with_luma_decorations(options), shell, build)
    }

    /// Open a window with separate app-provided title bar and content views.
    /// The shell manages the frame and window controls.
    fn open_luma_window_with_titlebar<H: Render + 'static, V: Render + 'static>(
        &mut self,
        options: WindowOptions,
        shell: ShellOptions,
        build: impl FnOnce(&mut Window, &mut App) -> (Entity<H>, Entity<V>),
    ) -> anyhow::Result<WindowHandle<ShellWindow>> {
        self.open_shell_window_with_titlebar(with_luma_decorations(options), shell, build)
    }
}

impl LumaWindowExt for App {}

fn with_luma_decorations(mut options: WindowOptions) -> WindowOptions {
    if cfg!(target_os = "linux") {
        options.window_decorations.get_or_insert(WindowDecorations::Client);
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unspecified_linux_decorations_change() {
        use WindowDecorations::{Client, Server};
        for requested in [None, Some(Client), Some(Server)] {
            let options = WindowOptions { window_decorations: requested, is_resizable: false, ..Default::default() };
            let result = with_luma_decorations(options);
            let expected = match requested {
                None if cfg!(target_os = "linux") => Some(Client),
                other => other,
            };
            assert_eq!(result.window_decorations, expected);
            assert!(!result.is_resizable);
        }
    }
}

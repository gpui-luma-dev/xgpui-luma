use gpui::{App, Window, WindowAppearance};
use xgpui_luma::theme::ThemeMode;
use xgpui_shell::ShellWindowAppearance;

/// Match this window's chrome to its Luma theme without changing other windows.
/// Defer native updates because they can trigger appearance observers during render.
pub fn sync_shell_appearance(mode: ThemeMode, window: &Window, cx: &mut App) {
    let appearance = match mode {
        ThemeMode::Light => WindowAppearance::Light,
        ThemeMode::Dark => WindowAppearance::Dark,
    };
    if window.shell_appearance_override(cx) != Some(appearance) {
        window.defer(cx, move |window, cx| window.set_shell_appearance(Some(appearance), cx));
    }
}

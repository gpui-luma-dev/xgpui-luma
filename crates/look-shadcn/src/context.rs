use std::cell::RefCell;

use xgpui_luma_color::style::{
    ColorControlTheme, active_color_control_theme, active_color_style_source, set_active_color_control_theme,
    set_active_color_style_source,
};
use xgpui_luma::theme::ThemeMode;

use crate::look::ShadcnLook;

thread_local! {
    static ACTIVE_LOOK: RefCell<Option<ShadcnLook>> = const { RefCell::new(None) };
}

/// Syncs SDK color-control chrome (field/slider/ring borders) from the active shadcn look, and points the
/// color controls' `.lss` (e.g. `color_ring`) at the look's live theme (#545).
pub fn sync_color_control_theme(look: &ShadcnLook) {
    use xgpui_luma::style::PartRead;
    let resolved = color_chrome_style(look).resolve();
    let chrome = resolved.root();
    set_active_color_control_theme(ColorControlTheme::new(
        chrome.color("border"),
        chrome.color("background"),
        matches!(look.mode(), ThemeMode::Dark),
    ));
    let source = look.clone();
    set_active_color_style_source(Some(xgpui_luma::style::ThemeSource::Live(std::sync::Arc::new(move || {
        source.style_theme()
    }))));
}

/// The color controls' chrome `.lss` (`style/color_chrome.lss`) (#433).
pub fn color_chrome_style(look: &ShadcnLook) -> xgpui_luma::controls::display::color_chrome::StyledColorChrome {
    let source = look.clone();
    xgpui_luma::controls::display::color_chrome::StyledColorChrome::new(xgpui_luma::style::StyleBinding::new(
        "color_chrome",
        xgpui_luma::style::ThemeSource::Live(std::sync::Arc::new(move || source.style_theme())),
    ))
}

/// Binds the active look to the thread's scope during layout/render block execution.
pub fn with_look<R>(look: &ShadcnLook, f: impl FnOnce() -> R) -> R {
    let previous_color_theme = active_color_control_theme();
    let previous_style_source = active_color_style_source();

    ACTIVE_LOOK.with(|cell| {
        *cell.borrow_mut() = Some(look.clone());
    });
    sync_color_control_theme(look);

    let result = f();

    ACTIVE_LOOK.with(|cell| {
        *cell.borrow_mut() = None;
    });
    set_active_color_control_theme(previous_color_theme);
    set_active_color_style_source(previous_style_source);

    result
}

pub(crate) fn with_active_look<R>(f: impl FnOnce(Option<ShadcnLook>) -> R) -> R {
    ACTIVE_LOOK.with(|cell| f(cell.borrow().clone()))
}

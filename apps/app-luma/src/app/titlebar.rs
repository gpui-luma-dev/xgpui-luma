//! Shell window setup and title bar content with localized SDK buttons.
#[cfg(target_os = "macos")]
mod native_appearance;

use gpui::{prelude::*, *};
use lucide_svg_static::Icon;
use xgpui_luma::controls::button::{Button, ButtonBuilder};
use xgpui_luma::controls::button_family::ButtonFamilyRole;
use xgpui_luma::focus::LumaFocusScopeExt;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_l10n::{L10nExt, Localizer};
use xgpui_luma::shell::LumaWindowExt;
use xgpui_shell::{ShellColors, ShellDragRegion, ShellOptions, ShellWindow, ShellWindowTitle};

use super::LumaApp;
use crate::language::{Named, label, messages::*, text, toggle_language};
use crate::theme::{ColorVizLookExt, Look};

pub(crate) fn open_shell(cx: &mut App) -> anyhow::Result<()> {
    open_shell_window(cx)?;
    cx.activate(true);
    Ok(())
}

/// The shell owns the frame and window controls; App Luma supplies the title bar content.
/// Headless shell tests use this same composition.
pub(super) fn open_shell_window(cx: &mut App) -> anyhow::Result<(WindowHandle<ShellWindow>, Entity<LumaApp>)> {
    let bounds = Bounds::centered(None, size(px(1400.), px(1000.)), cx);
    let mut content = None;
    let handle = cx.open_luma_window_with_titlebar(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(720.), px(480.))),
            ..Default::default()
        },
        ShellOptions::default(),
        |window, cx| {
            window.set_shell_title(cx.tr_message(msg_app_title()).as_ref());
            let app = cx.new(|cx| LumaApp::new(window, cx));
            content = Some(app.clone());
            let header = cx.new(|cx| LumaTitleBar::new(app.clone(), window, cx));
            (header, app)
        },
    )?;
    // The shell invokes its content builder synchronously on successful open.
    let app = content.ok_or_else(|| anyhow::anyhow!("shell did not construct App Luma content"))?;
    let options = shell_options(&app.read(cx).look, cx.platform_info().os);
    handle.update(cx, |shell, _, cx| shell.set_options(options, cx))?;
    Ok((handle, app))
}

/// The shell paints the whole header, including the native-control insets, in the app's colors.
fn shell_options(look: &Look, os: OperatingSystem) -> ShellOptions {
    let chrome = look.chrome();
    let header = srgb(chrome.app_background);
    ShellOptions {
        colors: Some(ShellColors {
            header,
            text: srgb(chrome.title_text),
            // macOS keeps a seamless header.
            border: if os == OperatingSystem::Mac {
                header
            } else {
                srgb(chrome.app_background.blend(chrome.border))
            },
            hover: srgb(chrome.app_background.blend(look.interaction_colors().hovered)),
        }),
        ..Default::default()
    }
}

fn srgb(color: Hsla) -> u32 {
    let color = Rgba::from(color);
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

/// App Luma's title bar content; window controls belong to the shell.
struct LumaTitleBar {
    app: Entity<LumaApp>,
    /// The header is outside the app's focus scope, so it needs its own for Tab to work.
    focus_scope: FocusHandle,
}

impl LumaTitleBar {
    fn new(app: Entity<LumaApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Recolor the shell in the same frame as the app when its theme changes.
        cx.observe_in(&app, window, |_, app, window, cx| {
            let options = shell_options(&app.read(cx).look, cx.platform_info().os);
            if let Some(shell) = window.root::<ShellWindow>().flatten() {
                shell.update(cx, |shell, cx| shell.set_options(options, cx));
            }
            cx.notify();
        })
        .detach();
        Self { app, focus_scope: cx.focus_handle() }
    }
}

impl Render for LumaTitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let chrome = app.look.chrome();
        div()
            .size_full()
            .luma_focus_scope(&self.focus_scope)
            .flex()
            .items_center()
            .px_2()
            .gap_1()
            .text_color(chrome.title_text)
            .child(app.toolbar.toggle.clone())
            .child(ShellDragRegion::new(
                "luma-title-drag",
                div().size_full().flex().items_center().px_1().child(window.shell_title()),
            ))
            .child(app.toolbar.language.clone())
            .child(app.toolbar.theme.clone())
    }
}

fn button(id: &'static str, look: &Look) -> ButtonBuilder {
    Button::new(id)
        .template(std::sync::Arc::new(look.ghost_button_template::<()>()))
        .role(ButtonFamilyRole::Icon)
        .compact()
        .with_template_modifier(move |root, _| root.debug_selector(move || id.into()))
}

pub(super) struct Toolbar {
    toggle: Entity<Button>,
    language: Entity<Button>,
    theme: Entity<Button>,
    #[cfg(target_os = "macos")]
    native_mode: Option<ThemeMode>,
}

impl Toolbar {
    pub(super) fn new(look: &Look, window: &mut Window, cx: &mut Context<LumaApp>) -> Self {
        cx.observe_global_in::<Localizer>(window, |_, window, cx| {
            window.set_shell_title(cx.tr_message(msg_app_title()).as_ref());
            cx.notify();
        })
        .detach();
        let toggle = button("shell-toggle-sidebar", look)
            .content(|face, _| xgpui_luma::infra::icon::lucide_icon(Icon::PanelLeft, face.foreground(), 18.))
            .on_hover_changed(cx, |app, hovered, cx| {
                app.split.update(cx, |split, cx| split.set_preview_trigger_hovered(hovered, cx));
            })
            .on_activate(cx, |app, cx| app.split.update(cx, |split, cx| split.toggle_collapsed(cx)))
            .spawn(cx)
            .named(text(msg_titlebar_toggle_sidebar), cx);
        let language = button("shell-language", look)
            .content(|face, _| {
                div().text_size(px(13.)).text_color(face.foreground()).child(label(msg_titlebar_language_code))
            })
            .on_activate(cx, |_, cx| toggle_language(cx))
            .spawn(cx)
            .named(text(msg_titlebar_toggle_language), cx);
        let theme_look = look.clone();
        let theme = button("shell-theme", look)
            .content(move |face, _| {
                let icon = if theme_look.mode() == ThemeMode::Dark {
                    Icon::Sun
                } else {
                    Icon::Moon
                };
                xgpui_luma::infra::icon::lucide_icon(icon, face.foreground(), 18.)
            })
            .on_activate(cx, |app, cx| {
                let mode = match app.look.mode() {
                    ThemeMode::Light => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::Light,
                };
                app.set_theme_mode(mode, cx);
            })
            .spawn(cx)
            .named(text(msg_titlebar_toggle_theme), cx);
        Self {
            toggle,
            language,
            theme,
            #[cfg(target_os = "macos")]
            native_mode: None,
        }
    }

    /// Keep the macOS traffic lights and other native chrome in the app's theme.
    pub(super) fn sync_native_appearance(&mut self, _look: &Look, _window: &mut Window, _cx: &mut Context<LumaApp>) {
        #[cfg(target_os = "macos")]
        if !_cx.is_test() && self.native_mode != Some(_look.mode()) {
            let mode = _look.mode();
            self.native_mode = Some(mode);
            _window.defer(_cx, move |window, _| {
                if let Err(error) = native_appearance::sync(window, mode) {
                    log::warn!("could not synchronize native appearance: {error:#}");
                }
                window.refresh();
            });
        }
    }
}

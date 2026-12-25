//! Full-window title bar with native window controls and localized SDK buttons.
#[cfg(target_os = "macos")]
mod native_appearance;

use gpui::{prelude::*, *};
use lucide_svg_static::Icon;
use xgpui_luma::controls::button::{Button, ButtonBuilder};
use xgpui_luma::controls::button_family::ButtonFamilyRole;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::shell::{TITLE_BAR_HEIGHT, TitleBar};
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_l10n::{L10nExt, Localizer};

use super::LumaApp;
use crate::language::{Named, label, messages::*, text, toggle_language};
use crate::theme::{ColorVizLookExt, Look};

pub(super) const HEIGHT: Pixels = px(44.);

pub(crate) fn open_shell(cx: &mut App) -> anyhow::Result<()> {
    let bounds = Bounds::centered(None, size(px(1400.), px(1000.)), cx);
    let mut titlebar = TitleBar::title_bar_options();
    if let Some(position) = &mut titlebar.traffic_light_position {
        position.y += (HEIGHT - TITLE_BAR_HEIGHT) / 2.;
    }
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(720.), px(480.))),
            titlebar: Some(titlebar),
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        |window, cx| {
            window.set_window_title(cx.tr_message(msg_app_title()).as_ref());
            cx.new(|cx| LumaApp::new(window, cx))
        },
    )?;
    cx.activate(true);
    Ok(())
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
            window.set_window_title(cx.tr_message(msg_app_title()).as_ref());
            cx.notify();
        })
        .detach();
        let toggle = button("shell-toggle-sidebar", look)
            .content(|face, _| xgpui_luma::infra::icon::lucide_icon(Icon::PanelLeft, face.foreground(), 18.))
            .on_hover_changed(cx, |app, hovered, cx| {
                if hovered {
                    app.split.update(cx, |split, cx| split.preview(cx));
                }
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

    pub(super) fn render(&mut self, look: &Look, _window: &mut Window, _cx: &mut Context<LumaApp>) -> TitleBar {
        #[cfg(target_os = "macos")]
        if !_cx.is_test() && self.native_mode != Some(look.mode()) {
            let mode = look.mode();
            self.native_mode = Some(mode);
            _window.defer(_cx, move |window, _| {
                if let Err(error) = native_appearance::sync(window, mode) {
                    log::warn!("could not synchronize native appearance: {error:#}");
                }
                window.refresh();
            });
        }
        TitleBar::new()
            .window_control_labels(
                text(msg_titlebar_minimize),
                text(msg_titlebar_maximize),
                text(msg_titlebar_restore),
                text(msg_titlebar_close),
            )
            .height(HEIGHT)
            .background_color(transparent_black())
            .border_color(transparent_black())
            .text_color(look.chrome().title_text)
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .pl_1()
                    .pr_4()
                    .gap_1()
                    .child(self.toggle.clone())
                    .child(div().flex_1())
                    .child(self.language.clone())
                    .child(self.theme.clone()),
            )
    }
}

#![windows_subsystem = "windows"]

mod app;
mod assets;
mod color_rgb;
mod color_stop;
mod color_stop_list;
mod compositions;
mod custom_controls;
mod fonts;
mod lab_controls;
mod language;
mod settings;
// The lab's screen layout kit, copied whole; not every slot is used here.
#[allow(dead_code, unused_imports)]
mod screen;
mod theme;
mod workshop;

use assets::Assets;
use gpui::{App, KeyBinding, Menu, MenuItem, actions};
use language::messages::{msg_app_title, msg_menu_quit};
use xgpui_luma_l10n::{L10nExt, Localizer};

actions!(app_luma, [Quit]);

fn quit(_: &Quit, cx: &mut App) {
    cx.quit();
}

fn set_menus(cx: &mut App) {
    let title = cx.tr_message(msg_app_title());
    let quit = cx.tr_message(msg_menu_quit());
    cx.set_menus([Menu::new(title).items([MenuItem::action(quit, Quit)])]);
}

fn main() {
    let parley = fonts::parley_text_system()
        .inspect_err(|error| eprintln!("Parley text system unavailable, using the native one: {error:#}"))
        .ok();
    let app = match parley.clone() {
        Some(text_system) => {
            gpui::Application::with_platform_and_text_system(gpui_platform::current_platform(false), text_system)
        }
        None => gpui_platform::application(),
    }
    .with_assets(Assets);

    app.run(move |cx| {
        if let Some(backend) = parley {
            xgpui_parley::typeset::install(backend.clone(), cx);
            // Plain text too is laid out as Parley paragraphs, not only `typeset()` elements.
            xgpui_parley::install_text_layout(backend, cx);
        }
        cx.on_action(quit);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        if let Err(error) = xgpui_luma::init(cx).and_then(|_| {
            theme::register_fonts(cx)?;
            language::install_messages(cx)?;
            xgpui_luma::focus::bind_default_focus_keys(cx);
            xgpui_luma::key_handling::bind_default_control_keys(cx);
            app::workspace::init(cx);
            set_menus(cx);
            cx.observe_global::<Localizer>(set_menus).detach();
            app::open_shell(cx)
        }) {
            eprintln!("failed to open app-luma: {error:?}");
        }
    });
}

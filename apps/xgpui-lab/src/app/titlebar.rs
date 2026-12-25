//! Lab shell composition: window setup, toolbar layout, controls and callbacks.
#[cfg(target_os = "macos")]
use crate::native_appearance;
use gpui::{prelude::*, *};
use xgpui_shell::{ShellApp, ShellOptions, ShellWindowTitle, ShellDragRegion};
use xgpui_luma::shell::{TITLE_BAR_HEIGHT, TitleBar};
use xgpui_luma::controls::button::Button;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::theme::ThemeMode;
use crate::language::{label, text, messages::*, toggle_language};
use xgpui_luma_look_radix::Look;
use crate::launch::LaunchOptions;
use crate::theme::ColorVizLookExt;
use lucide_svg_static::Icon;
use super::XgpuiLabApp;

pub(super) const HEIGHT: Pixels = px(44.);
pub(crate) fn open_shell(cx: &mut App, launch: &LaunchOptions) -> anyhow::Result<()> {
    open_shell_window(cx, launch)?;
    cx.activate(true);
    Ok(())
}

/// The production composition is also used by headless shell interaction tests.
pub(super) fn open_shell_window(
    cx: &mut App,
    launch: &LaunchOptions,
) -> anyhow::Result<(WindowHandle<XgpuiLabApp>, Entity<XgpuiLabApp>)> {
    let bounds = Bounds::centered(None, launch.size.unwrap_or(size(px(1400.), px(1000.))), cx);
    let mut titlebar = TitleBar::title_bar_options();
    if let Some(position) = &mut titlebar.traffic_light_position {
        position.y += (HEIGHT - TITLE_BAR_HEIGHT) / 2.;
    }
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(720.), px(480.))),
            titlebar: Some(titlebar),
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        |window, cx| {
            window.set_window_title("XGPUI Lab");
            cx.new(|cx| XgpuiLabApp::with_launch(launch, window, cx))
        },
    )?;
    let app = handle.update(cx, |_, _, cx| cx.entity())?;
    Ok((handle, app))
}

/// A separate Lab window opened from the Shell Lab page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct TestWindow {
    pub(crate) fixed_size: bool,
    /// The Windows caption row height; `None` keeps the platform default. Other platforms ignore it.
    pub(crate) windows_titlebar_height: Option<Pixels>,
    /// Where to open it; `None` centers it on the screen.
    pub(crate) bounds: Option<Bounds<Pixels>>,
}

/// Open another full Lab with independent view/theme/preview state, directly on Shell Lab.
pub(crate) fn open_shell_test_window(cx: &mut App, request: TestWindow) -> anyhow::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT_WINDOW: AtomicUsize = AtomicUsize::new(1);
    // These probes exercise xgpui-shell's native caption and resizing options.
    let bounds = request.bounds.unwrap_or_else(|| Bounds::centered(None, size(px(1400.), px(1000.)), cx));
    let handle = cx.open_shell_window_with_titlebar(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(720.), px(480.))),
            is_resizable: !request.fixed_size,
            ..Default::default()
        },
        ShellOptions { windows_titlebar_height: request.windows_titlebar_height, ..Default::default() },
        |window, cx| {
            let launch = LaunchOptions {
                route: Some(super::Route { workspace: crate::shell_lab::APP.id, page: "Shell Lab" }),
                ..Default::default()
            };
            let app = cx.new(|cx| {
                let mut app = XgpuiLabApp::with_launch(&launch, window, cx);
                app.toolbar.external = true;
                app
            });
            let header = cx.new(|cx| {
                cx.observe(&app, |_, _, cx| cx.notify()).detach();
                TestHeader(app.clone())
            });
            (header, app)
        },
    )?;
    let number = NEXT_WINDOW.fetch_add(1, Ordering::Relaxed);
    let kind = if request.fixed_size { "Fixed-size" } else { "Resizable" };
    let caption = request
        .windows_titlebar_height
        .map_or(String::new(), |height| format!(" · {}px caption", f32::from(height)));
    handle.update(cx, |_, window, _| {
        window.set_shell_title(&format!("XGPUI Shell Lab — {kind} window {number}{caption}"));
        window.activate_window();
    })?;
    Ok(())
}

struct TestHeader(Entity<XgpuiLabApp>);

impl Render for TestHeader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.0.read(cx);
        let chrome = app.look.chrome();
        div()
            .size_full()
            .flex()
            .items_center()
            .px_2()
            .gap_2()
            .bg(chrome.app_background)
            .text_color(chrome.title_text)
            .child(app.toolbar.toggle.clone())
            .child(ShellDragRegion::new(
                "lab-title-drag",
                div().size_full().flex().items_center().child(window.shell_title()),
            ))
            .child(app.toolbar.language.clone())
            .child(app.toolbar.theme.clone())
    }
}
fn toolbar_button(id: &'static str, look: &Look) -> xgpui_luma_look_radix::Button {
    xgpui_luma_look_radix::Button::new(id)
        .role(xgpui_luma::controls::button_family::ButtonFamilyRole::Icon)
        .look(look)
        .content_only()
        .compact()
        .size(xgpui_luma_look_radix::ButtonSize::Two)
        .face_height(28.)
        .with_template_modifier(move |root, _| root.debug_selector(move || id.into()))
}

pub(super) struct Toolbar {
    toggle: Entity<Button>,
    theme: Entity<Button>,
    language: Entity<Button>,
    external: bool,
    #[cfg(target_os = "macos")]
    native_mode: Option<ThemeMode>,
}

impl Toolbar {
    pub(super) fn inset(&self) -> Pixels {
        if self.external { px(0.) } else { HEIGHT }
    }

    pub(super) fn new(look: &Look, cx: &mut Context<XgpuiLabApp>) -> Self {
        let toggle = toolbar_button("lab-toggle-sidebar", look)
            .content(|face, _| xgpui_luma::infra::icon::lucide_icon(Icon::PanelLeft, face.foreground(), 18.))
            .on_hover_changed(cx, |app, hovered, cx| {
                if hovered {
                    app.split.update(cx, |split, cx| split.preview(cx));
                }
            })
            .on_activate(cx, |app, cx| app.split.update(cx, |split, cx| split.toggle_collapsed(cx)))
            .spawn(cx);
        let language = toolbar_button("lab-language", look)
            .content(|face, _| {
                div().text_size(px(13.)).text_color(face.foreground()).child(label(msg_titlebar_language_code))
            })
            .on_activate(cx, |_, cx| toggle_language(cx))
            .spawn(cx);
        language.update(cx, |button, cx| button.set_aria_label(Some(text(msg_titlebar_toggle_language)), cx));
        let theme_look = look.clone();
        let theme = toolbar_button("lab-theme", look)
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
            .spawn(cx);
        for (button, label) in [(&toggle, "Toggle sidebar"), (&theme, "Toggle theme")] {
            button.update(cx, |button, cx| button.set_aria_label(Some(crate::language::ui(label)), cx));
        }
        Self {
            toggle,
            theme,
            language,
            external: false,
            #[cfg(target_os = "macos")]
            native_mode: None,
        }
    }

    pub(super) fn render(
        &mut self,
        look: &Look,
        _window: &mut Window,
        _cx: &mut Context<XgpuiLabApp>,
    ) -> Option<TitleBar> {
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
        if self.external {
            return None;
        }
        Some(
            TitleBar::new()
                .window_control_labels(
                    crate::language::ui("Minimize"),
                    crate::language::ui("Maximize"),
                    crate::language::ui("Restore"),
                    crate::language::ui("Close"),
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
                ),
        )
    }
}

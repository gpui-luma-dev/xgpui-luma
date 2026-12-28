//! Lab shell composition: window setup, toolbar layout, controls and callbacks.
#[cfg(target_os = "macos")]
use crate::native_appearance;
use gpui::{prelude::*, *};
use xgpui_luma::shell::LumaWindowExt;
use xgpui_shell::{ShellColors, ShellDragRegion, ShellOptions, ShellWindow, ShellWindowTitle};
use xgpui_luma::controls::button::Button;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::theme::ThemeMode;
use crate::language::{label, text, messages::*, toggle_language};
use xgpui_luma_look_radix::Look;
use crate::launch::LaunchOptions;
use crate::theme::ColorVizLookExt;
use lucide_svg_static::Icon;
use super::XgpuiLabApp;

pub(crate) fn open_shell(cx: &mut App, launch: &LaunchOptions) -> anyhow::Result<()> {
    open_shell_window(cx, launch)?;
    cx.activate(true);
    Ok(())
}

/// The production composition is also used by headless shell interaction tests.
pub(super) fn open_shell_window(
    cx: &mut App,
    launch: &LaunchOptions,
) -> anyhow::Result<(WindowHandle<ShellWindow>, Entity<XgpuiLabApp>)> {
    open_lab_window(cx, launch, &TestWindow::default(), "XGPUI Lab")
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

/// Every interactive Lab window: the shell owns the frame and window controls, the Lab supplies the
/// title bar content.
fn open_lab_window(
    cx: &mut App,
    launch: &LaunchOptions,
    request: &TestWindow,
    title: &str,
) -> anyhow::Result<(WindowHandle<ShellWindow>, Entity<XgpuiLabApp>)> {
    let size = launch.size.unwrap_or(size(px(1400.), px(1000.)));
    let bounds = request.bounds.unwrap_or_else(|| Bounds::centered(None, size, cx));
    let windows_titlebar_height = request.windows_titlebar_height;
    let mut content = None;
    let handle = cx.open_luma_window_with_titlebar(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(gpui::size(px(720.), px(480.))),
            is_resizable: !request.fixed_size,
            ..Default::default()
        },
        ShellOptions { windows_titlebar_height, ..Default::default() },
        |window, cx| {
            window.set_shell_title(title);
            let app = cx.new(|cx| XgpuiLabApp::with_launch(launch, window, cx));
            content = Some(app.clone());
            let header = cx.new(|cx| LabTitleBar::new(app.clone(), windows_titlebar_height, window, cx));
            (header, app)
        },
    )?;
    // The shell invokes its content builder synchronously on successful open.
    let app = content.ok_or_else(|| anyhow::anyhow!("shell did not construct Lab content"))?;
    let options = shell_options(&app.read(cx).look, windows_titlebar_height, cx.platform_info().os);
    handle.update(cx, |shell, _, cx| shell.set_options(options, cx))?;
    Ok((handle, app))
}

/// Open another full Lab with independent view/theme/preview state, directly on Shell Lab.
pub(crate) fn open_shell_test_window(cx: &mut App, request: TestWindow) -> anyhow::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT_WINDOW: AtomicUsize = AtomicUsize::new(1);
    // These probes exercise xgpui-shell's native caption and resizing options.
    let number = NEXT_WINDOW.fetch_add(1, Ordering::Relaxed);
    let kind = if request.fixed_size { "Fixed-size" } else { "Resizable" };
    let caption = request
        .windows_titlebar_height
        .map_or(String::new(), |height| format!(" · {}px caption", f32::from(height)));
    let launch = LaunchOptions {
        route: Some(super::Route { workspace: crate::shell_lab::APP.id, page: "Shell Lab" }),
        ..Default::default()
    };
    let title = format!("XGPUI Shell Lab — {kind} window {number}{caption}");
    let (handle, _) = open_lab_window(cx, &launch, &request, &title)?;
    handle.update(cx, |_, window, _| window.activate_window())?;
    Ok(())
}

/// The shell paints the whole header, including the native-control insets, in the Lab's colors.
fn shell_options(look: &Look, windows_titlebar_height: Option<Pixels>, os: OperatingSystem) -> ShellOptions {
    let chrome = look.chrome();
    let header = srgb(chrome.app_background);
    ShellOptions {
        windows_titlebar_height,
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

pub(super) fn srgb(color: Hsla) -> u32 {
    let color = Rgba::from(color);
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

/// The Lab's title bar content; window controls belong to the shell.
struct LabTitleBar {
    app: Entity<XgpuiLabApp>,
    windows_titlebar_height: Option<Pixels>,
}

impl LabTitleBar {
    fn new(
        app: Entity<XgpuiLabApp>,
        windows_titlebar_height: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Recolor the shell in the same frame as the Lab when its theme changes.
        cx.observe_in(&app, window, |header, app, window, cx| {
            let options = shell_options(&app.read(cx).look, header.windows_titlebar_height, cx.platform_info().os);
            if let Some(shell) = window.root::<ShellWindow>().flatten() {
                shell.update(cx, |shell, cx| shell.set_options(options, cx));
            }
            cx.notify();
        })
        .detach();
        Self { app, windows_titlebar_height }
    }
}

impl Render for LabTitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let chrome = app.look.chrome();
        let bar = div().size_full().flex().items_center().px_2().gap_2().text_color(chrome.title_text);
        // A full-window preview asks for no toolbar; the shell's title bar itself stays.
        // Read the page, not `app.hide_titlebar`: the Lab updates that after this view renders.
        if app.active_app().is_some_and(|page| page.presentation(cx).hide_titlebar) {
            return bar.child(ShellDragRegion::new("lab-title-drag", div().size_full()));
        }
        bar.child(app.toolbar.toggle.clone())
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
    #[cfg(target_os = "macos")]
    native_mode: Option<ThemeMode>,
}

impl Toolbar {
    pub(super) fn new(look: &Look, cx: &mut Context<XgpuiLabApp>) -> Self {
        let toggle = toolbar_button("lab-toggle-sidebar", look)
            .content(|face, _| xgpui_luma::infra::icon::lucide_icon(Icon::PanelLeft, face.foreground(), 18.))
            .on_hover_changed(cx, |app, hovered, cx| {
                app.split.update(cx, |split, cx| split.set_preview_trigger_hovered(hovered, cx));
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
            #[cfg(target_os = "macos")]
            native_mode: None,
        }
    }

    /// Keep the macOS traffic lights and other native chrome in the Lab's theme.
    pub(super) fn sync_native_appearance(
        &mut self,
        _look: &Look,
        _window: &mut Window,
        _cx: &mut Context<XgpuiLabApp>,
    ) {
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

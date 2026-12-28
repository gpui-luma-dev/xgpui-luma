//! Embedded port of xgpui's shell-lab: shared renderer, desktop readings and overrides.
use std::{collections::VecDeque, sync::Arc};
use gpui::{prelude::*, *};
use xgpui_shell::{
    ClientFramePreview, ShellOptions, ShellTypography, ShellWindowAppearance, SystemAppearance, TitlebarAction,
};
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma_look_radix::Look;
use crate::{
    lab_controls::{Choice, labels},
    screen::{
        self, FormRow, Hero, LabScreen, PanelShell, TextRole, form_group, form_groups, labeled_control, properties,
        readout,
    },
    theme::ColorVizLookExt,
};

mod cursor_gallery;
mod platform_features;
mod custom_cursors;
pub(crate) mod native_views;

pub(crate) const PAGES: &[(&str, &str)] =
    &[("Shell Lab", "Shell Lab"), (platform_features::TITLE, platform_features::TITLE)];

/// Windows caption row heights for new Lab windows: the platform default, or xgpui#463's 48 px.
const CAPTION_HEIGHTS: [(&str, Option<f32>); 2] = [("Default", None), ("48 px", Some(48.))];
const CAPTION_GAP: Pixels = px(16.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Setting {
    State,
    Appearance,
    Active,
    Focus,
    Hover,
    Layout,
    Contrast,
    Accent,
    Scale,
    Typography,
    Motion,
    DoubleClick,
    MiddleClick,
    RightClick,
}
/// Desktop-preference overrides, grouped by what they affect. Index 0 of each is "System".
const OVERRIDE_GROUPS: [(&str, &[Setting]); 3] = [
    ("Accessibility", &[Setting::Contrast, Setting::Accent, Setting::Motion]),
    ("Text", &[Setting::Scale, Setting::Typography]),
    ("Titlebar actions", &[Setting::DoubleClick, Setting::MiddleClick, Setting::RightClick]),
];
const SETTINGS: [Setting; 14] = [
    Setting::State,
    Setting::Appearance,
    Setting::Active,
    Setting::Focus,
    Setting::Hover,
    Setting::Layout,
    Setting::Contrast,
    Setting::Accent,
    Setting::Scale,
    Setting::Typography,
    Setting::Motion,
    Setting::DoubleClick,
    Setting::MiddleClick,
    Setting::RightClick,
];
impl Setting {
    fn spec(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::State => ("Window state", &["Floating", "Maximized", "Tiled", "Fullscreen"]),
            Self::Appearance => ("Appearance", &["Native", "Light", "Dark"]),
            Self::Active => ("Activation", &["Inactive", "Active"]),
            Self::Focus => ("Close focus", &["Off", "On"]),
            Self::Hover => ("Close hover", &["Off", "On"]),
            Self::Layout => ("Buttons", &["Platform / fallback", "Close only", "On left"]),
            Self::Contrast => ("Contrast", &["System", "Normal", "High contrast"]),
            Self::Accent => ("Focus accent", &["System", "Blue", "Orange", "Black"]),
            Self::Scale => ("Logical scale", &["System", "100%", "125%", "150%", "200%"]),
            Self::Typography => ("Title font", &["System", "System UI 14px", "Large bold 24px", "Georgia 18px"]),
            Self::Motion => ("Reduce motion", &["System", "Normal", "Reduce"]),
            Self::DoubleClick => ("Double click", &["System", "Maximize / restore", "Minimize", "Menu", "None"]),
            Self::MiddleClick => ("Middle click", &["System", "Maximize / restore", "Minimize", "Menu", "None"]),
            Self::RightClick => ("Right click", &["System", "Maximize / restore", "Minimize", "Menu", "None"]),
        }
    }
}

pub(crate) struct ShellPage {
    look: Arc<Look>,
    active_page: SharedString,
    values: [usize; 14],
    choices: Vec<(Setting, Choice)>,
    reset: Entity<xgpui_luma::controls::button::Button>,
    new_windows: Vec<Entity<xgpui_luma::controls::button::Button>>,
    /// The caption height new windows get, an index into `CAPTION_HEIGHTS`.
    caption_height: usize,
    caption: Choice,
    compare_captions: Entity<xgpui_luma::controls::button::Button>,
    events: VecDeque<String>,
    subscriptions: Vec<Subscription>,
    observing_window: bool,
    cursors: custom_cursors::Gallery,
    native_views: native_views::Launcher,
}
impl ShellPage {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let native_views = native_views::Launcher::new(&look, cx);
        let values = Self::defaults();
        let choices = SETTINGS
            .into_iter()
            .map(|setting| {
                let (label, options) = setting.spec();
                let choice = Choice::new(
                    format!("shell-{setting:?}"),
                    label,
                    &look,
                    labels(options),
                    values[setting as usize],
                    cx,
                    move |page: &mut Self, index, cx| {
                        page.values[setting as usize] = index;
                        page.sync_preview_controls(cx);
                        page.sync_reset(cx);
                        page.record(format!("{}: {} (preview only)", label, options[index]));
                        cx.notify();
                    },
                );
                (setting, choice)
            })
            .collect();
        let reset = xgpui_luma_look_radix::Button::new("shell-reset")
            .look(&look)
            .outline()
            .enabled(false)
            .content(|_, _| "Reset to desktop defaults")
            .on_activate(cx, |page: &mut Self, cx| {
                page.values = Self::defaults();
                for (setting, choice) in &page.choices {
                    choice.sync(labels(setting.spec().1), page.values[*setting as usize], cx);
                }
                page.sync_preview_controls(cx);
                page.sync_reset(cx);
                page.record("Reset preview to desktop defaults");
                cx.notify();
            })
            .spawn(cx);
        let new_windows =
            [("shell-new-window", "New window", false), ("shell-new-fixed-window", "New fixed-size window", true)]
                .into_iter()
                .map(|(id, label, fixed)| {
                    xgpui_luma_look_radix::Button::new(id)
                        .look(&look)
                        .content(move |_, _| label)
                        .with_template_modifier(move |root, _| root.debug_selector(move || id.into()))
                        .on_activate(cx, move |page: &mut Self, cx| {
                            match crate::app::open_shell_test_window(cx, page.test_window(fixed)) {
                                Ok(()) => page.record(format!(
                                    "Opened {} window with independent defaults",
                                    if fixed { "fixed-size" } else { "resizable" }
                                )),
                                Err(error) => page.record(format!("Could not open test window: {error:#}")),
                            }
                            cx.notify();
                        })
                        .spawn(cx)
                })
                .collect();
        let windows = cx.platform_info().os == OperatingSystem::Windows;
        let caption = Choice::new(
            "shell-caption-height",
            "Caption height",
            &look,
            CAPTION_HEIGHTS.iter().map(|(label, _)| (*label).to_owned()).collect(),
            0,
            cx,
            |page: &mut Self, index, cx| {
                page.caption_height = index;
                page.record(format!("New windows: {} caption", CAPTION_HEIGHTS[index].0));
                cx.notify();
            },
        );
        caption.selector.update(cx, |selector, cx| selector.set_enabled(windows, cx));
        let compare_captions = xgpui_luma_look_radix::Button::new("shell-compare-captions")
            .look(&look)
            .enabled(windows)
            .content(|_, _| "Compare caption heights")
            .with_template_modifier(|root, _| root.debug_selector(|| "shell-compare-captions".into()))
            .on_activate(cx, |page: &mut Self, cx| {
                match compare_caption_heights(cx) {
                    Ok(()) => page.record("Opened default and 48 px caption windows side by side"),
                    Err(error) => page.record(format!("Could not compare caption heights: {error:#}")),
                }
                cx.notify();
            })
            .spawn(cx);
        let weak = cx.entity().downgrade();
        let desktop = cx.observe_desktop_preferences(move |app| {
            let _ = weak.update(app, |page, cx| {
                page.record("Detected desktop preferences changed");
                cx.notify();
            });
        });
        Self {
            cursors: custom_cursors::Gallery::new(&look, cx),
            look,
            active_page: PAGES[0].0.into(),
            native_views,
            values,
            choices,
            reset,
            new_windows,
            caption_height: 0,
            caption,
            compare_captions,
            events: VecDeque::from(["Following desktop preferences; overrides affect the preview only".into()]),
            subscriptions: vec![desktop],
            observing_window: false,
        }
    }
    /// The request for a new Lab window from this page.
    fn test_window(&self, fixed_size: bool) -> crate::app::TestWindow {
        crate::app::TestWindow {
            fixed_size,
            windows_titlebar_height: CAPTION_HEIGHTS[self.caption_height].1.map(px),
            bounds: None,
        }
    }
    fn sync_preview_controls(&self, cx: &mut App) {
        let visible_chrome = self.values[Setting::State as usize] != 3;
        for (setting, choice) in &self.choices {
            if matches!(setting, Setting::Focus | Setting::Hover) {
                choice.selector.update(cx, |selector, cx| selector.set_enabled(visible_chrome, cx));
            }
        }
    }
    /// Reset is available only when something differs from the desktop defaults.
    fn sync_reset(&self, cx: &mut App) {
        let changed = self.values != Self::defaults();
        self.reset.update(cx, |button, cx| button.set_enabled(changed, cx));
    }
    fn defaults() -> [usize; 14] {
        let mut values = [0; 14];
        values[Setting::Active as usize] = 1;
        values
    }
    pub(crate) fn activate(&mut self, page: SharedString, cx: &mut Context<Self>) {
        self.cursors.clear_hover();
        self.active_page = page;
        cx.notify();
    }
    fn record(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.events.back() != Some(&message) {
            self.events.push_back(message);
            while self.events.len() > 12 {
                self.events.pop_front();
            }
        }
    }
    fn options(&self) -> ShellOptions {
        let value = |setting| self.values[setting as usize];
        let boolean = |setting| match value(setting) {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        };
        let action = |setting| match value(setting) {
            1 => Some(TitlebarAction::ToggleMaximize),
            2 => Some(TitlebarAction::Minimize),
            3 => Some(TitlebarAction::Menu),
            4 => Some(TitlebarAction::None),
            _ => None,
        };
        ShellOptions {
            high_contrast: boolean(Setting::Contrast),
            accent: match value(Setting::Accent) {
                1 => Some(0x3584e4),
                2 => Some(0xf97316),
                3 => Some(0),
                _ => None,
            },
            text_scale: match value(Setting::Scale) {
                1 => Some(1.),
                2 => Some(1.25),
                3 => Some(1.5),
                4 => Some(2.),
                _ => None,
            },
            typography: match value(Setting::Typography) {
                1 => Some(ShellTypography::default()),
                2 => Some(ShellTypography { font: font(".SystemUIFont").bold(), size: 24. }),
                3 => Some(ShellTypography { font: font("Georgia"), size: 18. }),
                _ => None,
            },
            reduced_motion: boolean(Setting::Motion),
            double_click_action: action(Setting::DoubleClick),
            middle_click_action: action(Setting::MiddleClick),
            right_click_action: action(Setting::RightClick),
            ..Default::default()
        }
    }
    fn appearance(&self, window: &Window, cx: &App) -> WindowAppearance {
        match self.values[Setting::Appearance as usize] {
            1 => WindowAppearance::Light,
            2 => WindowAppearance::Dark,
            _ => window.shell_appearance(cx),
        }
    }
    fn preview(&self, window: &Window, cx: &App) -> ClientFramePreview {
        let mut preview = ClientFramePreview::new(
            "XGPUI Shell — preview",
            self.options(),
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(self.look.chrome().content_background)
                .text_color(self.look.chrome().body_text)
                .child(crate::language::display("Application content keeps its Radix theme")),
        );
        preview.appearance = self.appearance(window, cx);
        preview.active = self.values[Setting::Active as usize] == 1;
        preview.maximized = self.values[Setting::State as usize] == 1;
        preview.fullscreen = self.values[Setting::State as usize] == 3;
        preview.tiling = if self.values[Setting::State as usize] == 2 {
            Tiling { top: true, left: true, bottom: true, right: false }
        } else {
            Tiling::default()
        };
        preview.show_focus = self.values[Setting::Focus as usize] == 1;
        preview.show_hover = self.values[Setting::Hover as usize] == 1;
        preview.button_layout = match self.values[Setting::Layout as usize] {
            1 => Some(WindowButtonLayout { left: [None; 3], right: [Some(WindowButton::Close), None, None] }),
            2 => Some(WindowButtonLayout {
                left: [Some(WindowButton::Close), Some(WindowButton::Minimize), Some(WindowButton::Maximize)],
                right: [None; 3],
            }),
            _ => None,
        };
        preview
    }
    /// The preview's own settings (`preview == true`) or the desktop-preference overrides.
    fn choices_for(&self, preview: bool) -> impl Iterator<Item = Div> + '_ {
        self.choices
            .iter()
            .filter(move |(setting, _)| ((*setting as usize) < Setting::Contrast as usize) == preview)
            .map(|(_, choice)| labeled_control(&self.look, choice.clone().into_element()))
    }
    fn observe_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.observing_window {
            return;
        }
        self.observing_window = true;
        self.subscriptions.push(cx.observe_window_bounds(window, |page, _, cx| {
            page.record("Host window bounds/state changed");
            cx.notify();
        }));
        self.subscriptions.push(cx.observe_window_activation(window, |page, _, cx| {
            page.record("Host window activation changed");
            cx.notify();
        }));
        let weak = cx.entity().downgrade();
        self.subscriptions.push(cx.observe_system_appearance(move |app| {
            let _ = weak.update(app, |_, cx| cx.notify());
        }));
        let weak = cx.entity().downgrade();
        self.subscriptions.push(window.observe_window_appearance(move |_, app| {
            let _ = weak.update(app, |_, cx| cx.notify());
        }));
        let weak = cx.entity().downgrade();
        self.subscriptions.push(window.observe_button_layout_changed(move |_, app| {
            let _ = weak.update(app, |_, cx| cx.notify());
        }));
        let weak = cx.entity().downgrade();
        self.subscriptions.push(window.observe_window_display(move |_, app| {
            let _ = weak.update(app, |_, cx| cx.notify());
        }));
    }
    fn overrides(&self) -> PanelShell {
        let overridden = |setting: &Setting| self.values[*setting as usize] != 0;
        let total: usize = OVERRIDE_GROUPS.iter().map(|(_, settings)| settings.len()).sum();
        let count = OVERRIDE_GROUPS.iter().flat_map(|(_, settings)| settings.iter()).filter(|s| overridden(s)).count();
        let subtitle = match count {
            0 => format!("All {total} follow the desktop"),
            n => format!("{n} of {total} overridden · the rest follow the desktop"),
        };
        let groups = OVERRIDE_GROUPS.iter().map(|(title, settings)| {
            let rows = settings.iter().filter_map(|setting| {
                let choice = &self.choices.iter().find(|(id, _)| id == setting)?.1;
                Some(FormRow::new(choice.label(), choice.selector.clone(), overridden(setting)))
            });
            form_group(&self.look, *title, rows)
        });
        PanelShell::new("Preview overrides")
            .subtitle(subtitle)
            .action(self.reset.clone())
            .child(form_groups(groups))
    }

    fn inspector(&self, window: &Window, cx: &App) -> PanelShell {
        let resolved = self.options().resolved_preferences(&cx.desktop_preferences());
        let look = resolved.resolved_look(self.appearance(window, cx), self.values[Setting::Active as usize] == 1);
        // Swatches show the resolved frame colors: data colors, each with its hex readout.
        let swatches = div().flex().flex_wrap().items_center().gap_3().children(
            [
                ("Header", look.colors.header),
                ("Text", look.colors.text),
                ("Border", look.colors.border),
                ("Hover", look.colors.hover),
                ("Focus", look.focus),
            ]
            .into_iter()
            .map(|(label, color)| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(px(14.))
                            .rounded_sm()
                            .bg(rgb(color))
                            .border_1()
                            .border_color(self.look.chrome().border),
                    )
                    .child(readout(&self.look, [(label, format!("#{color:06X}"))]))
            }),
        );
        PanelShell::new("Resolved client-frame look")
            .child(swatches)
            .child(properties(
                &self.look,
                [
                    (
                        "Title font",
                        format!(
                            "{} · {:.1}px · weight {}",
                            look.typography.font.family, look.typography.size, look.typography.font.weight
                        ),
                    ),
                    (
                        "Geometry",
                        format!(
                            "header {:.1}px · button {:.1}px · scale {:.0}%",
                            look.titlebar_height,
                            look.button_size,
                            resolved.text_scale * 100.
                        ),
                    ),
                    (
                        "Titlebar actions",
                        format!(
                            "double {:?} · middle {:?} · right {:?}",
                            resolved.double_click_action, resolved.middle_click_action, resolved.right_click_action
                        ),
                    ),
                    ("Reduced motion", format!("{} (policy; frame has no animation)", look.reduced_motion)),
                ],
            ))
            .footer("Requested font may be substituted. Logical text scale is separate from device DPI. Native controls and compositor decorations remain platform-owned.")
    }

    fn readings(&self, window: &Window, cx: &App) -> PanelShell {
        let desktop = cx.desktop_preferences();
        PanelShell::new("Platform preferences — actual readings").child(properties(
            &self.look,
            [
                ("Platform", format!("{:?}", cx.platform_info())),
                ("System appearance", detected(cx.system_appearance())),
                ("Window appearance", format!("{:?}", window.shell_appearance(cx))),
                ("Button layout", format!("{:?}", cx.button_layout())),
                ("Accent", detected(desktop.accent_color)),
                ("High contrast", detected(desktop.high_contrast)),
                ("Reduced motion", detected(desktop.reduced_motion)),
                ("Font", detected(desktop.font)),
                ("Text scale", detected(desktop.text_scale)),
                (
                    "Titlebar actions",
                    format!(
                        "double {} · middle {} · right {}",
                        detected(desktop.titlebar_double_click),
                        detected(desktop.titlebar_middle_click),
                        detected(desktop.titlebar_right_click)
                    ),
                ),
                ("Decorations", format!("{:?}", window.window_decorations())),
                (
                    "Window state",
                    format!(
                        "active {} · maximized {} · fullscreen {} · resizable {}",
                        window.is_window_active(),
                        window.is_maximized(),
                        window.is_fullscreen(),
                        window.is_resizable()
                    ),
                ),
                ("Capabilities", format!("{:?}", window.window_controls())),
                ("Device scale", format!("{:.2}×", window.scale_factor())),
            ],
        ))
    }

    fn events(&self) -> PanelShell {
        self.events.iter().rev().fold(PanelShell::new("Recent events"), |panel, event| {
            panel.child(screen::text(&self.look, TextRole::Caption, event.clone()))
        })
    }
}
/// Two windows side by side in the middle of `work_area`, each at most 650 × 700; `None` when the
/// area is too small for two usable windows.
fn caption_pair(work_area: Bounds<Pixels>) -> Option<[Bounds<Pixels>; 2]> {
    let width = ((work_area.size.width - CAPTION_GAP * 3.) / 2.).min(px(650.));
    let height = (work_area.size.height - CAPTION_GAP * 2.).min(px(700.));
    if width < px(280.) || height < px(280.) {
        return None;
    }
    let pair = Bounds::centered_at(work_area.center(), size(width * 2. + CAPTION_GAP, height));
    Some([0., 1.].map(|i| Bounds::new(pair.origin + point((width + CAPTION_GAP) * i, px(0.)), size(width, height))))
}

/// Open a default-caption and a 48 px-caption Lab window side by side (Windows only).
fn compare_caption_heights(cx: &mut App) -> anyhow::Result<()> {
    use anyhow::Context as _;
    anyhow::ensure!(cx.platform_info().os == OperatingSystem::Windows, "Caption height comparison requires Windows");
    let display = cx.primary_display().context("No primary display")?;
    let pair = caption_pair(display.visible_bounds()).context("The primary display is too small for two windows")?;
    for (bounds, (_, height)) in pair.into_iter().zip(CAPTION_HEIGHTS) {
        crate::app::open_shell_test_window(
            cx,
            crate::app::TestWindow { fixed_size: false, windows_titlebar_height: height.map(px), bounds: Some(bounds) },
        )?;
    }
    Ok(())
}
fn detected<T: std::fmt::Debug>(value: Option<T>) -> String {
    value.map(|v| format!("{v:?}")).unwrap_or_else(|| "not reported".into())
}
impl Render for ShellPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.active_page == "Native Views" {
            return self.native_views.screen(&self.look);
        }
        self.observe_window(window, cx);
        let resolved = self.options().resolved_preferences(&cx.desktop_preferences());
        let look = resolved.resolved_look(self.appearance(window, cx), self.values[Setting::Active as usize] == 1);
        if self.active_page == "Cursor Gallery" {
            let os = cx.platform_info().os;
            let panels = cursor_gallery::style_panels(&self.look, os)
                .into_iter()
                .chain(cursor_gallery::native_panels(&self.look, os, window, cx));
            return panels.fold(
                LabScreen::new("cursor-gallery", self.look.clone())
                    .crumb("xgpui", "Cursor Gallery")
                    .title("Cursor Gallery")
                    .lede("Hover a tile to compare custom SVG cursors, built-in xgpui styles and native system cursors.")
                    .section_panel(self.cursors.panel(&self.look, window, cx)),
                LabScreen::section_panel,
            )
            .note("xgpui styles map to the platform's nearest cursor; Windows has no native grab, copy or context-menu cursors, so those fall back. Native tiles show which cursors are available in this session.");
        }
        let desktop = self.active_page == "Desktop Preferences";
        let title = if desktop { "Desktop Preferences" } else { "Shell Lab" };
        let screen = LabScreen::new("shell-lab", self.look.clone())
            .crumb(if desktop { "xgpui" } else { "xgpui-shell" }, title)
            .title(title);
        if desktop {
            return screen
            .lede(if matches!(cx.platform_info().os, OperatingSystem::Linux | OperatingSystem::FreeBsd) {
                "Linux portal preferences with optional GNOME/KDE fallbacks. Not reported can mean unavailable, unsupported or pending."
            } else {
                "System appearance follows the desktop. Window appearance follows the Lab theme. Some preferences may be unavailable."
            })
            .panels(self.readings(window, cx), self.events());
        }
        let screen = screen.lede("Desktop-aware window chrome, preferences and client-frame diagnostics.");
        let preview = div()
            .id("shell-client-frame-preview")
            .debug_selector(|| "shell-client-frame-preview".into())
            .w_full()
            .h(px(look.titlebar_height + 150.))
            .flex_shrink_0()
            .child(self.preview(window, cx));
        let this_window = if window.is_resizable() {
            "resizable"
        } else {
            "fixed-size (resizing disabled)"
        };
        let screen = screen.hero(Hero::full(preview)).caption(
            "Simulation only: frame buttons, dragging and resizing never operate the Lab window. Preview overrides do not change desktop settings or the host titlebar.",
        );
        let screen = self.choices_for(true).fold(screen, LabScreen::control);
        self.new_windows
            .iter()
            .fold(screen, |screen, button| screen.action(button.clone()))
            .action(labeled_control(&self.look, self.caption.clone().into_element()))
            .action(self.compare_captions.clone())
            .panels(self.overrides(), self.inspector(window, cx))
            .section_panel(self.events())
            .note(format!(
                "This window is {this_window}. Each new-window button opens a separate Lab on this page with its own theme and preview state. Close a test window with its native traffic lights; no restart is needed. Caption height and Compare caption heights apply to Windows' caption row (xgpui#463) and are disabled elsewhere."
            ))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use ::core::prelude::v1::test;

    #[test]
    fn new_window_buttons_open_distinct_resizable_and_fixed_shell_windows() {
        use xgpui_shell::{ShellWindow, ShellWindowTitle};
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| ShellPage::new(crate::theme::default_look(), cx));
        let original = cx.update(|window, _| window.window_bounds());
        for (index, fixed) in [(0, false), (1, true)] {
            let (before, button) = cx.update(|_, cx| (cx.windows(), page.read(cx).new_windows[index].clone()));
            button.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
            cx.run_until_parked();
            cx.update(|host, cx| {
                let windows = cx.windows();
                assert_eq!(windows.len(), before.len() + 1);
                let new_window = windows.into_iter().find(|handle| !before.contains(handle)).expect("new window");
                new_window
                    .update(cx, |_, window, _| {
                        assert!(window.root::<ShellWindow>().flatten().is_some());
                        assert_eq!(window.is_resizable(), !fixed);
                        assert!(window.shell_title().contains(if fixed { "Fixed-size" } else { "Resizable" }));
                    })
                    .unwrap();
                assert_eq!(host.window_bounds(), original);
                assert_eq!(page.read(cx).values, ShellPage::defaults());
            });
        }
    }

    #[test]
    fn the_cursor_gallery_shows_each_style_group_and_this_platforms_native_cursors() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| ShellPage::new(crate::theme::default_look(), cx));
        cx.simulate_resize(size(px(1600.), px(3000.)));
        page.update(cx, |page, cx| page.activate("Cursor Gallery".into(), cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("cursor-gallery-title").is_some(), "the gallery page renders");
        let os = cx.update(|_, cx| cx.platform_info().os);
        let look = page.read_with(cx, |page, _| page.look.clone());
        assert_eq!(cursor_gallery::style_panels(&look, os).len(), cursor_gallery::STYLE_GROUPS.len());
        // One tile from each native section on this platform.
        let native: &[&'static str] = if cfg!(target_os = "macos") {
            &[
                "cursor-tile-Disappearing item",
                "cursor-tile-Column · left",
                "cursor-tile-Top · inward",
                "cursor-tile-Up and down",
            ]
        } else if cfg!(target_os = "windows") {
            &["cursor-tile-IDC_ARROW", "cursor-tile-Pen"]
        } else if cfg!(target_os = "linux") {
            &["cursor-tile-Default pointer", "cursor-tile-Row divider", "cursor-tile-Zoom out"]
        } else {
            &[]
        };
        for &tile in native {
            assert!(cx.debug_bounds(tile).is_some(), "{tile} is shown");
        }
    }

    #[test]
    fn the_caption_height_reaches_new_windows_and_the_compare_pair_sits_side_by_side() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| ShellPage::new(crate::theme::default_look(), cx));
        let windows = cx.update(|_, cx| cx.platform_info().os == OperatingSystem::Windows);
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert_eq!(page.test_window(false).windows_titlebar_height, None, "the platform default first");
            assert_eq!(page.caption.selector.read(cx).is_enabled(), windows, "Windows only");
            assert_eq!(page.compare_captions.read(cx).is_enabled(), windows, "Windows only");
        });
        let caption = cx.update(|_, cx| page.read(cx).caption.clone());
        cx.update(|_, cx| caption.select(1, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let request = page.read(cx).test_window(true);
            assert_eq!(
                request,
                crate::app::TestWindow { fixed_size: true, windows_titlebar_height: Some(px(48.)), bounds: None }
            );
        });

        let screen = Bounds::new(point(px(0.), px(25.)), size(px(1440.), px(875.)));
        let [left, right] = caption_pair(screen).expect("a laptop screen fits two windows");
        assert_eq!(left.size, right.size);
        assert_eq!(left.size, size(px(650.), px(700.)));
        assert_eq!(right.origin.x - left.right(), CAPTION_GAP, "side by side, one gap apart");
        assert_eq!(left.origin.y, right.origin.y);
        assert!(screen.contains(&left.origin) && screen.contains(&right.bottom_right()));
        assert_eq!(caption_pair(Bounds::new(point(px(0.), px(0.)), size(px(500.), px(400.)))), None, "too small");
    }

    #[test]
    fn sdk_choices_drive_preview_and_reset_without_mutating_host_or_other_pages() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| ShellPage::new(crate::theme::default_look(), cx));
        let other = cx.new(|cx| ShellPage::new(crate::theme::default_look(), cx));
        let before = cx.update(|window, cx| {
            (
                window.window_bounds(),
                window.window_decorations(),
                window.is_maximized(),
                window.is_fullscreen(),
                cx.desktop_preferences(),
            )
        });
        for (setting, index) in [
            (Setting::State, 2),
            (Setting::Appearance, 2),
            (Setting::Scale, 3),
            (Setting::Accent, 3),
            (Setting::Contrast, 2),
            (Setting::DoubleClick, 4),
            (Setting::Typography, 2),
            (Setting::Motion, 1),
            (Setting::Layout, 2),
            (Setting::Hover, 1),
            (Setting::Focus, 1),
        ] {
            let choice =
                cx.update(|_, cx| page.read(cx).choices.iter().find(|(key, _)| *key == setting).unwrap().1.clone());
            cx.update(|_, cx| choice.select(index, cx));
            cx.run_until_parked();
        }
        cx.update(|window, cx| {
            let page = page.read(cx);
            let preview = page.preview(window, cx);
            assert_eq!(preview.appearance, WindowAppearance::Dark);
            assert!(preview.tiling.left && preview.show_hover && preview.show_focus);
            assert_eq!(preview.button_layout.unwrap().left[0], Some(WindowButton::Close));
            let resolved = page.options().resolved_preferences(&cx.desktop_preferences());
            assert_eq!(resolved.text_scale, 1.5);
            assert_eq!(resolved.accent, 0);
            assert!(resolved.high_contrast);
            assert!(!resolved.reduced_motion);
            assert_eq!(resolved.double_click_action, TitlebarAction::None);
            assert_eq!(resolved.typography.size, 24.);
            assert_eq!(other.read(cx).values, ShellPage::defaults());
            assert_eq!(
                before,
                (
                    window.window_bounds(),
                    window.window_decorations(),
                    window.is_maximized(),
                    window.is_fullscreen(),
                    cx.desktop_preferences()
                )
            );
        });
        // Navigation keeps overrides; returning to the page uses the same retained controls.
        page.update(cx, |page, cx| page.activate("Desktop Preferences".into(), cx));
        cx.run_until_parked();
        page.update(cx, |page, cx| page.activate("Shell Lab".into(), cx));
        cx.run_until_parked();
        let reset = cx.update(|_, cx| page.read(cx).reset.clone());
        reset.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert_eq!(page.values, ShellPage::defaults());
            let resolved = page.options().resolved_preferences(&cx.desktop_preferences());
            assert_eq!(resolved, ShellOptions::default().resolved_preferences(&cx.desktop_preferences()));
            for (_, choice) in &page.choices {
                assert!(choice.selector.read(cx).selected_id().is_some());
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Preview,
    Platform,
}

impl crate::mini_app::PageSet for Slot {
    fn for_page(page: &'static str) -> Self {
        if page == platform_features::TITLE {
            Self::Platform
        } else {
            Self::Preview
        }
    }

    fn build(self, services: &crate::mini_app::Services, cx: &mut gpui::App) -> Box<dyn crate::mini_app::Mounted> {
        use gpui::AppContext as _;
        match self {
            Self::Preview => Box::new(cx.new(|cx| ShellPage::new(services.look.clone(), cx))),
            Self::Platform => {
                Box::new(cx.new(|cx| platform_features::PlatformFeatures::new(services.look.clone(), cx)))
            }
        }
    }
}

impl crate::mini_app::MiniApp for ShellPage {
    fn enter(&mut self, page: &'static str, cx: &mut gpui::Context<Self>) {
        self.activate(page.into(), cx);
    }

    fn leave(&mut self, _cx: &mut gpui::Context<Self>) {
        self.cursors.clear_hover();
    }
}

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("xgpui-shell"),
    label: "xgpui-shell",
    group: crate::mini_app::Group::Extension,
    pages: PAGES,
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|_| crate::mini_app::Router::<Slot>::new(services.clone())))
    },
};

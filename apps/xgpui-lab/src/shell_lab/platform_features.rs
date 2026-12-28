//! Compare application defaults and per-window overrides against the live desktop.
use super::detected;
use crate::{
    lab_controls::{Choice, labels},
    mini_app::{MiniApp, Presentation},
    screen::{LabScreen, PanelShell, labeled_control, properties, readout},
    theme::Look,
};
use xgpui_luma::prelude::HasPresenter;
use gpui::{prelude::*, *};
use std::sync::Arc;
use xgpui_luma::{
    focus::LumaFocusScopeExt,
    interaction::surface::SurfaceExt,
    theme::{ThemeMode, LumaThemeSyncExt},
};
use xgpui_shell::{ShellApp, ShellWindowAppearance, SystemAppearance};

pub(super) const TITLE: &str = "Platform Features";
const APPLICATION: [&str; 3] = ["System", "Light", "Dark"];
const WINDOW: [&str; 3] = ["Follow app", "Light", "Dark"];
const MODES: [Option<WindowAppearance>; 3] = [None, Some(WindowAppearance::Light), Some(WindowAppearance::Dark)];

// The effective app appearance alone cannot distinguish System from a matching explicit choice.
#[derive(Default)]
struct AppChoice(usize);
impl Global for AppChoice {}

pub(super) struct PlatformFeatures {
    look: Arc<Look>,
    application: Choice,
    window_choice: Choice,
    requested: Option<WindowAppearance>,
    another: Entity<xgpui_luma::controls::button::Button>,
    error: Option<String>,
    changes: usize,
    subscriptions: Vec<Subscription>,
    standalone_focus: Option<FocusHandle>,
}

impl PlatformFeatures {
    pub(super) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let selected = cx.default_global::<AppChoice>().0;
        let application = Choice::new(
            "platform-app",
            "Application",
            &look,
            labels(&APPLICATION),
            selected,
            cx,
            |_: &mut Self, index, cx| {
                cx.set_window_appearance(MODES[index]);
                cx.set_global(AppChoice(index));
            },
        );
        let window_choice = Choice::new(
            "platform-window",
            "This window",
            &look,
            labels(&WINDOW),
            0,
            cx,
            |page: &mut Self, index, cx| {
                page.requested = MODES[index];
                cx.notify();
            },
        );
        let another = xgpui_luma_look_radix::Button::new("platform-new-window")
            .look(&look)
            .content(|_, _| crate::language::display("Open another window"))
            .with_template_modifier(|root, _| root.debug_selector(|| "platform-new-window".into()))
            .on_activate(cx, |page: &mut Self, cx| {
                page.error = open(cx).err().map(|error| format!("{error:#}"));
                cx.notify();
            })
            .spawn(cx);
        Self {
            look,
            application,
            window_choice,
            requested: None,
            another,
            error: None,
            changes: 0,
            subscriptions: Vec::new(),
            standalone_focus: None,
        }
    }

    fn observe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.subscriptions.is_empty() {
            return;
        }
        self.application.sync(labels(&APPLICATION), cx.global::<AppChoice>().0, cx);
        self.subscriptions.push(cx.observe_global::<AppChoice>(|page, cx| {
            page.application.sync(labels(&APPLICATION), cx.global::<AppChoice>().0, cx);
            cx.notify();
        }));
        let weak = cx.weak_entity();
        self.subscriptions.push(cx.observe_system_appearance(move |cx| {
            let _ = weak.update(cx, |page, cx| {
                page.changes += 1;
                cx.notify();
            });
        }));
        let weak = cx.weak_entity();
        self.subscriptions.push(cx.observe_desktop_preferences(move |cx| {
            let _ = weak.update(cx, |_, cx| cx.notify());
        }));
        self.subscriptions.push(cx.observe_window_appearance(window, |_, _, cx| cx.notify()));
    }
}

impl MiniApp for PlatformFeatures {
    fn enter(&mut self, _: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }
    fn leave(&mut self, _: &mut Context<Self>) {
        self.subscriptions.clear();
    }
    fn presentation(&self, _: &App) -> Presentation {
        Presentation { controls_appearance: true, ..Default::default() }
    }
}

impl Render for PlatformFeatures {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.observe(window, cx);
        if window.shell_appearance_override(cx) != self.requested {
            cx.defer_in(window, |page, window, cx| {
                if !page.subscriptions.is_empty() {
                    window.set_shell_appearance(page.requested, cx);
                    cx.notify();
                }
            });
        }
        let shell = window.shell_appearance(cx);
        // Only standalone windows own their look. The explorer keeps its toolbar theme.
        if self.standalone_focus.is_some() {
            let mode = match shell {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
                _ => ThemeMode::Light,
            };
            if self.look.mode() != mode {
                self.look.set_mode(mode);
                cx.bump_luma_theme_revision();
            }
        }
        let desktop = cx.desktop_preferences();
        let readings = PanelShell::new("Appearance").child(properties(
            &self.look,
            [
                ("System appearance", detected(cx.system_appearance())),
                ("System changes", self.changes.to_string()),
                ("Application", format!("{:?}", cx.window_appearance())),
                ("Shell appearance", format!("{shell:?}")),
                ("GPUI window", format!("{:?}", window.appearance())),
            ],
        ));
        let mut preferences = PanelShell::new("Desktop Preferences").child(properties(
            &self.look,
            [
                ("High contrast", detected(desktop.high_contrast)),
                ("Reduced motion", detected(desktop.reduced_motion)),
                ("Text scale", detected(desktop.text_scale)),
            ],
        ));
        if let Some([r, g, b]) = desktop.accent_color {
            let channel = |v: f32| (v * 255.).round() as u32;
            let color = channel(r) << 16 | channel(g) << 8 | channel(b);
            preferences = preferences.child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().size(px(16.)).rounded_sm().bg(rgb(color)))
                    .child(readout(&self.look, [("Accent", format!("#{color:06X}"))])),
            );
        } else {
            preferences = preferences.child(properties(&self.look, [("Accent", "not reported")]));
        }
        let mut page = LabScreen::new("platform-features", self.look.clone())
            .crumb("xgpui-shell", TITLE).title(TITLE)
            .lede("Open a second window and choose opposite appearances. Change the desktop theme to compare the readings.")
            .control(labeled_control(&self.look, self.application.clone().into_element()))
            .control(labeled_control(&self.look, self.window_choice.clone().into_element()))
            .action(self.another.clone())
            .panels(readings, preferences)
            .note("Application affects all windows that follow the app. Select System to clear it. The Lab restores its own window theme when you leave this page.");
        if let Some(error) = &self.error {
            page = page.note(error.clone());
        }
        div()
            .id("platform-root")
            .size_full()
            .when_some(self.standalone_focus.as_ref(), |root, focus| root.surface_scope(cx).luma_focus_scope(focus))
            .child(page)
    }
}

fn open(cx: &mut App) -> anyhow::Result<()> {
    let bounds = cx
        .primary_display()
        .and_then(|display| super::caption_pair(display.visible_bounds()))
        .map(|pair| pair[cx.windows().len() % 2])
        .unwrap_or_else(|| Bounds::centered(None, size(px(650.), px(700.)), cx));
    cx.open_shell_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::language::ui(TITLE).resolve(cx)),
                ..Default::default()
            }),
            #[cfg(target_os = "linux")]
            window_decorations: Some(WindowDecorations::Client),
            ..Default::default()
        },
        Default::default(),
        |window, cx| {
            cx.new(|cx| {
                let mut page = PlatformFeatures::new(crate::theme::default_look(), cx);
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                page.standalone_focus = Some(focus);
                page
            })
        },
    )?;
    Ok(())
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn application_choices_are_shared_but_window_overrides_are_independent() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (first, initial) = app.add_window_view(|_, cx| PlatformFeatures::new(crate::theme::default_look(), cx));
        let handle = initial.update(|window, _| window.window_handle());
        let one = &mut VisualTestContext::from_window(handle, &app);
        let (second, two) = app.add_window_view(|_, cx| PlatformFeatures::new(crate::theme::default_look(), cx));
        one.run_until_parked();
        two.run_until_parked();
        let dark = first.read_with(one, |page, _| page.window_choice.clone());
        let (light, application) =
            second.read_with(two, |page, _| (page.window_choice.clone(), page.application.clone()));
        one.update(|_, cx| dark.select(2, cx));
        two.update(|_, cx| light.select(1, cx));
        for index in [2, 1, 0] {
            two.update(|_, cx| application.select(index, cx));
            two.run_until_parked();
            one.run_until_parked();
            one.update(|window, cx| {
                let page = first.read(cx);
                assert_eq!(page.application.selector.read(cx).selected_id().unwrap().as_ref(), index.to_string());
                assert_eq!(window.shell_appearance_override(cx), Some(WindowAppearance::Dark));
                assert_eq!(page.changes, 0);
            });
        }
        one.update(|_, cx| dark.select(0, cx));
        one.run_until_parked();
        one.update(|window, cx| {
            assert_eq!(window.shell_appearance_override(cx), None);
            assert_eq!(window.shell_appearance(cx), cx.window_appearance());
        });
        two.update(|window, cx| assert_eq!(window.shell_appearance_override(cx), Some(WindowAppearance::Light)));
    }
}

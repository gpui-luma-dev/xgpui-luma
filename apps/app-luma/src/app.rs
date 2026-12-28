//! Navigation and workspace below the shell window's title bar.
use std::sync::Arc;
use gpui::{AnyView, Context, Entity, FocusHandle, Pixels, Render, Window, div, prelude::*, px};
use xgpui_luma::controls::split_view::{
    SplitView, SplitViewPosition, SplitViewPreviewMode, SplitViewEdgeTrigger, SplitViewSeparatorVisibility,
};
use xgpui_luma::focus::LumaFocusScopeExt;
use xgpui_luma::theme::{LumaThemeSyncExt, ThemeMode};
use xgpui_luma_color::style::{ColorControlTheme, set_active_color_control_theme};

use crate::compositions::ColorCompositions;
use crate::theme::{ColorVizLookExt, Look};
use crate::workshop::{Workshop, START_CONTROL};

mod navigation;
mod titlebar;
pub(crate) mod workspace;
#[cfg(all(test, feature = "test-support"))]
mod tests;
use navigation::Page;
pub(crate) use titlebar::open_shell;

const SIDEBAR_WIDTH: Pixels = px(340.);

pub(crate) struct LumaApp {
    focus_scope: FocusHandle,
    look: Arc<Look>,
    toolbar: titlebar::Toolbar,
    split: Entity<SplitView>,
    page: Page,
    content: AnyView,
    /// Wraps every page but the control stage, which navigates itself.
    pan: Entity<workspace::WorkspacePan>,
    /// Watches for Space being pressed.
    _space: gpui::Subscription,
    workshop: Entity<Workshop>,
    compositions: Option<Entity<ColorCompositions>>,
    custom_controls: Option<Entity<crate::custom_controls::Page>>,
    settings: Option<Entity<crate::settings::SettingsScreen>>,
}

impl LumaApp {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        if let Err(error) = window.set_color_mode(gpui::WindowColorMode::WideGamutSdr) {
            log::warn!("wide gamut unavailable: {error}");
        }
        let focus_scope = cx.focus_handle();
        let look = crate::theme::default_look();
        sync_color_control_theme(&look);
        let toolbar = titlebar::Toolbar::new(&look, window, cx);
        let workshop = cx.new(|cx| Workshop::new(Arc::new(look.studio()), cx));
        workshop.update(cx, |workshop, cx| workshop.sync_theme(look.mode(), cx));
        let split = Self::split(&look, cx);
        // Focused from the start, so the navigation keys work before anything is clicked.
        window.focus(&focus_scope, cx);
        // Seen before key bindings, which would otherwise take Space from a focused control unnoticed.
        let space = cx.intercept_keystrokes(|event, _, cx| {
            if event.keystroke.key == "space" && !event.keystroke.modifiers.modified() {
                cx.set_global(workspace::SpaceHeld(true));
            }
        });
        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                cx.set_global(workspace::SpaceHeld(false));
            }
        })
        .detach();
        let pan = cx.new(|_| workspace::WorkspacePan::new(workshop.clone().into()));
        Self {
            pan,
            _space: space,
            focus_scope,
            look,
            toolbar,
            split,
            page: Page::Control(START_CONTROL),
            content: workshop.clone().into(),
            workshop,
            compositions: None,
            custom_controls: None,
            settings: None,
        }
    }

    fn split(look: &Look, cx: &mut Context<Self>) -> Entity<SplitView> {
        let sidebar = navigation::sidebar(look, cx);
        let shell = cx.weak_entity();
        let content = cx.weak_entity();
        SplitView::new("shell-panels")
            .theme(look.sdk().split_view_theme())
            .separator_aria_label(crate::language::text(crate::language::messages::msg_titlebar_toggle_sidebar))
            .sidebar_position(SplitViewPosition::Left)
            .sidebar_min_width(px(220.))
            .sidebar_max_width(px(480.))
            .sidebar_width(SIDEBAR_WIDTH)
            .content_min_width(px(380.))
            .preview_mode(SplitViewPreviewMode::Overlay)
            .edge_trigger(SplitViewEdgeTrigger::Both)
            .separator_visibility(SplitViewSeparatorVisibility::Hover)
            .double_click_collapse(true)
            .sidebar_with(move |cx| {
                let Some(app) = shell.upgrade() else { return div() };
                let app = app.read(cx);
                div().size_full().bg(app.look.chrome().panel_background).px_2().pb_2().child(sidebar.clone())
            })
            .content_with(move |cx| {
                let view = content.upgrade().map(|app| app.read(cx).content.clone());
                div().debug_selector(|| "shell-workspace".into()).size_full().children(view)
            })
            .spawn(cx)
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.split.update(cx, |split, cx| split.dismiss_preview(cx));
        if self.page == page {
            return;
        }
        if matches!(self.page, Page::Custom(_))
            && let Some(custom) = &self.custom_controls
        {
            custom.update(cx, |custom, cx| custom.leave(cx));
        }
        self.content = match page {
            Page::Control(id) => {
                self.workshop.update(cx, |workshop, cx| workshop.select(id, cx));
                self.workshop.clone().into()
            }
            Page::Custom(index) => {
                let custom = self
                    .custom_controls
                    .get_or_insert_with(|| cx.new(|cx| crate::custom_controls::page(Arc::new(self.look.studio()), cx)));
                custom.update(cx, |custom, cx| custom.select(index, cx));
                custom.clone().into()
            }
            Page::Composition(id) => {
                let view =
                    self.compositions.get_or_insert_with(|| cx.new(|cx| ColorCompositions::new(self.look.clone(), cx)));
                view.update(cx, |view, cx| view.activate_page(id, cx));
                view.clone().into()
            }
            Page::Settings => self.settings(cx).into(),
        };
        let on_stage = matches!(page, Page::Control(_)) && self.workshop.read(cx).on_stage();
        if !on_stage {
            let view = self.content.clone();
            self.pan.update(cx, |pan, cx| pan.show(view, cx));
            self.content = self.pan.clone().into();
        }
        self.page = page;
        self.split.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.pan.update(cx, |pan, cx| pan.reset(cx));
        self.workshop.update(cx, |workshop, cx| workshop.reset_view(cx));
    }

    fn zoom_stage(&mut self, factor: f32, cx: &mut Context<Self>) {
        if matches!(self.page, Page::Control(_)) {
            self.workshop.update(cx, |workshop, cx| workshop.zoom_by(factor, cx));
        }
    }

    /// The settings screen, built on first use and then retained.
    pub(super) fn settings(&mut self, cx: &mut Context<Self>) -> Entity<crate::settings::SettingsScreen> {
        if let Some(settings) = &self.settings {
            return settings.clone();
        }
        let (look, app) = (Arc::new(self.look.studio()), cx.weak_entity());
        let settings = cx.new(|cx| crate::settings::SettingsScreen::new(look, app, cx));
        self.settings = Some(settings.clone());
        settings
    }

    pub(super) fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.look.set_mode(mode);
        self.refresh_theme(cx);
    }

    /// Redraw everything after the theme changed: the mode, a chosen color or the font.
    pub(super) fn refresh_theme(&mut self, cx: &mut Context<Self>) {
        let mode = self.look.mode();
        self.sync_theme(mode, cx);
        sync_color_control_theme(&self.look);
        cx.bump_luma_theme_revision();
        cx.notify();
        self.sync_settings(cx);
    }

    /// Tell the settings screen that a setting changed elsewhere (the title bar, a language switch).
    pub(super) fn sync_settings(&mut self, cx: &mut Context<Self>) {
        // Deferred: the change may come from the settings screen itself, which is being updated.
        let settings = self.settings.clone();
        cx.defer(move |cx| {
            if let Some(settings) = settings {
                settings.update(cx, |settings, cx| settings.sync(cx));
            }
        });
    }

    /// Apply the text-and-layout size the user picked in Settings.
    pub(super) fn set_ui_scale(&mut self, scale: crate::theme::Scale, cx: &mut Context<Self>) {
        if self.look.ui_scale() == scale {
            return;
        }
        self.look.set_ui_scale(scale);
        self.sync_theme(self.look.mode(), cx);
        cx.bump_luma_theme_revision();
        cx.notify();
        self.sync_settings(cx);
    }

    fn sync_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.workshop.update(cx, |workshop, cx| workshop.sync_theme(mode, cx));
    }
}

fn sync_color_control_theme(look: &Look) {
    let chrome = look.chrome();
    set_active_color_control_theme(ColorControlTheme::new(
        chrome.border,
        chrome.panel_background,
        matches!(look.mode(), ThemeMode::Dark),
    ));
}

impl Render for LumaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.look.chrome();
        luma_app_common::sync_shell_appearance(self.look.mode(), window, cx);
        div()
            .id("luma-shell")
            .luma_focus_scope(&self.focus_scope)
            .capture_key_up(|event, _, cx| {
                if event.keystroke.key == "space" {
                    cx.set_global(workspace::SpaceHeld(false));
                }
            })
            .on_action(cx.listener(|this, _: &workspace::ResetView, _, cx| this.reset_view(cx)))
            .on_action(cx.listener(|this, _: &workspace::ZoomIn, _, cx| this.zoom_stage(1.25, cx)))
            .on_action(cx.listener(|this, _: &workspace::ZoomOut, _, cx| this.zoom_stage(0.8, cx)))
            .size_full()
            .relative()
            .font_family(self.look.font().unwrap_or_else(|| "System UI".into()))
            .text_color(chrome.body_text)
            .bg(chrome.content_background)
            .child(self.split.clone())
    }
}

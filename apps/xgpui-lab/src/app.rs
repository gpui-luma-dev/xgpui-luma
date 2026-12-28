pub(crate) mod navigation_regression;
use xgpui_luma::interaction::surface::SurfaceExt;
use gpui::{Context, Entity, FocusHandle, Render, Window, div, prelude::*, px};
use xgpui_luma_color::style::{ColorControlTheme, set_active_color_control_theme};
use xgpui_luma::focus::LumaFocusScopeExt;
use xgpui_luma::theme::{LumaThemeSyncExt, ThemeMode};
use xgpui_luma_look_radix::Look;
use crate::theme::ColorVizLookExt;
use std::{collections::HashMap, sync::Arc};
use gpui::Pixels;
use xgpui_luma::controls::sidebar::SidebarControl;
use xgpui_luma::controls::split_view::{
    SplitView, SplitViewPosition, SplitViewPreviewMode, SplitViewEdgeTrigger, SplitViewSeparatorVisibility,
};
use crate::mini_app::{ColorOverride, Definition, Group, Mounted, Presentation, Services, Workspace};
#[cfg(all(test, feature = "test-support"))]
use crate::shader::ShaderLab;

mod introduction;
mod navigation;
mod titlebar;
const SIDEBAR_WIDTH: Pixels = px(340.);
pub(crate) use titlebar::{TestWindow, open_shell, open_shell_test_window};

/// Every mini app the shell hosts, in navigation order. Adding a mini app is one line here; its
/// pages, label and factory live in the `Definition` it declares.
const REGISTRY: &[&Definition] = &[
    &introduction::APP,
    &crate::core_lab::APP,
    &crate::canvas_lab::APP,
    &crate::color_lab::APP,
    &crate::curve_lab::APP,
    &crate::gamut::APP,
    &crate::gpu_interop::APP,
    &crate::media_lab::APP,
    &crate::parley_lab::APP,
    &crate::shader::APP,
    &crate::shell_lab::APP,
    &crate::svg_lab::APP,
    &crate::color_gamut_page::APP,
    &crate::color_renderers::APP,
    &crate::compositions::APP,
    &crate::gradient_builder::APP,
    &crate::vgpu_examples::APP,
];

fn definition(workspace: Workspace) -> &'static Definition {
    REGISTRY.iter().copied().find(|app| app.id == workspace).expect("every workspace is registered")
}

/// A page in the lab's navigation: a section's workspace and one of its page ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    workspace: Workspace,
    page: &'static str,
}

impl Route {
    /// Where a plain start opens.
    pub(crate) const DEFAULT_START: Route = Route { workspace: introduction::APP.id, page: "Introduction" };

    /// Resolve `section/page` (e.g. `xgpui-media/Image Filters`) or a page name that is unique
    /// across sections. Matching ignores case and accepts a page's id or its label.
    pub(crate) fn resolve(spec: &str) -> Result<Self, String> {
        let spec = spec.trim();
        // Section names contain no '/', but page names may ("Float / P3"), so split at the first one.
        let (section, page) = match spec.split_once('/') {
            Some((section, page)) if REGISTRY.iter().any(|app| app.label.eq_ignore_ascii_case(section.trim())) => {
                (Some(section.trim()), page.trim())
            }
            _ => (None, spec),
        };
        // Preserve bookmarks for the platform pages previously listed under Shell.
        let section = match section {
            Some(name) if name.eq_ignore_ascii_case("xgpui-shell") && crate::core_lab::was_shell_page(page) => {
                Some("xgpui")
            }
            other => other,
        };
        let matches: Vec<_> = REGISTRY
            .iter()
            .filter(|app| section.is_none_or(|section| app.label.eq_ignore_ascii_case(section)))
            .flat_map(|app| {
                app.pages
                    .iter()
                    .filter(|(id, name)| id.eq_ignore_ascii_case(page) || name.eq_ignore_ascii_case(page))
                    .map(move |(id, _)| (Route { workspace: app.id, page: id }, app.label))
            })
            .collect();
        match matches.as_slice() {
            [(route, _)] => Ok(*route),
            [] => Err(format!("no lab page matches \"{spec}\"; run with --list-pages")),
            many => Err(format!(
                "\"{spec}\" matches several pages; use one of: {}",
                many.iter()
                    .map(|(route, section)| format!("{section}/{}", route.page))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    pub(crate) fn page(self) -> &'static str {
        self.page
    }

    /// Build the mini app that owns this route's workspace. The single factory for interactive
    /// navigation and `--demo-check`.
    pub(crate) fn mount(self, services: &Services, cx: &mut gpui::App) -> Box<dyn Mounted> {
        (definition(self.workspace).mount)(services, cx)
    }

    /// Every page as `section/page`, in navigation order.
    pub(crate) fn all() -> Vec<String> {
        REGISTRY
            .iter()
            .flat_map(|app| app.pages.iter().map(move |(id, _)| format!("{}/{id}", app.label)))
            .collect()
    }
}

pub struct XgpuiLabApp {
    focus_scope: FocusHandle,
    look: Arc<Look>,
    toolbar: titlebar::Toolbar,
    sidebar: Entity<SidebarControl>,
    split: Entity<SplitView>,
    /// Settings has no mini app.
    active: Option<Route>,
    pub(crate) settings: Option<Entity<crate::settings::SettingsScreen>>,
    ui_scale: u32,
    /// Mini apps built so far, keyed by workspace. A workspace is built on its first visit and
    /// then retained, with its state, for the life of the window.
    mounted: HashMap<Workspace, Box<dyn Mounted>>,
    p3_error: Option<String>,
    color: ColorOverride,
    /// Whether the window is opted into three-finger zoom (see `Presentation::three_finger_zoom`).
    three_finger_zoom: bool,
    hide_titlebar: bool,
    presentation_pending: bool,
}

impl XgpuiLabApp {
    /// A plain start: the default page, theme and navigation.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_launch(&crate::launch::LaunchOptions::default(), window, cx)
    }

    /// Start on the page, theme and navigation state the command line asked for (see `launch.rs`).
    pub fn with_launch(launch: &crate::launch::LaunchOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::language::install_messages(cx).expect("validated lab messages");
        let p3_error = window.set_color_mode(gpui::WindowColorMode::WideGamutSdr).err().map(|error| error.to_string());
        let focus_scope = cx.focus_handle();
        // Give surface shortcuts a dispatch path even before the first click.
        if window.focused(cx).is_none() {
            focus_scope.focus(window, cx);
        }

        let look = crate::theme::default_look();
        let start = launch.start();
        let hide_nav = launch.hide_nav;
        if let Some(theme) = launch.theme {
            look.set_mode(theme);
        }
        sync_color_control_theme(&look);
        cx.on_focus_lost(window, |app, window, cx| {
            app.focus_scope.focus(window, cx);
        })
        .detach();
        let mut this = Self {
            focus_scope,
            toolbar: titlebar::Toolbar::new(&look, cx),
            sidebar: navigation::sidebar(&look, start, cx),
            split: Self::split(&look, hide_nav, cx),
            look,
            mounted: HashMap::new(),
            p3_error,
            active: None,
            settings: None,
            ui_scale: 100,
            color: ColorOverride::default(),
            three_finger_zoom: false,
            hide_titlebar: false,
            presentation_pending: false,
        };
        this.activate(start.workspace, start.page, cx);
        this
    }

    fn split(look: &Look, hide_nav: bool, cx: &mut Context<Self>) -> Entity<SplitView> {
        let shell = cx.weak_entity();
        let content = cx.weak_entity();
        xgpui_luma_look_radix::split_view_builder(&look.with_size(xgpui_luma_look_radix::RadixSize::One), "lab-panels")
            .collapsed(hide_nav)
            .separator_aria_label(crate::language::ui("Toggle sidebar"))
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
                div().size_full().bg(app.look.chrome().panel_background).px_2().pb_2().child(app.sidebar.clone())
            })
            .content_with(move |cx| {
                let Some(shell) = content.upgrade() else { return div() };
                let app = shell.read(cx);
                let workspace = div().debug_selector(|| "lab-workspace".into()).size_full();
                if let Some(page) = app.active_app() {
                    workspace.child(page.view())
                } else {
                    workspace.children(app.settings.clone())
                }
            })
            .spawn(cx)
    }

    fn active_app(&self) -> Option<&dyn Mounted> {
        self.mounted.get(&self.active?.workspace).map(Box::as_ref)
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn route(&self) -> Route {
        self.active.unwrap()
    }
    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn look_mode(&self) -> ThemeMode {
        self.look.mode()
    }
    #[cfg(all(test, feature = "test-support"))]
    fn mounted_as<T: crate::mini_app::MiniApp>(&self, workspace: Workspace) -> Option<Entity<T>> {
        self.mounted.get(&workspace)?.as_any().downcast_ref::<Entity<T>>().cloned()
    }

    /// The index always stops the previous page before replacing its view,
    /// including navigation between pages within the same workspace.
    fn leave_active_demo(&mut self, cx: &mut Context<Self>) {
        if let Some(app) = self.active_app() {
            app.leave(cx);
        }
    }

    /// The workspace's mini app, built on first use.
    fn mounted_app(&mut self, workspace: Workspace, page: &'static str, cx: &mut Context<Self>) -> &dyn Mounted {
        let route = Route { workspace, page };
        let (look, p3_error) = (&self.look, &self.p3_error);
        let app = self.mounted.entry(workspace).or_insert_with(|| {
            let app = route.mount(&Services { look: look.clone(), p3_error: p3_error.clone() }, cx);
            if workspace == introduction::APP.id
                && let Ok(intro) = app.view().downcast::<introduction::Introduction>()
            {
                cx.subscribe(&intro, |shell, _, event: &introduction::RevealExtension, cx| {
                    shell.split.update(cx, |split, cx| split.set_collapsed(false, cx));
                    shell.sidebar.update(cx, |sidebar, cx| sidebar.reveal_branch(event.0, cx));
                })
                .detach();
            }
            app
        });
        &**app
    }

    fn activate(&mut self, workspace: Workspace, page: &'static str, cx: &mut Context<Self>) {
        self.show(Some(Route { workspace, page }), cx);
    }

    pub(crate) fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.look.set_mode(mode);
        self.refresh_theme(cx);
    }

    pub(crate) fn set_ui_scale(&mut self, percent: u32, cx: &mut Context<Self>) {
        self.ui_scale = percent;
        self.refresh_theme(cx);
    }

    pub(crate) fn refresh_theme(&mut self, cx: &mut Context<Self>) {
        sync_color_control_theme(&self.look);
        let template = navigation::sidebar_template(&self.look, self.ui_scale);
        self.sidebar.update(cx, |sidebar, cx| sidebar.set_panel_template(template, cx));
        cx.bump_luma_theme_revision();
        self.split.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn show(&mut self, route: Option<Route>, cx: &mut Context<Self>) {
        self.split.update(cx, |split, cx| split.dismiss_preview(cx));
        self.leave_active_demo(cx);
        self.active = route;
        if let Some(Route { workspace, page }) = route {
            self.mounted_app(workspace, page, cx).enter(page, cx);
        } else if self.settings.is_none() {
            let app = cx.weak_entity();
            self.settings = Some(cx.new(|cx| crate::settings::SettingsScreen::new(self.look.clone(), app, cx)));
        }
        self.split.update(cx, |_, cx| cx.notify());
        cx.notify();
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

impl Render for XgpuiLabApp {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // The shell is the only code that changes the window's colour mode: it applies the visible
        // mini app's requirement and restores the user's negotiated mode when none applies.
        let presentation = match self.active_app() {
            Some(app) => app.presentation(_cx),
            None => Presentation::default(),
        };
        let requirement = presentation.color;
        if presentation.three_finger_zoom != self.three_finger_zoom {
            self.three_finger_zoom = presentation.three_finger_zoom;
            _window.set_three_finger_zoom(presentation.three_finger_zoom);
        }
        if !self.presentation_pending && !self.color.is_settled(requirement) {
            self.presentation_pending = true;
            _cx.defer_in(_window, move |this, window, cx| {
                this.color.apply(requirement, window);
                this.presentation_pending = false;
                cx.notify();
            });
        }
        let chrome = self.look.chrome();
        _window.set_rem_size(px(16. * self.ui_scale as f32 / 100.));
        if self.hide_titlebar != presentation.hide_titlebar {
            self.hide_titlebar = presentation.hide_titlebar;
            #[cfg(target_os = "macos")]
            _window.set_native_titlebar_visibility(!self.hide_titlebar);
        }
        if !presentation.controls_appearance {
            luma_app_common::sync_shell_appearance(self.look.mode(), _window, _cx);
        }
        div()
            .id("lab-shell")
            .surface_scope(_cx)
            .luma_focus_scope(&self.focus_scope)
            .size_full()
            .relative()
            .font_family(self.look.typography().font.sans.family)
            .text_color(chrome.body_text)
            .bg(chrome.content_background)
            .child(self.split.clone())
    }
}

#[cfg(all(test, feature = "test-support"))]
pub(crate) mod tests {
    use super::*;
    use gpui::TestAppContext;

    use std::{cell::RefCell, rc::Rc};
    #[test]
    fn sidebar_routes_duplicate_labels_and_retains_workspaces() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        {
            let color_pages: Vec<_> = crate::color_lab::APP.pages.iter().map(|&(id, _)| id).collect();
            assert_eq!(
                color_pages,
                [
                    "Color Spaces",
                    "Conversions",
                    "Interpolation",
                    "Gamut Mapping",
                    "CPU Gradients",
                    "White Balance",
                    "Italy Photo Comparison",
                    "Flowers Photo Comparison"
                ]
            );
        }
        let mut retained = std::collections::HashMap::new();
        for (workspace, page) in [
            (crate::compositions::APP.id, "harmonies"),
            (crate::gradient_builder::APP.id, "mesh"),
            (crate::canvas_lab::APP.id, "Spatial Canvas"),
            (crate::shell_lab::APP.id, "Shell Lab"),
            (crate::shell_lab::APP.id, "Platform Features"),
            (crate::core_lab::APP.id, "Desktop Preferences"),
            (crate::core_lab::APP.id, "Window & Display"),
            (crate::core_lab::APP.id, "Input & Gestures"),
            (crate::core_lab::APP.id, "Cursor Gallery"),
            (crate::core_lab::APP.id, "Native Views"),
            (crate::core_lab::APP.id, "Text System"),
            (crate::core_lab::APP.id, "Custom Painting"),
            (crate::core_lab::APP.id, "Renderer Diagnostics"),
            (crate::shader::APP.id, "Pastel Waves"),
            (crate::gpu_interop::APP.id, "GPU Interop Lab"),
            (crate::gpu_interop::APP.id, "Interop Boids"),
            (crate::gpu_interop::APP.id, "GPU Canvas Workbench"),
            (crate::gpu_interop::APP.id, "GPU Interop Lab"),
            (crate::color_lab::APP.id, "Gamut Mapping"),
            (crate::color_lab::APP.id, "Italy Photo Comparison"),
            (crate::color_lab::APP.id, "Color Spaces"),
            (crate::gamut::APP.id, "Gamut Mapping"),
            (crate::gamut::APP.id, "Hidden Wide-Gamut Symbol"),
            (crate::compositions::APP.id, "picker"),
            (crate::gradient_builder::APP.id, "freeform"),
            (crate::color_gamut_page::APP.id, "Chromaticity & Gamut"),
            (crate::gradient_builder::APP.id, "mesh"),
            (crate::color_gamut_page::APP.id, "Chromaticity & Gamut"),
        ] {
            cx.update(|_, cx| select_page(&view, workspace, page, cx));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let shell = view.read(cx);
                assert_eq!((shell.route().workspace, shell.route().page), (workspace, page));
                let mounted = shell.mounted[&workspace].view().entity_id();
                assert_eq!(*retained.entry(workspace).or_insert(mounted), mounted, "{workspace:?} keeps its mini app");
            });
        }
    }

    use gpui::{MouseButton, MouseDownEvent, VisualTestContext, point};
    use std::time::Duration;

    pub(crate) fn shell_test_window(app: &TestAppContext) -> (Entity<XgpuiLabApp>, VisualTestContext) {
        shell_test_window_with(app, &crate::launch::LaunchOptions::default())
    }

    fn shell_test_window_with(
        app: &TestAppContext,
        launch: &crate::launch::LaunchOptions,
    ) -> (Entity<XgpuiLabApp>, VisualTestContext) {
        let (window, view) = app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::key_handling::bind_default_control_keys(cx);
            xgpui_luma::focus::bind_default_focus_keys(cx);
            super::titlebar::open_shell_window(cx, launch).unwrap()
        });
        let visual = VisualTestContext::from_window(window.into(), app);
        visual.run_until_parked();
        (view, visual)
    }

    fn assert_aligned(cx: &mut VisualTestContext) {
        let workspace = cx.debug_bounds("lab-workspace").unwrap();
        let toggle = cx.debug_bounds("lab-toggle-sidebar").unwrap();
        assert!(toggle.right() < workspace.left());
        let row = cx.debug_bounds("shell-titlebar-bounds").expect("the shell draws the title bar");
        assert_eq!(workspace.top(), row.bottom(), "content starts below the shell title bar");
        for face in ["lab-toggle-sidebar-face", "lab-language-face", "lab-theme-face"] {
            let center = cx.debug_bounds(face).unwrap().center().y;
            assert!((center - row.center().y).abs() <= px(1.), "{face} is off center: {center} in {row:?}");
        }
    }

    /// The Lab inside the shell window that owns its frame and controls.
    #[test]
    fn main_window_is_a_shell_window_with_one_owner_for_controls() {
        let mut app = TestAppContext::single();
        app.set_platform_info(gpui::PlatformInfo {
            os: gpui::OperatingSystem::Linux,
            target: gpui::PlatformTarget::Native,
        });
        let (_view, mut cx) = shell_test_window(&app);
        cx.update(|window, _| {
            assert!(window.root::<xgpui_shell::ShellWindow>().flatten().is_some());
            assert_eq!(window.window_decorations(), gpui::Decorations::Server);
        });
        // The test backend starts with compositor decorations regardless of the request.
        assert!(cx.debug_bounds("shell-control-close").is_none());
        assert_aligned(&mut cx);

        #[cfg(target_os = "linux")]
        {
            let handle = cx.update(|window, _| window.window_handle());
            cx.simulate_window_decorations_change(handle, gpui::Decorations::Client { tiling: Default::default() });
            cx.run_until_parked();
            assert!(cx.debug_bounds("shell-control-close").is_some());
            assert_aligned(&mut cx);
        }

        // Walk the window by Tab alone; focus must not get stuck on a title bar control.
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        for stop in 0..24 {
            let before = cx.update(|window, cx| window.focused(cx)).expect("tab stop");
            cx.simulate_keystrokes("tab");
            let after = cx.update(|window, cx| window.focused(cx)).expect("next tab stop");
            assert!(before != after, "Tab is dead at stop {stop}");
        }
    }

    #[test]
    fn gradient_previews_cover_the_shell_and_restore_it_after_resize() {
        for (page, trigger, artwork) in [
            ("gradients", "linear-preview", "gradient-preview"),
            ("mesh", "mesh-preview", "mesh-preview-artwork"),
            ("freeform", "freeform-preview", "freeform-preview-artwork"),
            ("mesh-lattice", "lattice-preview", "lattice-preview-artwork"),
        ] {
            let app = TestAppContext::single();
            let (view, mut cx) = shell_test_window(&app);
            cx.update(|window, cx| {
                window.activate_window();
                select_page(&view, crate::gradient_builder::APP.id, page, cx);
            });
            cx.run_until_parked();
            let sidebar = cx.debug_bounds("lab-workspace").unwrap().left();
            let toggle = cx.debug_bounds("lab-toggle-sidebar").unwrap().center();
            let preview = cx.debug_bounds(trigger).unwrap().center();
            cx.simulate_click(preview, Default::default());
            cx.run_until_parked();
            for size in [cx.update(|window, _| window.viewport_size()), gpui::size(px(720.), px(480.))] {
                cx.simulate_resize(size);
                cx.run_until_parked();
                let overlay = cx.debug_bounds("gradient-preview-overlay").unwrap();
                let gradient = cx.debug_bounds(artwork).unwrap();
                let close = cx.debug_bounds("gradient-close-preview").unwrap();
                assert_eq!(overlay, gpui::Bounds::new(point(px(0.), px(0.)), size));
                assert_eq!(gradient.center(), overlay.center());
                assert!(gradient.top() >= px(48.) && gradient.left() >= px(48.));
                assert!(close.top() > px(0.) && close.bottom() < gradient.top());
                assert!((close.right() - gradient.right()).abs() < px(1.));
                assert!(cx.debug_bounds("lab-workspace").is_some());
                assert!(cx.debug_bounds("lab-theme").is_none());
            }
            // Clicking over the old toggle exits without changing the sidebar.
            cx.simulate_click(toggle, Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds("gradient-preview-overlay").is_none());
            assert_eq!(cx.debug_bounds("lab-workspace").unwrap().left(), sidebar);
            assert_aligned(&mut cx);
            assert!(cx.debug_bounds(trigger).is_some());
        }
    }

    #[test]
    fn sidebar_tracks_drag_and_restores_from_both_collapse_paths() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        assert_aligned(cx);
        let workspace = cx.debug_bounds("lab-workspace").unwrap();
        let start = point(workspace.left(), workspace.top() + px(100.0));
        let end = start + point(px(60.0), px(0.0));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        assert_aligned(cx);
        let resized_width = cx.update(|_, cx| view.read(cx).split.read(cx).sidebar_width());
        assert!(resized_width > SIDEBAR_WIDTH, "drag must resize the sidebar");
        let toggle = cx.debug_bounds("lab-toggle-sidebar").unwrap().center();
        let edge = point(px(5.), start.y);
        for via_button in [true, false] {
            if via_button {
                cx.simulate_click(toggle, Default::default());
            } else {
                let seam = point(resized_width, start.y);
                cx.simulate_event(MouseDownEvent {
                    position: seam,
                    button: MouseButton::Left,
                    click_count: 2,
                    ..Default::default()
                });
                cx.simulate_mouse_up(seam, MouseButton::Left, Default::default());
            }
            cx.run_until_parked();
            let closed = cx.debug_bounds("lab-workspace").unwrap();
            assert_eq!(closed.left(), px(0.));
            assert_eq!(cx.debug_bounds("lab-toggle-sidebar").unwrap().center(), toggle);
            cx.simulate_mouse_move(edge, None, Default::default());
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(310));
            cx.run_until_parked();
            assert!(cx.update(|_, cx| view.read(cx).split.read(cx).is_previewing()));
            assert_eq!(cx.debug_bounds("lab-workspace").unwrap(), closed);
            cx.simulate_click(edge, Default::default());
            cx.run_until_parked();
            assert_aligned(cx);
            assert_eq!(cx.debug_bounds("lab-workspace").unwrap().left(), resized_width);
        }
    }

    fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
        let row = cx.debug_bounds(selector).unwrap_or_else(|| panic!("missing {selector}"));
        cx.simulate_click(row.center(), Default::default());
        cx.run_until_parked();
    }

    #[test]
    fn introduction_opens_first_and_remains_accessible_from_the_sidebar() {
        let app = TestAppContext::single();
        let (view, mut cx) = shell_test_window(&app);
        cx.simulate_resize(gpui::size(px(1280.), px(1200.)));
        cx.run_until_parked();
        let home = "sidebar-row-XGPUI Lab/Introduction";
        cx.update(|_, cx| {
            assert_eq!(view.read(cx).route(), Route::resolve("Introduction").unwrap());
            assert_eq!(view.read(cx).look_mode(), ThemeMode::Dark);
        });
        let intro = cx.debug_bounds(home).unwrap();
        let first_lab = cx.debug_bounds("sidebar-row-xgpui").unwrap();
        assert!(first_lab.bottom() <= cx.debug_bounds("sidebar-row-xgpui-canvas").unwrap().top());
        let last_lab = cx.debug_bounds("sidebar-row-xgpui-svg").unwrap();
        let demos = cx.debug_bounds("sidebar-row-Color & Gamut").unwrap();
        assert!(intro.bottom() < first_lab.top() && first_lab.bottom() < last_lab.top());
        assert!(demos.top() - last_lab.bottom() >= px(36.));
        click(&mut cx, "intro-xgpui-canvas");
        click(&mut cx, "intro-xgpui-color");
        click(&mut cx, "intro-xgpui-color");
        assert!(cx.debug_bounds("sidebar-row-xgpui-canvas/Spatial Canvas").is_some());
        cx.update(|_, cx| {
            assert_eq!(view.read(cx).route(), Route::DEFAULT_START);
            assert_eq!(view.read(cx).mounted.len(), 1);
        });
        click(&mut cx, "sidebar-row-xgpui-color/Color Spaces");
        cx.update(|_, cx| assert_eq!(view.read(cx).route(), Route::resolve("xgpui-color/Color Spaces").unwrap()));
        click(&mut cx, home);
        assert!(cx.debug_bounds("lab-intro-title").is_some());
        assert!(cx.debug_bounds("sidebar-row-xgpui-color/Color Spaces").is_some());
        cx.update(|_, cx| assert_eq!(view.read(cx).route(), Route::DEFAULT_START));
    }

    #[test]
    fn introduction_names_a_sidebar_example_for_every_extension_in_both_languages() {
        use xgpui_luma_l10n::L10nExt;
        let app = TestAppContext::single();
        let (view, mut cx) = shell_test_window(&app);
        cx.simulate_resize(gpui::size(px(720.), px(480.)));
        view.update(&mut cx, |shell, cx| shell.set_ui_scale(150, cx));
        for language in [0, 1] {
            cx.update(|_, cx| crate::language::set_language_index(language, cx));
            cx.run_until_parked();
            let workspace = cx.debug_bounds("lab-workspace").unwrap();
            for selector in ["intro-xgpui-curve", "intro-xgpui-gpu-interop", "intro-xgpui-svg"] {
                let button = cx.debug_bounds(selector).unwrap();
                assert!(
                    button.left() >= workspace.left() && button.right() <= workspace.right(),
                    "{selector} in language {language}: {button:?} outside {workspace:?}"
                );
            }
            cx.update(|_, cx| {
                for app in REGISTRY.iter().filter(|app| app.group == Group::Extension) {
                    let guide = cx.tr(&format!("lab-intro-{}", app.label));
                    assert!(
                        app.pages
                            .iter()
                            .any(|(_, label)| guide.contains(crate::language::ui(*label).resolve(cx).as_str())),
                        "{} needs a localized page name in {guide}",
                        app.label
                    );
                }
            });
        }
    }

    #[test]
    fn introduction_reveals_a_hidden_sidebar_and_scrolls_to_an_offscreen_folder() {
        let app = TestAppContext::single();
        let (view, mut cx) = shell_test_window(&app);
        cx.simulate_resize(gpui::size(px(1560.), px(1300.)));
        cx.run_until_parked();
        click(&mut cx, "intro-xgpui-curve");
        click(&mut cx, "intro-xgpui-shader");
        click(&mut cx, "lab-toggle-sidebar");
        assert_eq!(cx.debug_bounds("lab-workspace").unwrap().left(), px(0.));
        click(&mut cx, "intro-xgpui-svg");
        assert!(cx.debug_bounds("lab-workspace").unwrap().left() > px(0.));
        let folder = cx.debug_bounds("sidebar-row-xgpui-svg").unwrap();
        let page = cx.debug_bounds("sidebar-row-xgpui-svg/Rendering").unwrap();
        let footer = cx.debug_bounds("sidebar-row-lab-settings").unwrap();
        assert!(folder.top() > px(0.) && page.bottom() < footer.top(), "{folder:?} {page:?} {footer:?}");
        cx.update(|_, cx| assert_eq!(view.read(cx).route(), Route::DEFAULT_START));
    }

    #[test]
    fn sidebar_branches_keep_pages_lazy_and_support_keyboard_selection() {
        let app = TestAppContext::single();
        let (view, mut cx) = shell_test_window(&app);
        assert!(cx.debug_bounds("sidebar-row-Compositions/picker").is_none());
        click(&mut cx, "sidebar-row-Compositions");
        cx.update(|_, cx| assert_eq!(view.read(cx).mounted.len(), 1));
        click(&mut cx, "sidebar-row-Compositions/picker");
        cx.update(|_, cx| assert_eq!(view.read(cx).route().page, "picker"));
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(view.read(cx).route().page, "hsv-plane"));
        click(&mut cx, "sidebar-row-lab-settings");
        cx.update(|_, cx| assert!(view.read(cx).active.is_none()));
        click(&mut cx, "sidebar-row-Compositions/picker");
        cx.update(|_, cx| assert_eq!(view.read(cx).route().page, "picker"));
    }

    #[test]
    fn sidebar_preview_dismisses_on_exit_or_selection_and_can_be_pinned() {
        let app = TestAppContext::single();
        let (_view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        let toggle = cx.debug_bounds("lab-toggle-sidebar").unwrap().center();
        let outside = cx.debug_bounds("lab-workspace").unwrap().center();
        click(cx, "lab-toggle-sidebar");
        for action in ["exit", "select", "pin"] {
            let closed = cx.debug_bounds("lab-workspace").unwrap();
            assert_eq!(closed.left(), px(0.));
            cx.simulate_mouse_move(outside, None, Default::default());
            cx.simulate_mouse_move(toggle, None, Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds("sidebar-row-lab-settings").is_none());
            cx.executor().advance_clock(Duration::from_millis(150));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("lab-workspace").unwrap(), closed);
            assert!(cx.debug_bounds("sidebar-row-lab-settings").is_some());
            match action {
                "select" => {
                    click(cx, "sidebar-row-lab-settings");
                    assert!(cx.debug_bounds("sidebar-row-lab-settings").is_none());
                }
                "pin" => click(cx, "lab-toggle-sidebar"),
                _ => {}
            }
            cx.simulate_mouse_move(outside, None, Default::default());
            cx.run_until_parked();
            if action == "exit" {
                assert!(cx.debug_bounds("sidebar-row-lab-settings").is_some());
            }
            cx.executor().advance_clock(Duration::from_millis(300));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("sidebar-row-lab-settings").is_some(), action == "pin");
        }
        assert_eq!(cx.debug_bounds("lab-workspace").unwrap().left(), SIDEBAR_WIDTH);
        assert!(cx.debug_bounds("visual-style").is_some());
    }

    #[test]
    fn platform_features_opens_a_comparison_window_and_restores_lab_chrome_on_leave() {
        use xgpui_shell::ShellWindowAppearance;
        let app = TestAppContext::single();
        let (view, mut cx) = shell_test_window(&app);
        let original = cx.update(|window, cx| window.shell_appearance_override(cx).unwrap());
        go(&view, "xgpui-shell/Platform Features", &mut cx);
        cx.update(|window, cx| assert_eq!(window.shell_appearance_override(cx), None));
        let button = cx.debug_bounds("platform-new-window").unwrap();
        cx.simulate_click(button.center(), Default::default());
        cx.run_until_parked();
        let other = cx.update(|window, cx| {
            assert_eq!(cx.windows().len(), 2);
            cx.windows().into_iter().find(|w| w.window_id() != window.window_handle().window_id()).unwrap()
        });
        let mut comparison = VisualTestContext::from_window(other, &app);
        comparison.run_until_parked();
        assert!(comparison.debug_bounds("platform-features-title").is_some());
        go(&view, "xgpui-shell/Shell Lab", &mut cx);
        cx.update(|window, cx| assert_eq!(window.shell_appearance_override(cx), Some(original)));
        comparison.update(|window, cx| assert_eq!(window.shell_appearance_override(cx), None));
    }

    #[test]
    fn theme_toggle_switches_radix_and_keeps_selected_page() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let toggle = cx.debug_bounds("lab-theme").unwrap().center();
            cx.simulate_click(toggle, Default::default());
            cx.run_until_parked();
            cx.update(|window, cx| {
                use xgpui_shell::ShellWindowAppearance;
                let expected = match mode {
                    ThemeMode::Light => gpui::WindowAppearance::Light,
                    ThemeMode::Dark => gpui::WindowAppearance::Dark,
                };
                assert_eq!(window.shell_appearance_override(cx), Some(expected));
                let shell = view.read(cx);
                assert_eq!(shell.look.mode(), mode);
                assert_eq!(shell.route(), Route::DEFAULT_START);
            });
        }
    }

    #[test]
    fn mac_titlebar_edges_follow_radix_on_startup_theme_and_activation_changes() {
        let mut app = TestAppContext::single();
        app.set_platform_info(gpui::PlatformInfo {
            os: gpui::OperatingSystem::Mac,
            target: gpui::PlatformTarget::Native,
        });
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        let root = cx.update(|window, _| window.root::<xgpui_shell::ShellWindow>().flatten().unwrap());

        for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
            if cx.update(|_, cx| view.read(cx).look.mode()) != mode {
                let toggle = cx.debug_bounds("lab-theme").unwrap().center();
                cx.simulate_click(toggle, Default::default());
                cx.run_until_parked();
            }
            for active in [true, false, true] {
                if active {
                    cx.update(|window, _| window.activate_window());
                } else {
                    cx.deactivate_window();
                }
                cx.update(|window, cx| {
                    let focus = view.read(cx).focus_scope.clone();
                    focus.focus(window, cx);
                });
                cx.run_until_parked();
                cx.update(|window, cx| {
                    assert_eq!(window.root::<xgpui_shell::ShellWindow>().flatten().unwrap(), root);
                    assert!(view.read(cx).focus_scope.is_focused(window), "color updates retain content focus");
                    let chrome = view.read(cx).look.chrome();
                    let quads = window.painted_quads();
                    let scale = window.scale_factor();
                    // One header color spans both native-control insets.
                    let header: gpui::Hsla = gpui::rgb(titlebar::srgb(chrome.app_background)).into();
                    for x in [px(2.), window.viewport_size().width - px(2.)] {
                        let expected = header;
                        let sample = point(x, px(12.));
                        let point = sample.scale(scale);
                        let top = quads
                            .iter()
                            .filter(|quad| {
                                quad.bounds.contains(&point)
                                    && quad.content_mask.bounds.contains(&point)
                                    && quad.background.as_solid().is_some_and(|color| color.a > 0.)
                            })
                            .max_by_key(|quad| quad.order)
                            .expect("titlebar background painted");
                        assert_eq!(top.background.as_solid(), Some(expected), "sample {sample:?} in {mode:?}");
                    }
                });
            }
        }
    }

    #[test]
    fn hide_nav_launch_starts_closed_and_the_toggle_reopens_it() {
        let app = TestAppContext::single();
        let args = ["xgpui-lab", "--open", "Typography", "--hide-nav"].map(str::to_owned);
        let (view, mut visual) = shell_test_window_with(&app, &crate::launch::LaunchOptions::parse(&args).unwrap());
        let cx = &mut visual;
        let split = cx.update(|_, cx| view.read(cx).split.clone());
        cx.update(|_, cx| assert!(split.read(cx).collapsed(), "--hide-nav starts closed"));
        let toggle = cx.debug_bounds("lab-toggle-sidebar").unwrap().center();
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(!split.read(cx).collapsed());
            assert!((split.read(cx).effective_sidebar_width().as_f32() - f32::from(SIDEBAR_WIDTH)).abs() < 1.);
        });
    }

    #[test]
    fn sidebar_toggle_retains_width_and_selected_content() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        let split = cx.update(|_, cx| view.read(cx).split.clone());
        let width = cx.update(|_, cx| split.read(cx).effective_sidebar_width().as_f32());
        for collapsed in [true, false] {
            let toggle = cx.debug_bounds("lab-toggle-sidebar").unwrap().center();
            cx.simulate_click(toggle, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                assert_eq!(split.read(cx).collapsed(), collapsed);
                if !collapsed {
                    assert!((split.read(cx).effective_sidebar_width().as_f32() - width).abs() < 1.);
                }
                let shell = view.read(cx);
                assert_eq!(shell.route(), Route::DEFAULT_START);
                assert_eq!(
                    shell.mounted.keys().collect::<Vec<_>>(),
                    [&introduction::APP.id],
                    "launch mounts only the introduction"
                );
            });
        }
    }
    fn go(view: &Entity<XgpuiLabApp>, spec: &str, cx: &mut gpui::VisualTestContext) {
        let route = Route::resolve(spec).unwrap();
        view.update(cx, |shell, cx| shell.activate(route.workspace, route.page, cx));
        cx.run_until_parked();
    }

    #[test]
    fn player_hides_only_during_playback_and_expansion_is_scoped_to_one_page() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        cx.simulate_resize(gpui::size(px(1440.), px(1050.)));
        go(&view, "xgpui-shader/Gradients", cx);
        let toggle = cx.debug_bounds("shader-animate").unwrap().center();
        let idle = |cx: &mut VisualTestContext| {
            crate::lab_controls::playback::advance_frame(cx, std::time::Duration::from_secs(3))
        };
        idle(cx);
        assert!(cx.debug_bounds("animation-player").is_some());
        cx.simulate_click(toggle, Default::default());
        idle(cx);
        assert!(cx.debug_bounds("animation-player").is_none());
        cx.simulate_mouse_move(toggle, None, Default::default());
        cx.run_until_parked();
        let pause = cx.debug_bounds("shader-animate").unwrap().center();
        cx.simulate_click(pause, Default::default());
        idle(cx);
        let expand = cx.debug_bounds("shader-animate-expand").unwrap().center();
        cx.simulate_click(expand, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("shader-animate-expand").is_some());
        assert!(cx.debug_bounds("shader-gradients-title").is_none());
        go(&view, "xgpui-shader/Gradient Paints", cx);
        assert!(cx.debug_bounds("shader-animate").is_some());
        assert!(cx.debug_bounds("shader-gradient-paints-title").is_some());
    }

    #[test]
    fn animation_pages_expose_playback_at_the_preview() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        cx.simulate_resize(gpui::size(px(1290.), px(900.)));
        let mut missing = Vec::new();
        for (page, button) in [
            ("xgpui-canvas/Spatial Canvas", "canvas-run-sweep"),
            ("Color Renderers/Field", "field-sweep"),
            ("Color Renderers/Radial", "field-sweep"),
            ("Gradients/gradients", "linear-animate"),
            ("Gradients/mesh", "mesh-animate"),
            ("Gradients/freeform", "freeform-animate"),
            ("Gradients/mesh-lattice", "lattice-animate"),
            ("xgpui-curve/Zeta Mapping", "zeta-play"),
            ("xgpui-curve/Functions & Easing", "functions-animate"),
            ("xgpui-shader/Gradients", "shader-animate"),
            ("xgpui-shader/Gradient Paints", "shader-animate"),
            ("xgpui-shader/WGSL Paints", "wgsl-toggle"),
            ("xgpui-shader/Instancing", "shader-animate"),
            ("xgpui-shader/Shader Depot: Grid", "grid-pulse"),
            ("xgpui-shader/Shadertoy: Seascape", "seascape-animate"),
            ("xgpui-shader/Borders", "borders-animate"),
            ("xgpui-shader/Typography", "typography-play"),
            ("xgpui-shader/Pastel Waves", "waves-play"),
            ("xgpui-media/Textures & Mipmaps", "media-sweep"),
            ("xgpui-media/Image Filters", "media-sweep"),
            ("xgpui-media/Linear Adjustments", "media-adjust"),
            ("xgpui-media/Float / P3", "media-adjust"),
            ("xgpui-media/Video Frames", "media-play"),
            ("xgpui-svg/Path Effects", "svg-action-Animate"),
            ("xgpui-parley/Scrolling", "scroll-player"),
            ("vgpu Examples/Instanced Rendering", "vgpu-play"),
            ("vgpu Examples/Batch Rendering", "vgpu-play"),
            ("xgpui-gpu-interop/GPU Interop Lab", "waves-engine-play"),
            ("xgpui-gpu-interop/Interop Boids", "interop-start"),
            ("xgpui-gpu-interop/GPU Canvas Workbench", "interop-start"),
        ] {
            go(&view, page, cx);
            if cx.debug_bounds(button).is_none_or(|b| {
                b.size.width <= px(0.)
                    || b.bottom() > px(900.)
                    || b.top() < px(0.)
                    || b.left() < px(0.)
                    || b.right() > px(1290.)
            }) {
                missing.push((page, cx.debug_bounds(button)));
            }
        }
        assert!(missing.is_empty(), "missing or clipped playback buttons on {missing:?}");
    }

    #[test]
    fn every_registered_page_can_be_opened_through_the_shell() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        for language in [1, 0] {
            cx.update(|_, cx| crate::language::set_language_index(language, cx));
            for spec in Route::all() {
                go(&view, &spec, cx);
                cx.update(|_, cx| {
                    let route = view.read(cx).route();
                    let app = definition(route.workspace);
                    assert_eq!(format!("{}/{}", app.label, route.page), spec);
                    let (_, page) = app.pages.iter().find(|(id, _)| *id == route.page).unwrap();
                    for name in [app.label, *page] {
                        let resolved = crate::language::ui(name).resolve(cx);
                        assert_eq!(resolved.as_str() == name, language == 0, "{name}: {resolved}");
                    }
                });
            }
        }
        cx.update(|_, cx| assert_eq!(view.read(cx).mounted.len(), REGISTRY.len(), "every mini app mounted"));
    }
    #[test]
    fn every_warm_hook_runs_without_a_window() {
        let warmed = REGISTRY.iter().filter_map(|app| app.warm).inspect(|warm| warm()).count();
        assert_eq!(warmed, 1, "only the Chromaticity page warms anything today");
        super::warm_start(Route::DEFAULT_START);
    }

    #[test]
    fn retired_benchmark_pages_are_absent_from_lab_navigation() {
        for page in [
            "xgpui-parley/Benchmarks",
            "xgpui-shader/Benchmarks",
            "xgpui-media/Benchmarks",
            "xgpui-gamut/Benchmarks",
            "Standalone Benchmarks/Dense Metal Producers",
            "Standalone Benchmarks/Quad Composition",
            "Standalone Benchmarks/Color Field",
            "Standalone Benchmarks/Quad Benchmark",
            "Standalone Benchmarks/Color Field Benchmark",
        ] {
            assert!(Route::resolve(page).is_err(), "{page} still resolves");
        }
        assert!(!REGISTRY.iter().any(|app| app.label == "Standalone Benchmarks"));
        assert!(Route::resolve("xgpui-svg/Benchmarks").is_ok());
    }

    #[test]
    fn published_lab_routes_match_the_registry() {
        let overview = include_str!("../../../pages/xgpui-lab.html").replace("&amp;", "&");
        for app in REGISTRY {
            assert!(overview.contains(app.label), "missing {} in the Lab overview", app.label);
        }
        for guide in [overview.as_str(), include_str!("../docs/launching.md")] {
            for route in Route::all().iter().filter(|route| route.ends_with("/Benchmarks")) {
                assert!(guide.contains(route), "missing {route} in the benchmark inventory");
            }
            for example in guide.split("--open \"").skip(1) {
                let (page, _) = example.split_once('"').expect("quoted --open example");
                Route::resolve(page).unwrap_or_else(|error| panic!("documented --open example: {error}"));
            }
        }
    }

    #[test]
    fn the_registry_is_well_formed_and_resolves_every_page_to_its_owner() {
        use std::collections::HashSet;
        for page in ["Desktop Preferences", "Cursor Gallery", "Native Views"] {
            assert_eq!(
                Route::resolve(&format!("xgpui-shell/{page}")).unwrap(),
                Route::resolve(&format!("xgpui/{page}")).unwrap()
            );
        }
        let ids: HashSet<_> = REGISTRY.iter().map(|app| app.id).collect();
        let labels: HashSet<_> = REGISTRY.iter().map(|app| app.label.to_ascii_lowercase()).collect();
        assert_eq!((ids.len(), labels.len()), (REGISTRY.len(), REGISTRY.len()), "ids and labels are unique");
        for app in REGISTRY {
            assert!(!app.pages.is_empty(), "{} serves no page", app.label);
            let pages: HashSet<_> = app.pages.iter().map(|(id, _)| id).collect();
            assert_eq!(pages.len(), app.pages.len(), "{} repeats a page id", app.label);
            for (id, _) in app.pages {
                // `section/page` is unambiguous and round-trips to the owning mini app.
                let route = Route::resolve(&format!("{}/{id}", app.label)).unwrap();
                assert_eq!((route.workspace, route.page), (app.id, *id));
            }
        }
        assert_eq!(Route::all().len(), REGISTRY.iter().map(|app| app.pages.len()).sum::<usize>());
    }
    #[test]
    fn opening_a_page_at_launch_mounts_only_its_workspace() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let args = ["xgpui-lab", "--open", "Typography"].map(String::from);
        let launch = crate::launch::LaunchOptions::parse(&args).unwrap();
        let (view, cx) = app.add_window_view(|window, cx| XgpuiLabApp::with_launch(&launch, window, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.mounted.keys().copied().collect::<Vec<_>>(), [crate::shader::APP.id]);
            let shader = shell.mounted_as::<ShaderLab>(crate::shader::APP.id).unwrap();
            let built = super::super::shader::PAGES.iter().filter(|(id, _)| shader.read(cx).is_built(id));
            assert_eq!(built.map(|(id, _)| *id).collect::<Vec<_>>(), ["Typography"]);
        });
    }
    #[test]
    fn mini_apps_mount_on_first_visit_and_are_retained() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        cx.update(|_, cx| {
            let mounted = view.read(cx).mounted.keys().copied().collect::<Vec<_>>();
            assert_eq!(mounted, [introduction::APP.id], "the default route mounts only the introduction");
        });

        go(&view, "xgpui-shader/Typography", cx);
        let shader = cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.mounted.len(), 2, "only the introduction and the visited workspace are built");
            let shader = shell.mounted_as::<ShaderLab>(crate::shader::APP.id).unwrap();
            assert!(shader.read(cx).is_built("Typography"));
            assert!(!shader.read(cx).is_built("Pastel Waves"), "pages wait for their own visit");
            shader.entity_id()
        });

        go(&view, "xgpui-color/Conversions", cx);
        go(&view, "xgpui-shader/Pastel Waves", cx);
        cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.mounted.len(), 3);
            let revisited = shell.mounted_as::<ShaderLab>(crate::shader::APP.id).unwrap();
            assert_eq!(revisited.entity_id(), shader, "revisiting reuses the mini app");
            assert!(revisited.read(cx).is_built("Pastel Waves"));
        });
    }

    #[test]
    fn every_shader_page_is_reachable_from_every_other() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        let pages: Vec<_> = crate::shader::PAGES.iter().map(|(id, _)| *id).collect();
        for from in &pages {
            for to in &pages {
                go(&view, &format!("xgpui-shader/{from}"), cx);
                go(&view, &format!("xgpui-shader/{to}"), cx);
                cx.update(|_, cx| {
                    let shell = view.read(cx);
                    assert_eq!(shell.route(), Route::resolve(&format!("xgpui-shader/{to}")).unwrap(), "{from} -> {to}");
                });
            }
        }
    }

    /// A mini app that records the lifecycle calls the shell makes.
    struct Recorder(Rc<RefCell<Vec<String>>>);

    impl Render for Recorder {
        fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl crate::mini_app::MiniApp for Recorder {
        fn enter(&mut self, page: &'static str, _: &mut Context<Self>) {
            self.0.borrow_mut().push(format!("enter {page}"));
        }
        fn leave(&mut self, _: &mut Context<Self>) {
            self.0.borrow_mut().push("leave".into());
        }
    }

    #[test]
    fn each_navigation_leaves_the_old_page_once_and_enters_the_new_page_once() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        let events = Rc::new(RefCell::new(Vec::new()));
        view.update(cx, |shell, cx| {
            let recorder = cx.new(|_| Recorder(events.clone()));
            shell.mounted.insert(crate::svg_lab::APP.id, Box::new(recorder));
        });
        for page in [
            "xgpui-svg/Rendering",
            "xgpui-svg/Scaling",       // within the same mini app
            "xgpui-color/Conversions", // away
            "xgpui-svg/Rendering",     // and back
        ] {
            go(&view, page, cx);
        }
        assert_eq!(
            *events.borrow(),
            ["enter Rendering", "leave", "enter Scaling", "leave", "enter Rendering"],
            "no double leave, no missing leave"
        );
    }

    #[test]
    fn holding_space_is_visible_to_surface_handlers_before_the_first_click() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        view.update(cx, |shell, cx| shell.activate(crate::curve_lab::APP.id, "Node Editor", cx));
        cx.run_until_parked();
        let keystroke = gpui::Keystroke::parse("space").unwrap();
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        assert!(cx.update(|window, cx| xgpui_luma::interaction::surface::space_held(window, cx)));
        cx.simulate_event(gpui::KeyUpEvent { keystroke });
        assert!(!cx.update(|window, cx| xgpui_luma::interaction::surface::space_held(window, cx)));
    }

    #[test]
    fn switching_between_zeta_and_other_pages_preserves_native_pinch() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        let zoom = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| view.read(cx).three_finger_zoom);
        assert!(!zoom(cx), "a plain start does not opt in");
        let (curve, other) = (crate::curve_lab::APP.id, crate::shader::APP.id);
        // Rapid switching ends in the state of the page that is shown.
        for (workspace, page) in [
            (curve, "Zeta Mapping"),
            (other, "Typography"),
            (curve, "Zeta Mapping"),
            (crate::core_lab::APP.id, "Input & Gestures"),
        ] {
            view.update(cx, |shell, cx| shell.activate(workspace, page, cx));
            cx.run_until_parked();
            assert!(!zoom(cx), "{workspace:?} {page}");
        }
    }
    #[test]
    fn opening_a_page_mounts_only_its_mini_app() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let args = ["xgpui-lab", "--open", "Typography"].map(str::to_owned);
        let launch = crate::launch::LaunchOptions::parse(&args).unwrap();
        let (view, cx) = app.add_window_view(|window, cx| XgpuiLabApp::with_launch(&launch, window, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.mounted.keys().copied().collect::<Vec<_>>(), [crate::shader::APP.id]);
        });
    }

    #[test]
    fn index_stops_waves_before_switching_pages_and_never_resumes_on_return() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        let select = |workspace, page, cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| select_page(&view, workspace, page, cx));
        };
        let mut retained = None;
        for (workspace, page) in [
            (crate::shader::APP.id, "Typography"),
            (crate::color_lab::APP.id, "Conversions"),
            (crate::gradient_builder::APP.id, "mesh"),
        ] {
            select(crate::shader::APP.id, "Pastel Waves", cx);
            cx.run_until_parked();
            let waves = cx.update(|_, cx| {
                view.read(cx)
                    .mounted_as::<ShaderLab>(crate::shader::APP.id)
                    .unwrap()
                    .read(cx)
                    .page_as::<crate::pastel_waves::PastelWaves>("Pastel Waves")
                    .unwrap()
            });
            cx.update(|_, cx| {
                assert!(!waves.read(cx).is_playing());
                if let Some(id) = retained {
                    assert_eq!(waves.entity_id(), id);
                } else {
                    retained = Some(waves.entity_id());
                }
            });
            let play = cx.update(|_, cx| waves.read(cx).play_button());
            play.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
            cx.update(|_, cx| assert!(waves.read(cx).is_playing()));
            select(workspace, page, cx);
            cx.update(|_, cx| {
                assert!(!waves.read(cx).is_playing(), "index must halt the outgoing animation before the next draw")
            });
            cx.run_until_parked();
        }
    }
}

#[cfg(all(test, feature = "test-support"))]
fn select_page(view: &Entity<XgpuiLabApp>, workspace: Workspace, page: &'static str, cx: &mut gpui::App) {
    let sidebar = view.read(cx).sidebar.clone();
    sidebar.update(cx, |_, cx| {
        cx.emit(xgpui_luma::controls::sidebar::SidebarEvent::Activate {
            item_id: Route { workspace, page }.sidebar_id().into(),
        })
    });
}

/// Start the start page's warm-up work (see [`Definition::warm`]) on a spare thread, so it overlaps
/// with platform startup instead of delaying the first frame.
pub(crate) fn warm_start(start: Route) {
    if let Some(warm) = definition(start.workspace).warm {
        std::thread::spawn(warm);
    }
}

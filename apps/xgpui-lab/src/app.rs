pub(crate) mod navigation_regression;
use gpui::{Context, Entity, FocusHandle, Render, Window, div, prelude::*, px};
use xgpui_luma_color::style::{ColorControlTheme, set_active_color_control_theme};
use xgpui_luma::focus::LumaFocusScopeExt;
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_look_radix::Look;
use crate::theme::ColorVizLookExt;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use xgpui_luma::controls::{
    resizable_panels::{
        ResizablePanels, ResizablePanelSpec, ResizablePanelsEvent, ResizeHandleVisibility, ResizeCollapseBehavior,
        ResizeCollapseMode, ResizeCollapseDirection, PanelHideMode,
    },
    accordion::{Accordion, AccordionContent, AccordionItem, AccordionTrigger},
};
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::controls::resizable_panels::ResizablePanelsEventExt;

use crate::gradient_builder::GradientBuilder;
use crate::compositions::ColorCompositions;
use crate::extension_pane::ExtensionPane;
use crate::mini_app::{ColorOverride, ColorRequirement, Mounted};
use crate::shader::ShaderLab;

pub(crate) mod nav_accordion;
mod shell_style;
mod titlebar;
use shell_style::*;
pub(crate) use titlebar::{open_shell, open_shell_test_window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Explorer,
    Workshop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Workspace {
    Gradients,
    Compositions,
    ColorGamut,
    Color,
    Gamut,
    GpuInterop,
    Media,
    Parley,
    Shader,
    Svg,
    Canvas,
    Standalone,
    Shell,
}

type Section = (Workspace, &'static str, &'static [(&'static str, &'static str)]);

const SECTIONS: &[Section] = &[
    (Workspace::ColorGamut, "Color & Gamut", &[("Chromaticity & Gamut", "Chromaticity & Gamut")]),
    (
        Workspace::Compositions,
        "Compositions",
        &[
            ("picker", "Color Picker"),
            ("hsv-plane", "HSV Plane"),
            ("hsv-wheel", "HSV Wheel"),
            ("sv-triangle", "SV Triangle"),
            ("split-ring", "Split Ring"),
            ("harmonies", "Color Harmonies"),
            ("color-stops", "Color Stop List"),
        ],
    ),
    (
        Workspace::Gradients,
        "Gradients",
        &[("gradients", "Linear"), ("mesh", "Mesh"), ("freeform", "Freeform")],
    ),
    (
        Workspace::Standalone,
        "Standalone Benchmarks",
        &[
            ("Quad Benchmark", "Quad Composition"),
            ("Color Field Benchmark", "Color Field"),
            ("Dense Metal Producers", "Dense Metal Producers"),
        ],
    ),
    (
        Workspace::Canvas,
        "xgpui-canvas",
        &[("Spatial Canvas", "Spatial Canvas"), ("Mandelbrot", "Mandelbrot")],
    ),
    (
        Workspace::Color,
        "xgpui-color",
        &[
            ("Color Spaces", "Color Spaces"),
            ("Conversions", "Conversions"),
            ("Interpolation", "Interpolation"),
            ("Gamut Mapping", "Gamut Mapping"),
            ("CPU Gradients", "CPU Gradients"),
            ("Italy Photo Comparison", "Italy Photo Comparison"),
        ],
    ),
    (
        Workspace::Gamut,
        "xgpui-gamut",
        &[
            ("Wide Color Fills", "Wide Color Fills"),
            ("Wide Gradients", "Wide Gradients"),
            ("Hidden Wide-Gamut Symbol", "Hidden Wide-Gamut Symbol"),
            ("Gamut Mapping", "Gamut Mapping"),
            ("Overlays", "Overlays"),
            ("Benchmarks", "Benchmarks"),
        ],
    ),
    (Workspace::GpuInterop, "xgpui-gpu-interop", crate::gpu_interop::PAGES),
    (
        Workspace::Media,
        "xgpui-media",
        &[
            ("Images", "Images"),
            ("Textures & Mipmaps", "Textures & Mipmaps"),
            ("Image Filters", "Image Filters"),
            ("Linear Adjustments", "Linear Adjustments"),
            ("Float / P3", "Float / P3"),
            ("Tiled Canvas", "Tiled Canvas"),
            ("Photo Viewer", "Photo Viewer"),
            ("Video Frames", "Video Frames"),
            ("Resource Limits", "Resource Limits"),
            ("Benchmarks", "Benchmarks"),
        ],
    ),
    (
        Workspace::Parley,
        "xgpui-parley",
        &[
            ("Text Shaping", "Text Shaping"),
            ("Line Layout", "Line Layout"),
            ("Paragraphs", "Paragraphs"),
            ("Paragraph API", "Paragraph API"),
            ("Text Field", "Text Field"),
            ("Fonts & Fallback", "Fonts & Fallback"),
            ("Rasterization", "Rasterization"),
            ("Scrolling", "Scrolling"),
            ("Benchmarks", "Benchmarks"),
        ],
    ),
    (Workspace::Shader, "xgpui-shader", crate::shader::PAGES),
    (Workspace::Shell, "xgpui-shell", crate::shell_lab::PAGES),
    (
        Workspace::Svg,
        "xgpui-svg",
        &[
            ("Rendering", "Rendering"),
            ("Scaling", "Scaling"),
            ("Path Effects", "Path Effects"),
            ("Scheduling & Cache", "Scheduling & Cache"),
            ("Benchmarks", "Benchmarks"),
        ],
    ),
];

/// A page in the lab's navigation: a section's workspace and one of its page ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    workspace: Workspace,
    page: &'static str,
}

impl Route {
    /// Resolve `section/page` (e.g. `xgpui-media/Image Filters`) or a page name that is unique
    /// across sections. Matching ignores case and accepts a page's id or its label.
    pub(crate) fn resolve(spec: &str) -> Result<Self, String> {
        let spec = spec.trim();
        // Section names contain no '/', but page names may ("Float / P3"), so split at the first one.
        let (section, page) = match spec.split_once('/') {
            Some((section, page))
                if SECTIONS.iter().any(|(_, label, _)| label.eq_ignore_ascii_case(section.trim())) =>
            {
                (Some(section.trim()), page.trim())
            }
            _ => (None, spec),
        };
        let matches: Vec<_> = SECTIONS
            .iter()
            .filter(|(_, label, _)| section.is_none_or(|section| label.eq_ignore_ascii_case(section)))
            .flat_map(|(workspace, label, pages)| {
                pages
                    .iter()
                    .filter(|(id, name)| id.eq_ignore_ascii_case(page) || name.eq_ignore_ascii_case(page))
                    .map(move |(id, _)| (Route { workspace: *workspace, page: id }, *label))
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

    /// Build the mini app that owns this route's workspace, or `None` for the pages the shell
    /// still hosts itself. The single factory for interactive navigation and `--demo-check`.
    pub(crate) fn mount(
        self,
        look: &Arc<Look>,
        p3_error: Option<String>,
        cx: &mut gpui::App,
    ) -> Option<Box<dyn Mounted>> {
        // Workspaces not yet converted to their own mini app share the `ExtensionPane` adapter.
        let pane_id = match self.workspace {
            Workspace::Gradients | Workspace::Compositions | Workspace::ColorGamut => return None,
            Workspace::Shader => return Some(Box::new(cx.new(|_| ShaderLab::new(look.clone())))),
            Workspace::Color => "xgpui-color-tabs",
            Workspace::Gamut => "xgpui-gamut-tabs",
            Workspace::GpuInterop => "xgpui-gpu-interop-tabs",
            Workspace::Media => "xgpui-media-tabs",
            Workspace::Parley => "xgpui-parley-tabs",
            Workspace::Svg => "xgpui-svg-tabs",
            Workspace::Canvas => "xgpui-canvas-tabs",
            Workspace::Standalone => "standalone-benchmark-tabs",
            Workspace::Shell => "xgpui-shell-tabs",
        };
        Some(Box::new(cx.new(|cx| ExtensionPane::new(pane_id, look.clone(), p3_error, cx))))
    }

    /// Every page as `section/page`, in navigation order.
    pub(crate) fn all() -> Vec<String> {
        SECTIONS
            .iter()
            .flat_map(|(_, section, pages)| pages.iter().map(move |(id, _)| format!("{section}/{id}")))
            .collect()
    }
}

struct NavigationEntry {
    workspace: Workspace,
    page: &'static str,
    button: Entity<xgpui_luma::controls::button::Button>,
    selected: Arc<AtomicBool>,
}

/// The Workshop's sidebar rows, shared with the explorer panel so it can show them once built.
#[derive(Default)]
struct WorkshopSidebars {
    controls: Vec<Entity<xgpui_luma::controls::button::Button>>,
    other: Vec<Entity<xgpui_luma::controls::button::Button>>,
    color: Vec<Entity<xgpui_luma::controls::button::Button>>,
}

pub struct XgpuiLabApp {
    destination: Rc<Cell<Destination>>,
    /// The Control Workshop, built the first time it is opened: its three control lists take about
    /// 60 ms to construct, which launch should not pay for a screen that is not shown.
    workshop: Option<Entity<crate::workshop::Workshop>>,
    workshop_sidebars: Rc<RefCell<WorkshopSidebars>>,
    sidebar_hidden: bool,
    rail_navigation: Entity<xgpui_luma::controls::sidebar::SidebarControl>,
    focus_scope: FocusHandle,
    look: Arc<Look>,
    nav_look: Arc<Look>,
    gradient_builder: Entity<GradientBuilder>,
    compositions: Option<Entity<ColorCompositions>>,
    color_gamut: Option<Entity<crate::color_gamut_page::Page>>,
    navigation: Vec<NavigationEntry>,
    panels: Entity<ResizablePanels>,
    rail: Entity<xgpui_luma::controls::frame::FrameControl>,
    sidebar_width: gpui::Pixels,
    body_origin: gpui::Pixels,
    _activation_subscription: gpui::Subscription,
    content: Rc<RefCell<gpui::AnyView>>,
    active_page: &'static str,
    /// Mini apps built so far, keyed by workspace. A workspace is built on its first visit and
    /// then retained, with its state, for the life of the window.
    mounted: HashMap<Workspace, Box<dyn Mounted>>,
    p3_error: Option<String>,
    active: Workspace,
    color: ColorOverride,
    presentation_pending: bool,
    hide_nav_pending: bool,
}

fn explorer_heading(label: &'static str, look: &Look) -> impl IntoElement {
    div().px_2().py_3().text_size(px(11.)).text_color(look.chrome().muted_text).child(label)
}

impl XgpuiLabApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let p3_error = window.set_color_mode(gpui::WindowColorMode::WideGamutSdr).err().map(|error| error.to_string());
        let focus_scope = cx.focus_handle();
        let activation_subscription = cx.observe_window_activation(window, |_, _, cx| cx.notify());
        let look = crate::theme::default_look();
        // Command-line launch options pick the starting page and theme (see `launch.rs`).
        let launch = cx.try_global::<crate::launch::LaunchOptions>();
        let start = launch
            .and_then(|launch| launch.route)
            .unwrap_or(Route { workspace: Workspace::ColorGamut, page: "Chromaticity & Gamut" });
        let hide_nav = launch.is_some_and(|launch| launch.hide_nav);
        if let Some(theme) = launch.and_then(|launch| launch.theme) {
            look.set_mode(theme);
        }
        let start_workspace = start.workspace;
        let nav_look = look.clone();
        sync_color_control_theme(&look);
        let gradient_builder = cx.new(|cx| GradientBuilder::new(look.clone(), cx));
        let mut navigation = Vec::new();
        let mut items = Vec::new();
        for &(workspace, label, entries) in SECTIONS {
            let mut rows = Vec::new();
            for &(page, title) in entries {
                let selected = Arc::new(AtomicBool::new(workspace == start.workspace && page == start.page));
                let paint_selected = selected.clone();
                let entry_look = nav_look.clone();
                let label_look = nav_look.clone();
                let label_selected = selected.clone();
                let button = xgpui_luma_look_radix::Button::new(format!("index-{label}-{page}"))
                    .look(nav_look.as_ref())
                    .ghost()
                    .gray()
                    .size(xgpui_luma_look_radix::ButtonSize::One)
                    .content(move |_, _| {
                        let step = if label_selected.load(Ordering::Relaxed) { 12 } else { 11 };
                        div()
                            .text_color(label_look.resolve_step(xgpui_luma_look_radix::ScaleFamily::Gray, step).hsla())
                            .child(title)
                    })
                    .with_template_modifier(|row, _| row.w_full())
                    .on_click(cx, move |this: &mut Self, cx| this.activate(workspace, page, cx))
                    .spawn(cx);
                let template = xgpui_luma_look_radix::button_template_for::<()>(
                    &nav_look,
                    xgpui_luma_look_radix::ButtonVariant::Ghost,
                    xgpui_luma_look_radix::Paint::gray(),
                )
                .with_modifier(move |row, model| {
                    let colors = entry_look.interaction_colors();
                    row.w_full().justify_start().text_align(gpui::TextAlign::Left).when_some(
                        colors.background(paint_selected.load(Ordering::Relaxed), model.state),
                        |row, color| row.bg(color),
                    )
                });
                button.update(cx, |button, cx| button.set_template(Arc::new(template), cx));
                rows.push(button.clone());
                navigation.push(NavigationEntry { workspace, page, button, selected });
            }
            items.push(
                AccordionItem::new(
                    label,
                    AccordionTrigger::new(label),
                    AccordionContent::custom(move |_, _| {
                        div().w_full().flex().flex_col().pl(px(20.)).gap_1().children(rows.clone()).into_any_element()
                    }),
                )
                .expanded(workspace == start_workspace),
            );
        }
        let split =
            SECTIONS.iter().position(|(workspace, _, _)| *workspace == Workspace::Canvas).unwrap_or(items.len());
        let extension_items = items.split_off(split);
        // Radix size 1 is the compact navigation size.
        let nav_size_look = nav_look.with_size(xgpui_luma_look_radix::RadixSize::One);
        let make_accordion = |id, items, cx: &mut Context<Self>| -> Accordion {
            xgpui_luma_look_radix::accordion_builder(&nav_size_look, id)
                .template(nav_accordion::template(&nav_size_look))
                .multiple()
                .collapsible(true)
                .item_dividers(false)
                .content_padding_y(4.)
                .items(items)
                .spawn(cx)
        };
        let accordion = make_accordion("lab-explorer", items, cx);
        let extension_accordion = make_accordion("xgpui-lab-explorer", extension_items, cx);
        let destination = Rc::new(Cell::new(Destination::Explorer));
        let sidebar_destination = destination.clone();
        let workshop_sidebars = Rc::new(RefCell::new(WorkshopSidebars::default()));
        let panel_sidebars = workshop_sidebars.clone();
        let content: Rc<RefCell<gpui::AnyView>> = Rc::new(RefCell::new(gradient_builder.clone().into()));
        let content_view = content.clone();
        let sidebar_look = nav_look.clone();
        let content_look = look.clone();
        let panels = xgpui_luma_look_radix::resizable_panels_builder(
            // Radix size 1: the compact handle, matching the former SDK builder default.
            &look.with_size(xgpui_luma_look_radix::RadixSize::One),
            "shell-2026-panels",
        )
        .show_border(false)
        .motion_enabled(true)
        .handle_visibility(ResizeHandleVisibility::Hover)
        .double_click_collapse(Some(ResizeCollapseBehavior::new(
            ResizeCollapseMode::Completely,
            ResizeCollapseDirection::Left,
        )))
        .panel(
            ResizablePanelSpec::new_render(move || {
                if sidebar_destination.get() == Destination::Workshop {
                    return div()
                        .id("control-workshop-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .p(px(8.))
                        .text_color(sidebar_look.chrome().body_text)
                        .child(explorer_heading("LUMA CONTROLS", &sidebar_look))
                        .child(div().flex().flex_col().gap_1().children(panel_sidebars.borrow().controls.clone()))
                        .child(explorer_heading("OTHER CONTROLS", &sidebar_look))
                        .child(div().flex().flex_col().gap_1().children(panel_sidebars.borrow().other.clone()))
                        .child(explorer_heading("LUMA COLOR CONTROLS", &sidebar_look))
                        .child(div().flex().flex_col().gap_1().children(panel_sidebars.borrow().color.clone()))
                        .into_any_element();
                }
                div()
                    .id("lab-explorer-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .p(px(8.))
                    .text_color(sidebar_look.chrome().body_text)
                    .child(explorer_heading("LAB EXPLORER", &sidebar_look))
                    .child(accordion.clone())
                    .child(explorer_heading("XGPUI LAB EXPLORER", &sidebar_look))
                    .child(extension_accordion.clone())
                    .into_any_element()
            })
            .size(INITIAL_SIDEBAR_WIDTH)
            .min(MIN_SIDEBAR_WIDTH)
            .max(MAX_SIDEBAR_WIDTH),
        )
        .panel(
            ResizablePanelSpec::new_render(move || {
                div()
                    .debug_selector(|| "shell-2026-workspace".into())
                    .size_full()
                    .min_w_0()
                    .bg(content_look.chrome().content_background)
                    .child(content_view.borrow().clone())
            })
            .weight(1.)
            .min(MIN_WORKSPACE_WIDTH),
        )
        .spawn(cx);
        let (rail, rail_navigation) = spawn_rail(&nav_look, cx);
        panels.clone().on_event(cx, |this: &mut Self, event, cx| {
            if let ResizablePanelsEvent::PanelHiddenChanged { panel_index: 0, hidden } = event {
                let hidden = *hidden;
                this.sidebar_hidden = hidden;
                if let Some(workshop) = &this.workshop {
                    workshop.update(cx, |workshop, cx| workshop.set_sidebar_hidden(hidden, cx));
                }
            }
            if let ResizablePanelsEvent::SizesChanged { sizes_px } = event
                && let Some(width) = sizes_px.first()
            {
                this.sidebar_width = px(*width);
                cx.notify();
            }
            // `--hide-nav`: hiding needs the measured width, which the first size event brings.
            if matches!(event, ResizablePanelsEvent::SizesChanged { .. }) && std::mem::take(&mut this.hide_nav_pending)
            {
                this.panels.update(cx, |panels, cx| panels.hide_panel(0, PanelHideMode::Completely, cx));
            }
        });
        let mut this = Self {
            destination,
            workshop: None,
            workshop_sidebars,
            sidebar_hidden: false,
            rail_navigation,
            focus_scope,
            look,
            nav_look,
            gradient_builder,
            compositions: None,
            color_gamut: None,
            navigation,
            mounted: HashMap::new(),
            p3_error,
            active: Workspace::Gradients,
            color: ColorOverride::default(),
            presentation_pending: false,
            hide_nav_pending: hide_nav,
            panels,
            rail,
            sidebar_width: INITIAL_SIDEBAR_WIDTH,
            body_origin: px(0.0),
            _activation_subscription: activation_subscription,
            content,
            active_page: "gradients",
        };
        this.activate(start.workspace, start.page, cx);
        this
    }
    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn route(&self) -> Route {
        Route { workspace: self.active, page: self.active_page }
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
        if self.active == Workspace::Gradients {
            self.gradient_builder.update(cx, |builder, cx| builder.suspend(cx));
        }
        if let Some(app) = self.mounted.get(&self.active) {
            app.leave(cx);
        }
    }

    /// The Control Workshop, built on first use and then retained.
    fn workshop(&mut self, cx: &mut Context<Self>) -> Entity<crate::workshop::Workshop> {
        if let Some(workshop) = &self.workshop {
            return workshop.clone();
        }
        let workshop = cx.new(|cx| crate::workshop::Workshop::new(self.look.clone(), cx));
        // It was not around for the theme and sidebar changes made before its first visit.
        let (mode, hidden) = (self.look.mode(), self.sidebar_hidden);
        workshop.update(cx, |workshop, cx| {
            workshop.sync_theme(mode, cx);
            workshop.set_sidebar_hidden(hidden, cx);
        });
        let built = workshop.read(cx);
        *self.workshop_sidebars.borrow_mut() = WorkshopSidebars {
            controls: built.controls_sidebar.clone(),
            other: built.other_sidebar.clone(),
            color: built.color_sidebar.clone(),
        };
        self.workshop = Some(workshop.clone());
        workshop
    }

    fn switch_destination(&mut self, destination: Destination, cx: &mut Context<Self>) {
        if self.destination.get() == destination {
            return;
        }
        match destination {
            Destination::Explorer => self.activate(self.active, self.active_page, cx),
            Destination::Workshop => {
                self.leave_active_demo(cx);
                self.destination.set(destination);
                let workshop = self.workshop(cx);
                *self.content.borrow_mut() = workshop.into();
                self.rail_navigation.update(cx, |rail, cx| rail.set_selected_id("control-workshop", cx));
                self.panels.update(cx, |_, cx| cx.notify());
                cx.notify();
            }
        }
    }

    /// The workspace's mini app, built on first use.
    fn mounted_app(&mut self, workspace: Workspace, page: &'static str, cx: &mut Context<Self>) -> &dyn Mounted {
        let route = Route { workspace, page };
        let (look, p3_error) = (&self.look, &self.p3_error);
        let app = self
            .mounted
            .entry(workspace)
            .or_insert_with(|| route.mount(look, p3_error.clone(), cx).expect("workspace is hosted by a mini app"));
        &**app
    }

    fn activate(&mut self, workspace: Workspace, page: &'static str, cx: &mut Context<Self>) {
        if self.destination.get() == Destination::Explorer {
            self.leave_active_demo(cx);
        }
        self.destination.set(Destination::Explorer);
        self.rail_navigation.update(cx, |rail, cx| rail.set_selected_id("home", cx));
        self.active = workspace;
        self.active_page = page;
        let view: gpui::AnyView = match workspace {
            Workspace::ColorGamut => self
                .color_gamut
                .as_ref()
                .map(|view| view.clone().into())
                .unwrap_or_else(|| self.content.borrow().clone()),
            Workspace::Gradients => {
                self.gradient_builder.update(cx, |view, cx| view.activate_page(page, cx));
                self.gradient_builder.clone().into()
            }
            Workspace::Compositions => {
                let view =
                    self.compositions.get_or_insert_with(|| cx.new(|cx| ColorCompositions::new(self.look.clone(), cx)));
                view.update(cx, |view, cx| view.activate_page(page, cx));
                view.clone().into()
            }
            _ => {
                let app = self.mounted_app(workspace, page, cx);
                app.enter(page, cx);
                app.view()
            }
        };
        *self.content.borrow_mut() = view;
        for entry in &self.navigation {
            entry.selected.store(entry.workspace == workspace && entry.page == page, Ordering::Relaxed);
            entry.button.update(cx, |_, cx| cx.notify());
        }
        self.panels.update(cx, |_, cx| cx.notify());
        cx.notify();
    }
}

// Preserve shell-2026's complete destination rail and footer.
fn spawn_rail(
    look: &Look,
    cx: &mut Context<XgpuiLabApp>,
) -> (
    Entity<xgpui_luma::controls::frame::FrameControl>,
    Entity<xgpui_luma::controls::sidebar::SidebarControl>,
) {
    use xgpui_luma::controls::sidebar::*;
    use lucide_svg_static::Icon;
    let mut menu = SidebarMenuBuilder::new("shell-2026-destinations");
    for (id, label, icon) in [
        ("home", "Lab Explorer", Icon::House),
        ("control-workshop", "Control Workshop", Icon::PanelsTopLeft),
        ("history", "History", Icon::Clock),
        ("library", "Library", Icon::BookOpen),
        ("gallery", "Gallery", Icon::Image),
        ("activity", "Activity", Icon::AtSign),
        ("more", "More", Icon::Ellipsis),
    ] {
        menu = menu.item(SidebarMenuItemBuilder::new(id, label).icon(icon).help(label));
    }
    let navigation = xgpui_luma_look_radix::sidebar_builder(look, "shell-2026-rail")
        .selected_id("home")
        .on_select(cx, |app: &mut XgpuiLabApp, id, cx| match id.as_ref() {
            "home" => app.switch_destination(Destination::Explorer, cx),
            "control-workshop" => app.switch_destination(Destination::Workshop, cx),
            _ => {}
        })
        .presentation(SidebarPresentation::Icons)
        .motion_enabled(false)
        .auto_hide_scrollbar(true)
        .sidebar(
            SidebarBuilder::new("shell-2026-rail-panel")
                .content(SidebarContentBuilder::new().group(SidebarGroupBuilder::new().menu(menu)))
                .footer(
                    SidebarFooterBuilder::new()
                        .child(SidebarMenuItemBuilder::new("help", "Help").icon(Icon::CircleQuestionMark))
                        .child(SidebarMenuItemBuilder::new("profile", "Profile").icon(Icon::CircleUser)),
                ),
        )
        .spawn(cx);
    // shell-2026's transparent, square sidebar frame has an 8 px inset.
    let frame = xgpui_luma::controls::frame::FrameBuilder::new("shell-2026-rail-frame")
        .p(px(8.0))
        .bg(gpui::transparent_black())
        .rounded(px(0.0))
        .child(navigation.clone())
        .spawn(cx);
    (frame, navigation)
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
        if self.destination.get() == Destination::Explorer
            && self.active == Workspace::ColorGamut
            && self.color_gamut.is_none()
        {
            let page = _cx.new(|cx| crate::color_gamut_page::Page::new(self.look.clone(), cx));
            *self.content.borrow_mut() = page.clone().into();
            self.color_gamut = Some(page);
            self.panels.update(_cx, |_, cx| cx.notify());
        }
        // The shell is the only code that changes the window's colour mode: it applies the visible
        // mini app's requirement and restores the user's negotiated mode when none applies.
        let requirement = match self.mounted.get(&self.active) {
            Some(app) if self.destination.get() == Destination::Explorer => app.presentation(_cx).color,
            _ => ColorRequirement::Any,
        };
        if !self.presentation_pending && !self.color.is_settled(requirement) {
            self.presentation_pending = true;
            _cx.defer_in(_window, move |this, window, cx| {
                this.color.apply(requirement, window);
                this.presentation_pending = false;
                cx.notify();
            });
        }
        let chrome = self.look.chrome();
        let sans_family = "System UI".to_string();

        let app_entity = _cx.entity().downgrade();
        let body = div()
            .size_full()
            .bg(shell_background(&self.look, _window.is_window_active()))
            .relative()
            .child(
                gpui::canvas(
                    move |bounds, _, cx| {
                        let _ = app_entity.update(cx, |app, cx| {
                            if app.body_origin != bounds.origin.x {
                                app.body_origin = bounds.origin.x;
                                cx.notify();
                            }
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .flex()
            .child(
                div()
                    .debug_selector(|| "shell-2026-rail-bounds".into())
                    .w(RAIL_WIDTH)
                    .flex_none()
                    .h_full()
                    .child(self.rail.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .mt(CANVAS_TOP_INSET)
                    .mr(CANVAS_EDGE_INSET)
                    .mb(CANVAS_EDGE_INSET)
                    .relative()
                    .rounded(CANVAS_RADIUS)
                    .overflow_hidden()
                    .border(CANVAS_BORDER)
                    .border_color(canvas_border_color(&self.look))
                    .bg(chrome.content_background)
                    .child(
                        div()
                            .debug_selector(|| "shell-2026-sidebar-fill".into())
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left_0()
                            .w(self.sidebar_width)
                            .rounded_tl(CANVAS_RADIUS - CANVAS_BORDER)
                            .rounded_bl(CANVAS_RADIUS - CANVAS_BORDER)
                            .bg(self.nav_look.chrome().panel_background),
                    )
                    .child(div().relative().size_full().child(self.panels.clone())),
            );
        div()
            .luma_focus_scope(&self.focus_scope)
            .size_full()
            .flex()
            .flex_col()
            .font_family(sans_family)
            .bg(shell_background(&self.look, _window.is_window_active()))
            .text_color(chrome.body_text)
            .child(div().flex_1().min_h_0().child(body))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn workshop_rail_supports_keyboard_destination_switching() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::key_handling::bind_default_control_keys(cx);
        });
        let (view, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            XgpuiLabApp::new(window, cx)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.blur(cx);
            window.focus_next(cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(view.read(cx).destination.get(), Destination::Workshop));
        cx.simulate_keystrokes("up enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(view.read(cx).destination.get(), Destination::Explorer));
    }

    #[test]
    fn workshop_rail_switching_retains_explorer_and_shell_state() {
        use xgpui_luma::controls::sidebar::SidebarEvent;
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            XgpuiLabApp::new(window, cx)
        });
        view.update(cx, |shell, cx| shell.activate(Workspace::Compositions, "harmonies", cx));
        cx.run_until_parked();
        cx.update(|_, cx| assert!(view.read(cx).workshop.is_none(), "launch does not build the Workshop"));
        let (rail, explorer, panels) = cx.update(|_, cx| {
            let shell = view.read(cx);
            (shell.rail_navigation.clone(), shell.content.borrow().entity_id(), shell.panels.clone())
        });
        let mut workshop = None;
        for _ in 0..3 {
            rail.update(cx, |_, cx| cx.emit(SidebarEvent::Select { id: "control-workshop".into() }));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let shell = view.read(cx);
                assert_eq!(shell.destination.get(), Destination::Workshop);
                let built = shell.workshop.as_ref().expect("opened, so built").entity_id();
                assert_eq!(*workshop.get_or_insert(built), built, "the same Workshop every visit");
                assert_eq!(shell.content.borrow().entity_id(), built);
                assert_eq!(shell.panels, panels);
                assert_eq!(shell.active_page, "harmonies");
            });
            rail.update(cx, |_, cx| cx.emit(SidebarEvent::Select { id: "home".into() }));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let shell = view.read(cx);
                assert_eq!(shell.destination.get(), Destination::Explorer);
                assert_eq!(shell.content.borrow().entity_id(), explorer);
                assert_eq!(shell.active_page, "harmonies");
            });
        }
    }

    #[test]
    fn sidebar_routes_duplicate_labels_and_retains_workspaces() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        cx.update(|_, cx| {
            let shell = view.read(cx);
            let color_pages: Vec<_> = shell
                .navigation
                .iter()
                .filter(|entry| entry.workspace == Workspace::Color)
                .map(|entry| entry.page)
                .collect();
            assert_eq!(
                color_pages,
                [
                    "Color Spaces",
                    "Conversions",
                    "Interpolation",
                    "Gamut Mapping",
                    "CPU Gradients",
                    "Italy Photo Comparison"
                ]
            );
        });
        let gradients = cx.update(|_, cx| view.read(cx).gradient_builder.clone());
        let mut compositions = None;
        let mut color_gamut = None;
        for (workspace, page) in [
            (Workspace::Compositions, "harmonies"),
            (Workspace::Gradients, "mesh"),
            (Workspace::Canvas, "Spatial Canvas"),
            (Workspace::Shell, "Shell Lab"),
            (Workspace::Shell, "Desktop Preferences"),
            (Workspace::Shader, "Pastel Waves"),
            (Workspace::Standalone, "Quad Benchmark"),
            (Workspace::Standalone, "Color Field Benchmark"),
            (Workspace::Standalone, "Dense Metal Producers"),
            (Workspace::GpuInterop, "GPU Interop Lab"),
            (Workspace::GpuInterop, "Interop Boids"),
            (Workspace::GpuInterop, "GPU Canvas Workbench"),
            (Workspace::GpuInterop, "GPU Interop Lab"),
            (Workspace::Color, "Gamut Mapping"),
            (Workspace::Color, "Italy Photo Comparison"),
            (Workspace::Color, "Color Spaces"),
            (Workspace::Gamut, "Gamut Mapping"),
            (Workspace::Gamut, "Hidden Wide-Gamut Symbol"),
            (Workspace::Compositions, "picker"),
            (Workspace::Gradients, "freeform"),
            (Workspace::ColorGamut, "Chromaticity & Gamut"),
            (Workspace::Gradients, "mesh"),
            (Workspace::ColorGamut, "Chromaticity & Gamut"),
        ] {
            let button = cx.update(|_, cx| {
                view.read(cx)
                    .navigation
                    .iter()
                    .find(|entry| entry.workspace == workspace && entry.page == page)
                    .unwrap()
                    .button
                    .clone()
            });
            button.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Click));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let shell = view.read(cx);
                assert_eq!((shell.active, shell.active_page), (workspace, page));
                assert_eq!(shell.gradient_builder, gradients);
                if workspace == Workspace::ColorGamut {
                    let retained = shell.color_gamut.as_ref().expect("color workspace loaded");
                    if let Some(first) = &color_gamut {
                        assert_eq!(retained, first);
                    } else {
                        color_gamut = Some(retained.clone());
                    }
                }
                assert_eq!(shell.navigation.iter().filter(|entry| entry.selected.load(Ordering::Relaxed)).count(), 1);
                let retained = shell.compositions.as_ref().unwrap();
                if let Some(first) = &compositions {
                    assert_eq!(retained, first);
                } else {
                    compositions = Some(retained.clone());
                }
            });
        }
    }

    use super::titlebar::{CLOSED_TITLEBAR_WIDTH, titlebar_compartment_width};
    use gpui::{MouseButton, MouseDownEvent, VisualTestContext, point};

    fn shell_test_window(app: &TestAppContext) -> (Entity<XgpuiLabApp>, VisualTestContext) {
        let (window, view) = app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            super::titlebar::open_shell_window(cx).unwrap()
        });
        let visual = VisualTestContext::from_window(window.into(), app);
        visual.run_until_parked();
        (view, visual)
    }

    fn assert_aligned(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        let separator = cx.debug_bounds("shell-2026-separator").unwrap();
        let title = cx.debug_bounds("lab-title-label").unwrap();
        let toggle = cx.debug_bounds("shell-2026-toggle-sidebar").unwrap();
        assert!((title.center().y - toggle.center().y).abs() <= px(1.0), "title {title:?}, toggle {toggle:?}");
        let workspace = cx.debug_bounds("shell-2026-workspace").unwrap();
        assert!(
            (separator.origin.x - workspace.origin.x).abs() <= px(1.0),
            "separator {separator:?}, workspace {workspace:?}"
        );
        assert_eq!(cx.debug_bounds("shell-2026-sidebar-fill").unwrap().right(), workspace.left());
        assert!(separator.bottom() < workspace.top(), "the two separators must remain disconnected");
        assert_eq!(cx.debug_bounds("shell-2026-rail-bounds").unwrap().size.width, RAIL_WIDTH);
        assert_eq!(
            cx.debug_bounds("shell-2026-rail-bounds").unwrap().top(),
            cx.debug_bounds("shell-titlebar-bounds").unwrap().bottom()
        );
    }

    #[test]
    fn rendered_separator_tracks_drag_and_restores_from_both_collapse_paths() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        assert_aligned(cx);
        let workspace = cx.debug_bounds("shell-2026-workspace").unwrap();
        let start = point(workspace.left(), workspace.top() + px(100.0));
        let end = start + point(px(60.0), px(0.0));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        assert_aligned(cx);
        let resized_width = cx.update(|_, cx| view.read(cx).sidebar_width);
        assert!(resized_width > INITIAL_SIDEBAR_WIDTH, "drag must resize the sidebar");
        let samples = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let panels = view.read(cx).panels.clone();
            let samples = samples.clone();
            cx.subscribe(&panels, move |_, event: &ResizablePanelsEvent, _| {
                if let ResizablePanelsEvent::SizesChanged { sizes_px } = event {
                    samples.borrow_mut().push(sizes_px[0]);
                }
            })
        });
        let toggle = cx.debug_bounds("shell-2026-toggle-sidebar").unwrap().center();
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        assert!(
            samples.borrow().iter().any(|&width| width > 0.0 && width < resized_width.as_f32()),
            "collapse must publish intermediate animated widths"
        );
        let closed_separator = cx.debug_bounds("shell-2026-separator").unwrap();
        assert_eq!(
            closed_separator.left(),
            cx.debug_bounds("lab-toolbar-bounds").unwrap().left() + CLOSED_TITLEBAR_WIDTH - px(1.0)
        );
        assert_eq!(
            cx.debug_bounds("shell-2026-workspace").unwrap().left(),
            cx.debug_bounds("shell-2026-rail-bounds").unwrap().left() + RAIL_WIDTH + CANVAS_BORDER
        );
        assert_eq!(cx.debug_bounds("shell-2026-rail-bounds").unwrap().size.width, RAIL_WIDTH);
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        assert_aligned(cx);
        assert_eq!(cx.update(|_, cx| view.read(cx).sidebar_width), resized_width);

        let workspace = cx.debug_bounds("shell-2026-workspace").unwrap();
        let seam = point(workspace.left(), workspace.top() + px(100.0));
        samples.borrow_mut().clear();
        cx.simulate_event(MouseDownEvent {
            position: seam,
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        });
        cx.simulate_mouse_up(seam, MouseButton::Left, Default::default());
        assert!(
            samples.borrow().iter().any(|&width| width > 0.0 && width < resized_width.as_f32()),
            "double-click collapse must also animate"
        );
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("shell-2026-separator").unwrap(), closed_separator);
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        assert_aligned(cx);
        assert_eq!(cx.update(|_, cx| view.read(cx).sidebar_width), resized_width);
    }

    #[test]
    fn separator_tracks_the_body_seam_including_native_and_fullscreen_insets() {
        for origin in [px(12.0), px(80.0), px(92.0)] {
            for width in [px(200.0), px(260.0), px(379.5), px(480.0)] {
                let separator_x = origin + titlebar_compartment_width(width, origin) - px(1.0);
                assert_eq!(separator_x, RAIL_WIDTH + CANVAS_BORDER + width);
            }
        }
    }

    #[test]
    fn closed_separator_has_a_fixed_position_after_the_navigation_controls() {
        assert_eq!(titlebar_compartment_width(px(0.0), px(80.0)), CLOSED_TITLEBAR_WIDTH);
        assert_eq!(titlebar_compartment_width(px(0.0), px(92.0)), CLOSED_TITLEBAR_WIDTH);
    }

    #[test]
    fn explorer_focus_does_not_move_following_accordion_sections() {
        use gpui::Focusable;
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        let bounds = cx.debug_bounds("accordion-trigger-Compositions").unwrap();
        let button = cx.update(|_, cx| {
            view.read(cx)
                .navigation
                .iter()
                .find(|entry| entry.workspace == Workspace::ColorGamut && entry.page == "Chromaticity & Gamut")
                .unwrap()
                .button
                .clone()
        });
        cx.update(|window, cx| button.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("accordion-trigger-Compositions").unwrap(), bounds);
        cx.update(|window, cx| window.blur(cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("accordion-trigger-Compositions").unwrap(), bounds);
    }

    #[test]
    fn folder_icon_precedes_label_and_tracks_expansion_without_changing_page() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        let label = cx.debug_bounds("nav-label-Color & Gamut").unwrap();
        let folder = cx.debug_bounds("nav-folder-Color & Gamut-open").unwrap();
        assert!((label.left() - folder.right() - px(6.)).abs() < px(1.));
        let header = cx.debug_bounds("accordion-trigger-Color & Gamut").unwrap();
        cx.simulate_click(header.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("nav-folder-Color & Gamut-closed").is_some());
        cx.simulate_click(header.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("nav-folder-Color & Gamut-open").is_some());
        cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!((shell.active, shell.active_page), (Workspace::ColorGamut, "Chromaticity & Gamut"));
        });
    }

    #[test]
    fn theme_toggle_switches_radix_and_keeps_selected_page() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let toggle = cx.debug_bounds("shell-2026-theme").unwrap().center();
            cx.simulate_click(toggle, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                let shell = view.read(cx);
                assert_eq!(shell.look.mode(), mode);
                assert_eq!((shell.active, shell.active_page), (Workspace::ColorGamut, "Chromaticity & Gamut"));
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
                let toggle = cx.debug_bounds("shell-2026-theme").unwrap().center();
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
                let toolbar = cx.debug_bounds("lab-toolbar-bounds").unwrap();
                cx.update(|window, cx| {
                    assert_eq!(window.root::<xgpui_shell::ShellWindow>().flatten().unwrap(), root);
                    assert!(view.read(cx).focus_scope.is_focused(window), "color updates retain content focus");
                    let expected = shell_background(&view.read(cx).look, active);
                    assert_eq!(window.is_window_active(), active);
                    if mode == ThemeMode::Light {
                        assert_eq!(
                            expected,
                            gpui::Hsla::from(gpui::rgb(if active { 0xececed } else { 0xf0f0f0 })),
                            "light shell must use the requested off-white"
                        );
                    }
                    let quads = window.painted_quads();
                    let scale = window.scale_factor();
                    for sample in [
                        point(px(2.), toolbar.center().y),
                        point(window.viewport_size().width - px(2.), toolbar.center().y),
                        point(window.viewport_size().width / 2., toolbar.bottom() + px(0.5)),
                    ] {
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
                        if sample.y > toolbar.bottom() {
                            let border = quads
                                .iter()
                                .rev()
                                .find(|quad| {
                                    quad.bounds.contains(&point)
                                        && quad.content_mask.bounds.contains(&point)
                                        && point.y >= quad.bounds.bottom() - quad.border_widths.bottom
                                        && quad.border_color.a > 0.
                                })
                                .expect("shell-owned bottom border");
                            assert_eq!(border.border_color, expected, "shell-owned bottom seam");
                        }
                    }
                });
            }
        }
    }

    #[test]
    fn hide_nav_launch_starts_closed_and_the_toggle_reopens_it() {
        let app = TestAppContext::single();
        app.update(|cx| {
            let args = ["xgpui-lab", "--open", "Typography", "--hide-nav"].map(str::to_owned);
            cx.set_global(crate::launch::LaunchOptions::parse(&args).unwrap().unwrap());
        });
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        let split = cx.update(|_, cx| view.read(cx).panels.clone());
        cx.update(|_, cx| assert!(split.read(cx).is_panel_hidden(0), "--hide-nav starts closed"));
        let toggle = cx.debug_bounds("shell-2026-toggle-sidebar").unwrap().center();
        cx.simulate_click(toggle, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(!split.read(cx).is_panel_hidden(0));
            assert!((split.read(cx).panel_sizes_px()[0] - f32::from(INITIAL_SIDEBAR_WIDTH)).abs() < 1.);
        });
    }

    #[test]
    fn sidebar_toggle_retains_width_and_selected_content() {
        let app = TestAppContext::single();
        let (view, mut visual) = shell_test_window(&app);
        let cx = &mut visual;
        let split = cx.update(|_, cx| view.read(cx).panels.clone());
        let width = cx.update(|_, cx| split.read(cx).panel_sizes_px()[0]);
        for collapsed in [true, false] {
            let toggle = cx.debug_bounds("shell-2026-toggle-sidebar").unwrap().center();
            cx.simulate_click(toggle, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                assert_eq!(split.read(cx).is_panel_hidden(0), collapsed);
                if !collapsed {
                    assert!((split.read(cx).panel_sizes_px()[0] - width).abs() < 1.);
                }
                let shell = view.read(cx);
                assert_eq!((shell.active, shell.active_page), (Workspace::ColorGamut, "Chromaticity & Gamut"));
                assert!(shell.compositions.is_none());
            });
        }
    }
    fn go(view: &Entity<XgpuiLabApp>, spec: &str, cx: &mut gpui::VisualTestContext) {
        let route = Route::resolve(spec).unwrap();
        view.update(cx, |shell, cx| shell.activate(route.workspace, route.page, cx));
        cx.run_until_parked();
    }

    #[test]
    fn mini_apps_mount_on_first_visit_and_are_retained() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        cx.update(|_, cx| assert!(view.read(cx).mounted.is_empty(), "the default route mounts no mini app"));

        go(&view, "xgpui-shader/Typography", cx);
        let shader = cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.mounted.len(), 1, "only the visited workspace is built");
            let shader = shell.mounted_as::<ShaderLab>(Workspace::Shader).unwrap();
            assert!(shader.read(cx).is_built("Typography"));
            assert!(!shader.read(cx).is_built("Pastel Waves"), "pages wait for their own visit");
            shader.entity_id()
        });

        go(&view, "xgpui-color/Conversions", cx);
        go(&view, "xgpui-shader/Pastel Waves", cx);
        cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.mounted.len(), 2);
            let revisited = shell.mounted_as::<ShaderLab>(Workspace::Shader).unwrap();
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
            shell.mounted.insert(Workspace::Svg, Box::new(recorder));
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

        events.borrow_mut().clear();
        view.update(cx, |shell, cx| shell.switch_destination(Destination::Workshop, cx));
        view.update(cx, |shell, cx| shell.switch_destination(Destination::Explorer, cx));
        cx.run_until_parked();
        assert_eq!(*events.borrow(), ["leave", "enter Rendering"], "the Workshop round trip");
    }

    #[test]
    fn opening_a_page_mounts_only_its_mini_app() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            let args = ["xgpui-lab", "--open", "Typography"].map(str::to_owned);
            cx.set_global(crate::launch::LaunchOptions::parse(&args).unwrap().unwrap());
        });
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        cx.update(|_, cx| {
            let shell = view.read(cx);
            assert_eq!(shell.mounted.keys().copied().collect::<Vec<_>>(), [Workspace::Shader]);
        });
    }

    #[test]
    fn index_stops_waves_before_switching_pages_and_never_resumes_on_return() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(XgpuiLabApp::new);
        cx.run_until_parked();
        let select = |workspace, page, cx: &mut gpui::VisualTestContext| {
            let button = cx.update(|_, cx| {
                view.read(cx)
                    .navigation
                    .iter()
                    .find(|entry| entry.workspace == workspace && entry.page == page)
                    .unwrap()
                    .button
                    .clone()
            });
            button.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Click));
        };
        let mut retained = None;
        for (workspace, page) in
            [(Workspace::Shader, "Typography"), (Workspace::Color, "Conversions"), (Workspace::Gradients, "mesh")]
        {
            select(Workspace::Shader, "Pastel Waves", cx);
            cx.run_until_parked();
            let waves = cx.update(|_, cx| {
                view.read(cx)
                    .mounted_as::<ShaderLab>(Workspace::Shader)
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
            play.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Click));
            cx.update(|_, cx| assert!(waves.read(cx).is_playing()));
            select(workspace, page, cx);
            cx.update(|_, cx| {
                assert!(!waves.read(cx).is_playing(), "index must halt the outgoing animation before the next draw")
            });
            cx.run_until_parked();
        }
    }
}

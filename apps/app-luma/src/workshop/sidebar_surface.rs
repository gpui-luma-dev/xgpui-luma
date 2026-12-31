//! The SDK sidebar on the design surface page (issue #383). Its `.lss` (`sidebar`) styles section labels
//! and navigation rows: hover, pressed, focused, disabled, and `selected` for the current page. Design mode
//! pins the picked states on every row; `:selected` keeps the current page, and without it no row is.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*};
use xgpui_luma::controls::scroll_container::ScrollContainer;
use xgpui_luma::controls::scrollbar::default_scrollbar_template;
use xgpui_luma::controls::sidebar::{
    self, SidebarControl, SidebarEvent, SidebarNodeKind, SidebarNodeState, SidebarPanelRenderModel,
    SidebarPanelTemplate, SidebarPanelTemplateHandlers, SidebarRenderedNode, SidebarTheme, StyledSidebar,
    ThemedSidebarPanelTemplate,
};
use xgpui_luma::infra::icon::DisclosureIcons;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;
use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages::*};
use xgpui_luma::controls::sidebar::{SidebarDragDrop, SidebarPresentation};
use xgpui_luma::prelude::Label;
use xgpui_luma_l10n::L10nExt;
use lucide_svg_static::Icon;

/// The current page at the start.
const SELECTED: &str = "typography";
/// The `.lss` states a row reads.
const STATES: [&str; 5] = ["hover", "pressed", "focused", "selected", "disabled"];
/// Gives the sidebar, which fills its parent, a size on the stage.
struct SidebarHost {
    /// The stage zoom, from the theme last bound.
    scale: f32,
    sidebar: Entity<SidebarControl>,
}

impl Render for SidebarHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rail = self.sidebar.read(cx).presentation() == SidebarPresentation::Icons;
        div()
            .debug_selector(|| "workshop-sidebar-viewport".into())
            .w(gpui::px(self.scale * if rail { 48. } else { 260. }))
            .h(gpui::px(self.scale * 280.))
            .child(self.sidebar.clone())
    }
}

pub(super) struct SidebarSurface {
    sidebar: Entity<SidebarControl>,
    host: Entity<SidebarHost>,
    presentation: Choice,
    /// Each matrix cell's scroll region, kept across redraws.
    cell_scrolls: RefCell<HashMap<SharedString, ScrollContainer>>,
}

impl SidebarSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let library = sidebar::sidebar_menu_sub()
            .item(sidebar::sidebar_menu_item("symbols", msg_sidebar_symbols()).icon(Icon::Star))
            .item(sidebar::sidebar_menu_item("patterns", msg_sidebar_patterns()).icon(Icon::Image));
        let projects = sidebar::sidebar_menu_sub()
            .item(sidebar::sidebar_menu_item("playground", msg_sidebar_playground()).icon(Icon::Paintbrush))
            .item(sidebar::sidebar_menu_item("library", msg_sidebar_library()).icon(Icon::Folder).sub(library));
        let menu = sidebar::sidebar_menu("destinations")
            .item(
                sidebar::sidebar_menu_item(
                    SELECTED,
                    Label::new(msg_sidebar_typography()).description(msg_sidebar_details()),
                )
                .icon(Icon::FileText)
                .help(msg_sidebar_typography()),
            )
            .item(sidebar::sidebar_menu_item("projects", msg_sidebar_projects()).icon(Icon::Folder).sub(projects))
            .item(sidebar::sidebar_menu_item("legacy", msg_sidebar_legacy()).icon(Icon::Archive).disabled(true))
            .item(sidebar::sidebar_menu_item("spacing", msg_sidebar_spacing()).icon(Icon::Ruler));
        let panel = sidebar::sidebar("workshop-sidebar-panel")
            .header(sidebar::sidebar_header().title(msg_sidebar_title()).subtitle(msg_sidebar_subtitle()))
            .content(sidebar::sidebar_content().group(sidebar::sidebar_group().label(msg_sidebar_section()).menu(menu)))
            .footer(
                sidebar::sidebar_footer()
                    .child(sidebar::sidebar_menu_item("settings", msg_sidebar_settings()).icon(Icon::Settings)),
            );
        let sidebar = sidebar::SidebarControlBuilder::new("workshop-sdk-sidebar")
            .aria_label(msg_sidebar_nav())
            .selected_id(SELECTED)
            .drag_drop(SidebarDragDrop::new())
            .sidebar(panel)
            .spawn(cx);
        let host = cx.new(|_| SidebarHost { scale: 1., sidebar: sidebar.clone() });
        let target = host.clone();
        let presentation = Choice::new(
            "sidebar-presentation",
            crate::language::messages::msg_wss_view(),
            look,
            labels(&["Expanded", "Icon rail"]),
            0,
            cx,
            move |_, index, cx| {
                let mode = if index == 0 {
                    SidebarPresentation::Expanded
                } else {
                    SidebarPresentation::Icons
                };
                target.update(cx, |host, cx| {
                    host.sidebar.update(cx, |sidebar, cx| sidebar.set_presentation(mode, cx));
                    cx.notify();
                });
            },
        );
        super::group_surface::localize_options(
            &presentation,
            &[crate::language::messages::msg_wss_expanded, crate::language::messages::msg_wss_icon_rail],
            cx,
        );
        Box::new(Self { sidebar, host, presentation, cell_scrolls: RefCell::default() })
    }

    /// The SDK sidebar, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn sidebar(&self) -> Entity<SidebarControl> {
        self.sidebar.clone()
    }
}

/// The sidebar from a theme's `sidebar` control, with the SDK's layout.
struct LssSidebarTheme(StyledSidebar);

impl SidebarTheme for LssSidebarTheme {
    fn style(&self) -> StyleBinding {
        self.0.binding()
    }
}

/// The sidebar template for the `sidebar` control in `theme`.
fn template(theme: Theme) -> ThemedSidebarPanelTemplate {
    let styled = StyledSidebar::new(StyleBinding::new("sidebar", ThemeSource::Fixed(theme)));
    ThemedSidebarPanelTemplate::new(Arc::new(LssSidebarTheme(styled)))
}

/// Puts `nodes` and their children in the picked states; `:selected` keeps the current page.
fn pin_nodes(nodes: &mut [SidebarRenderedNode], states: &StateSet) {
    for node in nodes {
        let state = &mut node.state;
        state.hovered = states.has("hover");
        state.pressed = states.has("pressed");
        state.focused = states.has("focused");
        state.enabled = !states.has("disabled");
        state.disabled = states.has("disabled");
        state.selected &= states.has("selected");
        pin_nodes(&mut node.children, states);
    }
}

/// `model` with every row in the picked states.
fn pinned_model(mut model: SidebarPanelRenderModel, states: &StateSet) -> SidebarPanelRenderModel {
    for nodes in [
        &mut model.header_nodes,
        &mut model.nodes,
        &mut model.footer_nodes,
        &mut model.rail_nodes,
        &mut model.rail_footer_nodes,
    ] {
        pin_nodes(nodes, states);
    }
    if !states.has("selected") {
        model.selected_id = None;
    }
    model
}

/// A matrix cell's node: a section label or a row.
fn cell_node(id: &str, kind: SidebarNodeKind, label: &str, index: usize, selected: bool) -> SidebarRenderedNode {
    SidebarRenderedNode {
        description: None,
        drop_layout: None,
        drag_drop: None,
        tooltip: None,
        id: id.to_string().into(),
        kind,
        label: Some(label.to_string().into()),
        badge: None,
        action_label: None,
        icon: None,
        state: SidebarNodeState {
            id: id.to_string().into(),
            depth: 0,
            sidebar_collapsed: false,
            index,
            sibling_count: 3,
            selected,
            hovered: false,
            pressed: false,
            focused: false,
            expanded: false,
            enabled: true,
            disabled: false,
        },
        custom_element: None,
        focus_handle: None,
        has_children: false,
        expansion_progress: 0.,
        children_height_px: 0.,
        children: Vec::new(),
    }
}

impl SurfaceControl for SidebarSurface {
    fn title(&self) -> &'static str {
        "Sidebar"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    fn options(&self) -> Option<AnyElement> {
        Some(div().flex().items_center().gap_3().child(self.presentation.clone()).into_any_element())
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        // Design mode pins the picked states on the first row only; the others draw at rest (#397).
        let rows = pinned.map(|states| states.first_item_override(SharedString::from(SELECTED)));
        self.host.update(cx, |host, cx| {
            host.scale = theme.length_scale();
            cx.notify();
        });
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_panel_template(Arc::new(template(theme)), cx);
            sidebar.set_item_state_override(rows, cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.sidebar.update(cx, |sidebar, cx| sidebar.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    /// Whether a row is the current page.
    fn lasting_states(&self, cx: &App) -> Vec<(&'static str, bool)> {
        vec![("selected", self.sidebar.read(cx).selected_id().is_some())]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.sidebar, move |side: &mut ControlSide, _, event: &SidebarEvent, cx| {
            let state = match event {
                SidebarEvent::HoverChanged { item_id: id } => Some(("hover", id.is_some())),
                SidebarEvent::Activate { .. } => Some(("selected", true)),
                SidebarEvent::ItemPressedChanged { pressed, .. } => Some(("pressed", *pressed)),
                SidebarEvent::FocusChanged { focused } => Some(("focused", *focused)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    /// The section label and two rows in `states`, the first one current when `:selected` is.
    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let scroll = self
            .cell_scrolls
            .borrow_mut()
            .entry(id.clone())
            .or_insert_with(|| ScrollContainer::new(format!("{id}-scroll"), default_scrollbar_template(), cx))
            .clone();
        let nodes = vec![
            cell_node("section", SidebarNodeKind::Section, &cx.tr_message(msg_sidebar_section()), 0, false),
            cell_node(SELECTED, SidebarNodeKind::Item, &cx.tr_message(msg_sidebar_typography()), 1, true),
            cell_node("spacing", SidebarNodeKind::Item, &cx.tr_message(msg_sidebar_spacing()), 2, false),
        ];
        let model = SidebarPanelRenderModel {
            id: id.clone(),
            title: None,
            subtitle: None,
            header_nodes: Vec::new(),
            nodes,
            footer_nodes: Vec::new(),
            rail_nodes: Vec::new(),
            rail_footer_nodes: Vec::new(),
            rail_submenu: None,
            selected_id: Some(SELECTED.into()),
            collapsed: false,
            disclosure_icons: DisclosureIcons::default(),
        };
        let model = pinned_model(model, states);
        let panel = template(theme.clone()).render(model, &scroll, SidebarPanelTemplateHandlers::default(), window, cx);
        div().w(gpui::px(200.)).h(gpui::px(104.)).child(panel).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{TestAppContext, point, px};

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn sidebar_switches_language_with_open_branches_and_navigates_the_icon_rail() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "sidebar");
        let (sidebar, presentation) = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<SidebarSurface>().unwrap();
            (surface.sidebar(), surface.presentation.clone())
        });
        sidebar.update(cx, |sidebar, cx| sidebar.set_motion_enabled(false, cx));
        let select = |choice: &Choice, index, cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| choice.select(index, cx));
            cx.run_until_parked();
        };
        let selected =
            |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| sidebar.read(cx).selected_id().cloned().unwrap());
        let projects = cx.debug_bounds("sidebar-row-projects").unwrap();
        cx.simulate_click(projects.center(), Default::default());
        cx.run_until_parked();
        let child = cx.debug_bounds("sidebar-label-playground").unwrap();
        assert!(child.left() > cx.debug_bounds("sidebar-label-projects").unwrap().left());
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        let child = cx.debug_bounds("sidebar-label-playground").unwrap();
        assert!(child.right() < cx.debug_bounds("sidebar-label-projects").unwrap().right());
        cx.simulate_keystrokes("left enter");
        cx.run_until_parked();
        assert_eq!(selected(cx).as_ref(), "playground");
        // Skip the disabled row and reveal the measured row below the expanded subtree.
        cx.simulate_keystrokes("down left down down down");
        cx.run_until_parked();
        assert_eq!(selected(cx).as_ref(), "spacing");
        // The event log no longer drives frames while Properties is selected. Allow the
        // focus change to lay out the row, then measure the resulting scroll offset.
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let last = cx.debug_bounds("sidebar-row-spacing").unwrap();
        assert!(last.bottom() <= cx.debug_bounds("sidebar-row-settings").unwrap().top());
        cx.simulate_keystrokes("home down left enter right right");
        cx.run_until_parked();
        assert!(cx.debug_bounds("sidebar-row-playground").is_none());
        select(&presentation, 1, cx);
        assert_eq!(selected(cx).as_ref(), "playground");
        let rail = cx.debug_bounds("sidebar-row-projects").unwrap();
        cx.simulate_click(rail.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("sidebar-rail-menu").unwrap().right() <= rail.left());
        cx.simulate_keystrokes("end left");
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu-row-symbols").is_some());
        cx.update(|_, cx| crate::language::set_language(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("sidebar-rail-menu").unwrap().left() >= rail.right());
        cx.simulate_keystrokes("left right end enter");
        cx.run_until_parked();
        assert_eq!(selected(cx).as_ref(), "patterns");
        assert!(cx.debug_bounds("sidebar-rail-menu").is_none());
        cx.simulate_click(rail.center(), Default::default());
        cx.run_until_parked();
        let branch = cx.debug_bounds("menu-row-library").unwrap().center();
        cx.simulate_mouse_move(branch, None, Default::default());
        cx.run_until_parked();
        let symbol = cx.debug_bounds("menu-row-symbols").unwrap().center();
        cx.simulate_click(symbol, Default::default());
        cx.run_until_parked();
        assert_eq!(selected(cx).as_ref(), "symbols");
        let footer = cx.debug_bounds("sidebar-row-settings").unwrap();
        cx.simulate_click(footer.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(selected(cx).as_ref(), "settings");
    }

    #[test]
    fn localized_drag_moves_the_selected_item_by_id() {
        use gpui::MouseButton;
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "sidebar");
        let sidebar = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<SidebarSurface>().unwrap();
            let sidebar = surface.sidebar();
            crate::language::set_language(1, cx);
            sidebar
        });
        cx.run_until_parked();
        let start = cx.debug_bounds("sidebar-row-typography").unwrap().center();
        let end = cx.debug_bounds("sidebar-row-projects").unwrap().center();
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(point(start.x - px(12.), start.y), MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("sidebar-drag-preview").is_some());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let sidebar = sidebar.read(cx);
            assert_eq!(sidebar.selected_id().map(|s| s.as_ref()), Some(SELECTED));
            assert_eq!(sidebar.item_location(SELECTED).unwrap().parent_id.as_deref(), Some("projects"));
        });
    }

    #[test]
    fn the_sidebar_page_expands_skips_disabled_rows_and_pins_its_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "sidebar");
        let side = cx.update(|_, cx| page.read(cx).side());
        let sidebar = cx.update(|_, cx| side.read(cx).control_as::<SidebarSurface>().expect("a sidebar").sidebar());
        assert!(cx.update(|_, cx| side.read(cx).state_on("selected")), "a row starts current");

        let row = cx.debug_bounds("sidebar-row-typography").expect("first row");
        cx.simulate_click(row.center(), Default::default());
        cx.simulate_keystrokes("home down right down enter");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(sidebar.read(cx).selected_id().map(|id| id.as_ref()), Some("playground")));
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("Activate"), "activation is logged: {text}");

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("pressed", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("pressed") && pinned.has("selected"), "{pinned:?}");

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw sidebars");
    }
}

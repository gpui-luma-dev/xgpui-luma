//! The SDK tree view on the design surface page (issue #383). Its `.lss` (`tree_view`) styles a row: hover,
//! pressed, disabled, and `selected` for selected nodes. Design mode pins the picked states on every row
//! through the tree's theme; `:selected` keeps the selection, and without it no row is selected. A tree lays
//! out a virtualized list, so each State matrix cell is a small tree of its own, drawn in that cell's states.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, Hsla, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::tree_view::{
    StyledTreeView, ThemedTreeViewTemplate, TreeNode, TreeView, TreeViewBuilder, TreeViewEvent, TreeViewPalette,
    TreeViewScale, TreeViewTheme, TreeDropProposal, TreeDropPosition, TreeViewDragDrop, TreeViewSelectionMode,
};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::{InteractionState, MetricTokens};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::{Look, ColorVizLookExt};
use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages};
use xgpui_luma::prelude::Label;
use xgpui_luma_l10n::{L10nExt, Localizer};

/// The `.lss` states a row reads, and `focused` for the keyboard outline.
const STATES: [&str; 5] = ["hover", "pressed", "focused", "selected", "disabled"];

/// The live tree: folders and files, with ascenders and descenders.
pub(crate) fn nodes() -> Vec<TreeNode<()>> {
    vec![
        TreeNode::new("projects", "Projects", ())
            .children([
                TreeNode::new("budget", "Quarterly budget.xlsx", ()),
                TreeNode::new("playground", "Playground", ()).children([
                    TreeNode::new("display", "Display.svg", ()),
                    TreeNode::new("spacing", "Spacing.svg", ()),
                ]),
            ])
            .expanded(true),
        TreeNode::new("legacy", "Legacy photos", ()).children([TreeNode::new("holiday", "Holiday.jpg", ())]),
    ]
}

/// A matrix cell's tree: one folder, open, with two files.
fn cell_nodes() -> Vec<TreeNode<()>> {
    vec![
        TreeNode::new("projects", "Projects", ())
            .children([
                TreeNode::new("budget", "Quarterly budget.xlsx", ()),
                TreeNode::new("typography", "Typography.pdf", ()),
            ])
            .expanded(true),
    ]
}

pub(crate) fn display_label(id: &str, descriptions: bool) -> Label {
    use messages::*;
    let (title, description) = match id {
        "projects" => (msg_tree_projects(), msg_tree_projects_description()),
        "budget" => (msg_tree_budget(), msg_tree_budget_description()),
        "playground" => (msg_tree_playground(), msg_tree_playground_description()),
        "display" => (msg_tree_display(), msg_tree_display_description()),
        "spacing" => (msg_tree_spacing(), msg_tree_spacing_description()),
        "legacy" => (msg_tree_legacy(), msg_tree_legacy_description()),
        "holiday" => (msg_tree_holiday(), msg_tree_holiday_description()),
        "typography" => (msg_tree_typography(), msg_tree_typography_description()),
        _ => unreachable!("unknown workshop node"),
    };
    let label = Label::new(title);
    if descriptions {
        label.description(description)
    } else {
        label
    }
}

fn take_node(nodes: &mut Vec<TreeNode<()>>, id: &SharedString) -> Option<TreeNode<()>> {
    if let Some(index) = nodes.iter().position(|node| node.id == *id) {
        return Some(nodes.remove(index));
    }
    nodes.iter_mut().find_map(|node| take_node(&mut node.children, id))
}

fn children_of<'a>(
    nodes: &'a mut Vec<TreeNode<()>>,
    parent: Option<&SharedString>,
) -> Option<&'a mut Vec<TreeNode<()>>> {
    let Some(id) = parent else { return Some(nodes) };
    for node in nodes {
        if node.id == *id {
            return Some(&mut node.children);
        }
        if let Some(found) = children_of(&mut node.children, parent) {
            return Some(found);
        }
    }
    None
}

// Work on a snapshot so a failed move leaves every subtree intact.
pub(crate) fn drop_nodes(proposal: TreeDropProposal<()>, _: &mut Window, cx: &mut App) {
    if let Err(error) = proposal.validate(cx) {
        proposal.rejected(error, cx);
        return;
    }
    let Some(tree) = proposal.target() else { return };
    let location = proposal.location();
    if location.anchor_id.as_ref().is_some_and(|id| proposal.node_ids().contains(id)) {
        proposal.committed(false, cx);
        return;
    }
    let mut nodes = tree.read(cx).items().to_vec();
    let moving = proposal.node_ids().iter().map(|id| take_node(&mut nodes, id)).collect::<Option<Vec<_>>>();
    let Some(children) = children_of(&mut nodes, location.parent_id.as_ref()) else {
        proposal.rejected(cx.tr_message(crate::language::messages::msg_wss_reject_folder()), cx);
        return;
    };
    let index = match location.position {
        TreeDropPosition::Into => Some(children.len()),
        position => children
            .iter()
            .position(|node| Some(&node.id) == location.anchor_id.as_ref())
            .map(|index| index + usize::from(position == TreeDropPosition::After)),
    };
    let (Some(index), Some(moving)) = (index, moving) else {
        proposal.rejected(cx.tr_message(crate::language::messages::msg_wss_reject_file()), cx);
        return;
    };
    children.splice(index..index, moving);
    fn same_order(a: &[TreeNode<()>], b: &[TreeNode<()>]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id && same_order(&a.children, &b.children))
    }
    let changed = !same_order(&nodes, tree.read(cx).items());
    if changed {
        let result = tree.update(cx, |tree, cx| tree.replace_items(nodes, cx));
        if let Err(error) = result {
            proposal.rejected(error.to_string(), cx);
            return;
        }
    }
    proposal.committed(changed, cx);
}

/// The tree from a theme's `tree_view` control, every row in the picked states when some are pinned.
struct PinnedTreeTheme {
    base: StyledTreeView,
    pinned: Option<StateSet>,
}

impl PinnedTreeTheme {
    fn new(theme: Theme, pinned: Option<StateSet>) -> Self {
        Self { base: StyledTreeView::new(StyleBinding::new("tree_view", ThemeSource::Fixed(theme))), pinned }
    }

    fn state(&self, state: InteractionState) -> InteractionState {
        self.pinned.as_ref().map_or(state, StateSet::interaction)
    }
}

impl TreeViewTheme for PinnedTreeTheme {
    fn resolve_row(&self, state: InteractionState, selected: bool) -> TreeViewPalette {
        // A matrix cell's tree has no selection of its own: `:selected` draws on every row.
        let selected = self.pinned.as_ref().map_or(selected, |states| states.has("selected"));
        self.base.row(self.state(state), selected)
    }

    fn row_outline(&self, state: InteractionState) -> Option<Hsla> {
        self.base.outline(self.state(state))
    }

    fn metrics(&self) -> MetricTokens {
        MetricTokens::default()
    }

    fn resolve_scale(&self, scale_factor: f32) -> TreeViewScale {
        self.base.scale(scale_factor)
    }
}

fn template(theme: PinnedTreeTheme) -> Arc<ThemedTreeViewTemplate> {
    Arc::new(ThemedTreeViewTemplate::new(Arc::new(theme)))
}

/// The tree's size on the stage, at actual size.
const STAGE_SIZE: (f32, f32) = (300., 220.);

/// Gives the tree, which fills its parent, a size on the stage.
struct TreeHost {
    tree: TreeView<()>,
}

impl Render for TreeHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "workshop-tree-host".into()).size_full().child(self.tree.clone())
    }
}

pub(super) struct TreeViewSurface {
    tree: TreeView<()>,
    host: Entity<TreeHost>,
    content: Choice,
    descriptions: Rc<Cell<bool>>,
    /// Each matrix cell's tree, made with the theme last bound.
    cells: RefCell<HashMap<SharedString, TreeView<()>>>,
}

impl TreeViewSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let descriptions = Rc::new(Cell::new(true));
        let details = descriptions.clone();
        let content = Choice::new(
            "tree-view-content",
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["Label only", "Label + description"]),
            1,
            cx,
            move |side, index, cx| {
                details.set(index == 1);
                side.bind_control(cx);
                cx.notify();
            },
        );
        let details = descriptions.clone();
        let drag = TreeViewDragDrop::new(cx.entity_id(), drop_nodes)
            .drag_selected(true)
            .group_label(messages::msg_tree_moving);
        let tree = TreeViewBuilder::new("workshop-sdk-tree")
            .items(nodes())
            .display_label(move |id, _| display_label(id, details.get()))
            .aria_label(messages::msg_tree_files())
            .selection_mode(TreeViewSelectionMode::Extended)
            .scrollbar_template(look.scrollbar_template())
            .drag_drop(drag)
            .spawn(cx);
        cx.observe_global::<Localizer>(|side, cx| side.bind_control(cx)).detach();
        let host = cx.new(|_| TreeHost { tree: tree.clone() });
        super::group_surface::localize_options(
            &content,
            &[crate::language::messages::msg_wss_label_only, crate::language::messages::msg_wss_label_description],
            cx,
        );
        Box::new(Self { tree, host, content, descriptions, cells: RefCell::default() })
    }

    /// The SDK tree view, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn tree(&self) -> TreeView<()> {
        self.tree.clone()
    }
}

impl SurfaceControl for TreeViewSurface {
    fn title(&self) -> &'static str {
        "Tree View"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    fn design_options(&self) -> Option<AnyElement> {
        Some(self.content.clone().into_any_element())
    }

    /// The tree fills the size the stage gives it, which can be dragged.
    fn stage_width(&self) -> Option<f32> {
        Some(STAGE_SIZE.0)
    }

    fn stage_height(&self) -> Option<f32> {
        Some(STAGE_SIZE.1)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        // Design mode pins the picked states on the first row only; the others draw at rest (#397).
        let rows = pinned.and_then(|states| {
            self.tree.read(cx).items().first().map(|node| states.first_item_override(node.id.clone()))
        });
        let template = template(PinnedTreeTheme::new(theme, None));
        self.tree.update(cx, |tree, cx| {
            tree.set_template(template, cx);
            tree.set_item_state_override(rows, cx);
        });
        // Cells are remade in the new theme.
        self.cells.borrow_mut().clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.tree.update(cx, |tree, cx| tree.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    /// Whether a node is selected.
    fn lasting_states(&self, cx: &App) -> Vec<(&'static str, bool)> {
        vec![("selected", !self.tree.read(cx).selected_ids().is_empty())]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.tree, move |side: &mut ControlSide, _, event: &TreeViewEvent<()>, cx| {
            // Scrolling reports are noise.
            if matches!(event, TreeViewEvent::ScrollChanged { .. }) {
                return;
            }
            let state = match event {
                TreeViewEvent::ItemHoverChanged { hovered, .. } => Some(("hover", *hovered)),
                TreeViewEvent::FocusChanged { focused } => Some(("focused", *focused)),
                TreeViewEvent::SelectionChanged { selected_ids } => Some(("selected", !selected_ids.is_empty())),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    /// A folder and two files in `states`, every row selected when `:selected` is.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let tree = self
            .cells
            .borrow_mut()
            .entry(id.clone())
            .or_insert_with(|| {
                let theme = PinnedTreeTheme::new(theme.clone(), Some(states.clone()));
                let details = self.descriptions.get();
                TreeViewBuilder::new(id)
                    .items(cell_nodes())
                    .display_label(move |id, _| display_label(id, details))
                    .aria_label(messages::msg_tree_files())
                    .enabled(false)
                    .template(template(theme))
                    .spawn(cx)
            })
            .clone();
        div()
            .w(px(240.))
            .h(px(if self.descriptions.get() { 158. } else { 96. }))
            .child(tree)
            .into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Focusable, TestAppContext};

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn localized_rows_reflow_and_mirror_navigation_without_replacing_nodes() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "tree-view");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (tree, content) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<TreeViewSurface>().unwrap();
            (surface.tree(), surface.content.clone())
        });
        tree.update(cx, |tree, cx| tree.set_motion_enabled(false, cx));
        cx.run_until_parked();
        let root = cx.debug_bounds("tree-disclosure-projects").unwrap();
        let nested = cx.debug_bounds("tree-disclosure-playground").unwrap();
        assert!(nested.left() > root.left());
        let row = cx.debug_bounds("workshop-sdk-tree/node/budget").unwrap();
        cx.simulate_click(row.center(), Default::default());
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        let rtl_root = cx.debug_bounds("tree-disclosure-projects").unwrap();
        let rtl_nested = cx.debug_bounds("tree-disclosure-playground").unwrap();
        assert!(rtl_root.left() > row.center().x && rtl_nested.left() < rtl_root.left());
        cx.update(|_, cx| {
            let tree = tree.read(cx);
            assert!(tree.selected_ids().contains("budget"));
            assert_eq!(tree.items()[0].label.as_ref(), "Projects");
            assert_eq!(display_label("projects", true).resolve(cx).title.as_ref(), "المشاريع");
        });
        cx.simulate_keystrokes("down left left");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(tree.read(cx).active_node_id().unwrap().as_ref(), "display"));
        cx.simulate_keystrokes("right right");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(!tree.read(cx).is_expanded(&"playground".into()));
            assert!(tree.read(cx).is_expanded(&"projects".into()));
        });
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| content.select(0, cx));
        cx.run_until_parked();
        let compact = cx.debug_bounds("workshop-sdk-tree/node/budget").unwrap();
        assert!(compact.size.height < row.size.height);
        cx.update(|_, cx| assert!(tree.read(cx).selected_ids().contains("budget")));
    }

    #[test]
    fn drop_into_a_nested_folder_mirrors_the_target_and_preserves_selection() {
        for rtl in [false, true] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, "tree-view");
            let side = cx.update(|_, cx| page.read(cx).side());
            let tree = cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<TreeViewSurface>().unwrap();
                surface.tree()
            });
            tree.update(cx, |tree, cx| tree.set_motion_enabled(false, cx));
            cx.update(|_, cx| crate::language::set_language(usize::from(rtl), cx));
            cx.run_until_parked();
            let source = cx.debug_bounds("workshop-sdk-tree/node/budget").unwrap().center();
            let folder = cx.debug_bounds("workshop-sdk-tree/node/playground").unwrap();
            cx.simulate_click(source, Default::default());
            cx.simulate_mouse_down(source, gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_move(source + gpui::point(px(15.), px(0.)), gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_move(folder.center(), gpui::MouseButton::Left, Default::default());
            cx.run_until_parked();
            let zone = cx.debug_bounds("workshop-sdk-tree-playground-Into").unwrap();
            assert_eq!(zone.left() == folder.left(), rtl);
            assert_eq!(zone.right() == folder.right(), !rtl);
            cx.simulate_mouse_up(folder.center(), gpui::MouseButton::Left, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                let tree = tree.read(cx);
                let children = &tree.items()[0].children;
                assert_eq!(children.len(), 1);
                assert_eq!(children[0].children.last().unwrap().id.as_ref(), "budget");
                assert!(tree.selected_ids().contains("budget"));
            });
        }
    }

    #[test]
    fn the_tree_view_page_expands_selects_and_pins_its_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "tree-view");
        let side = cx.update(|_, cx| page.read(cx).side());
        let tree = cx.update(|_, cx| side.read(cx).control_as::<TreeViewSurface>().expect("a tree").tree());

        cx.update(|window, cx| tree.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("end right end space");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(tree.read(cx).is_expanded(&"legacy".into()));
            assert!(tree.read(cx).selected_ids().contains("holiday"));
        });
        assert!(cx.update(|_, cx| side.read(cx).state_on("selected")), "the page follows the selection");

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("pressed", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("pressed") && pinned.has("selected"), "{pinned:?}");

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw trees");
    }

    /// Design mode draws the picked states on the first row only; the others draw at rest, not disabled (#397).
    #[test]
    fn design_mode_pins_the_first_row_only() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "tree-view");
        let side = cx.update(|_, cx| page.read(cx).side());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("hover", cx));
        cx.run_until_parked();
        let theme = cx.update(|_, cx| side.read(cx).bound_theme());
        let styled = StyledTreeView::new(StyleBinding::new("tree_view", ThemeSource::Fixed(theme)));
        let hover = styled.row(InteractionState { hovered: true, ..Default::default() }, false).background;
        let hover = gpui::Background::from(hover.expect("a hovered row has a fill"));
        // Count the tree's quads only: elsewhere on the page a disabled control can share the hover gray.
        let host = cx.debug_bounds("workshop-tree-host").expect("the tree draws");
        let hovered = cx.update(|window, _| {
            let host = host.scale(window.scale_factor());
            window
                .painted_quads()
                .iter()
                .filter(|quad| quad.background == hover && host.contains(&quad.bounds.origin))
                .count()
        });
        assert_eq!(hovered, 1, "only the first row draws hovered");
    }

    /// A matrix cell's tree takes no input; its rows fade only when `:disabled` is picked (#397).
    #[test]
    fn cell_rows_fade_only_for_a_picked_disabled() {
        let theme = xgpui_luma::style::default_theme();
        let fade_lss =
            xgpui_luma::style::lss::Source::new("fade.lss", "tree_view { part root { :disabled { opacity = 0.5 } } }");
        let sheet = theme.stylesheet().with_source("app", fade_lss).expect("compiles");
        let theme = theme.with_stylesheet(&sheet).expect("binds");
        // The cell's own state: input off.
        let input_off = InteractionState { disabled: true, ..Default::default() };
        let fade = |pinned: Option<StateSet>| {
            PinnedTreeTheme::new(theme.clone(), pinned).resolve_row(input_off, false).opacity
        };
        assert_eq!(fade(None), 0.5, "a disabled row fades");
        assert_eq!(fade(Some(StateSet::new(["pressed"]))), 1.0, "input off in Design, but not :disabled");
        assert_eq!(fade(Some(StateSet::new(["disabled"]))), 0.5, "a picked :disabled fades");
    }
}

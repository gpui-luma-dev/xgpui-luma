//! The tree view as the app's look draws it, with drag and drop.
use std::sync::Arc;

use gpui::{Context, IntoElement, ParentElement, Styled, div, px};
use xgpui_luma::controls::tree_view::{TreeViewBuilder, TreeViewDragDrop, TreeViewSelectionMode};

use super::{row, sample};
use crate::custom_controls::kit::{CardSize, Gallery, Sample};
use crate::language::messages::*;
use crate::theme::{ColorVizLookExt, Look};
use crate::workshop::{drop_tree_nodes, tree_label, tree_nodes};

pub(crate) fn tree_view(look: &Arc<Look>, _index: usize, cx: &mut Context<Gallery>) -> Sample {
    let drag = TreeViewDragDrop::new(cx.entity_id(), drop_tree_nodes)
        .drag_selected(true)
        .group_label(msg_tree_moving);
    let tree = TreeViewBuilder::new("look-tree")
        .items(tree_nodes())
        .display_label(|id, _| tree_label(id, false))
        .aria_label(msg_tree_files())
        .selection_mode(TreeViewSelectionMode::Extended)
        .template(look.tree_view_template())
        .scrollbar_template(look.scrollbar_template())
        .drag_drop(drag)
        .spawn(cx);
    sample(msg_cc_look_tree_name, msg_cc_look_tree_sub, CardSize::WIDE, move |_, _| {
        row().child(div().w(px(300.)).h(px(150.)).child(tree.clone())).into_any_element()
    })
}

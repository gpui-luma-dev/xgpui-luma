//! Shared toolbar for the two editable canvases. The surface owns the persistent tool.
use gpui::{App, Context, KeyDownEvent, Modifiers};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupItem};
use xgpui_luma::interaction::surface::SurfaceTool;
use xgpui_luma_look_radix::Look;

use crate::{lab_controls::toggle_group, language::ui};

pub(super) type ToolPicker = ControlGroup<ControlGroupItem>;

pub(super) fn picker<V: 'static>(look: &Look, cx: &mut Context<V>, set_tool: fn(&mut V, SurfaceTool)) -> ToolPicker {
    toggle_group(look, "canvas-tools", look.size())
        .single_required()
        .aria_label(ui("Canvas tool"))
        .items([
            ControlGroupItem::new("pan").label(ui("Pan (H)")),
            ControlGroupItem::new("select").label(ui("Select (V)")),
        ])
        .on_selection_changed(cx, move |view, id, selected, _, cx| {
            if selected {
                set_tool(
                    view,
                    if id == "pan" {
                        SurfaceTool::Pan
                    } else {
                        SurfaceTool::Select
                    },
                );
                cx.notify();
            }
        })
        .spawn(cx)
}

pub(super) fn sync(picker: &ToolPicker, tool: Option<SurfaceTool>, cx: &mut App) {
    let id = match tool {
        Some(SurfaceTool::Pan) => "pan",
        Some(SurfaceTool::Select) => "select",
        None => return,
    };
    if picker.read(cx).selected_id().is_none_or(|selected| selected != id) {
        picker.update(cx, |group, cx| group.set_selected_ids([id], cx));
    }
}

pub(super) fn shortcut(event: &KeyDownEvent) -> Option<SurfaceTool> {
    if event.keystroke.modifiers != Modifiers::default() {
        return None;
    }
    match event.keystroke.key.as_str() {
        "h" => Some(SurfaceTool::Pan),
        "v" => Some(SurfaceTool::Select),
        _ => None,
    }
}

use std::time::Duration;

use gpui::{Context, Entity, Pixels, Window, div, prelude::*, px};
use lucide_svg_static::Icon;
use xgpui_luma::controls::{
    icon_button::IconButton,
    resizable_panels::{
        PanelHideMode, ResizablePanelSpec, ResizablePanels, ResizablePanelsEvent, ResizeCollapseBehavior,
        ResizeCollapseDirection, ResizeCollapseMode, ResizeHandleVisibility,
    },
};
use xgpui_luma::motion::{Easing, Transition};
use xgpui_luma_look_shadcn::{ShadcnLook, ShadcnSize};
use super::{ChatShell, sidebar, title_button};

const SIDEBAR_WIDTH: Pixels = px(340.);
const INSPECTOR_WIDTH: Pixels = px(280.);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Left,
    Right,
}

impl Side {
    fn panel(self, shell: &mut ChatShell) -> &mut SidePanel {
        match self {
            Self::Left => &mut shell.left,
            Self::Right => &mut shell.right,
        }
    }
}

pub(super) struct SidePanel {
    pub(super) panels: Entity<ResizablePanels>,
    pub(super) toggle: IconButton,
    pub(super) width: Pixels,
    pub(super) expanded_width: Pixels,
    index: usize,
    preview: bool,
}

impl SidePanel {
    pub(super) fn new(
        side: Side,
        content: ResizablePanelSpec,
        look: &ShadcnLook,
        window: &Window,
        cx: &mut Context<ChatShell>,
    ) -> Self {
        let (index, id, direction, initial) = match side {
            Side::Left => (0, "chat-panes", ResizeCollapseDirection::Left, SIDEBAR_WIDTH),
            Side::Right => (1, "chat-inspector-panes", ResizeCollapseDirection::Right, INSPECTOR_WIDTH),
        };
        let rows = match side {
            Side::Left => sidebar::navigation(look, cx),
            Side::Right => sidebar::inspector(look, cx),
        };
        let shell = cx.weak_entity();
        let edge = ResizablePanelSpec::new_render_with(move |cx| {
            // Anchor full-width rows to the moving seam while the pane clips them.
            let width = shell
                .upgrade()
                .map(|shell| {
                    let shell = shell.read(cx);
                    match side {
                        Side::Left => shell.left.expanded_width,
                        Side::Right => shell.right.expanded_width,
                    }
                })
                .unwrap_or(initial);
            div().relative().size_full().child(
                div()
                    .absolute()
                    .top_0()
                    .size_full()
                    .when(side == Side::Left, |content| content.right_0())
                    .when(side == Side::Right, |content| content.left_0())
                    .when(!cx.has_active_drag(), |content| content.min_w(width))
                    .px_2()
                    .pb_2()
                    .child(rows.clone()),
            )
        })
        .size(initial)
        .min(px(220.))
        .max(px(480.));
        let panels = look
            .with_size(ShadcnSize::Sm)
            .resizable_panels(id)
            .show_border(false)
            .motion(|motion| motion.extent = Transition::timed(Duration::from_millis(260), Easing::InOutCubic))
            .handle_visibility(ResizeHandleVisibility::Hover)
            .double_click_collapse(Some(ResizeCollapseBehavior::new(ResizeCollapseMode::Completely, direction)))
            .panels(match side {
                Side::Left => [edge, content],
                Side::Right => [content, edge],
            })
            .on_event(cx, move |shell, event, cx| side.panel(shell).on_panel_event(event, cx))
            .spawn(cx);

        if side == Side::Right {
            // Seed the inner split before first paint and settle the initial hide
            // immediately. The first user-triggered reveal still animates.
            panels.update(cx, |panels, cx| {
                let mut size = window.viewport_size();
                size.width -= SIDEBAR_WIDTH;
                panels.set_measured_size(size, cx);
                panels.hide_panel(index, PanelHideMode::Completely, cx);
                panels.set_motion_enabled(false, cx);
                panels.set_motion_enabled(true, cx);
            });
        }
        let (toggle_id, icon, label) = match side {
            Side::Left => ("chat-toggle", Icon::PanelLeft, "Toggle sidebar"),
            Side::Right => ("chat-inspector", Icon::PanelRight, "Toggle inspector"),
        };
        let toggle = title_button(toggle_id, look, move || icon)
            .on_hover_changed(cx, move |shell, hovered, cx| {
                let panel = side.panel(shell);
                if hovered && panel.width == px(0.) {
                    panel.preview = true;
                    panel.panels.update(cx, |panels, cx| panels.show_panel(index, cx));
                }
            })
            .on_activate(cx, move |shell, cx| {
                let panel = side.panel(shell);
                // Clicking a preview pins the already visible panel.
                if !std::mem::take(&mut panel.preview) {
                    panel
                        .panels
                        .update(cx, |panels, cx| panels.toggle_panel_hidden(index, PanelHideMode::Completely, cx));
                }
            })
            .spawn(cx);
        toggle.update(cx, |button, cx| button.set_aria_label(Some(label.into()), cx));
        Self {
            panels,
            toggle,
            index,
            width: if side == Side::Left { initial } else { px(0.) },
            expanded_width: initial,
            preview: false,
        }
    }

    fn on_panel_event(&mut self, event: &ResizablePanelsEvent, cx: &mut Context<ChatShell>) {
        match event {
            ResizablePanelsEvent::SizesChanged { sizes_px } => self.width = px(sizes_px[self.index]),
            ResizablePanelsEvent::ResizeEnded { sizes_px } => {
                if sizes_px[self.index] > 0. {
                    self.expanded_width = px(sizes_px[self.index]);
                } else {
                    self.preview = false;
                }
            }
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn dismiss(&mut self, cx: &mut Context<ChatShell>) {
        if std::mem::take(&mut self.preview) {
            self.panels.update(cx, |panels, cx| panels.hide_panel(self.index, PanelHideMode::Completely, cx));
        }
    }
}

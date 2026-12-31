use super::*;
use crate::style::{PartRead, lss::Resolved};
use std::{sync::Arc, time::Duration};
use gpui::{Bounds, HitboxBehavior, MouseExitEvent, MouseMoveEvent, Point, canvas};

impl SplitView {
    /// True while a transient reveal is active. [`Self::collapsed`] remains true until pinned.
    pub fn is_previewing(&self) -> bool {
        self.previewing
    }

    /// Change how a preview-enabled split allocates workspace space, including during a reveal.
    pub fn set_preview_mode(&mut self, mode: SplitViewPreviewMode, cx: &mut Context<Self>) {
        if self.model.preview_mode != Some(mode) {
            self.model.preview_mode = Some(mode);
            self.update_extents();
            cx.notify();
        }
    }

    fn style(&self) -> Arc<Resolved> {
        super::super::resolve_split_view(&self.model.theme.style(), self.model.enabled)
    }

    fn delay(&self, name: &str, explicit: Option<Duration>) -> Duration {
        explicit.unwrap_or_else(|| Duration::from_millis(self.style().root().number(name).round() as u64))
    }

    pub(super) fn edge_width(&self) -> Pixels {
        if self.model.edge == SplitViewEdgeTrigger::Off {
            return px(0.);
        }
        self.model.edge_width.unwrap_or_else(|| px(self.style().root().number("edge_width").max(0.)))
    }

    pub(super) fn cancel_preview_timers(&mut self) {
        self.edge_dwell = None;
        self.trigger_dwell = None;
        self.dismiss_timer = None;
    }

    /// Forward both hover changes from a titlebar button or another external trigger.
    /// Leaving before the styled delay cancels the reveal. Use [Self::preview] for immediate commands.
    pub fn set_preview_trigger_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.trigger_hovered = hovered;
        if !hovered {
            self.trigger_dwell = None;
            // The split receives pointer movement before the titlebar reports hover exit.
            if self.previewing && !self.pointer_in_preview && !cx.has_active_drag() {
                self.leave_preview(cx);
            }
            return;
        }
        self.dismiss_timer = None;
        self.edge_dwell = None;
        if self.previewing || self.trigger_dwell.is_some() || !self.can_preview(cx) {
            return;
        }
        let delay = self.delay("preview_delay", self.model.preview_delay);
        if delay.is_zero() {
            self.preview(cx);
            return;
        }
        self.trigger_dwell = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(delay).await;
            let _ = weak.update(cx, |this, cx| {
                this.trigger_dwell = None;
                this.preview(cx);
            });
        }));
    }

    fn leave_preview(&mut self, cx: &mut Context<Self>) {
        self.edge_dwell = None;
        if self.trigger_hovered || !self.previewing || self.dismiss_timer.is_some() {
            return;
        }
        let delay = self.delay("dismiss_delay", self.model.dismiss_delay);
        if delay.is_zero() {
            self.dismiss_preview(cx);
            return;
        }
        self.dismiss_timer = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(delay).await;
            let _ = weak.update(cx, |this, cx| {
                this.dismiss_timer = None;
                if !cx.has_active_drag() {
                    this.dismiss_preview(cx);
                }
            });
        }));
    }

    /// Temporarily reveal a closed sidebar without transferring keyboard focus.
    pub fn preview(&mut self, cx: &mut Context<Self>) {
        if self.can_preview(cx) {
            self.cancel_preview_timers();
            self.set_previewing(true, cx);
        }
    }

    fn can_preview(&self, cx: &App) -> bool {
        // A pointer click can deliver a hover notification as the pinned pane starts closing.
        self.model.preview_mode.is_some()
            && self.model.enabled
            && self.model.collapsed
            && !self.reserved.is_animating()
            && !cx.has_active_drag()
    }

    /// Cancel any pending reveal and dismiss an active preview. Pinned panes stay open.
    pub fn dismiss_preview(&mut self, cx: &mut Context<Self>) {
        self.cancel_preview_timers();
        self.set_previewing(false, cx);
    }

    pub(super) fn set_previewing(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.previewing == open {
            return;
        }
        self.previewing = open;
        self.pointer_in_preview = false;
        self.update_extents_for(!open && self.model.collapsed);
        cx.emit(SplitViewEvent::PreviewChanged { previewing: open });
        cx.notify();
    }

    pub(super) fn update_extents(&mut self) {
        self.update_extents_for(false);
    }

    fn update_extents_for(&mut self, exiting_preview: bool) {
        let pinned = !self.model.collapsed;
        let role = if pinned {
            "expand"
        } else if self.previewing {
            "preview_enter"
        } else if exiting_preview {
            "preview_exit"
        } else {
            "collapse"
        };
        let styled = if self.model.preview_mode.is_none() || self.override_extent {
            None
        } else {
            self.style().root().value(role).and_then(|v| v.as_motion()).map(|m| crate::style::transition(&m))
        };
        let motion = styled.as_ref().unwrap_or(&self.model.motion.profile().extent);
        let resize = self.previewing && self.model.preview_mode == Some(SplitViewPreviewMode::Resize);
        for (channel, open) in
            [(&mut self.transition, pinned || self.previewing), (&mut self.reserved, pinned || resize)]
        {
            let target = if open { 1. } else { 0. };
            if self.model.motion_enabled {
                channel.set_target_with(target, motion);
            } else {
                channel.snap_to(target);
            }
        }
    }

    // Hover leaves focus in the workspace or the titlebar, possibly outside this subtree.
    pub(super) fn watch_escape(&mut self, window: &Window, cx: &mut Context<Self>) {
        // Escape can also cancel a pending dwell before the first visible frame.
        if !self.model.enabled || !self.model.collapsed || self.model.preview_mode.is_none() {
            self.escape = None;
        } else if self.escape.is_none() {
            let owner = window.window_handle();
            self.escape = Some(cx.observe_keystrokes(move |this, event, window, cx| {
                if owner == window.window_handle() && event.keystroke.key == "escape" && !cx.has_active_drag() {
                    this.dismiss_preview(cx);
                }
            }));
        }
    }

    fn distance_from_edge(&self, bounds: Bounds<Pixels>, point: Point<Pixels>, cx: &App) -> Pixels {
        if self.model.sidebar_position.is_right(cx) {
            bounds.right() - point.x
        } else {
            point.x - bounds.left()
        }
    }

    fn hover_edge(&mut self, bounds: Bounds<Pixels>, width: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.edge.hovers() || self.trigger_dwell.is_some() {
            return;
        }
        let distance =
            self.distance_from_edge(bounds, window.mouse_position(), cx) - self.model.sidebar_collapsed_width;
        if distance < px(0.) || distance >= width {
            self.edge_dwell = None;
        } else if self.edge_dwell.is_none() {
            let delay = self.delay("edge_delay", self.model.edge_delay);
            if delay.is_zero() {
                self.preview(cx);
                return;
            }
            self.edge_dwell = Some(cx.spawn_in(window, async move |weak, cx| {
                cx.background_executor().timer(delay).await;
                let _ = weak.update_in(cx, |this, window, cx| {
                    this.edge_dwell = None;
                    let point = window.mouse_position();
                    let distance = this.distance_from_edge(bounds, point, cx) - this.model.sidebar_collapsed_width;
                    if bounds.contains(&point) && distance >= px(0.) && distance < this.edge_width() {
                        this.preview(cx);
                    }
                });
            }));
        }
    }

    // A non-blocking hitbox after the panes lets normal workspace events through. A
    // deferred popup above it occludes this hitbox, so moving into a menu keeps it open.
    pub(super) fn preview_input(&self, edge_width: Pixels, cx: &Context<Self>) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let weak = owner.clone();
                let hit = hitbox.id;
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }
                    let Some(entity) = weak.upgrade() else { return };
                    entity.update(cx, |this, cx| {
                        let inside = bounds.contains(&event.position);
                        this.pointer_in_preview = this.previewing
                            && inside
                            && this.distance_from_edge(bounds, event.position, cx) < this.effective_sidebar_width();
                        if event.pressed_button.is_some() || cx.has_active_drag() || (inside && !hit.is_hovered(window))
                        {
                            this.edge_dwell = None;
                            this.dismiss_timer = None;
                            return;
                        }
                        if !inside || this.previewing && !this.pointer_in_preview {
                            this.leave_preview(cx);
                        } else if this.previewing {
                            this.dismiss_timer = None;
                        } else {
                            this.hover_edge(bounds, edge_width, window, cx);
                        }
                    });
                });
                let weak = owner.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.capture()
                        && let Some(entity) = weak.upgrade()
                    {
                        entity.update(cx, |this, cx| {
                            this.cancel_preview_timers();
                            if this.previewing
                                && (!bounds.contains(&event.position)
                                    || hit.is_hovered(window)
                                        && this.distance_from_edge(bounds, event.position, cx)
                                            >= this.effective_sidebar_width())
                            {
                                this.dismiss_preview(cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseExitEvent, phase, _, cx| {
                    if phase.capture()
                        && event.pressed_button.is_none()
                        && !cx.has_active_drag()
                        && let Some(entity) = owner.upgrade()
                    {
                        entity.update(cx, |this, cx| {
                            this.trigger_dwell = None;
                            this.trigger_hovered = false;
                            this.pointer_in_preview = false;
                            this.leave_preview(cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}

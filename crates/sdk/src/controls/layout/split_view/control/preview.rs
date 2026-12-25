use super::*;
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

    /// Temporarily reveal a closed sidebar without transferring keyboard focus.
    pub fn preview(&mut self, cx: &mut Context<Self>) {
        // A pointer click can deliver a hover notification as the pinned pane starts closing.
        if self.model.preview_mode.is_some()
            && self.model.enabled
            && self.model.collapsed
            && !self.reserved.is_animating()
            && !cx.has_active_drag()
        {
            self.set_previewing(true, cx);
        }
    }

    /// Cancel any pending edge reveal and dismiss an active preview. Pinned panes stay open.
    pub fn dismiss_preview(&mut self, cx: &mut Context<Self>) {
        self.dwell = None;
        self.set_previewing(false, cx);
    }

    pub(super) fn set_previewing(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.previewing == open {
            return;
        }
        self.dwell = None;
        self.previewing = open;
        self.escape = None;
        self.update_extents();
        cx.emit(SplitViewEvent::PreviewChanged { previewing: open });
        cx.notify();
    }

    pub(super) fn update_extents(&mut self) {
        let pinned = !self.model.collapsed;
        let resize = self.previewing && self.model.preview_mode == Some(SplitViewPreviewMode::Resize);
        for (channel, open) in
            [(&mut self.transition, pinned || self.previewing), (&mut self.reserved, pinned || resize)]
        {
            let target = if open { 1. } else { 0. };
            if self.model.motion_enabled {
                channel.set_target(target);
            } else {
                channel.snap_to(target);
            }
        }
    }

    // Hover leaves focus in the workspace or the titlebar, possibly outside this subtree.
    pub(super) fn watch_escape(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.previewing && self.escape.is_none() {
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

    fn hover_edge(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(delay) = self.model.edge.delay() else { return };
        let distance =
            self.distance_from_edge(bounds, window.mouse_position(), cx) - self.model.sidebar_collapsed_width;
        if distance < px(0.) || distance >= self.model.edge_width {
            self.dwell = None;
        } else if self.dwell.is_none() {
            if delay.is_zero() {
                self.preview(cx);
                return;
            }
            self.dwell = Some(cx.spawn_in(window, async move |weak, cx| {
                cx.background_executor().timer(delay).await;
                let _ = weak.update_in(cx, |this, window, cx| {
                    this.dwell = None;
                    let point = window.mouse_position();
                    let distance = this.distance_from_edge(bounds, point, cx) - this.model.sidebar_collapsed_width;
                    if bounds.contains(&point) && distance >= px(0.) && distance < this.model.edge_width {
                        this.preview(cx);
                    }
                });
            }));
        }
    }

    // A non-blocking hitbox after the panes lets normal workspace events through. A
    // deferred popup above it occludes this hitbox, so moving into a menu keeps it open.
    pub(super) fn preview_input(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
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
                        if event.pressed_button.is_some() || cx.has_active_drag() || (inside && !hit.is_hovered(window))
                        {
                            this.dwell = None;
                            return;
                        }
                        if !inside
                            || this.previewing
                                && this.distance_from_edge(bounds, event.position, cx) >= this.effective_sidebar_width()
                        {
                            this.dismiss_preview(cx);
                        } else if !this.previewing {
                            this.hover_edge(bounds, window, cx);
                        }
                    });
                });
                let weak = owner.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.capture()
                        && let Some(entity) = weak.upgrade()
                    {
                        entity.update(cx, |this, cx| {
                            this.dwell = None;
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
                        entity.update(cx, |this, cx| this.dismiss_preview(cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}

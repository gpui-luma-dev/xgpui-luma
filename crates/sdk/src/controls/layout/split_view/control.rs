use gpui::{
    App, ClickEvent, Context, FocusHandle, Focusable, DragMoveEvent, EventEmitter, IntoElement, MouseDownEvent,
    MouseUpEvent, Pixels, Render, SharedString, Window, div, prelude::*, px,
};

use super::{
    model::{PaneRender, SplitViewModel, clamp_sidebar_width, effective_sidebar_width},
    template::SplitViewTemplateHandlers,
    SplitViewBuilder, SplitViewRenderModel, SplitViewPosition, SplitViewPreviewLayout, SplitViewPreviewMode,
    SplitViewEdgeTrigger,
};
use crate::motion::VisualTransition;
use std::rc::Rc;

mod preview;

#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum SplitViewEvent {
    ResizeStarted,
    SidebarWidthChanged {
        width: Pixels,
    },
    ResizeEnded {
        width: Pixels,
    },
    CollapsedChanged {
        collapsed: bool,
    },
    SeparatorHoverChanged {
        hovered: bool,
    },
    /// Temporary reveals do not change the persistent collapse state.
    PreviewChanged {
        previewing: bool,
    },
}

#[derive(Clone, Debug)]
pub struct SplitViewSeparatorDrag {
    pub(crate) id: SharedString,
}

impl SplitViewSeparatorDrag {
    pub(crate) fn new(id: SharedString) -> Self {
        Self { id }
    }
}

impl Render for SplitViewSeparatorDrag {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

struct ResizeSession {
    right: bool,
    start_x: Pixels,
    start_width: Pixels,
    moved: bool,
}

pub struct SplitView {
    model: SplitViewModel,
    separator_hovered: bool,
    separator_focus: FocusHandle,
    available_width: Option<Pixels>,
    drag: Option<ResizeSession>,
    suppress_next_separator_click: bool,
    transition: VisualTransition,
    // Visible extent can advance independently of the space reserved for the sidebar.
    reserved: VisualTransition,
    previewing: bool,
    override_extent: bool,
    edge_dwell: Option<gpui::Task<()>>,
    trigger_dwell: Option<gpui::Task<()>>,
    trigger_hovered: bool,
    pointer_in_preview: bool,
    dismiss_timer: Option<gpui::Task<()>>,
    escape: Option<gpui::Subscription>,
}

impl EventEmitter<SplitViewEvent> for SplitView {}

impl SplitView {
    const DRAG_CLICK_SUPPRESS_THRESHOLD_PX: f32 = 2.0;

    #[allow(clippy::new_ret_no_self)]
    pub fn new(id: impl Into<SharedString>) -> SplitViewBuilder {
        SplitViewBuilder::new(id)
    }

    crate::motion_snapshot!(super::SplitViewMotion, model.motion);

    pub(crate) fn from_builder(builder: SplitViewBuilder, cx: &mut Context<Self>) -> Self {
        let mut builder = builder;
        // Look factories pass the legacy shared extent even when untouched. Only
        // an authored look transition or an instance edit supersedes the four LSS roles.
        let motion = &mut builder.model.motion;
        let override_extent =
            motion.has_edits() || !motion.profile().extent.same_definition(&super::SplitViewMotion::default().extent);
        motion.freeze();
        let definition = motion.profile().extent.clone();
        let initial_progress = if builder.model.collapsed { 0.0 } else { 1.0 };
        Self {
            model: builder.model,
            separator_hovered: false,
            separator_focus: cx.focus_handle().tab_stop(true),
            available_width: None,
            drag: None,
            suppress_next_separator_click: false,
            reserved: VisualTransition::with_transition(initial_progress, definition.clone()),
            transition: VisualTransition::with_transition(initial_progress, definition),
            previewing: false,
            override_extent,
            edge_dwell: None,
            trigger_dwell: None,
            trigger_hovered: false,
            pointer_in_preview: false,
            dismiss_timer: None,
            escape: None,
        }
    }

    /// Configured placement, before resolving the current reading direction.
    pub fn sidebar_position(&self) -> SplitViewPosition {
        self.model.sidebar_position
    }

    /// Change the side in place, preserving the expanded width and collapse state.
    pub fn set_sidebar_position(&mut self, position: SplitViewPosition, cx: &mut Context<Self>) {
        if self.model.sidebar_position != position {
            self.cancel_preview_timers();
            self.model.sidebar_position = position;
            self.cancel_mirrored_drag(cx);
            cx.notify();
        }
    }

    /// Preferred expanded width, retained when the parent temporarily shrinks.
    pub fn sidebar_width(&self) -> Pixels {
        self.model.sidebar_width
    }

    pub fn effective_sidebar_width(&self) -> Pixels {
        let (_, max) = self.width_limits();
        effective_sidebar_width(
            self.model.collapsed && !self.previewing,
            self.model.sidebar_width,
            self.model.sidebar_collapsed_width,
        )
        .min(max)
    }

    fn width_limits(&self) -> (Pixels, Pixels) {
        let max = self.available_width.map_or(self.model.sidebar_max_width, |width| {
            (width - self.model.content_min_width).max(px(0.)).min(self.model.sidebar_max_width)
        });
        (self.model.sidebar_min_width.min(max), max)
    }

    /// Whether the sidebar is unpinned. A preview leaves this value unchanged.
    pub fn collapsed(&self) -> bool {
        self.model.collapsed
    }

    pub fn separator_visibility(&self) -> super::SplitViewSeparatorVisibility {
        self.model.separator_visibility
    }

    pub fn set_separator_visibility(
        &mut self,
        visibility: super::SplitViewSeparatorVisibility,
        cx: &mut Context<Self>,
    ) {
        if self.model.separator_visibility == visibility {
            return;
        }

        self.model.separator_visibility = visibility;
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: std::sync::Arc<dyn super::theme::SplitViewTheme>, cx: &mut Context<Self>) {
        if std::sync::Arc::ptr_eq(&self.model.theme, &theme) {
            cx.notify();
            return;
        }

        self.model.theme = theme;
        cx.notify();
    }

    pub fn set_template(&mut self, template: std::sync::Arc<dyn super::SplitViewTemplate>, cx: &mut Context<Self>) {
        self.model.template = template;
        cx.notify();
    }

    pub fn set_panes(&mut self, sidebar: PaneRender, content: PaneRender, cx: &mut Context<Self>) {
        self.model.sidebar = Rc::new(move |_| sidebar());
        self.model.content = Rc::new(move |_| content());
        cx.notify();
    }

    /// Set the width. Silent, like every setter: events report what the user or a command did.
    pub fn set_sidebar_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        self.change_sidebar_width(width, false, cx);
    }

    fn change_sidebar_width(&mut self, width: Pixels, emit: bool, cx: &mut Context<Self>) {
        let width = clamp_sidebar_width(width, self.model.sidebar_min_width, self.model.sidebar_max_width);
        if (self.model.sidebar_width.as_f32() - width.as_f32()).abs() <= f32::EPSILON {
            return;
        }

        self.model.sidebar_width = width;
        if emit {
            cx.emit(SplitViewEvent::SidebarWidthChanged { width });
        }
        cx.notify();
    }

    /// Set the persistent state without emitting `CollapsedChanged`. Ends an active preview.
    pub fn set_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        self.change_collapsed(collapsed, false, cx);
    }

    fn change_collapsed(&mut self, collapsed: bool, emit: bool, cx: &mut Context<Self>) {
        self.cancel_preview_timers();
        let changed = self.model.collapsed != collapsed;
        if !changed && !self.previewing {
            return;
        }

        self.finish_drag(false, cx);
        self.model.collapsed = collapsed;
        if self.previewing {
            self.set_previewing(false, cx);
        } else {
            self.update_extents();
        }
        self.separator_hovered = false;
        self.suppress_next_separator_click = false;
        if emit && changed {
            cx.emit(SplitViewEvent::CollapsedChanged { collapsed });
        }
        cx.notify();
    }

    /// Pin a closed or previewing sidebar, or close a pinned one.
    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.change_collapsed(!self.model.collapsed, true, cx);
    }

    pub fn motion_enabled(&self) -> bool {
        self.model.motion_enabled
    }

    pub fn set_motion_enabled(&mut self, motion_enabled: bool, cx: &mut Context<Self>) {
        if self.model.motion_enabled == motion_enabled {
            return;
        }

        self.model.motion_enabled = motion_enabled;
        self.update_extents();
        cx.notify();
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.model.enabled == enabled {
            return;
        }

        self.model.enabled = enabled;
        if !enabled {
            self.dismiss_preview(cx);
            self.finish_drag(false, cx);
            if self.separator_hovered {
                cx.emit(SplitViewEvent::SeparatorHoverChanged { hovered: false });
            }
            self.separator_hovered = false;
            self.suppress_next_separator_click = false;
        }
        cx.notify();
    }

    fn render_model(&self, cx: &App) -> SplitViewRenderModel<'_> {
        let (min, max) = self.width_limits();
        // Give flex layout the preferred width so it can recover immediately when the parent grows.
        let width = if self.model.preview_mode.is_some() || self.model.content_min_width > px(0.) {
            self.model.sidebar_width.min(max)
        } else {
            self.model.sidebar_width
        };
        let collapsed_width = self.model.sidebar_collapsed_width.min(max);
        SplitViewRenderModel {
            sidebar_on_right: self.model.sidebar_position.is_right(cx),
            sidebar_min_width: min,
            sidebar_max_width: max,
            separator_focus: Some(&self.separator_focus),
            separator_aria_label: self.model.separator_aria_label.as_ref().map(|label| label.resolve(cx)),
            id: &self.model.id,
            sidebar_width: self.model.sidebar_width,
            sidebar_collapsed_width: self.model.sidebar_collapsed_width,
            effective_sidebar_width: self.transition.interpolate_pixels(collapsed_width, width),
            collapsed: self.model.collapsed,
            resizable: self.model.resizable,
            enabled: self.model.enabled,
            separator_hovered: self.separator_hovered,
            separator_visibility: self.model.separator_visibility,
            theme: &self.model.theme,
            separator_color_override: self.model.separator_color_override,
            separator_hover_color_override: self.model.separator_hover_color_override,
        }
    }

    fn template_handlers(&self, cx: &mut Context<Self>) -> SplitViewTemplateHandlers {
        SplitViewTemplateHandlers {
            available_width: Rc::new(cx.listener(|view, width: &Pixels, window, cx| {
                if view.available_width != Some(*width) {
                    view.available_width = Some(*width);
                    if view.model.preview_mode.is_some() || view.model.content_min_width > px(0.) {
                        cx.notify();
                    }
                    window.request_animation_frame();
                }
            })),
            separator_resize: Rc::new(cx.listener(Self::handle_separator_resize)),
            separator_hover: Box::new(cx.listener(Self::handle_separator_hover)),
            separator_mouse_down: Box::new(cx.listener(Self::handle_separator_mouse_down)),
            separator_click: Box::new(cx.listener(Self::handle_separator_click)),
            mouse_up: Box::new(cx.listener(Self::handle_mouse_up)),
            mouse_up_out: Box::new(cx.listener(Self::handle_mouse_up_out)),
            drag_move: Box::new(cx.listener(Self::handle_drag_move)),
        }
    }

    fn handle_separator_hover(&mut self, hovered: &bool, _window: &mut Window, cx: &mut Context<Self>) {
        if self.separator_hovered == *hovered {
            return;
        }

        self.separator_hovered = *hovered;
        cx.emit(SplitViewEvent::SeparatorHoverChanged { hovered: *hovered });
        cx.notify();
    }

    fn handle_separator_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }
        self.separator_focus.focus(window, cx);
        if self.model.double_click && !self.model.collapsed && event.click_count == 2 {
            self.toggle_collapsed(cx);
            self.suppress_next_separator_click = true;
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        self.suppress_next_separator_click = false;
        if self.model.resizable && !self.model.collapsed {
            self.drag = Some(ResizeSession {
                right: self.model.sidebar_position.is_right(cx),
                start_x: event.position.x,
                start_width: self.effective_sidebar_width(),
                moved: false,
            });
        }
        cx.notify();
    }

    fn handle_separator_click(&mut self, event: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled {
            return;
        }
        if std::mem::take(&mut self.suppress_next_separator_click) && matches!(event, ClickEvent::Mouse(_)) {
            return;
        }
        if matches!(event, ClickEvent::Mouse(_))
            && (self.model.double_click && !self.model.collapsed
                || self.model.collapsed && self.model.preview_mode.is_some() && !self.model.edge.clicks())
        {
            return;
        }
        self.toggle_collapsed(cx);
    }

    // A keyboard or accessibility command is a single completed resize.
    fn handle_separator_resize(&mut self, width: &Pixels, _: &mut Window, cx: &mut Context<Self>) {
        if !self.model.enabled || !self.model.resizable || self.model.collapsed || self.drag.is_some() {
            return;
        }
        let (min, max) = self.width_limits();
        let width = clamp_sidebar_width(*width, min, max);
        if width == self.effective_sidebar_width() {
            return;
        }
        cx.emit(SplitViewEvent::ResizeStarted);
        self.change_sidebar_width(width, true, cx);
        cx.emit(SplitViewEvent::ResizeEnded { width: self.model.sidebar_width });
    }

    fn cancel_mirrored_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.as_ref().is_some_and(|drag| drag.right != self.model.sidebar_position.is_right(cx)) {
            self.finish_drag(true, cx);
        }
    }

    fn handle_drag_move(
        &mut self,
        event: &DragMoveEvent<SplitViewSeparatorDrag>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.drag(cx).id != self.model.id {
            return;
        }
        self.cancel_mirrored_drag(cx);
        let (min, max) = self.width_limits();
        let Some(drag) = &mut self.drag else {
            return;
        };
        let delta = event.event.position.x - drag.start_x;
        if !drag.moved {
            if delta.abs() < px(Self::DRAG_CLICK_SUPPRESS_THRESHOLD_PX) {
                return;
            }
            drag.moved = true;
            cx.emit(SplitViewEvent::ResizeStarted);
        }
        let width = if drag.right {
            drag.start_width - delta
        } else {
            drag.start_width + delta
        };
        self.change_sidebar_width(clamp_sidebar_width(width, min, max), true, cx);
    }

    fn finish_drag(&mut self, suppress_click: bool, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take()
            && drag.moved
        {
            self.suppress_next_separator_click = suppress_click;
            cx.emit(SplitViewEvent::ResizeEnded { width: self.model.sidebar_width });
            cx.notify();
        }
    }

    fn handle_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.finish_drag(true, cx);
    }

    fn handle_mouse_up_out(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.finish_drag(false, cx);
    }
}

impl Focusable for SplitView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.separator_focus.clone()
    }
}

impl Render for SplitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let was_animating = self.transition.is_animating() || self.reserved.is_animating();
        self.reserved.sync();
        self.watch_escape(window, cx);
        self.transition.sync();
        if self.transition.is_animating() {
            self.transition.schedule_frame(window, cx);
        } else {
            self.reserved.schedule_frame(window, cx);
        }
        if was_animating {
            // Defer invalidation until the current layout is committed.
            let id = cx.entity_id();
            cx.defer(move |cx| cx.notify(id));
        }
        self.cancel_mirrored_drag(cx);
        let sidebar = (self.model.sidebar)(cx);
        let content = (self.model.content)(cx);
        let template = self.model.template.clone();
        let model = self.render_model(cx);
        let handlers = self.template_handlers(cx);

        let width = model.sidebar_width.min(model.sidebar_max_width);
        let collapsed_width = model.sidebar_collapsed_width.min(model.sidebar_max_width);
        let layout = self.model.preview_mode.map(|_| SplitViewPreviewLayout {
            reserved_width: self.reserved.interpolate_pixels(collapsed_width, width),
            expanded_width: width,
            previewing: self.previewing,
            edge_width: self.edge_width(),
            edge_click: self.model.edge.clicks(),
        });
        let mut root = div().relative().size_full().child(template.render_with_layout(
            &model,
            layout,
            (sidebar, content),
            handlers,
            window,
            cx,
        ));
        if let Some(layout) = layout
            && model.enabled
            && model.collapsed
        {
            root = root.child(self.preview_input(layout.edge_width, cx));
        }
        root.into_any_element()
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use super::super::template::accessible_separator;
    use crate::infra::label::UiText;
    use crate::infra::popup_placement::{set_layout_direction, layout_direction, LayoutDirection::*};
    use gpui::{
        TestAppContext, Element,
        accesskit::{Action, Node, Orientation},
    };

    use gpui::MouseButton;
    use std::time::Duration;

    #[test]
    fn edge_dwell_cancels_and_preview_keeps_focus_until_pin_or_dismissal() {
        let dwell = Duration::from_millis(200);
        for (side, mode) in [
            (SplitViewPosition::Left, SplitViewPreviewMode::Overlay),
            (SplitViewPosition::Right, SplitViewPreviewMode::Resize),
        ] {
            let mut app = TestAppContext::single();
            let focus = app.update(|cx| cx.focus_handle());
            let workspace_focus = focus.clone();
            let (split, cx) = app.add_window_view(|window, cx| {
                window.activate_window();
                SplitView::from_builder(
                    SplitView::new("reveal")
                        .motion_enabled(false)
                        .collapsed(true)
                        .sidebar_position(side)
                        .sidebar_width(px(260.))
                        .preview_mode(mode)
                        .edge_trigger(SplitViewEdgeTrigger::Both)
                        .edge_delay(dwell)
                        .edge_width(px(9.))
                        .sidebar(|| div().size_full().debug_selector(|| "nav".into()))
                        .content(move || {
                            div().size_full().track_focus(&workspace_focus).debug_selector(|| "workspace".into())
                        }),
                    cx,
                )
            });
            cx.run_until_parked();
            cx.update(|window, cx| focus.focus(window, cx));
            let closed = cx.debug_bounds("workspace").unwrap();
            let edge = cx.debug_bounds("split-view-separator").unwrap();
            assert_eq!(edge.size.width, px(9.));
            assert_eq!(edge.left() == closed.left(), side == SplitViewPosition::Left);
            let outside = closed.center();
            let hover = |cx: &mut gpui::VisualTestContext| {
                cx.simulate_mouse_move(edge.center(), None, Default::default());
                cx.run_until_parked();
                cx.executor().advance_clock(dwell);
                cx.run_until_parked();
            };
            cx.simulate_mouse_move(edge.center(), None, Default::default());
            cx.run_until_parked();
            cx.executor().advance_clock(dwell / 2);
            assert!(cx.debug_bounds("nav").is_none());
            cx.simulate_mouse_move(outside, None, Default::default());
            cx.executor().advance_clock(dwell);
            cx.run_until_parked();
            assert!(cx.debug_bounds("nav").is_none());
            for dismiss in ["escape", "outside", "pin"] {
                hover(cx);
                let nav = cx.debug_bounds("nav").expect("dwell reveals sidebar");
                assert_eq!(nav.size.width, px(260.));
                let workspace = cx.debug_bounds("workspace").unwrap();
                if mode == SplitViewPreviewMode::Overlay {
                    assert_eq!(workspace, closed);
                } else {
                    assert_eq!(workspace.size.width, closed.size.width - nav.size.width);
                }
                assert!(cx.update(|window, _| focus.is_focused(window)));
                cx.simulate_mouse_move(nav.center(), None, Default::default());
                cx.simulate_mouse_move(outside, MouseButton::Left, Default::default());
                assert!(cx.update(|_, cx| split.read(cx).is_previewing()));
                match dismiss {
                    "escape" => cx.simulate_keystrokes("escape"),
                    "outside" => cx.simulate_click(outside, Default::default()),
                    _ => cx.simulate_click(edge.center(), Default::default()),
                }
                cx.run_until_parked();
                assert!(!cx.update(|_, cx| split.read(cx).is_previewing()), "{dismiss}");
                assert_eq!(cx.debug_bounds("nav").is_some(), dismiss == "pin");
            }
            assert_eq!(cx.debug_bounds("workspace").unwrap().size.width, closed.size.width - px(260.));
        }
    }

    #[test]
    fn lss_selects_each_extent_and_a_shared_motion_edit_takes_precedence() {
        use crate::style::{
            StyleBinding,
            lss::{Motion, Overrides, PartId, Prop},
        };
        use super::super::StyledSplitViewTheme;
        let app = TestAppContext::single();
        app.update(|cx| {
            let split = SplitView::new("styled")
                .motion_defaults(super::super::SplitViewMotion::default())
                .preview_mode(SplitViewPreviewMode::Overlay)
                .spawn(cx);
            split.update(cx, |split, cx| {
                let sample = |split: &mut SplitView, duration_ms, quarter: f32| {
                    let channel = &mut split.transition;
                    let duration = Duration::from_millis(duration_ms);
                    // Sampling before halfway distinguishes symmetric easing curves.
                    channel.elapse_for_test(duration / 4);
                    assert!(channel.sync());
                    assert!((channel.progress() - quarter).abs() < 0.001);
                    channel.elapse_for_test(duration);
                    assert!(!channel.sync());
                    split.reserved.finish();
                };
                split.set_collapsed(true, cx);
                sample(split, 320, 0.875);
                split.preview(cx);
                sample(split, 230, 0.4375);
                split.dismiss_preview(cx);
                sample(split, 260, 0.5625);
                split.toggle_collapsed(cx);
                sample(split, 290, 0.125);
            });

            let legacy = SplitView::new("legacy").collapsed(true).spawn(cx);
            legacy.update(cx, |split, cx| {
                split.toggle_collapsed(cx);
                split.transition.elapse_for_test(Duration::from_millis(200));
                assert!(!split.transition.sync(), "non-preview hosts keep their existing motion");
            });

            let overrides = Overrides::new().set(PartId::ROOT, Prop::new("preview_enter"), Motion::Instant).set(
                PartId::ROOT,
                Prop::new("edge_width"),
                17.0_f32,
            );
            let themed = || {
                SplitView::new("override")
                    .theme(std::sync::Arc::new(StyledSplitViewTheme::new(
                        StyleBinding::sdk("split_view").with_overrides(&overrides),
                    )))
                    .edge_trigger(SplitViewEdgeTrigger::Both)
                    .collapsed(true)
                    .preview_mode(SplitViewPreviewMode::Overlay)
            };
            themed().spawn(cx).update(cx, |split, cx| {
                assert_eq!(split.edge_width(), px(17.));
                split.preview(cx);
                assert_eq!(split.transition.progress(), 1.);
            });
            themed()
                .edge_width(px(7.))
                .motion(|m| m.extent = Default::default())
                .spawn(cx)
                .update(cx, |split, cx| {
                    assert_eq!(split.edge_width(), px(7.));
                    split.preview(cx);
                    assert!(split.transition.is_animating());
                });
        });
    }

    #[test]
    fn trigger_dwell_and_dismissal_cancel_on_pointer_return_or_pin() {
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_, cx| {
            SplitView::from_builder(
                SplitView::new("trigger")
                    .collapsed(true)
                    .motion_enabled(false)
                    .preview_mode(SplitViewPreviewMode::Overlay)
                    .preview_delay(Duration::from_millis(50))
                    .dismiss_delay(Duration::from_millis(70))
                    .content(|| div().size_full().debug_selector(|| "workspace".into())),
                cx,
            )
        });
        cx.run_until_parked();
        let outside = cx.debug_bounds("workspace").unwrap().center();
        let inside = gpui::point(px(20.), outside.y);
        let advance = |cx: &mut gpui::VisualTestContext, ms, expected| {
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(ms));
            cx.run_until_parked();
            assert_eq!(cx.update(|_, cx| view.read(cx).is_previewing()), expected);
        };
        let trigger = |cx: &mut gpui::VisualTestContext, hovered| {
            cx.update(|_, cx| view.update(cx, |split, cx| split.set_preview_trigger_hovered(hovered, cx)));
        };
        trigger(cx, true);
        advance(cx, 49, false);
        trigger(cx, false);
        advance(cx, 70, false);
        trigger(cx, true);
        advance(cx, 20, false);
        cx.simulate_keystrokes("escape");
        advance(cx, 50, false);
        trigger(cx, true);
        advance(cx, 50, true);
        trigger(cx, false);
        cx.simulate_mouse_move(outside, None, Default::default());
        advance(cx, 69, true);
        cx.simulate_mouse_move(inside, None, Default::default());
        advance(cx, 70, true);
        cx.simulate_mouse_move(outside, None, Default::default());
        advance(cx, 70, false);
        trigger(cx, true);
        advance(cx, 10, false);
        cx.update(|_, cx| {
            view.update(cx, |split, cx| {
                split.toggle_collapsed(cx);
                split.toggle_collapsed(cx);
            })
        });
        advance(cx, 70, false);
    }

    #[test]
    fn pin_and_reverse_do_not_restart_the_visible_sidebar() {
        let app = TestAppContext::single();
        app.update(|cx| {
            let split = SplitView::new("animated")
                .collapsed(true)
                .preview_mode(SplitViewPreviewMode::Overlay)
                .motion(|motion| {
                    motion.extent =
                        crate::motion::Transition::timed(Duration::from_millis(200), crate::motion::Easing::Linear)
                })
                .spawn(cx);
            split.update(cx, |split, cx| {
                split.preview(cx);
                split.transition.elapse_for_test(Duration::from_millis(100));
                split.transition.sync();
                let halfway = split.transition.progress();
                assert!(halfway > 0. && halfway < 1.);
                assert_eq!(split.reserved.progress(), 0.);
                split.dismiss_preview(cx);
                split.preview(cx);
                assert_eq!(split.transition.progress(), halfway);
                split.transition.finish();
                split.toggle_collapsed(cx);
                assert_eq!(split.transition.progress(), 1.);
                assert!(!split.transition.is_animating());
                assert!(split.reserved.is_animating());
                split.toggle_collapsed(cx);
                split.set_motion_enabled(false, cx);
                assert_eq!(split.transition.progress(), 0.);
                assert_eq!(split.reserved.progress(), 0.);
            });
        });
    }

    fn info(split: &SplitView, cx: &mut Context<SplitView>) -> Node {
        let element = accessible_separator(
            div().id("separator"),
            &split.render_model(cx),
            split.template_handlers(cx).separator_resize,
        );
        let mut node = Node::new(element.a11y_role().unwrap());
        element.write_a11y_info(&mut node);
        node
    }

    #[test]
    fn separator_resolves_name_and_range_and_only_advertises_available_actions() {
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_, cx| {
            SplitView::from_builder(
                SplitView::new("internal-id")
                    .motion_enabled(false)
                    .sidebar_min_width(px(100.))
                    .sidebar_max_width(px(400.))
                    .sidebar_width(px(240.))
                    .sidebar_collapsed_width(px(40.))
                    .separator_aria_label(UiText::localized(|cx| match layout_direction(cx) {
                        LeftToRight => "Projects".into(),
                        RightToLeft => "المشاريع".into(),
                    })),
                cx,
            )
        });
        cx.run_until_parked();
        for (dir, name) in [(LeftToRight, "Projects"), (RightToLeft, "المشاريع")] {
            view.update(cx, |split, cx| {
                set_layout_direction(dir, cx);
                let node = info(split, cx);
                assert_eq!(node.role(), gpui::Role::Splitter);
                assert_eq!(node.orientation(), Some(Orientation::Vertical));
                assert_eq!(node.label(), Some(name));
                assert_eq!(node.is_expanded(), Some(true));
                assert_eq!(node.numeric_value(), Some(240.));
                assert_eq!(node.min_numeric_value(), Some(100.));
                assert_eq!(node.max_numeric_value(), Some(400.));
                assert_eq!(node.numeric_value_step(), Some(10.));
                for action in [Action::Focus, Action::Increment, Action::Decrement, Action::SetValue] {
                    assert!(node.supports_action(action));
                }
                split.set_collapsed(true, cx);
            });
            cx.run_until_parked();
            let divider = cx.debug_bounds("split-view-separator").unwrap();
            let width = cx.update(|window, _| window.viewport_size().width);
            assert_eq!(
                if dir == LeftToRight {
                    divider.left()
                } else {
                    width - divider.right()
                },
                px(40.)
            );
            view.update(cx, |split, cx| {
                let node = info(split, cx);
                assert_eq!(node.is_expanded(), Some(false));
                assert_eq!(node.numeric_value(), Some(40.));
                assert!(!node.supports_action(Action::SetValue));
                assert!(node.supports_action(Action::Focus));
                split.set_collapsed(false, cx);
            });
        }
        view.update(cx, |split, cx| {
            split.set_enabled(false, cx);
            let node = info(split, cx);
            assert!(!node.supports_action(Action::Focus));
            assert!(!node.supports_action(Action::Increment));
        });
    }

    #[test]
    fn narrow_parent_limits_the_divider_without_overwriting_the_user_width() {
        struct Host {
            split: gpui::Entity<SplitView>,
            width: Pixels,
        }
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(self.width).h(px(100.)).child(self.split.clone())
            }
        }
        let mut app = TestAppContext::single();
        let (host, cx) = app.add_window_view(|_, cx| Host {
            split: SplitView::new("private-id").sidebar_width(px(300.)).spawn(cx),
            width: px(180.),
        });
        cx.run_until_parked();
        let split = cx.update(|_, cx| host.read(cx).split.clone());
        let divider = cx.debug_bounds("split-view-separator").unwrap();
        assert_eq!(divider.right(), px(180.));
        split.update(cx, |split, cx| {
            assert_eq!(split.sidebar_width(), px(300.));
            assert_eq!(split.effective_sidebar_width(), divider.left());
            let node = info(split, cx);
            assert_eq!(node.label(), None);
            assert_eq!(node.numeric_value(), node.max_numeric_value());
        });
        host.update(cx, |host, cx| {
            host.width = px(600.);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("split-view-separator").unwrap().left(), px(300.));
    }
}

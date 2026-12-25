//! Owner-bound callbacks on controls returned by factories.
/// Semantic event callbacks. Subscriptions live until the control is released;
/// owners are held weakly. Capture entities weakly when they can own this control.
pub trait SplitViewEventExt: Sized {
    /// Append an owner-bound handler for every semantic event.
    /// Registrations append in order; released owners are skipped.
    fn on_event<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::split_view::SplitViewEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self;

    /// Handle `SplitViewEvent::ResizeStarted` through the existing event stream.
    fn on_resize_started<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::ResizeStarted = event {
                callback(owner, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::SidebarWidthChanged` through the existing event stream.
    fn on_sidebar_width_changed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, gpui::Pixels, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::SidebarWidthChanged { width } = event {
                callback(owner, *width, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::ResizeEnded` through the existing event stream.
    fn on_resize_ended<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, gpui::Pixels, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::ResizeEnded { width } = event {
                callback(owner, *width, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::CollapsedChanged` through the existing event stream.
    fn on_collapsed_changed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::CollapsedChanged { collapsed } = event {
                callback(owner, *collapsed, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::PreviewChanged` through the existing event stream.
    fn on_preview_changed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::PreviewChanged { previewing } = event {
                callback(owner, *previewing, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::SeparatorHoverChanged` through the existing event stream.
    fn on_separator_hover_changed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::SeparatorHoverChanged { hovered } = event {
                callback(owner, *hovered, cx);
            }
        })
    }
}

impl SplitViewEventExt for gpui::Entity<crate::controls::split_view::SplitView> {
    fn on_event<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::split_view::SplitViewEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        crate::infra::callbacks::EventCallbacks::default().on_event(cx, callback).bind(&self, cx);
        self
    }
}

//! Owner-bound callbacks on controls returned by factories.
/// Semantic event callbacks. Subscriptions live until the control is released;
/// owners are held weakly. Capture entities weakly when they can own this control.
pub trait SliderEventExt: Sized {
    /// Append an owner-bound handler for every semantic event.
    /// Registrations append in order; released owners are skipped.
    fn on_event<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::SliderEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self;

    /// Handle `SliderEvent::ValueChanged` through the existing event stream.
    fn on_value_changed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::ThumbId, f32, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::ValueChanged { thumb_id, value } = event {
                callback(owner, thumb_id, *value, cx);
            }
        })
    }

    /// Handle `SliderEvent::Commit` through the existing event stream.
    fn on_commit<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::ThumbId, f32, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::Commit { thumb_id, value } = event {
                callback(owner, thumb_id, *value, cx);
            }
        })
    }

    /// Handle `SliderEvent::DragStarted` through the existing event stream.
    fn on_drag_started<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::ThumbId, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::DragStarted { thumb_id } = event {
                callback(owner, thumb_id, cx);
            }
        })
    }

    /// Handle `SliderEvent::DragEnded` through the existing event stream.
    fn on_drag_ended<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::ThumbId, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::DragEnded { thumb_id } = event {
                callback(owner, thumb_id, cx);
            }
        })
    }

    /// Handle `SliderEvent::ThumbAdded` through the existing event stream.
    fn on_thumb_added<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::ThumbId, f32, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::ThumbAdded { thumb_id, value } = event {
                callback(owner, thumb_id, *value, cx);
            }
        })
    }

    /// Handle `SliderEvent::ThumbRemoved` through the existing event stream.
    fn on_thumb_removed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::ThumbId, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::ThumbRemoved { thumb_id } = event {
                callback(owner, thumb_id, cx);
            }
        })
    }

    /// Handle `SliderEvent::ThumbSelected` through the existing event stream.
    fn on_thumb_selected<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::ThumbId, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::ThumbSelected { thumb_id } = event {
                callback(owner, thumb_id, cx);
            }
        })
    }

    /// Handle a right-click: the thumb under the pointer if any, the value there, and where in the window.
    fn on_context_requested<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(
            &mut M,
            Option<crate::controls::slider::ThumbId>,
            f32,
            gpui::Point<gpui::Pixels>,
            &mut gpui::Context<M>,
        ) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::ContextRequested { thumb_id, value, position } = event {
                callback(owner, *thumb_id, *value, *position, cx);
            }
        })
    }

    /// Handle `SliderEvent::FocusChanged` through the existing event stream.
    fn on_focus_changed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::FocusChanged { focused } = event {
                callback(owner, *focused, cx);
            }
        })
    }

    /// Handle `SliderEvent::HoverChanged` through the existing event stream.
    fn on_hover_changed<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::slider::SliderEvent::HoverChanged { hovered } = event {
                callback(owner, *hovered, cx);
            }
        })
    }
}

impl SliderEventExt for gpui::Entity<crate::controls::slider::SliderControl> {
    fn on_event<M: 'static>(
        self,
        cx: &mut gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::slider::SliderEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        crate::infra::callbacks::EventCallbacks::default().on_event(cx, callback).bind(&self, cx);
        self
    }
}

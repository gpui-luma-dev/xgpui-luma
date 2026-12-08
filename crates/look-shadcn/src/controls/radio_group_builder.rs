//! Look-owned radio-group builder. Spawn synthesizes the SDK [`xgpui_luma::controls::radio_group::RadioGroup`].

use gpui::{Context, SharedString};
use xgpui_luma::controls::control_group::{ControlGroupItemLike, ControlGroupTemplate};
use xgpui_luma::controls::radio_group::{
    RadioGroupBuilder, RadioGroupLayout, radio_group_button_item_element_template, radio_group_buttons_template_with,
};

use super::button::ShadcnButtonStyle;
use crate::look::{ShadcnLook, resolve_look_from};

/// Builder in the guise of a radio group: Shadcn style plus SDK options, until `.spawn(cx)`.
pub struct RadioGroup<T>
where
    T: ControlGroupItemLike + Clone + Send + Sync + 'static,
{
    callbacks: xgpui_luma::infra::callbacks::EventCallbacks<xgpui_luma::controls::radio_group::RadioGroupEvent>,

    look: Option<ShadcnLook>,
    style: ShadcnButtonStyle,
    horizontal: bool,
    builder: RadioGroupBuilder<T>,
    custom_template: bool,
}

impl<T> RadioGroup<T>
where
    T: ControlGroupItemLike + Clone + Send + Sync + 'static,
{
    xgpui_luma::forward_motion!(xgpui_luma::controls::control_group::ControlGroupMotion, builder builder);
    pub fn motion_enabled(mut self, enabled: bool) -> Self {
        self.builder = self.builder.motion_enabled(enabled);
        self
    }

    /// Append an owner-bound handler for every semantic event.
    /// Registrations append in order; released owners are skipped.
    pub fn on_event<M: 'static>(
        mut self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &xgpui_luma::controls::radio_group::RadioGroupEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.callbacks = self.callbacks.on_event(cx, callback);
        self
    }

    /// Handle `RadioGroupEvent::SelectionChanged` through the existing event stream.
    pub fn on_selection_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &Option<gpui::SharedString>, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::radio_group::RadioGroupEvent::SelectionChanged { item_id: value, .. } = event {
                callback(owner, value, cx);
            }
        })
    }

    /// Handle `RadioGroupEvent::Activate` through the existing event stream.
    pub fn on_activate<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::radio_group::RadioGroupEvent::Activate { item_id: value } = event {
                callback(owner, value, cx);
            }
        })
    }

    /// Handle a right-click on an item: which one, and where in the window.
    pub fn on_item_context_requested<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, gpui::Point<gpui::Pixels>, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::radio_group::RadioGroupEvent::ItemContextRequested { item_id, position } =
                event
            {
                callback(owner, item_id, *position, cx);
            }
        })
    }

    /// Handle the pointer moving onto or off an item.
    pub fn on_item_hover_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::radio_group::RadioGroupEvent::ItemHoverChanged { item_id, hovered } = event {
                callback(owner, item_id, *hovered, cx);
            }
        })
    }

    /// Handle `RadioGroupEvent::FocusChanged` through the existing event stream.
    pub fn on_focus_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::radio_group::RadioGroupEvent::FocusChanged { focused } = event {
                callback(owner, *focused, cx);
            }
        })
    }

    /// Handle `RadioGroupEvent::ActiveItemChanged` through the existing event stream.
    pub fn on_active_item_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::radio_group::RadioGroupEvent::ActiveItemChanged { item_id } = event {
                callback(owner, item_id, cx);
            }
        })
    }

    /// Handle item presses: which item, down or up, and the key (`None` for the mouse).
    pub fn on_item_pressed_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, bool, &Option<gpui::SharedString>, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::radio_group::RadioGroupEvent::ItemPressedChanged { item_id, pressed, key } =
                event
            {
                callback(owner, item_id, *pressed, key, cx);
            }
        })
    }

    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            callbacks: Default::default(),

            look: None,
            style: ShadcnButtonStyle::Primary,
            horizontal: false,
            builder: xgpui_luma::controls::radio_group::new(id),
            custom_template: false,
        }
    }

    pub fn horizontal(id: impl Into<SharedString>) -> Self {
        Self {
            callbacks: Default::default(),

            look: None,
            style: ShadcnButtonStyle::Primary,
            horizontal: true,
            builder: xgpui_luma::controls::radio_group::horizontal(id),
            custom_template: false,
        }
    }

    /// Bind a look. Draft / fork paths must call this; ambient Global is not enough.
    pub fn look(mut self, look: &ShadcnLook) -> Self {
        self.look = Some(look.clone());
        self
    }

    pub fn primary(mut self) -> Self {
        self.style = ShadcnButtonStyle::Primary;
        self
    }

    pub fn secondary(mut self) -> Self {
        self.style = ShadcnButtonStyle::Secondary;
        self
    }

    pub fn outline(mut self) -> Self {
        self.style = ShadcnButtonStyle::Outline;
        self
    }

    pub fn ghost(mut self) -> Self {
        self.style = ShadcnButtonStyle::Ghost;
        self
    }

    pub fn item(mut self, item: T) -> Self {
        self.builder = self.builder.item(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = T>) -> Self {
        self.builder = self.builder.items(items);
        self
    }

    pub fn selected(mut self, selected_id: impl Into<SharedString>) -> Self {
        self.builder = self.builder.selected(selected_id);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.builder = self.builder.enabled(enabled);
        self
    }

    pub fn template(mut self, template: ControlGroupTemplate<T>) -> Self {
        self.custom_template = true;
        self.builder = self.builder.template(template);
        self
    }

    pub fn spawn<M: 'static>(mut self, cx: &mut Context<M>) -> xgpui_luma::controls::radio_group::RadioGroup<T> {
        let callbacks = std::mem::take(&mut self.callbacks);
        let control = {
            let look = resolve_look_from(self.look.as_ref(), cx);
            self.into_sdk_builder(look).spawn(cx)
        };
        callbacks.bind(&control, cx);
        control
    }

    fn into_sdk_builder(self, look: ShadcnLook) -> RadioGroupBuilder<T> {
        let self_builder = self
            .builder
            .stylesheet(look.mode_tokens().common())
            .motion_defaults(look.motion_defaults().control_group);
        let radio_template = look.radio_button_template(self.style);
        let mut builder =
            self_builder.item_element_template(radio_group_button_item_element_template(radio_template.clone()));
        if !self.custom_template {
            let layout = if self.horizontal {
                RadioGroupLayout::Horizontal
            } else {
                RadioGroupLayout::Vertical
            };
            builder = builder.template(radio_group_buttons_template_with(
                super::templates::radio::radio_group_binding(&look),
                radio_template,
                layout,
            ));
        }
        builder
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xgpui_luma::controls::radio_group::RadioGroupItem;

    #[test]
    fn into_sdk_builder_does_not_panic() {
        let look = ShadcnLook::built_in();
        let _builder = RadioGroup::new("ok")
            .look(&look)
            .secondary()
            .items([RadioGroupItem::new("a").label("A")])
            .selected("a")
            .into_sdk_builder(look);
    }
}

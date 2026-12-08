//! Multiple-selection Radix checkbox groups using SDK group state and input.

use std::sync::Arc;
use gpui::{Context, SharedString, div, prelude::*};
use xgpui_luma::controls::checkbox::CheckboxData;
use xgpui_luma::controls::control_group::{
    self, ControlGroupBuilder, ControlGroupItem, ControlGroupItemLike, ControlGroupLayout, ControlGroupTemplate,
};
use xgpui_luma::controls::radio_group::{RadioGroupGeometry, render_choice_rows};
use crate::{Look, Paint, CheckboxSize, CheckboxVariant, Radius};
use crate::look::resolve_look;

/// Checkbox rows with SDK-owned focus, disabled state and multiple selection. The SDK draws each item
/// as a choice (`render_choice_rows`); this lays the rows out.
pub fn checkbox_group_template<T: ControlGroupItemLike + 'static>(
    look: &Look,
    variant: CheckboxVariant,
    paint: Paint,
    size: CheckboxSize,
    radius: Radius,
) -> ControlGroupTemplate<T> {
    let checkbox: Arc<dyn xgpui_luma::controls::button::ButtonTemplate<CheckboxData>> =
        Arc::new(crate::checkbox::styled_checkbox_template_for(look, variant, paint, size, radius).with_modifier(
            |element, model| {
                let selector = model.id.to_string();
                element.debug_selector(move || selector.clone())
            },
        ));
    let binding = xgpui_luma::style::StyleBinding::new("radio_group", crate::textfield::live_source(look));
    Arc::new(move |model, handlers, window, cx| {
        let geometry = RadioGroupGeometry::from_binding(&binding);
        let rows = render_choice_rows(model, handlers, &checkbox, &CheckboxData::new, &geometry, window, cx);
        div()
            .id(model.id.clone())
            .flex()
            .gap_2()
            .items_start()
            .when(model.layout == ControlGroupLayout::Vertical, |group| group.flex_col())
            .children(rows)
    })
}

/// Look-owned checkbox group. Subscribe to SDK `ControlGroupEvent` for changes.
pub struct CheckboxGroup<T: ControlGroupItemLike + 'static = ControlGroupItem> {
    callbacks: xgpui_luma::infra::callbacks::EventCallbacks<xgpui_luma::controls::control_group::ControlGroupEvent>,

    look: Option<Look>,
    variant: CheckboxVariant,
    paint: Paint,
    size: CheckboxSize,
    radius: Radius,
    builder: ControlGroupBuilder<T>,
}
impl<T: ControlGroupItemLike + 'static> CheckboxGroup<T> {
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
        callback: impl Fn(&mut M, &xgpui_luma::controls::control_group::ControlGroupEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.callbacks = self.callbacks.on_event(cx, callback);
        self
    }

    /// Handle `ControlGroupEvent::Activate` through the existing event stream.
    pub fn on_activate<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::control_group::ControlGroupEvent::Activate { item_id: activated_id } = event {
                callback(owner, activated_id, cx);
            }
        })
    }

    /// Handle `ControlGroupEvent::SelectionChanged` through the existing event stream.
    pub fn on_selection_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, bool, &Vec<gpui::SharedString>, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::control_group::ControlGroupEvent::SelectionChanged {
                item_id: changed_id,
                selected,
                selected_ids,
            } = event
            {
                callback(owner, changed_id, *selected, selected_ids, cx);
            }
        })
    }

    /// Handle `ControlGroupEvent::ItemBoundsChanged` through the existing event stream.
    pub fn on_item_bounds_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &gpui::Bounds<gpui::Pixels>, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::control_group::ControlGroupEvent::ItemBoundsChanged { item_id, bounds } = event
            {
                callback(owner, item_id, bounds, cx);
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
            if let xgpui_luma::controls::control_group::ControlGroupEvent::ItemContextRequested { item_id, position } =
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
            if let xgpui_luma::controls::control_group::ControlGroupEvent::ItemHoverChanged { item_id, hovered } = event
            {
                callback(owner, item_id, *hovered, cx);
            }
        })
    }

    /// Handle `ControlGroupEvent::FocusChanged` through the existing event stream.
    pub fn on_focus_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::control_group::ControlGroupEvent::FocusChanged { focused } = event {
                callback(owner, *focused, cx);
            }
        })
    }

    /// Handle `ControlGroupEvent::ActiveItemChanged` through the existing event stream.
    pub fn on_active_item_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &gpui::SharedString, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let xgpui_luma::controls::control_group::ControlGroupEvent::ActiveItemChanged { item_id } = event {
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
            if let xgpui_luma::controls::control_group::ControlGroupEvent::ItemPressedChanged {
                item_id,
                pressed,
                key,
            } = event
            {
                callback(owner, item_id, *pressed, key, cx);
            }
        })
    }

    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            callbacks: Default::default(),

            look: None,
            variant: CheckboxVariant::default(),
            paint: Paint::accent(),
            size: CheckboxSize::default(),
            radius: Radius::default(),
            builder: control_group::new(id).multiple().independent_toggles(true),
        }
    }
    pub fn look(mut self, look: &Look) -> Self {
        self.look = Some(look.clone());
        self
    }
    pub fn variant(mut self, variant: CheckboxVariant) -> Self {
        self.variant = variant;
        self
    }
    pub fn paint(mut self, paint: Paint) -> Self {
        self.paint = paint;
        self
    }
    pub fn size(mut self, size: CheckboxSize) -> Self {
        self.size = size;
        self
    }
    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }
    pub fn horizontal(mut self) -> Self {
        self.builder = self.builder.horizontal();
        self
    }
    pub fn items(mut self, items: impl IntoIterator<Item = T>) -> Self {
        self.builder = self.builder.items(items);
        self
    }
    pub fn selected_ids<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<SharedString>,
    {
        self.builder = self.builder.selected_ids(ids);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.builder = self.builder.enabled(enabled);
        self
    }
    pub fn spawn<M: 'static>(mut self, cx: &mut Context<M>) -> control_group::ControlGroup<T> {
        let callbacks = std::mem::take(&mut self.callbacks);
        let control = {
            let look = resolve_look(self.look.as_ref(), cx.try_global::<Look>());
            self.builder
                .stylesheet(&look.stylesheet_snapshot())
                .motion_defaults(look.motion_defaults().control_group)
                .template(checkbox_group_template(&look, self.variant, self.paint, self.size, self.radius))
                .spawn(cx)
        };
        callbacks.bind(&control, cx);
        control
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window, px};
    use xgpui_luma::controls::control_group::{ControlGroup, make_control_group_item_template};

    use super::*;

    struct Host(ControlGroup<ControlGroupItem>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone())
        }
    }

    fn items() -> [ControlGroupItem; 2] {
        [ControlGroupItem::new("a").label("Alpha"), ControlGroupItem::new("b").label("Beta")]
    }

    /// Rows are 8px apart, stacked in a vertical group and side by side in a horizontal one, and line up at
    /// the start of the other axis (#409).
    #[test]
    fn rows_are_laid_out_by_the_group_with_an_8px_gap() {
        for horizontal in [false, true] {
            let mut app = TestAppContext::single();
            let (_host, cx) = app.add_window_view(|_, cx| {
                let look = Look::built_in();
                let group = CheckboxGroup::new("g").look(&look).items(items());
                Host(if horizontal { group.horizontal() } else { group }.spawn(cx))
            });
            cx.simulate_resize(gpui::size(px(600.0), px(400.0)));
            cx.run_until_parked();
            let (a, b) = (cx.debug_bounds("g-a").expect("row a"), cx.debug_bounds("g-b").expect("row b"));
            if horizontal {
                assert_eq!(b.left() - a.right(), px(8.0), "side by side, 8px apart");
                assert_eq!(a.top(), b.top(), "aligned at the top");
            } else {
                assert_eq!(b.top() - a.bottom(), px(8.0), "stacked, 8px apart");
                assert_eq!(a.left(), b.left(), "aligned at the start");
            }
        }
    }

    /// A group's item template supplies the content beside an indicator-only checkbox. The group used to
    /// ignore it (#409).
    #[test]
    fn an_item_template_supplies_the_content_beside_the_checkbox() {
        let mut app = TestAppContext::single();
        let (_host, cx) = app.add_window_view(|_, cx| {
            let look = Look::built_in();
            let group = control_group::new("g")
                .items(items())
                .multiple()
                .item_template(make_control_group_item_template::<ControlGroupItem, _, _>(|item, _, _| {
                    let id = item.item.id().clone();
                    div().debug_selector(move || format!("content-{id}")).child(format!("Custom {}", item.item.id()))
                }))
                .template(checkbox_group_template(
                    &look,
                    CheckboxVariant::Surface,
                    Paint::accent(),
                    CheckboxSize::Two,
                    Radius::Medium,
                ))
                .spawn(cx);
            Host(group)
        });
        cx.simulate_resize(gpui::size(px(600.0), px(400.0)));
        cx.run_until_parked();
        for (content, row) in [("content-a", "g-a"), ("content-b", "g-b")] {
            let bounds = cx.debug_bounds(content).unwrap_or_else(|| panic!("missing {content}"));
            assert!(bounds.size.width > px(0.0), "{content} has width");
            assert!(cx.debug_bounds(row).is_none(), "{row}: an item template makes the row indicator-only");
        }
    }
}

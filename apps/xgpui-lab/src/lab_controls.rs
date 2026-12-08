//! Labeled, directly selectable lab settings. Numeric IDs stay independent of display labels.
use std::{cell::RefCell, rc::Rc};
use gpui::{prelude::*, Context, Entity, SharedString, div};
use xgpui_luma::controls::control_group::{ControlGroupBuilder, ControlGroupItemLike};
use xgpui_luma::controls::selector::{Selector, SelectorItem};
use xgpui_luma_look_radix::{ButtonSize, Look, RadixSize, Selector as RadixSelector};

#[derive(Clone)]
pub(crate) struct Choice {
    pub selector: Entity<Selector>,
    label: SharedString,
    labels: Rc<RefCell<Vec<String>>>,
}

/// A Radix toggle group of text segments: the joined style Radix Studio shows (`icon_group_builder` with
/// `icon_group_item_template`), each item drawn as its label. Add `.single_required()` and the items.
pub(crate) fn toggle_group<T>(look: &Look, id: impl Into<SharedString>, size: RadixSize) -> ControlGroupBuilder<T>
where
    T: ControlGroupItemLike + Clone + Send + Sync + 'static,
{
    xgpui_luma_look_radix::icon_group_builder(look, id).item_template(xgpui_luma_look_radix::text_group_item_template(
        look,
        size,
        |item: &T| div().child(ControlGroupItemLike::label(item).clone()).into_any_element(),
    ))
}

pub(crate) fn labels(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn items(labels: &[String]) -> Vec<SelectorItem> {
    labels
        .iter()
        .enumerate()
        .map(|(index, label)| SelectorItem::new(index.to_string()).label(label.clone()))
        .collect()
}

impl Choice {
    pub fn new<M: 'static>(
        id: impl Into<SharedString>,
        label: &str,
        look: &Look,
        options: Vec<String>,
        selected: usize,
        cx: &mut Context<M>,
        on_change: impl Fn(&mut M, usize, &mut Context<M>) + 'static,
    ) -> Self {
        Self::sized(id, label, look, ButtonSize::default(), options, selected, cx, on_change)
    }

    /// Like [`Self::new`], at an explicit Radix size.
    #[allow(clippy::too_many_arguments)]
    pub fn sized<M: 'static>(
        id: impl Into<SharedString>,
        label: &str,
        look: &Look,
        size: ButtonSize,
        options: Vec<String>,
        selected: usize,
        cx: &mut Context<M>,
        on_change: impl Fn(&mut M, usize, &mut Context<M>) + 'static,
    ) -> Self {
        let labels = Rc::new(RefCell::new(options));
        let callback_labels = labels.clone();
        let selector = RadixSelector::new(id)
            .look(look)
            .size(size)
            .enabled(!labels.borrow().is_empty())
            .items(items(&labels.borrow()))
            .selected_id(selected.to_string())
            .on_selection_changed(cx, move |owner, id, _, cx| {
                let count = callback_labels.borrow().len();
                if let Ok(index) = id.parse::<usize>()
                    && index < count
                {
                    on_change(owner, index, cx);
                }
            })
            .spawn(cx);
        Self { selector, label: label.to_owned().into(), labels }
    }

    /// The label, for layouts that place it apart from the selector (e.g. `screen::form_group`).
    pub fn label(&self) -> SharedString {
        self.label.clone()
    }

    pub fn sync(&self, options: Vec<String>, selected: usize, cx: &mut gpui::App) {
        let changed = *self.labels.borrow() != options;
        if changed {
            *self.labels.borrow_mut() = options;
        }
        let id = (selected < self.labels.borrow().len()).then(|| selected.to_string());
        if changed || self.selector.read(cx).selected_id().map(|id| id.as_ref()) != id.as_deref() {
            self.selector.update(cx, |selector, cx| {
                if changed {
                    selector.set_items(items(&self.labels.borrow()), cx);
                    selector.set_enabled(!self.labels.borrow().is_empty(), cx);
                }
                if let Some(id) = id {
                    selector.set_selected_id(id, cx);
                }
            });
        }
    }

    #[cfg(test)]
    pub fn select(&self, index: usize, cx: &mut gpui::App) {
        let label = self.labels.borrow()[index].clone();
        self.selector.update(cx, |selector, cx| {
            selector.set_selected_id(index.to_string(), cx);
            cx.emit(xgpui_luma::controls::selector::SelectorEvent::SelectionChanged {
                item_id: index.to_string().into(),
                label: label.into(),
            });
        });
    }
}

impl IntoElement for Choice {
    type Element = gpui::Div;
    fn into_element(self) -> Self::Element {
        div().flex().items_center().gap_2().child(self.label).child(self.selector)
    }
}

/// Choose an option of a Radix toggle group as a person would, by index, for tests.
#[cfg(all(test, feature = "test-support"))]
pub(crate) fn choose(
    group: &xgpui_luma::controls::control_group::ControlGroup<xgpui_luma::controls::control_group::ControlGroupItem>,
    index: usize,
    cx: &mut gpui::App,
) {
    let ids: Vec<SharedString> = vec![index.to_string().into()];
    group.update(cx, |group, cx| {
        group.set_selected_ids(ids.clone(), cx);
        cx.emit(xgpui_luma::controls::control_group::ControlGroupEvent::SelectionChanged {
            item_id: ids[0].clone(),
            selected: true,
            selected_ids: ids,
        });
    });
}

/// Move a slider's thumb as a person would, for tests: the setter is silent, so report the change too.
#[cfg(test)]
pub(crate) fn move_thumb(
    slider: &mut xgpui_luma::controls::slider::SliderControl,
    position: f32,
    cx: &mut gpui::Context<xgpui_luma::controls::slider::SliderControl>,
) {
    let thumb_id = slider.primary_thumb_id();
    slider.set_thumb_position(thumb_id, position, cx);
    if let Some(value) = slider.thumb_value(thumb_id) {
        cx.emit(xgpui_luma::controls::slider::SliderEvent::ValueChanged { thumb_id, value });
    }
}

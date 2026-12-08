//! What the group pages of the design surface share (issue #409): the three items, the options, an item's state
//! under the group's states, and a group drawn with no live control behind it. A group page's states are the
//! group's own (`disabled`, keyboard focus); hover, press and selection belong to items and are tried live.

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use lucide_svg_static::Icon;
use xgpui_luma::controls::control_group::{
    ControlFocusState, ControlGroup, ControlGroupEvent, ControlGroupFocusStrategy, ControlGroupItem,
    ControlGroupItemLike, ControlGroupItemRenderModel, ControlGroupItemState, ControlGroupItemTemplate,
    ControlGroupLayout, ControlGroupRenderModel, ControlGroupStateMode, ControlGroupTemplate,
    ControlGroupTemplateHandlers, ControlSelectionMode,
};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma_look_radix::RadixSize;

use super::state_icons::icon_in_text_color;
use super::surface_control::StateSet;
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The items, with ascenders and descenders.
pub(super) const ITEMS: [(&str, &str); 3] = [("left", "Left"), ("center", "Center"), ("right", "Right")];
/// The item the "Disabled item" option disables.
const DISABLED_ITEM: &str = "right";

/// The items, one of them disabled when the option says so.
pub(super) fn items(disabled_item: bool) -> [ControlGroupItem; 3] {
    ITEMS.map(|(id, label)| ControlGroupItem::new(id).label(label).enabled(!(disabled_item && id == DISABLED_ITEM)))
}

/// An item's content: its label, or its alignment icon.
pub(super) fn content(item: &ControlGroupItem, icons: bool) -> AnyElement {
    let id = item.id().clone();
    let content = if icons {
        icon_in_text_color(match id.as_ref() {
            "left" => Icon::TextAlignStart,
            "center" => Icon::TextAlignCenter,
            _ => Icon::TextAlignEnd,
        })
    } else {
        div().child(ControlGroupItemLike::label(item).clone()).into_any_element()
    };
    div().debug_selector(move || format!("group-item-{id}")).child(content).into_any_element()
}

/// An item under the group's `states`: the whole group's disabled or focus (the ring is on the active item),
/// never hover or press, and the selection as it is.
pub(super) fn item_state(
    states: &StateSet,
    id: &str,
    disabled_item: bool,
    selected: bool,
    active: bool,
) -> ControlGroupItemState {
    let disabled = states.has("disabled") || (disabled_item && id == DISABLED_ITEM);
    let focused = active && !disabled && states.has("focused");
    ControlGroupItemState { disabled, selected, active: focused, focus_visible: focused, ..Default::default() }
}

/// The item the group's focus is on: its active one, else the first that is on, else the first.
pub(super) fn active_item(group: &ControlGroup<ControlGroupItem>, cx: &App) -> SharedString {
    let group = group.read(cx);
    group.active_id().or_else(|| group.selected_id()).cloned().unwrap_or_else(|| ITEMS[0].0.into())
}

/// An option: a small one-of toggle group of `choices` (id, label), starting at `selected`, calling `pick`.
pub(super) fn picker(
    look: &Look,
    id: &'static str,
    choices: &[(&'static str, &'static str)],
    selected: &'static str,
    cx: &mut Context<ControlSide>,
    pick: impl Fn(&str, &mut App) + 'static,
) -> ControlGroup<ControlGroupItem> {
    let picker = crate::lab_controls::toggle_group(look, id, RadixSize::One)
        .horizontal()
        .single_required()
        .items(choices.iter().map(|(id, label)| ControlGroupItem::new(*id).label(*label)))
        .selected_ids([selected])
        .spawn(cx);
    cx.subscribe(&picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
        if let ControlGroupEvent::SelectionChanged { item_id: changed_id, .. } = event {
            pick(changed_id, cx);
            // The matrix draws from the options too.
            cx.notify();
        }
    })
    .detach();
    picker
}

/// The "Disabled item" switch, calling `set`.
pub(super) fn disabled_item_switch(
    look: &Look,
    id: &'static str,
    cx: &mut Context<ControlSide>,
    set: impl Fn(bool, &mut App) + 'static,
) -> Switch {
    xgpui_luma_look_radix::Switch::new(id)
        .look(look)
        .size(xgpui_luma_look_radix::SwitchSize::One)
        .label("Disabled item")
        .checked(false)
        .on_value_changed(cx, move |_: &mut ControlSide, on, cx| {
            set(on, cx);
            cx.notify();
        })
        .spawn(cx)
}

/// The options in a row; `id` marks the switch.
pub(super) fn options_row(
    pickers: &[ControlGroup<ControlGroupItem>],
    id: &'static str,
    disabled_item: &Switch,
) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .children(pickers.iter().cloned())
        .child(div().debug_selector(move || id.into()).child(disabled_item.clone()))
        .into_any_element()
}

/// A group in `states` with no live control behind it (a matrix cell), drawn by the page's own templates and
/// selected as the live one is.
pub(super) struct StillGroup<'a> {
    pub(super) id: SharedString,
    pub(super) states: &'a StateSet,
    pub(super) disabled_item: bool,
    pub(super) layout: ControlGroupLayout,
    pub(super) live: &'a ControlGroup<ControlGroupItem>,
    pub(super) item_template: ControlGroupItemTemplate<ControlGroupItem>,
    pub(super) template: ControlGroupTemplate<ControlGroupItem>,
}

impl StillGroup<'_> {
    pub(super) fn draw(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let selected = self.live.read(cx).selected_ids().to_vec();
        let active = active_item(self.live, cx);
        let stylesheet = Default::default();
        let records = items(self.disabled_item);
        let enabled = !self.states.has("disabled");
        let focused = enabled && self.states.has("focused");
        let drawn = records
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let id = item.id();
                let state = item_state(self.states, id, self.disabled_item, selected.contains(id), *id == active);
                ControlGroupItemRenderModel {
                    group_id: &self.id,
                    stylesheet: &stylesheet,
                    layout: self.layout,
                    item,
                    index,
                    sibling_count: records.len(),
                    selected: state.selected,
                    selection_progress: if state.selected { 1. } else { 0. },
                    active: state.active,
                    enabled: !state.disabled,
                    state,
                    selection_mode: ControlSelectionMode::Multiple,
                    foreground: None,
                }
            })
            .collect();
        let model = ControlGroupRenderModel {
            id: &self.id,
            stylesheet: &stylesheet,
            items: drawn,
            selected_ids: &selected,
            active_id: Some(&active),
            selection_mode: ControlSelectionMode::Multiple,
            state_mode: ControlGroupStateMode::Unmanaged,
            enabled,
            layout: self.layout,
            scroll_handle: None,
            focus: ControlFocusState { focused, focus_visible: focused },
            focus_strategy: ControlGroupFocusStrategy::ActiveDescendant,
            item_template: Some(&self.item_template),
            item_element_template: None,
        };
        (self.template)(&model, still_handlers(records.len()), window, cx).into_any_element()
    }
}

/// Callbacks that do nothing, one set per item.
fn still_handlers(count: usize) -> ControlGroupTemplateHandlers {
    ControlGroupTemplateHandlers {
        item_bounds: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_hovers: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_mouse_downs: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_mouse_ups: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_mouse_up_outs: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
        item_clicks: (0..count).map(|_| Box::new(|_: &_, _: &mut Window, _: &mut App| {}) as _).collect(),
    }
}

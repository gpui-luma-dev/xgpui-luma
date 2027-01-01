//! What the group pages of the design surface share (issue #409): the three items, the options, an item's state
//! under the group's states, and a group drawn with no live control behind it. A group page's states are the
//! group's own (`disabled`, keyboard focus); hover, press and selection belong to items and are tried live.

use crate::language::MessageFn;
use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*};
use lucide_svg_static::Icon;
use xgpui_luma::controls::control_group::{
    ControlFocusState, ControlGroup, ControlGroupEvent, ControlGroupFocusStrategy, ControlGroupItem,
    ControlGroupItemLike, ControlGroupItemRenderModel, ControlGroupItemState, ControlGroupItemTemplate,
    ControlGroupRenderModel, ControlGroupStateMode, ControlGroupTemplate, ControlGroupTemplateHandlers,
};
use xgpui_luma::controls::switch::Switch;
use xgpui_luma::prelude::{HasPresenter, Label, UiText};
use super::choice_labels::{POSITIONS, messages::*};

use super::state_icons::icon_in_text_color;
use super::surface_control::StateSet;
use super::surface_page::ControlSide;
use crate::language;
use crate::lab_controls::{Choice, labels};
use crate::theme::Look;
use xgpui_luma::controls::selector::SelectorItem;

const DISABLED_ITEM: &str = "right";

pub(super) enum AlignmentContent {
    Icons,
    Label,
    LabelWithDescription,
}

/// Toggle Group and Segmented use the same messages and stable alignment IDs.
pub(super) fn alignment_items(content: AlignmentContent, disabled_item: bool) -> [ControlGroupItem; 3] {
    [
        ("left", msg_align_left(), msg_align_left_description()),
        ("center", msg_align_center(), msg_align_center_description()),
        ("right", msg_align_right(), msg_align_right_description()),
    ]
    .map(|(id, title, description)| {
        let item = ControlGroupItem::new(id).enabled(!(disabled_item && id == DISABLED_ITEM));
        match content {
            AlignmentContent::Icons => item.aria_label(title),
            AlignmentContent::Label => item.label(title),
            AlignmentContent::LabelWithDescription => item.label(Label::new(title).description(description)),
        }
    })
}

pub(super) fn alignment_icon(item: &ControlGroupItem) -> AnyElement {
    let id = item.id().clone();
    let content = icon_in_text_color(match id.as_ref() {
        "left" => Icon::TextAlignStart,
        "center" => Icon::TextAlignCenter,
        _ => Icon::TextAlignEnd,
    });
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
    group
        .active_id()
        .or_else(|| group.selected_id())
        .or_else(|| group.items().first().map(ControlGroupItemLike::id))
        .cloned()
        .unwrap_or_default()
}

/// A `.lss` position option, like `choice_labels::position_picker`, with a localized name.
pub(super) fn position_choice(
    id: impl Into<SharedString>,
    name: impl Into<UiText>,
    look: &Look,
    cx: &mut Context<ControlSide>,
    apply: impl Fn(&mut ControlSide, &str, &mut Context<ControlSide>) + 'static,
) -> Choice {
    Choice::new(id, name, look, labels(&POSITIONS), 0, cx, move |side, index, cx| apply(side, POSITIONS[index], cx))
}

/// Give a `Choice` items that follow the locale.
pub(super) fn localize_options(choice: &Choice, options: &[MessageFn], cx: &mut App) {
    choice.selector.update(cx, |selector, cx| {
        let items = options.iter().enumerate();
        selector.set_items(items.map(|(index, label)| SelectorItem::new(index.to_string()).label(label())), cx);
    });
}

/// An option: a small one-of toggle group of `choices` (id, label), starting at `selected`, calling `pick`.
pub(super) fn picker(
    look: &Look,
    id: &'static str,
    choices: &[(&'static str, MessageFn)],
    selected: &'static str,
    cx: &mut Context<ControlSide>,
    pick: impl Fn(&str, &mut App) + 'static,
) -> ControlGroup<ControlGroupItem> {
    let picker = crate::lab_controls::toggle_group(look, id)
        .vertical()
        .single_required()
        .items(choices.iter().map(|(id, label)| ControlGroupItem::new(*id).label(label())))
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
    xgpui_luma::controls::switch::new(id)
        .template(look.switch_template())
        .aria_label(crate::language::messages::msg_wss_disabled_item())
        .content(|_, _| div().child(language::label(crate::language::messages::msg_wss_disabled_item)))
        .with_data(false)
        .on_value_changed(cx, move |_: &mut ControlSide, on, cx| {
            set(on, cx);
            cx.notify();
        })
        .spawn(cx)
}

/// The options in a column; `id` marks the switch.
pub(super) fn options_column(
    pickers: &[ControlGroup<ControlGroupItem>],
    id: &'static str,
    disabled_item: &Switch,
) -> AnyElement {
    super::surface_control::options_column()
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
    pub(super) live: &'a ControlGroup<ControlGroupItem>,
    pub(super) item_template: Option<ControlGroupItemTemplate<ControlGroupItem>>,
    pub(super) template: ControlGroupTemplate<ControlGroupItem>,
}

impl StillGroup<'_> {
    pub(super) fn draw(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let disabled_item = self.disabled_item;
        let states = self.states;
        let selected = self.live.read(cx).selected_ids().to_vec();
        self.draw_with_state(
            selected,
            |id, selected, active| item_state(states, id, disabled_item, selected, active),
            window,
            cx,
        )
    }

    pub(super) fn draw_with_state(
        self,
        selected: Vec<SharedString>,
        state_for: impl Fn(&str, bool, bool) -> ControlGroupItemState,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let live = self.live.read(cx);
        let records = live.items().to_vec();
        let layout = live.layout();
        let selection_mode = live.selection_mode();
        let active = active_item(self.live, cx);
        let stylesheet = Default::default();
        let enabled = !self.states.has("disabled");
        let focused = enabled && self.states.has("focused");
        let drawn = records
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let id = item.id();
                let state = state_for(id, selected.contains(id), *id == active);
                ControlGroupItemRenderModel {
                    group_id: &self.id,
                    stylesheet: &stylesheet,
                    layout,
                    item,
                    label: item.resolve_label(cx),
                    index,
                    sibling_count: records.len(),
                    selected: state.selected,
                    selection_progress: if state.selected { 1. } else { 0. },
                    active: state.active,
                    enabled: !state.disabled,
                    state,
                    selection_mode,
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
            selection_mode,
            state_mode: ControlGroupStateMode::Unmanaged,
            enabled,
            layout,
            scroll_handle: None,
            focus: ControlFocusState { focused, focus_visible: focused },
            focus_strategy: ControlGroupFocusStrategy::ActiveDescendant,
            item_template: self.item_template.as_ref(),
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

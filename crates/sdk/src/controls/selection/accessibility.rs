//! Accessibility shared by the selector trigger and its deferred option list.
use gpui::{ClickEvent, Context, Div, Element, Role, SharedString, Stateful, Window, prelude::*};
use gpui::accesskit::{Action, HasPopup, Invalid, Live, Node};
use crate::infra::label::{ResolvedLabel, UiText};
use super::selector::SelectorVisualState;
use super::selector_list::SelectorPanelClickHandler;

pub(super) fn trigger<T: 'static>(
    root: Stateful<Div>,
    name: Option<&UiText>,
    label: SharedString,
    state: SelectorVisualState,
    cx: &Context<T>,
    handle: fn(&mut T, Action, &mut Window, &mut Context<T>),
) -> Stateful<Div> {
    // Respect a custom template that supplies its own accessible tree.
    if root.a11y_role() != Some(Role::ComboBox) {
        return root;
    }
    let enabled = !state.interaction.disabled;
    let invalid = state.invalid;
    let name = name.map(|text| text.resolve(cx)).filter(|name| !name.is_empty());
    let mut root = root
        .when_some(name, |root, name| root.aria_label(name))
        .aria_expanded(state.open)
        .a11y_synthetic_children(move |tree| {
            let node = tree.parent_node();
            node.set_has_popup(HasPopup::Listbox);
            if !enabled {
                node.set_disabled();
            }
            if invalid {
                node.set_invalid(Invalid::True);
            }
        });
    if state.selected {
        root = root.aria_value(label);
    } else if !label.is_empty() {
        root = root.aria_placeholder(label);
    }
    if enabled {
        for action in [Action::Click, if state.open { Action::Collapse } else { Action::Expand }] {
            let owner = cx.weak_entity();
            root = root.on_a11y_action(action, move |_, window, cx| {
                let _ = owner.update(cx, |selector, cx| handle(selector, action, window, cx));
            });
        }
    }
    root
}

pub type ClearButtonAccessibility = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;

pub(super) fn clear_button<T: 'static>(
    name: Option<&UiText>,
    enabled: bool,
    cx: &Context<T>,
    clear: fn(&mut T, &mut Window, &mut Context<T>),
) -> ClearButtonAccessibility {
    let name = name.map(|text| text.resolve(cx)).filter(|s| !s.is_empty());
    let owner = cx.weak_entity();
    Box::new(move |button| {
        let button = button.role(Role::Button).when_some(name, |button, name| button.aria_label(name));
        if !enabled {
            return button.a11y_synthetic_children(|tree| {
                let node = tree.parent_node();
                node.set_disabled();
                // GPUI also advertises a click for the template's pointer listener.
                node.remove_action(Action::Click);
            });
        }
        button.on_a11y_action(Action::Click, move |_, window, cx| {
            let _ = owner.update(cx, |control, cx| clear(control, window, cx));
        })
    })
}

pub(super) fn status(root: Stateful<Div>, message: SharedString) -> Stateful<Div> {
    root.role(Role::Status)
        .aria_label(message.clone())
        .aria_value(message)
        .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
}

pub(super) fn vertical_listbox(root: Stateful<Div>, count: usize) -> Stateful<Div> {
    root.role(Role::ListBox).aria_orientation(gpui::Orientation::Vertical).aria_size_of_set(count)
}

pub(super) fn listbox(root: Stateful<Div>, count: usize, open: bool, active: Option<usize>) -> Stateful<Div> {
    vertical_listbox(root, count).a11y_synthetic_children(move |tree| popup_state(tree.parent_node(), open, active))
}

fn popup_state(node: &mut Node, open: bool, active: Option<usize>) {
    if !open {
        // The closing animation can outlive the logical popup.
        node.set_hidden();
    } else if let Some(id) = active.and_then(|index| node.children().get(index)).copied() {
        // Deferred popup rows are children of the list, outside the focused trigger.
        node.set_active_descendant(id);
    }
}

pub(super) fn option(
    row: Stateful<Div>,
    label: ResolvedLabel,
    index: usize,
    selected: bool,
    enabled: bool,
    highlighted: bool,
) -> Stateful<Div> {
    row.role(gpui::Role::ListBoxOption)
        .aria_position_in_set(index)
        .aria_selected(selected)
        .when(!label.title.is_empty(), |row| row.aria_label(label.title))
        .when_some(label.description, |row, description| row.aria_description(description))
        .when(enabled && highlighted, |row| row.aria_active_descendant())
        .when(!enabled || highlighted, |row| {
            row.a11y_synthetic_children(move |tree| option_state(tree.parent_node(), enabled))
        })
}

fn option_state(node: &mut Node, enabled: bool) {
    if !enabled {
        node.set_disabled();
    } else if let Some(title) = node.label().map(str::to_owned) {
        // AccessKit on macOS announces the live node's value. Keep that
        // announcement on the highlighted row so the trigger retains its selection.
        node.set_value(title);
        node.set_live(Live::Polite);
    }
}

pub(super) fn option_click(row: Stateful<Div>, click: SelectorPanelClickHandler) -> Stateful<Div> {
    // A screen reader can activate a scrolled-out option. Route the click
    // by item instead of asking GPUI to synthesize a pointer at its center.
    // Both independent listeners share the same panel callback.
    let click = std::rc::Rc::new(click);
    let activate = click.clone();
    row.on_click(move |event, window, cx| click(event, window, cx)).on_a11y_action(
        Action::Click,
        move |_, window, cx| {
            activate(&ClickEvent::Keyboard(Default::default()), window, cx);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{div, accesskit::NodeId};

    #[test]
    fn empty_results_are_a_status_instead_of_an_option() {
        let status = status(div().id("empty"), "لا نتائج".into());
        assert_eq!(status.a11y_role(), Some(Role::Status));
        let mut node = Node::new(Role::Status);
        status.write_a11y_info(&mut node);
        assert_eq!(node.label(), Some("لا نتائج"));
        assert_eq!(node.value(), node.label());
        assert!(!node.supports_action(Action::Click));
    }

    #[test]
    fn popup_exposes_the_highlight_separately_from_selection_and_hides_during_close() {
        let mut list = Node::new(Role::ListBox);
        list.set_children(vec![NodeId(9), NodeId(17), NodeId(6)]);
        popup_state(&mut list, true, Some(1));
        assert_eq!(list.active_descendant(), Some(NodeId(17)));
        let mut closing = Node::new(Role::ListBox);
        popup_state(&mut closing, false, Some(1));
        assert!(closing.is_hidden());
        assert_eq!(closing.active_descendant(), None);

        for index in 0..3 {
            let label = ResolvedLabel {
                title: "جودة عالية".into(),
                description: Some("تفاصيل".into()),
                direction: crate::infra::popup_placement::LayoutDirection::RightToLeft,
            };
            let row = option(div().id("private"), label, index, index == 0, index != 2, index == 1);
            assert_eq!(row.a11y_role(), Some(Role::ListBoxOption));
            let mut node = Node::new(Role::ListBoxOption);
            row.write_a11y_info(&mut node);
            if index != 0 {
                option_state(&mut node, index != 2);
            }
            assert_eq!(node.label(), Some("جودة عالية"));
            assert_eq!(node.description(), Some("تفاصيل"));
            assert_eq!(node.is_selected(), Some(index == 0));
            assert_eq!(node.position_in_set(), Some(index));
            assert_eq!(node.is_disabled(), index == 2);
            assert_eq!(node.live(), (index == 1).then_some(Live::Polite));
            assert_eq!(node.value(), (index == 1).then_some("جودة عالية"));
        }
    }
}

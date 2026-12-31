use super::*;
use super::super::SelectionItem;
use gpui::{Focusable, TestAppContext, prelude::*};

#[test]
fn navigation_skips_disabled_results_and_down_reopens_only_matching_suggestions() {
    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let items = std::iter::once(SelectionItem::new("other", "Other"))
            .chain((0..7).map(|i| SelectionItem::new(i.to_string(), format!("Match {i}")).enabled(i == 1 || i == 5)));
        let mut builder = AutocompleteBuilder::new("navigate", items).motion_enabled(false);
        builder.model.row_limits = (1, 2);
        AutocompleteControl::from_builder(builder, cx)
    });
    cx.update(|window, app| control.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.update(|_, app| assert!(!control.read(app).behavior.state.open));
    cx.simulate_input("Mat");
    cx.run_until_parked();
    for (key, target) in [("end", "5"), ("home", "1"), ("pagedown", "5"), ("pageup", "1")] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        cx.update(|_, app| {
            let control = control.read(app);
            assert_eq!(control.behavior.highlighted_id(&control.model.items).as_deref(), Some(target), "{key}");
            assert_eq!(control.textfield.read(app).value(), "Mat");
            assert!(control.selected_id().is_none());
        });
    }
    cx.simulate_keystrokes("escape end pagedown pageup home");
    cx.run_until_parked();
    cx.update(|_, app| assert!(!control.read(app).behavior.state.open));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.update(|_, app| {
        let control = control.read(app);
        assert!(control.behavior.state.open);
        assert_eq!(control.behavior.state.filtered, [1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(control.behavior.highlighted_id(&control.model.items).as_deref(), Some("1"));
    });
    cx.simulate_keystrokes("end enter");
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(control.read(app).selected_id().unwrap().as_ref(), "5"));
}

#[test]
fn deferred_option_activation_rechecks_identity_after_reordering() {
    // Replace the results after the template received its click handler but before it fires.
    struct Target(Entity<AutocompleteControl>);
    impl gpui::Global for Target {}
    struct Delayed;
    impl AutocompleteItemsTemplate for Delayed {
        fn render(
            &self,
            _: &AutocompleteItemsRenderModel<'_>,
            handlers: AutocompleteItemsTemplateHandlers,
        ) -> gpui::Stateful<gpui::Div> {
            let first = handlers.item_clicks.into_iter().next().unwrap();
            div().id("first").debug_selector(|| "first".into()).w_full().h(px(24.)).on_click(
                move |event, window, cx| {
                    let control = cx.global::<Target>().0.clone();
                    control.update(cx, |control, cx| {
                        control.set_selector_items(
                            [SelectorItem::new("b").label("Match"), SelectorItem::new("a").label("Match")],
                            cx,
                        )
                    });
                    first(event, window, cx);
                },
            )
        }
    }
    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let builder =
            AutocompleteBuilder::new("reorder", [SelectionItem::new("a", "Match"), SelectionItem::new("b", "Match")])
                .items_template(std::sync::Arc::new(Delayed))
                .motion_enabled(false);
        AutocompleteControl::from_builder(builder, cx)
    });
    cx.update(|window, app| {
        app.set_global(Target(control.clone()));
        control.read(app).focus_handle(app).focus(window, app);
    });
    cx.run_until_parked();
    cx.simulate_input("Mat");
    cx.run_until_parked();
    let at = cx.debug_bounds("first").unwrap().center();
    cx.simulate_click(at, Default::default());
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(control.read(app).selected_id().unwrap().as_ref(), "a"));
}

#[test]
fn accessible_names_follow_language_without_accepting_the_query() {
    use crate::infra::popup_placement::{LayoutDirection, set_layout_direction};
    use gpui::{
        Element, Role,
        accesskit::{Action, Node},
    };
    let localized = |en: &'static str, ar: &'static str| {
        UiText::localized(move |cx| {
            if ReadingDirection::of(cx) == LayoutDirection::RightToLeft {
                ar.into()
            } else {
                en.into()
            }
        })
    };

    let mut app = TestAppContext::single();
    let (combo, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let builder = AutocompleteBuilder::from_selector_items(
            "private",
            [
                SelectorItem::new("a").label(localized("Alpha", "ألفا")),
                SelectorItem::new("b").label("Beta").enabled(false),
            ],
        )
        .aria_label(localized("Search", "بحث"))
        .clear_aria_label(localized("Clear", "مسح"))
        .placeholder(localized("Type", "اكتب"))
        .no_matches_text(localized("No results", "لا نتائج"))
        .motion_enabled(false);
        AutocompleteControl::from_builder(builder, cx)
    });
    cx.update(|window, app| combo.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_input("Al");
    cx.run_until_parked();

    let inspect = |cx: &mut gpui::VisualTestContext| {
        combo.update(cx, |control, cx| {
            let field = control.textfield.update(cx, |field, cx| field.accessible_node(cx));
            let clear = control.clear_button_accessibility(cx)(div().id("clear"));
            assert_eq!(clear.a11y_role(), Some(Role::Button));
            let mut button = Node::new(Role::Button);
            clear.write_a11y_info(&mut button);
            (field, button)
        })
    };
    let (field, button) = inspect(cx);
    assert_eq!(field.role(), Role::EditableComboBox);
    assert_eq!(field.label(), Some("Search"));
    assert_eq!(field.placeholder(), Some("Type"));
    assert_eq!(button.label(), Some("Clear"));
    assert!(button.supports_action(Action::Click));
    assert!(field.supports_action(Action::Collapse));
    cx.update(|_, app| {
        set_layout_direction(LayoutDirection::RightToLeft, app);
        app.refresh_windows();
    });
    cx.run_until_parked();
    let (field, button) = inspect(cx);
    assert_eq!(field.label(), Some("بحث"));
    assert_eq!(field.placeholder(), Some("اكتب"));
    assert_eq!(button.label(), Some("مسح"));
    for name in [None, Some("".into())] {
        combo.update(cx, |control, cx| control.set_clear_aria_label(name, cx));
        let (_, unnamed) = inspect(cx);
        assert_eq!(unnamed.label(), None);
        assert!(unnamed.supports_action(Action::Click));
    }
    assert_eq!(field.value(), Some("Al"));
    assert_eq!(field.is_expanded(), Some(true));
    assert!(cx.debug_bounds("autocomplete-empty").is_some());

    cx.update(|window, app| {
        combo.update(app, |control, cx| {
            control.handle_item_click(&"a".into(), cx);
            assert!(control.selected_id().is_none());
            control.set_expanded(false, window, cx);
        })
    });
    assert!(inspect(cx).0.supports_action(Action::Expand));
    cx.update(|window, app| {
        combo.update(app, |control, cx| {
            control.set_expanded(true, window, cx);
            assert!(control.focus_handle(cx).is_focused(window));
            assert!(control.behavior.state.open);
            control.set_enabled(false, cx);
        })
    });
    let (field, button) = inspect(cx);
    assert_eq!(field.is_expanded(), Some(false));
    assert!(!field.supports_action(Action::Expand));
    assert!(!button.supports_action(Action::Click));
}

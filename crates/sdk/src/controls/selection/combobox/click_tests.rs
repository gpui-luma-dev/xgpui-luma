//! Dispatch real popup row clicks, including disabled rows and filtered source indices.
use super::*;
use std::{cell::RefCell, rc::Rc};
use gpui::{Focusable, TestAppContext, div, prelude::*};
use super::super::behavior::SelectionItem;

#[test]
fn closed_popup_leaves_home_end_and_paging_to_the_editor() {
    let mut app = TestAppContext::single();
    let (combo, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        ComboBoxControl::from_builder(
            ComboBoxBuilder::new("editor", [SelectionItem::new("a", "Alpha")]).motion_enabled(false),
            cx,
        )
    });
    cx.update(|window, app| combo.read(app).textfield.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_input("Al");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    for key in ["end", "pageup", "pagedown", "home"] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        cx.update(|_, app| assert!(!combo.read(app).behavior.state.open, "{key}"));
    }
    cx.simulate_input("X");
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(combo.read(app).textfield.read(app).value(), "XAl"));
}

#[test]
fn open_popup_skips_disabled_edges_and_page_targets() {
    let mut app = TestAppContext::single();
    let (combo, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let items = std::iter::once(SelectionItem::new("other", "Other"))
            .chain((0..7).map(|i| SelectionItem::new(i.to_string(), format!("Match {i}")).enabled(i == 1 || i == 5)));
        let builder = ComboBoxBuilder::new("navigate", items)
            .popup_list(|list| list.max_visible_rows(2).min_visible_rows(1))
            .motion_enabled(false);
        ComboBoxControl::from_builder(builder, cx)
    });
    cx.update(|window, app| combo.read(app).textfield.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_input("Match");
    cx.run_until_parked();
    for (key, target) in [("end", "5"), ("home", "1"), ("pagedown", "5"), ("pageup", "1")] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        cx.update(|_, app| {
            let control = combo.read(app);
            assert_eq!(control.behavior.highlighted_id(&control.model.items).as_deref(), Some(target), "{key}");
            assert!(control.selected_id().is_none());
        });
    }
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(combo.read(app).selected_id().unwrap().as_ref(), "1"));
}

#[test]
fn disabled_rows_preserve_click_targets_after_filtering() {
    for query in ["", "Match"] {
        for (target, selector_id) in [("a", "option-a"), ("c", "option-c")] {
            let mut app = TestAppContext::single();
            let (selector, cx) = app.add_window_view(|window, cx| {
                window.activate_window();
                let builder = ComboBoxBuilder::new(
                    "row-clicks",
                    [
                        SelectionItem::new("other", "Other").enabled(false),
                        SelectionItem::new("a", "Match A"),
                        SelectionItem::new("b", "Match B").enabled(false),
                        SelectionItem::new("d", "Match D").enabled(false),
                        SelectionItem::new("c", "Match C"),
                    ],
                )
                .motion_enabled(false)
                .with_item_template(|model, _| {
                    let id = model.item.id.clone();
                    div()
                        .id(id.clone())
                        .debug_selector(move || format!("option-{id}"))
                        .w_full()
                        .h(px(24.0))
                        .child(model.item.label.clone())
                });
                ComboBoxControl::from_builder(builder, cx)
            });
            cx.run_until_parked();
            cx.update(|window, app| {
                selector.read(app).textfield.read(app).focus_handle(app).focus(window, app);
            });
            selector.update(cx, |selector, cx| selector.open_popup_with_all_items(cx));
            cx.run_until_parked();
            if !query.is_empty() {
                cx.simulate_input(query);
                cx.run_until_parked();
            }
            cx.update(|window, app| {
                let selector = selector.read(app);
                assert!(selector.behavior.state.open);
                assert_eq!(
                    selector.behavior.state.filtered,
                    if query.is_empty() {
                        vec![0, 1, 2, 3, 4]
                    } else {
                        vec![1, 2, 3, 4]
                    }
                );
                assert!(selector.textfield.read(app).focus_handle(app).is_focused(window));
            });

            let events = Rc::new(RefCell::new(Vec::new()));
            let capture = events.clone();
            let _subscription = cx.update(|_, app| {
                app.subscribe(&selector, move |_, event: &ComboBoxEvent, _| {
                    capture.borrow_mut().push(match event {
                        ComboBoxEvent::Select { item_id, label } => format!("select:{item_id}:{label}"),
                        ComboBoxEvent::Complete { .. } => "complete".into(),
                        ComboBoxEvent::Clear => "clear".into(),
                        ComboBoxEvent::OpenChanged { open } => format!("open:{open}"),
                        ComboBoxEvent::Dismiss => "dismiss".into(),
                        _ => return,
                    });
                })
            });
            for disabled in ["option-b", "option-d"] {
                let bounds = cx.debug_bounds(disabled).unwrap();
                cx.simulate_click(bounds.center(), Default::default());
                cx.run_until_parked();
                cx.update(|_, app| {
                    assert!(selector.read(app).behavior.state.open);
                    assert_eq!(selector.read(app).committed_selection, None);
                });
                assert!(events.borrow().is_empty());
            }
            let bounds = cx.debug_bounds(selector_id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
            cx.update(|window, app| {
                let selector = selector.read(app);
                assert!(!selector.behavior.state.open, "{query:?}, target={target}");
                let selected = selector.committed_selection.unwrap();
                assert_eq!(selector.model.items[selected].id.as_ref(), target);
                assert!(selector.textfield.read(app).focus_handle(app).is_focused(window));
            });
            let label = if target == "a" { "Match A" } else { "Match C" };
            assert_eq!(*events.borrow(), ["open:false".to_string(), format!("select:{target}:{label}")]);
        }
    }
}

#[test]
fn unicode_exact_match_commits_the_original_title_on_blur() {
    let mut app = TestAppContext::single();
    let (combo, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        ComboBoxControl::from_builder(
            ComboBoxBuilder::new("unicode", [SelectionItem::new("school", "École")]).motion_enabled(false),
            cx,
        )
    });
    cx.update(|window, app| combo.read(app).textfield.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    cx.simulate_input("e\u{301}cole");
    cx.run_until_parked();
    cx.update(|window, app| window.blur(app));
    cx.run_until_parked();
    cx.update(|_, app| {
        let control = combo.read(app);
        assert_eq!(control.committed_selection, Some(0));
        assert_eq!(control.textfield.read(app).value(), "École");
    });
}

#[test]
fn no_matches_keeps_the_query_open_and_blur_restores_the_commit() {
    let mut app = TestAppContext::single();
    let (combo, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        ComboBoxControl::from_builder(
            ComboBoxBuilder::new("filter", [SelectionItem::new("a", "Alpha"), SelectionItem::new("b", "Beta")])
                .motion_enabled(false),
            cx,
        )
    });
    cx.run_until_parked();
    cx.update(|window, app| combo.read(app).textfield.read(app).focus_handle(app).focus(window, app));
    cx.run_until_parked();
    combo.update(cx, |control, cx| control.select_item(1, false, cx));
    cx.run_until_parked();
    cx.simulate_input("x");
    cx.run_until_parked();
    cx.update(|window, app| {
        let control = combo.read(app);
        assert!(control.behavior.state.open);
        assert!(control.behavior.state.filtered.is_empty());
        assert_eq!(control.committed_selection, Some(1));
        assert_eq!(control.textfield.read(app).value(), "Betax");
        window.blur(app);
    });
    cx.run_until_parked();
    cx.update(|_, app| assert_eq!(combo.read(app).textfield.read(app).value(), "Beta"));
}

#[test]
fn locale_changes_replace_only_committed_titles_and_never_commit_an_edit() {
    use crate::infra::label::{Label, UiText};
    use gpui::{
        Element, Role,
        accesskit::{Action, Node},
    };

    struct Language(bool);
    impl gpui::Global for Language {}
    let mut app = TestAppContext::single();
    let (combo, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        cx.set_global(Language(false));
        let text = |en: &'static str, ar: &'static str| {
            UiText::localized(move |cx| {
                if cx.global::<Language>().0 {
                    ar.into()
                } else {
                    en.into()
                }
            })
        };
        let builder = ComboBoxBuilder::from_selector_items(
            "localized",
            [
                SelectorItem::new("a").label(text("Alpha", "ألفا")).selected(true),
                SelectorItem::new("b").label(Label::new(text("Beta", "بيتا")).description("Details")),
            ],
        )
        .input(|input| input.aria_label(text("Quality", "الجودة")).placeholder(text("Choose", "اختر")))
        .clear_button(|button| button.aria_label(text("Clear", "مسح")))
        .motion_enabled(false);
        ComboBoxControl::from_builder(builder, cx)
    });
    cx.run_until_parked();
    let language = |arabic, cx: &mut gpui::VisualTestContext| {
        cx.update(|_, app| {
            app.set_global(Language(arabic));
            app.refresh_windows();
        });
        cx.run_until_parked();
    };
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
    let (field, clear) = inspect(cx);
    assert_eq!(field.label(), Some("Quality"));
    assert_eq!(field.placeholder(), Some("Choose"));
    assert_eq!(field.value(), Some("Alpha"));
    assert_eq!(field.is_expanded(), Some(false));
    assert!(field.supports_action(Action::Expand));
    assert_eq!(clear.label(), Some("Clear"));
    assert!(clear.supports_action(Action::Click));
    language(true, cx);
    let (field, clear) = inspect(cx);
    assert_eq!(field.placeholder(), Some("اختر"));
    assert_eq!(field.label(), Some("الجودة"));
    assert_eq!(clear.label(), Some("مسح"));
    for name in [None, Some("".into())] {
        combo.update(cx, |control, cx| control.set_clear_aria_label(name, cx));
        let (_, unnamed) = inspect(cx);
        assert_eq!(unnamed.label(), None);
        assert!(unnamed.supports_action(Action::Click));
    }
    cx.update(|window, app| {
        let control = combo.read(app);
        let field = control.textfield.read(app);
        assert_eq!(field.value(), "ألفا");
        field.focus_handle(app).focus(window, app);
    });
    cx.run_until_parked();
    language(false, cx);
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Beta");
    cx.run_until_parked();
    language(true, cx);
    let (field, _) = inspect(cx);
    assert_eq!(field.label(), Some("الجودة"));
    assert_eq!(field.value(), Some("Beta"));
    assert_eq!(field.is_expanded(), Some(true));
    assert!(field.supports_action(Action::Collapse));
    assert!(!field.supports_action(Action::Expand));
    cx.update(|window, app| {
        let control = combo.read(app);
        assert!(control.behavior.state.open);
        assert!(control.behavior.state.filtered.is_empty());
        assert_eq!(control.textfield.read(app).value(), "Beta");
        assert_eq!(control.selected_id().unwrap().as_ref(), "a");
        window.blur(app);
    });
    cx.run_until_parked();
    cx.update(|_, app| {
        let control = combo.read(app);
        assert_eq!(control.textfield.read(app).value(), "ألفا");
        assert_eq!(control.selected_id().unwrap().as_ref(), "a");
    });
    combo.update(cx, |control, cx| control.set_enabled(false, cx));
    let (field, clear) = inspect(cx);
    assert_eq!(field.is_expanded(), Some(false));
    assert!(!field.supports_action(Action::Expand));
    assert!(!clear.supports_action(Action::Click));
}

#[test]
fn blur_preserves_an_explicit_empty_label_until_the_input_changes() {
    let mut app = TestAppContext::single();
    let (selector, cx) = app.add_window_view(|_, cx| {
        let builder =
            ComboBoxBuilder::new("empty", [SelectionItem::new("other", "Other"), SelectionItem::new("blank", "")])
                .input(|input| input.placeholder("Choose"))
                .popup_list(|list| list.no_matches_text("No results").max_visible_rows(8));
        assert!(builder.model.show_clear_button);
        ComboBoxControl::from_builder(builder, cx)
    });
    selector.update(cx, |selector, cx| {
        let field = selector.textfield.update(cx, |field, cx| field.accessible_node(cx));
        assert_eq!(field.placeholder(), Some("Choose"));
        assert_eq!(field.label(), None);
        selector.handle_text_selection_event(TextSelectionEvent::FocusEnter, cx);
        selector.select_item(1, false, cx);
        selector.handle_text_selection_event(TextSelectionEvent::FocusLeave, cx);
        assert_eq!(selector.committed_selection, Some(1));
        assert!(selector.behavior.state.query.is_empty());

        selector.handle_text_selection_event(TextSelectionEvent::FocusEnter, cx);
        selector.open_popup_with_all_items(cx);
        assert!(selector.behavior.state.open);
        selector.handle_text_selection_event(TextSelectionEvent::FocusLeave, cx);
        assert_eq!(selector.committed_selection, Some(1));

        selector.handle_text_selection_event(TextSelectionEvent::FocusEnter, cx);
        for value in ["O", ""] {
            selector.handle_text_selection_event(TextSelectionEvent::Change { value: value.into() }, cx);
        }
        selector.handle_text_selection_event(TextSelectionEvent::FocusLeave, cx);
        assert_eq!(selector.committed_selection, None);
    });
}

/// A text-field template that counts the frames it draws, around the SDK's.
struct RecordingTextField(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl crate::controls::textfield::TextFieldTemplate for RecordingTextField {
    fn render(
        &self,
        model: &crate::controls::textfield::TextFieldRenderModel<'_>,
        handlers: crate::controls::textfield::TextFieldTemplateHandlers,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> gpui::Stateful<gpui::Div> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        crate::controls::textfield::default_textfield_template().render(model, handlers, window, cx)
    }
}

/// `set_textfield_template` reaches the field the live combobox draws, not only its model (#397).
#[test]
fn set_textfield_template_draws_the_hosted_field_with_it() {
    let mut app = TestAppContext::single();
    let (combobox, cx) = app.add_window_view(|_, cx| {
        let builder = ComboBoxBuilder::new("themed", [SelectionItem::new("a", "A")]).motion_enabled(false);
        ComboBoxControl::from_builder(builder, cx)
    });
    cx.run_until_parked();
    let drawn = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let template = std::sync::Arc::new(RecordingTextField(drawn.clone()));
    combobox.update(cx, |combobox, cx| combobox.set_textfield_template(template, cx));
    cx.run_until_parked();
    assert!(drawn.load(std::sync::atomic::Ordering::SeqCst) > 0, "the field is drawn with the new template");
}

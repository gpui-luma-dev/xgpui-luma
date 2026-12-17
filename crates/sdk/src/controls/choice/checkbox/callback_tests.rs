use super::*;
use gpui::TestAppContext;
use std::{cell::Cell, rc::Rc};

struct Owner {
    control: Checkbox,
    log: Vec<String>,
    _observer: Option<Subscription>,
}

fn activate(control: &Checkbox, cx: &mut App) {
    let button = control.read(cx).button.clone();
    button.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
}

#[test]
fn callbacks_are_additive_and_coexist_with_subscribers() {
    let app = TestAppContext::single();
    let owner = app.update(|cx| {
        cx.new(|cx| {
            let control = new("choice")
                .on_event(cx, |owner: &mut Owner, event, _| {
                    if matches!(event, CheckboxEvent::ValueChanged { .. }) {
                        owner.log.push("all".into());
                    }
                })
                .on_value_changed(cx, |owner, value, _| owner.log.push(format!("first:{value}")))
                .on_value_changed(cx, |owner, value, _| owner.log.push(format!("second:{value}")))
                .with_data(false)
                .spawn(cx);
            let observer = cx.subscribe(&control, |owner: &mut Owner, _, event: &CheckboxEvent, _| {
                if matches!(event, CheckboxEvent::ValueChanged { .. }) {
                    owner.log.push("observer".into());
                }
            });
            Owner { control, log: vec![], _observer: Some(observer) }
        })
    });
    let control = app.read(|cx| owner.read(cx).control.clone());
    app.update(|cx| activate(&control, cx));
    app.read(|cx| {
        assert!(*control.read(cx).data());
        let log = &owner.read(cx).log;
        assert_eq!(
            log.iter().filter(|s| s.as_str() != "observer").map(String::as_str).collect::<Vec<_>>(),
            ["all", "first:true", "second:true"]
        );
        assert_eq!(log.iter().filter(|s| s.as_str() == "observer").count(), 1);
    });
}

#[test]
fn callbacks_relay_state_and_can_update_emitter() {
    let app = TestAppContext::single();
    let owner = app.update(|cx| {
        cx.new(|cx| {
            let control = new("choice")
                .on_value_changed(cx, |owner: &mut Owner, value, cx| {
                    owner.log.push(format!("change:{value}"));
                    owner.control.update(cx, |control, cx| control.set_enabled(false, cx));
                })
                .on_focus_changed(cx, |owner, value, _| owner.log.push(format!("focus:{value}")))
                .on_hover_changed(cx, |owner, value, _| owner.log.push(format!("hover:{value}")))
                .spawn(cx);
            Owner { control, log: vec![], _observer: None }
        })
    });
    let control = app.read(|cx| owner.read(cx).control.clone());
    app.update(|cx| {
        let button = control.read(cx).button.clone();
        button.update(cx, |_, cx| {
            cx.emit(ButtonEvent::FocusChanged { focused: true });
            cx.emit(ButtonEvent::HoverChanged { hovered: true });
        });
    });
    app.update(|cx| activate(&control, cx));
    app.update(|cx| control.update(cx, |control, cx| control.set_enabled(false, cx)));
    app.read(|cx| assert_eq!(owner.read(cx).log, ["focus:true", "hover:true", "change:true"]));
}

#[test]
fn factory_callbacks_preserve_builder_handlers_and_set_data_is_silent() {
    let app = TestAppContext::single();
    let owner = app.update(|cx| {
        cx.new(|cx| {
            let control = new("choice")
                .on_value_changed(cx, |owner: &mut Owner, _, _| owner.log.push("builder".into()))
                .spawn(cx)
                .on_value_changed(cx, |owner, _, _| owner.log.push("factory".into()));
            Owner { control, log: vec![], _observer: None }
        })
    });
    let control = app.read(|cx| owner.read(cx).control.clone());
    app.update(|cx| control.update(cx, |control, cx| control.set_data(true, cx)));
    app.read(|cx| assert!(owner.read(cx).log.is_empty()));
    app.update(|cx| activate(&control, cx));
    app.read(|cx| {
        assert!(!*control.read(cx).data());
        assert_eq!(owner.read(cx).log.len(), 2);
        assert!(owner.read(cx).log.iter().any(|s| s == "builder"));
        assert!(owner.read(cx).log.iter().any(|s| s == "factory"));
    });
}

#[test]
fn owner_is_weak_and_captures_release_with_control_or_builder() {
    let app = TestAppContext::single();
    let called = Rc::new(Cell::new(0));
    let capture = Rc::new(());
    let owner = app.update(|cx| {
        cx.new(|cx| {
            let called = called.clone();
            let capture = capture.clone();
            let control = new("choice")
                .on_value_changed(cx, move |_: &mut Owner, _, _| {
                    let _keep = &capture;
                    called.set(called.get() + 1);
                })
                .spawn(cx);
            Owner { control, log: vec![], _observer: None }
        })
    });
    let control = app.read(|cx| owner.read(cx).control.clone());
    let weak_owner = owner.downgrade();
    drop(owner);
    app.update(|_| {});
    assert!(weak_owner.upgrade().is_none());
    app.update(|cx| activate(&control, cx));
    assert_eq!(called.get(), 0);
    assert_eq!(Rc::strong_count(&capture), 2);
    drop(control);
    app.update(|_| {});
    assert_eq!(Rc::strong_count(&capture), 1);
    app.update(|cx| {
        let owner = cx.new(|_| ());
        owner.update(cx, |_, cx| {
            let capture = capture.clone();
            let builder = new("abandoned").on_value_changed(cx, move |_, _, _| {
                let _keep = &capture;
            });
            drop(builder);
        });
    });
    assert_eq!(Rc::strong_count(&capture), 1);
}

#[test]
fn labels_follow_direction_and_replacement_order() {
    use crate::infra::popup_placement::{LayoutDirection::*, set_layout_direction};
    let app = TestAppContext::single();
    app.update(|cx| {
        for (label, ltr_left, rtl_left) in [
            (Label::new("Default"), false, true),
            (Label::new("Before").before(), true, false),
            (Label::new("After").before().after(), false, true),
            (Label::new("Left").left(), true, true),
            (Label::new("Right").right(), false, false),
        ] {
            set_layout_direction(LeftToRight, cx);
            assert_eq!(label.resolve(None, cx).on_left, ltr_left);
            set_layout_direction(RightToLeft, cx);
            assert_eq!(label.resolve(None, cx).on_left, rtl_left);
            assert_eq!(label.resolve(Some(LeftToRight), cx).on_left, ltr_left);
        }
        let builder = new("id").label("Title").content(|_, _| div());
        assert!(builder.label.visible.is_none());
        let builder = HasPresenter::label(builder, String::from("Replacement"));
        assert_eq!(builder.label.visible.unwrap().resolve(None, cx).title.as_ref(), "Replacement");
    });
}

#[test]
fn checkbox_semantics_follow_rendered_copy_and_explicit_overrides() {
    use crate::infra::attachments::TooltipEntityExt;
    use gpui::{Element, Role, Toggled};
    let mut app = TestAppContext::single();
    let (control, cx) = app.add_window_view(|_, cx| {
        CheckboxControl::from_builder(
            new("internal-id").with_data(true).label(Label::new("Title").description("Details")),
            cx,
        )
    });
    let node = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            let button = control.read(cx).button.clone();
            button.update(cx, |button, cx| {
                let root = button.render_face(window, cx);
                assert_eq!(root.a11y_role(), Some(Role::CheckBox));
                let mut node = gpui::accesskit::Node::new(Role::CheckBox);
                root.write_a11y_info(&mut node);
                assert_eq!(node.toggled(), Some(Toggled::True));
                node
            })
        })
    };
    cx.update(|_, cx| {
        control.clone().help("Help", cx);
    });
    let initial = node(cx);
    assert_eq!(initial.label(), Some("Title"));
    assert_eq!(initial.description(), Some("Details"));
    control.update(cx, |control, cx| control.set_label("New title", cx));
    assert_eq!(node(cx).description(), Some("Help"));
    control.update(cx, |control, cx| control.set_presenter(Arc::new(|_, _| div().into_any_element()), cx));
    assert_eq!(node(cx).label(), None);
    let (icon, cx) = app.add_window_view(|_, cx| {
        CheckboxControl::from_builder(
            new("row-1")
                .indicator_only()
                .accessible_name("Select row")
                .accessible_description("Select this row only"),
            cx,
        )
    });
    cx.update(|window, cx| {
        let button = icon.read(cx).button.clone();
        button.update(cx, |button, cx| {
            let mut node = gpui::accesskit::Node::new(Role::CheckBox);
            button.render_face(window, cx).write_a11y_info(&mut node);
            assert_eq!(node.label(), Some("Select row"));
            assert_eq!(node.description(), Some("Select this row only"));
        });
    });
}

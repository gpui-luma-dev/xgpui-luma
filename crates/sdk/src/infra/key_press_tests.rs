//! Space and Enter hold a button, or a group's active item, pressed from key down to key up, as the mouse does.

use std::sync::{Arc, Mutex};

use gpui::{
    Context, Focusable, KeyDownEvent, KeyUpEvent, Keystroke, Render, TestAppContext, VisualTestContext, Window, div,
    prelude::*, px,
};

use crate::controls::button::{Button, ButtonEvent};
use crate::controls::control_group::{
    self, ControlGroup, ControlGroupEvent, ControlGroupItem, ControlGroupItemRenderModel,
    make_control_group_item_template,
};

struct Host<V: Render>(gpui::Entity<V>);

impl<V: Render> Render for Host<V> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

fn app() -> TestAppContext {
    let app = TestAppContext::single();
    app.update(crate::key_handling::bind_default_control_keys);
    app
}

/// Press events as they arrived: whether down, and the key (or [`MOUSE`]).
type Presses = Arc<Mutex<Vec<(bool, String)>>>;
const MOUSE: &str = "mouse";

fn name(key: &Option<gpui::SharedString>) -> String {
    key.as_ref().map_or_else(|| MOUSE.to_string(), ToString::to_string)
}

fn taken(presses: &Presses) -> Vec<(bool, String)> {
    std::mem::take(&mut *presses.lock().unwrap())
}

fn down(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false });
    cx.run_until_parked();
}

fn up(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
    cx.run_until_parked();
}

#[test]
fn a_button_is_pressed_while_its_activating_key_is_down() {
    for key in ["space", "enter"] {
        let mut app = app();
        let (host, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            let button = Button::new("held").spawn(cx);
            button.read(cx).focus_handle(cx).focus(window, cx);
            Host(button)
        });
        let button = cx.update(|_, cx| host.read(cx).0.clone());
        let clicks = Arc::new(Mutex::new(0));
        let presses: Presses = Arc::default();
        let _subscription = cx.update(|_, cx| {
            let (clicks, presses) = (clicks.clone(), presses.clone());
            cx.subscribe(&button, move |_, event: &ButtonEvent, _| match event {
                ButtonEvent::Activate => *clicks.lock().unwrap() += 1,
                ButtonEvent::PressedChanged { pressed, key } => presses.lock().unwrap().push((*pressed, name(key))),
                _ => {}
            })
        });
        cx.run_until_parked();
        let pressed =
            |cx: &mut VisualTestContext| cx.update(|window, cx| button.read(cx).render_model(window).state.pressed);

        down(cx, key);
        assert!(pressed(cx), "{key} down presses");
        assert_eq!(*clicks.lock().unwrap(), 1, "{key} acts on the way down");
        up(cx, key);
        assert!(!pressed(cx), "{key} up releases");
        assert_eq!(taken(&presses), [(true, key.to_string()), (false, key.to_string())]);

        // A release names the press's key, whichever key ended it.
        down(cx, key);
        up(cx, "a");
        assert_eq!(taken(&presses), [(true, key.to_string()), (false, key.to_string())]);

        // The mouse reports no key, and a completed click leaves nothing pressed.
        cx.simulate_click(gpui::point(px(5.), px(5.)), Default::default());
        cx.run_until_parked();
        assert_eq!(taken(&presses), [(true, MOUSE.to_string()), (false, MOUSE.to_string())]);
        assert!(!pressed(cx), "released after a click");

        // Focus leaving takes the press with it: the release would not arrive.
        down(cx, key);
        cx.update(|window, cx| window.blur(cx));
        cx.run_until_parked();
        assert!(!pressed(cx), "blur releases");

        button.update(cx, |button, cx| button.set_enabled(false, cx));
        down(cx, key);
        assert!(!pressed(cx), "a disabled button never presses");
    }
}

#[test]
fn a_groups_active_item_is_pressed_while_its_activating_key_is_down() {
    let drawn: Arc<Mutex<[bool; 2]>> = Arc::default();
    let seen = drawn.clone();
    let mut app = app();
    let (host, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let template =
            make_control_group_item_template(move |item: &ControlGroupItemRenderModel<'_, ControlGroupItem>, _, _| {
                seen.lock().unwrap()[item.index] = item.state.pressed;
                let index = item.index;
                div().debug_selector(move || format!("held-item-{index}")).size(px(20.)).into_any_element()
            });
        let group: ControlGroup<ControlGroupItem> = control_group::new("held")
            .items(["a", "b"].map(ControlGroupItem::new))
            .item_template(template)
            .spawn(cx);
        group.read(cx).focus_handle(cx).focus(window, cx);
        Host(group)
    });
    let group = cx.update(|_, cx| host.read(cx).0.clone());
    let presses: Presses = Arc::default();
    let _subscription = cx.update(|_, cx| {
        let presses = presses.clone();
        cx.subscribe(&group, move |_, event: &ControlGroupEvent, _| {
            if let ControlGroupEvent::ItemPressedChanged { pressed, key, .. } = event {
                presses.lock().unwrap().push((*pressed, name(key)));
            }
        })
    });
    cx.run_until_parked();

    down(cx, "right");
    up(cx, "right");
    down(cx, "space");
    assert_eq!(*drawn.lock().unwrap(), [false, true], "only the active item presses");
    cx.update(|_, cx| assert_eq!(group.read(cx).selected_ids(), ["b"], "selected on the way down"));
    up(cx, "space");
    assert_eq!(*drawn.lock().unwrap(), [false, false], "released");
    assert_eq!(taken(&presses), [(true, "space".to_string()), (false, "space".to_string())]);

    // The mouse reports no key, and its release arrives.
    let at = cx.debug_bounds("held-item-0").expect("the first item").center();
    cx.simulate_click(at, Default::default());
    cx.run_until_parked();
    assert_eq!(taken(&presses), [(true, MOUSE.to_string()), (false, MOUSE.to_string())]);
    assert_eq!(*drawn.lock().unwrap(), [false, false], "released after a click");

    group.update(cx, |group, cx| group.set_enabled(false, cx));
    down(cx, "space");
    assert_eq!(*drawn.lock().unwrap(), [false, false], "a disabled group never presses");
}

/// Every other control with a press reports it with the key: a checkbox, an accordion trigger, a sidebar row (#409).
#[test]
fn checkbox_accordion_and_sidebar_report_the_pressing_key() {
    use crate::controls::accordion::{AccordionContent, AccordionEvent, AccordionItem, AccordionTrigger};
    use crate::controls::checkbox::{self, CheckboxEvent};
    use crate::controls::sidebar::{
        SidebarControl, SidebarEvent, sidebar, sidebar_content, sidebar_group, sidebar_menu, sidebar_menu_item,
    };

    let expected = [(true, "space".to_string()), (false, "space".to_string())];

    let mut checkbox_app = app();
    let (host, cx) = checkbox_app.add_window_view(|window, cx| {
        window.activate_window();
        let control = checkbox::new("held-check").spawn(cx);
        control.read(cx).focus_handle(cx).focus(window, cx);
        Host(control)
    });
    let control = cx.update(|_, cx| host.read(cx).0.clone());
    let presses: Presses = Arc::default();
    let _subscription = cx.update(|_, cx| {
        let presses = presses.clone();
        cx.subscribe(&control, move |_, event: &CheckboxEvent, _| {
            if let CheckboxEvent::PressedChanged { pressed, key } = event {
                presses.lock().unwrap().push((*pressed, name(key)));
            }
        })
    });
    cx.run_until_parked();
    down(cx, "space");
    up(cx, "space");
    assert_eq!(taken(&presses), expected, "checkbox");

    let mut accordion_app = app();
    let (host, cx) = accordion_app.add_window_view(|window, cx| {
        window.activate_window();
        let content = AccordionContent::custom(|_, _| div().into_any_element());
        let control = crate::controls::accordion::new("held-accordion")
            .item(AccordionItem::new("one", AccordionTrigger::new("One"), content))
            .spawn(cx);
        control.read(cx).focus_handle(cx).focus(window, cx);
        Host(control)
    });
    let control = cx.update(|_, cx| host.read(cx).0.clone());
    let presses: Presses = Arc::default();
    let _subscription = cx.update(|_, cx| {
        let presses = presses.clone();
        cx.subscribe(&control, move |_, event: &AccordionEvent, _| {
            if let AccordionEvent::ItemPressedChanged { pressed, key, .. } = event {
                presses.lock().unwrap().push((*pressed, name(key)));
            }
        })
    });
    cx.run_until_parked();
    down(cx, "home");
    down(cx, "space");
    up(cx, "space");
    assert_eq!(taken(&presses), expected, "accordion");

    let mut sidebar_app = app();
    let (control, cx) = sidebar_app.add_window_view(|window, cx| {
        window.activate_window();
        SidebarControl::from_builder(
            SidebarControl::new("held-nav").motion_enabled(false).sidebar(
                sidebar("content").content(
                    sidebar_content()
                        .group(sidebar_group().menu(sidebar_menu("main").item(sidebar_menu_item("first", "First")))),
                ),
            ),
            cx,
        )
    });
    let presses: Presses = Arc::default();
    let _subscription = cx.update(|_, cx| {
        let presses = presses.clone();
        cx.subscribe(&control, move |_, event: &SidebarEvent, _| {
            if let SidebarEvent::ItemPressedChanged { pressed, key, .. } = event {
                presses.lock().unwrap().push((*pressed, name(key)));
            }
        })
    });
    cx.run_until_parked();
    // A click puts focus on the first row; its own press is the mouse's.
    cx.simulate_click(gpui::point(px(40.), px(15.)), Default::default());
    cx.run_until_parked();
    taken(&presses);
    down(cx, "space");
    up(cx, "space");
    assert_eq!(taken(&presses), expected, "sidebar");
}

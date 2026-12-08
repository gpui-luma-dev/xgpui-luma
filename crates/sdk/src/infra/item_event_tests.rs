//! Right-click requests, table row activation, picker highlights and text commits, through real input.

use std::sync::{Arc, Mutex};

use gpui::{
    Context, Focusable, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Render, TestAppContext,
    VisualTestContext, Window, div, point, prelude::*, px,
};

use crate::controls::autocomplete::{self, AutocompleteEvent};
use crate::controls::combobox::{self, ComboBoxEvent, SelectionItem};
use crate::controls::button::Button;
use crate::controls::control_group::{self, ControlGroup, ControlGroupEvent, ControlGroupItem};
use crate::controls::sidebar::{
    SidebarControl, SidebarEvent, sidebar, sidebar_content, sidebar_group, sidebar_menu, sidebar_menu_item,
};
use crate::controls::selector::{SelectorBuilder, SelectorEvent};
use crate::controls::selector_list::SelectorItem;
use crate::controls::slider::{self, SliderEvent};
use crate::controls::table::{TableBuilder, TableEvent};
use crate::controls::textfield::{self, TextFieldEvent};
use crate::controls::toolbar::{ToolbarBuilder, ToolbarEvent, ToolbarItem};
use crate::controls::tree_view::{TreeNode, TreeViewBuilder, TreeViewEvent};

struct Host<V: Render>(gpui::Entity<V>);

impl<V: Render> Render for Host<V> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .child(div().w(px(300.)).h(px(200.)).child(self.0.clone()))
    }
}

type Log = Arc<Mutex<Vec<String>>>;

fn app() -> TestAppContext {
    let app = TestAppContext::single();
    app.update(crate::key_handling::bind_default_control_keys);
    app
}

fn taken(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

fn press(cx: &mut VisualTestContext, position: Point<Pixels>, button: MouseButton, click_count: usize) {
    let modifiers = Modifiers::default();
    cx.simulate_event(MouseDownEvent { position, button, modifiers, click_count, first_mouse: false });
    cx.simulate_event(MouseUpEvent { position, button, modifiers, click_count });
    cx.run_until_parked();
}

/// Right-click across the control until something is reported; returns where, and what one press reported.
fn first_right_click(cx: &mut VisualTestContext, log: &Log) -> (Point<Pixels>, Vec<String>) {
    for y in (2..200).step_by(4) {
        for x in [12., 60., 150.] {
            let position = point(px(x), px(y as f32));
            press(cx, position, MouseButton::Right, 1);
            let events = taken(log);
            if !events.is_empty() {
                return (position, events);
            }
        }
    }
    panic!("nothing answered a right-click");
}

#[test]
fn a_right_click_on_a_group_item_is_reported_without_selecting_it() {
    let mut app = app();
    let (host, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let group: ControlGroup<ControlGroupItem> =
            control_group::new("group").items(["a", "b"].map(ControlGroupItem::new)).spawn(cx);
        Host(group)
    });
    let group = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&group, move |_, event: &ControlGroupEvent, _| match event {
            ControlGroupEvent::ItemContextRequested { item_id, .. } => {
                log.lock().unwrap().push(format!("context {item_id}"))
            }
            ControlGroupEvent::Activate { .. } | ControlGroupEvent::SelectionChanged { .. } => {
                log.lock().unwrap().push("acted".into())
            }
            ControlGroupEvent::ItemPressedChanged { .. } => log.lock().unwrap().push("pressed".into()),
            _ => {}
        })
    });
    cx.run_until_parked();

    assert_eq!(first_right_click(cx, &log).1, ["context a"]);
}

#[test]
fn a_slider_reports_one_context_request_for_a_thumb_or_the_track() {
    let mut app = app();
    let (host, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        Host(slider::new("slider").range(0.0..100.0).value(50.0).motion_enabled(false).spawn(cx))
    });
    let control = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&control, move |_, event: &SliderEvent, _| match event {
            SliderEvent::ContextRequested { thumb_id, .. } => {
                log.lock().unwrap().push(if thumb_id.is_some() { "thumb" } else { "track" }.into())
            }
            SliderEvent::ValueChanged { .. } | SliderEvent::DragStarted { .. } => {
                log.lock().unwrap().push("moved".into())
            }
            _ => {}
        })
    });
    cx.run_until_parked();

    let (start, first) = first_right_click(cx, &log);
    assert_eq!(first, ["track"], "the left end of the track");
    let mut kinds = Vec::new();
    for (x, y) in (4..300).step_by(4).flat_map(|x| (0..40).step_by(4).map(move |dy| (x, dy))) {
        press(cx, point(px(x as f32), start.y + px(y as f32)), MouseButton::Right, 1);
        let events = taken(&log);
        assert!(events.len() <= 1, "one request per press at x {x}: {events:?}");
        kinds.extend(events);
    }
    assert!(kinds.iter().any(|kind| kind == "thumb"), "the thumb answers as itself");
    assert!(kinds.iter().all(|kind| kind != "moved"), "a right press moves nothing");
}

#[test]
fn a_table_reports_context_requests_and_activation() {
    let mut app = app();
    let (host, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let table = TableBuilder::new_typed("rows")
            .items(["a", "b", "c"].map(String::from))
            .grid_columns()
            .column_fill("Name", |row: &String| div().child(row.clone()))
            .finish()
            .spawn(cx);
        table.read(cx).focus_handle(cx).focus(window, cx);
        Host(table)
    });
    let table = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&table, move |_, event: &TableEvent, _| match event {
            TableEvent::ItemContextRequested { index, .. } => log.lock().unwrap().push(format!("context {index}")),
            TableEvent::Activate { index, .. } => log.lock().unwrap().push(format!("activate {index}")),
            _ => {}
        })
    });
    cx.run_until_parked();

    let (row, events) = first_right_click(cx, &log);
    assert_eq!(events, ["context 0"]);
    press(cx, row, MouseButton::Left, 1);
    assert!(taken(&log).is_empty(), "one click only selects");
    press(cx, row, MouseButton::Left, 2);
    assert_eq!(taken(&log), ["activate 0"]);
    cx.simulate_keystrokes("space");
    assert!(taken(&log).is_empty(), "space only selects");
    cx.simulate_keystrokes("enter");
    assert_eq!(taken(&log), ["activate 0"]);
}

#[test]
fn a_tree_row_and_a_sidebar_item_report_context_requests() {
    let mut tree_app = app();
    let (host, cx) = tree_app.add_window_view(|window, cx| {
        window.activate_window();
        Host(TreeViewBuilder::new("tree").items([TreeNode::new("leaf", "Leaf", ())]).spawn(cx))
    });
    let tree = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&tree, move |_, event: &TreeViewEvent<()>, _| match event {
            TreeViewEvent::ItemContextRequested { item_id, .. } => {
                log.lock().unwrap().push(format!("context {item_id}"))
            }
            TreeViewEvent::SelectionChanged { .. } => log.lock().unwrap().push("selected".into()),
            _ => {}
        })
    });
    cx.run_until_parked();
    assert_eq!(first_right_click(cx, &log).1, ["context leaf"]);

    let mut sidebar_app = app();
    let (control, cx) = sidebar_app.add_window_view(|window, cx| {
        window.activate_window();
        SidebarControl::from_builder(
            SidebarControl::new("nav").motion_enabled(false).sidebar(
                sidebar("content").content(
                    sidebar_content()
                        .group(sidebar_group().menu(sidebar_menu("main").item(sidebar_menu_item("first", "First")))),
                ),
            ),
            cx,
        )
    });
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&control, move |_, event: &SidebarEvent, _| match event {
            SidebarEvent::ItemContextRequested { item_id, .. } => {
                log.lock().unwrap().push(format!("context {item_id}"))
            }
            SidebarEvent::Activate { .. } => log.lock().unwrap().push("acted".into()),
            _ => {}
        })
    });
    cx.run_until_parked();
    assert_eq!(first_right_click(cx, &log).1, ["context first"]);
}

#[test]
fn a_text_field_commits_an_edit_when_focus_leaves() {
    let mut app = app();
    let (host, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        Host(textfield::new("name").spawn(cx))
    });
    let field = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&field, move |_, event: &TextFieldEvent, _| match event {
            TextFieldEvent::Commit { value } => log.lock().unwrap().push(format!("commit {value}")),
            TextFieldEvent::Submit { value } => log.lock().unwrap().push(format!("submit {value}")),
            _ => {}
        })
    });
    let focus = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| field.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
    };
    let leave = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.blur(cx));
        cx.run_until_parked();
    };
    cx.run_until_parked();

    focus(cx);
    leave(cx);
    assert!(taken(&log).is_empty(), "nothing was edited");

    focus(cx);
    cx.simulate_input("a");
    leave(cx);
    assert_eq!(taken(&log), ["commit a"]);

    focus(cx);
    cx.update(|_, cx| field.update(cx, |field, cx| field.set_value("code", cx)));
    leave(cx);
    assert!(taken(&log).is_empty(), "a value your code set is not an edit");

    focus(cx);
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    leave(cx);
    let events = taken(&log);
    assert_eq!(events.len(), 1, "submit does not commit again: {events:?}");
    assert!(events[0].starts_with("submit "));
}

#[test]
fn a_picker_reports_its_highlight_moving() {
    let mut app = app();
    let (host, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        let items = [SelectionItem::new("ant", "Ant"), SelectionItem::new("bee", "Bee")];
        Host(combobox::new("pets", items).spawn(cx))
    });
    let picker = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&picker, move |_, event: &ComboBoxEvent, _| {
            if let ComboBoxEvent::ActiveItemChanged { item_id } = event {
                log.lock().unwrap().push(item_id.as_ref().map_or("none".into(), ToString::to_string));
            }
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
    taken(&log);

    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("escape");
    let events = taken(&log);
    assert!(events.contains(&"ant".to_string()) && events.contains(&"bee".to_string()), "{events:?}");
    assert_eq!(events.last().map(String::as_str), Some("none"), "closing clears it: {events:?}");
}

#[test]
fn a_selector_reports_hover_and_a_toolbar_reports_focus() {
    let mut selector_app = app();
    let (host, cx) = selector_app.add_window_view(|window, cx| {
        window.activate_window();
        Host(SelectorBuilder::<SelectorItem>::new("pick").spawn(cx))
    });
    let control = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&control, move |_, event: &SelectorEvent, _| {
            if let SelectorEvent::HoverChanged { hovered } = event {
                log.lock().unwrap().push(hovered.to_string());
            }
        })
    });
    cx.run_until_parked();
    for position in [point(px(12.), px(12.)), point(px(600.), px(600.))] {
        cx.simulate_mouse_move(position, None, Modifiers::default());
        cx.run_until_parked();
    }
    assert_eq!(taken(&log), ["true", "false"]);

    let mut toolbar_app = app();
    let (host, cx) = toolbar_app.add_window_view(|window, cx| {
        window.activate_window();
        let one = Button::new("one").spawn(cx);
        let item = ToolbarItem::command_button("one", one, cx);
        Host(ToolbarBuilder::new("bar").item(item).spawn(cx))
    });
    let bar = cx.update(|_, cx| host.read(cx).0.clone());
    let log = Log::default();
    let _subscription = cx.update(|_, cx| {
        let log = log.clone();
        cx.subscribe(&bar, move |_, event: &ToolbarEvent, _| {
            if let ToolbarEvent::FocusChanged { focused } = event {
                log.lock().unwrap().push(focused.to_string());
            }
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert_eq!(taken(&log), ["true", "false"]);
}

#[test]
fn escape_closes_an_open_picker_before_its_text_field_sees_it() {
    macro_rules! check {
        ($module:ident, $event:ident, $name:literal) => {{
            let mut app = app();
            let (host, cx) = app.add_window_view(|window, cx| {
                window.activate_window();
                Host($module::new($name, [SelectionItem::new("ant", "Ant")]).spawn(cx))
            });
            let picker = cx.update(|_, cx| host.read(cx).0.clone());
            let log = Log::default();
            let _subscription = cx.update(|_, cx| {
                let log = log.clone();
                cx.subscribe(&picker, move |_, event: &$event, _| match event {
                    $event::OpenChanged { open } => log.lock().unwrap().push(format!("open {open}")),
                    $event::Dismiss => log.lock().unwrap().push("dismiss".into()),
                    _ => {}
                })
            });
            cx.run_until_parked();
            cx.update(|window, cx| window.focus_next(cx));
            cx.run_until_parked();
            cx.simulate_input("a");
            cx.run_until_parked();
            assert_eq!(taken(&log), ["open true"], "{} opens", $name);
            cx.simulate_keystrokes("escape");
            assert_eq!(taken(&log), ["open false", "dismiss"], "{} closes on escape", $name);
        }};
    }
    check!(combobox, ComboBoxEvent, "combo");
    check!(autocomplete, AutocompleteEvent, "complete");
}

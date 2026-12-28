use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext, TestAppContext, div, px, size};

use super::*;
use crate::controls::resizable_panels::{
    ResizablePanelSpec, ResizeCollapseBehavior, ResizeCollapseDirection, ResizeCollapseMode,
};

fn builder(motion_enabled: bool) -> ResizablePanelsBuilder {
    ResizablePanels::horizontal("shell-regression")
        .motion_enabled(motion_enabled)
        .double_click_collapse(Some(ResizeCollapseBehavior::new(
            ResizeCollapseMode::Completely,
            ResizeCollapseDirection::Left,
        )))
        .panel(ResizablePanelSpec::new_render(div).size(px(260.0)).min(px(200.0)).max(px(480.0)))
        .panel(ResizablePanelSpec::new_render(div).weight(1.0).min(px(380.0)))
}

#[test]
fn toolbar_toggle_restores_double_click_collapse_and_can_hide_again() {
    for motion_enabled in [false, true] {
        let app = TestAppContext::single();
        app.update(|cx| {
            let panels = cx.new(|cx| ResizablePanels::from_builder(builder(motion_enabled), cx));
            panels.update(cx, |panels, cx| {
                panels.set_measured_size(size(px(1000.0), px(600.0)), cx);
                assert!(panels.apply_pair_delta(0, 80.0, cx));
                panels.refresh_panel_sizes_px();
                let original = panels.panel_sizes_px();
                assert_eq!(original[0], 340.0);
                assert!(panels.apply_double_click_collapse(0, cx));
                if motion_enabled {
                    assert_eq!(panels.panel_sizes_px(), original, "collapse must start at the visible width");
                    assert!(panels.transitions[0].is_animating());
                    panels.transitions[0].snap_to(0.0);
                    panels.refresh_panel_sizes_px();
                }
                assert_eq!(panels.panel_sizes_px()[0], 0.0);
                panels.toggle_panel_hidden(0, PanelHideMode::Completely, cx);
                if motion_enabled {
                    assert_eq!(panels.panel_sizes_px()[0], 0.0, "restore must start at the collapsed width");
                    assert!(panels.transitions[0].is_animating());
                    panels.transitions[0].snap_to(1.0);
                    panels.refresh_panel_sizes_px();
                }
                assert_eq!(panels.panel_sizes_px(), original);
                assert!(!panels.is_panel_hidden(0));
                panels.toggle_panel_hidden(0, PanelHideMode::Completely, cx);
                assert!(panels.is_panel_hidden(0));
                panels.toggle_panel_hidden(0, PanelHideMode::Completely, cx);
                assert!(!panels.is_panel_hidden(0));
            });
        });
    }
}

#[test]
fn reversing_an_in_flight_panel_transition_preserves_its_visible_width() {
    let app = TestAppContext::single();
    app.update(|cx| {
        let panels = cx.new(|cx| ResizablePanels::from_builder(builder(true), cx));
        panels.update(cx, |panels, cx| {
            panels.set_measured_size(size(px(1000.0), px(600.0)), cx);
            panels.hide_panel(0, PanelHideMode::Completely, cx);
            panels.transitions[0].snap_to(0.5);
            panels.refresh_panel_sizes_px();
            assert_eq!(panels.panel_sizes_px()[0], 130.0);
            panels.show_panel(0, cx);
            assert_eq!(panels.panel_sizes_px()[0], 130.0);
            panels.hide_panel(0, PanelHideMode::Completely, cx);
            assert_eq!(panels.panel_sizes_px()[0], 130.0);
        });
    });
}

#[test]
fn double_click_collapse_and_restore_preserve_the_resized_width() {
    let app = TestAppContext::single();
    app.update(|cx| {
        let panels = cx.new(|cx| ResizablePanels::from_builder(builder(false), cx));
        panels.update(cx, |panels, cx| {
            panels.set_measured_size(size(px(1000.0), px(600.0)), cx);
            assert!(panels.apply_pair_delta(0, 110.0, cx));
            panels.refresh_panel_sizes_px();
            assert!(panels.apply_double_click_collapse(0, cx));
            assert_eq!(panels.panel_sizes_px()[0], 0.0);
            assert!(panels.apply_double_click_collapse(0, cx));
            assert_eq!(panels.panel_sizes_px()[0], 370.0);
        });
    });
}

#[test]
fn parent_resize_publishes_solved_sizes_to_dependent_chrome() {
    let app = TestAppContext::single();
    let sizes = Rc::new(RefCell::new(Vec::new()));
    let (panels, _subscription) = app.update(|cx| {
        let panels = cx.new(|cx| ResizablePanels::from_builder(builder(false), cx));
        let sizes = sizes.clone();
        let subscription = cx.subscribe(&panels, move |_, event: &ResizablePanelsEvent, _| {
            if let ResizablePanelsEvent::SizesChanged { sizes_px } = event {
                sizes.borrow_mut().push(sizes_px.clone());
            }
        });
        (panels, subscription)
    });
    for width in [1000.0, 800.0, 1200.0] {
        app.update(|cx| {
            panels.update(cx, |panels, cx| {
                panels.set_measured_size(size(px(width), px(600.0)), cx);
            })
        });
        let last = sizes.borrow().last().cloned().expect("measurement must publish solved sizes");
        assert_eq!(last, vec![260.0, width - 260.0]);
    }
    let count = sizes.borrow().len();
    app.update(|cx| {
        panels.update(cx, |panels, cx| {
            panels.set_measured_size(size(px(1200.0), px(700.0)), cx);
        })
    });
    assert_eq!(sizes.borrow().len(), count, "cross-axis resizing must not publish unchanged widths");
}

#[test]
fn minimum_hide_retains_a_resizable_handle_and_complete_hide_requires_explicit_restore() {
    for motion in [false, true] {
        let app = TestAppContext::single();
        app.update(|cx| {
            let panels = builder(motion).spawn(cx);
            panels.update(cx, |panels, cx| {
                panels.set_measured_size(size(px(1000.), px(600.)), cx);
                panels.hide_panel(0, PanelHideMode::ToMinSize, cx);
                assert_eq!(panels.panel_sizes_px(), [200., 800.]);
                assert!(!panels.transitions[0].is_animating());
                assert!(!panels.render_model(cx).panel_hidden[0]);
                assert!(!panels.apply_pair_delta(0, -20., cx));
                assert!(panels.is_panel_hidden(0));
                assert!(panels.apply_pair_delta(0, 30., cx));
                panels.refresh_panel_sizes_px();
                assert_eq!(panels.panel_sizes_px(), [230., 770.]);
                assert!(!panels.is_panel_hidden(0));

                panels.hide_panel(0, PanelHideMode::ToMinSize, cx);
                panels.set_enabled(false, cx);
                panels.set_enabled(true, cx);
                panels.show_panel(0, cx);
                assert_eq!(panels.panel_sizes_px(), [230., 770.]);
                panels.hide_panel(0, PanelHideMode::Completely, cx);
                assert!(panels.render_model(cx).panel_hidden[0]);
            });
        });
    }
}

#[test]
fn collapse_uses_live_direction_and_restores_the_original_region_after_a_language_change() {
    use crate::infra::popup_placement::{LayoutDirection::*, set_layout_direction};
    use ResizeCollapseDirection::*;
    for (side, ltr, rtl) in [(Start, 0, 0), (End, 1, 1), (Left, 0, 1), (Right, 1, 0)] {
        let app = TestAppContext::single();
        app.update(|cx| {
            let id = PanelId::new("tools");
            let panels = ResizablePanels::horizontal("group")
                .motion_enabled(false)
                .double_click_collapse(Some(ResizeCollapseBehavior::new(ResizeCollapseMode::ToMinSize, side)))
                .region(id.clone(), ResizablePanelSpec::new_render(div).weight(2.).min(px(40.)))
                .panel(ResizablePanelSpec::new_render(div).weight(3.).min(px(40.)))
                .spawn(cx);
            panels.update(cx, |panels, cx| {
                panels.set_measured_size(size(px(500.), px(200.)), cx);
                for (direction, other, target) in [(LeftToRight, RightToLeft, ltr), (RightToLeft, LeftToRight, rtl)] {
                    set_layout_direction(direction, cx);
                    assert!(panels.apply_double_click_collapse(0, cx));
                    assert_eq!(panels.panel_sizes_px()[target], 40.);
                    set_layout_direction(other, cx);
                    assert_eq!(panels.panel_index_for_region(&id), Some(0));
                    assert!(panels.apply_double_click_collapse(0, cx));
                    assert_eq!(panels.panel_sizes_px(), [200., 300.]);
                }
            });
        });
    }
}

#[test]
fn splitter_accessibility_tracks_the_controlled_pane_and_available_range() {
    use super::super::template::accessible_handle;
    use crate::infra::{
        label::UiText,
        popup_placement::{LayoutDirection::*, layout_direction, set_layout_direction},
    };
    use gpui::{
        Element, InteractiveElement,
        accesskit::{Action, Node, Orientation},
    };
    fn info(panels: &ResizablePanels, index: usize, cx: &mut Context<ResizablePanels>) -> Node {
        let model = panels.render_model(cx);
        let handle = accessible_handle(div().id("handle"), index, &model, &panels.handle_focuses[index], cx);
        let mut node = Node::new(handle.a11y_role().unwrap());
        handle.write_a11y_info(&mut node);
        node
    }
    let mut app = TestAppContext::single();
    let (view, cx) = app.add_window_view(|_, cx| {
        let panels = ResizablePanels::horizontal("private")
            .motion_enabled(false)
            .double_click_collapse(Some(ResizeCollapseBehavior::new(
                ResizeCollapseMode::ToMinSize,
                ResizeCollapseDirection::End,
            )))
            .panel(ResizablePanelSpec::new_render(div).size(px(150.)).min(px(80.)).max(px(220.)))
            .panel(ResizablePanelSpec::new_render(div).size(px(150.)).min(px(40.)).aria_label(UiText::localized(
                |cx| match layout_direction(cx) {
                    LeftToRight => "Tools".into(),
                    RightToLeft => "الأدوات".into(),
                },
            )))
            .panel(ResizablePanelSpec::new_render(div).weight(1.));
        ResizablePanels::from_builder(panels, cx)
    });
    cx.update(|window, cx| {
        view.update(cx, |panels, cx| {
            panels.set_measured_size(size(px(500.), px(200.)), cx);
            assert_eq!(info(panels, 1, cx).label(), None);
            for (direction, name) in [(LeftToRight, "Tools"), (RightToLeft, "الأدوات")] {
                set_layout_direction(direction, cx);
                let node = info(panels, 0, cx);
                assert_eq!(node.role(), gpui::Role::Splitter);
                assert_eq!(node.orientation(), Some(Orientation::Vertical));
                assert_eq!(node.label(), Some(name));
                assert_eq!(node.min_numeric_value(), Some(80.));
                assert_eq!(node.max_numeric_value(), Some(220.));
                assert_eq!(node.numeric_value(), Some(150.));
                assert_eq!(node.numeric_value_step(), Some(2.));
                assert_eq!(node.is_expanded(), Some(true));
                for action in [Action::Focus, Action::Increment, Action::Decrement, Action::SetValue, Action::Collapse]
                {
                    assert!(node.supports_action(action));
                }
                panels.handle_action(0, Action::Increment, None, window, cx);
                assert_eq!(panels.panel_sizes_px(), [148., 152., 200.]);
                panels.handle_action(0, Action::Decrement, None, window, cx);
                panels.handle_action(0, Action::Collapse, None, window, cx);
                let closed = info(panels, 0, cx);
                assert_eq!(closed.is_expanded(), Some(false));
                assert_eq!(closed.numeric_value(), Some(80.));
                assert!(closed.supports_action(Action::Expand));
                panels.handle_action(0, Action::Expand, None, window, cx);
                assert_eq!(panels.panel_sizes_px(), [150., 150., 200.]);
            }
            panels.handle_action(0, Action::SetValue, Some(300.), window, cx);
            assert_eq!(panels.panel_sizes_px(), [80., 220., 200.]);
            panels.set_enabled(false, cx);
            let disabled = info(panels, 0, cx);
            assert!(!disabled.supports_action(Action::Focus));
            assert!(!disabled.supports_action(Action::Decrement));
            panels.handle_action(0, Action::Decrement, None, window, cx);
            assert_eq!(panels.panel_sizes_px(), [80., 220., 200.]);
        })
    });
}

#[test]
fn workspace_fills_growing_parent_before_split_is_remeasured() {
    use gpui::Styled;
    let mut app = TestAppContext::single();
    let gaps = Rc::new(RefCell::new(Vec::new()));
    let samples = gaps.clone();
    let (_, cx) = app.add_window_view(move |window, cx| {
        let workspace = ResizablePanelSpec::new_render(move || {
            let samples = samples.clone();
            gpui::canvas(
                move |bounds, window, _| samples.borrow_mut().push(window.viewport_size().width - bounds.right()),
                |_, _, _, _| {},
            )
            .size_full()
        })
        .weight(1.);
        let builder = ResizablePanels::horizontal("inner")
            .show_border(false)
            .motion_enabled(false)
            .panel(workspace)
            .panel(ResizablePanelSpec::new_render(div).size(px(280.)));
        let mut panels = ResizablePanels::from_builder(builder, cx);
        // Simulate the previous frame of a collapsing outer sidebar.
        let mut previous = window.viewport_size();
        previous.width -= px(40.);
        panels.set_measured_size(previous, cx);
        panels.hide_panel(1, PanelHideMode::Completely, cx);
        panels
    });
    cx.run_until_parked();
    let gaps = gaps.borrow();
    assert!(!gaps.is_empty());
    assert!(gaps.iter().all(|gap| *gap == px(0.)), "right edge gaps: {gaps:?}");
}

struct SizedHost {
    width: gpui::Pixels,
    panels: gpui::Entity<ResizablePanels>,
}

impl gpui::Render for SizedHost {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement, Styled};
        div().w(self.width).h(px(400.)).child(self.panels.clone())
    }
}

/// A nested split measures after layout, so a resizing parent must not wait a frame to reach it.
#[test]
fn fixed_pane_stays_on_the_edge_in_every_frame_while_the_parent_resizes() {
    use gpui::{ParentElement, Styled};

    let mut app = TestAppContext::single();
    app.update(|cx| crate::init(cx).unwrap());
    let right_edges = Rc::new(RefCell::new(Vec::new()));
    let edges = right_edges.clone();
    let (host, cx) = app.add_window_view(|_, cx| {
        let fixed = ResizablePanelSpec::new_render(move || {
            let edges = edges.clone();
            div().size_full().child(
                gpui::canvas(move |bounds, _, _| edges.borrow_mut().push(bounds.right()), |_, _, _, _| {}).size_full(),
            )
        })
        .size(px(280.));
        let panels = ResizablePanels::horizontal("nested")
            .show_border(false)
            .panel(ResizablePanelSpec::new_render(div).weight(1.).min(px(160.)))
            .panel(fixed)
            .spawn(cx);
        SizedHost { width: px(1000.), panels }
    });
    cx.run_until_parked();
    for width in [px(940.), px(700.), px(900.)] {
        right_edges.borrow_mut().clear();
        host.update(cx, |host, cx| {
            host.width = width;
            cx.notify();
        });
        cx.run_until_parked();
        let edges = right_edges.borrow();
        assert!(!edges.is_empty());
        assert!(edges.iter().all(|&edge| edge == width), "parent {width}: {edges:?}");
    }
}

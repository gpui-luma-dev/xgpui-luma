//! Test opens a resizable window drawer. Design and the matrix preview the same template inline.
use std::sync::Arc;

use gpui::{
    AnyElement, AnyView, App, Context, Entity, Focusable, FocusHandle, SharedString, Subscription, Window, div,
    prelude::*, px, size,
};
use xgpui_luma::controls::button::HasPresenter;
use xgpui_luma::controls::button::Button;
use xgpui_luma::infra::{label::ReadingDirection, popup_placement::LayoutDirection};
use xgpui_luma_l10n::{self as l10n, L10nExt};
use super::choice_labels::{messages::*};
use crate::lab_controls::{Choice, labels};
use xgpui_luma::controls::resizable_panels::{ResizablePanelsTheme, StyledResizablePanelsTheme};
use xgpui_luma::controls::slide_panel::{
    SlidePanelEdge, SlidePanelGeometry, SlidePanelOverlayHandlers, SlidePanelResizeHandlers, SlidePanelSizeConfig,
    SlidePanelState, SlidePanelTopAnchor, SlidePanelResizeDrag, render_slide_panel_surface, render_slide_panel_overlay,
};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::{InteractionState, ThemeTokens};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, ZoomedText};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The frame standing for the window the drawer slides over.
const FRAME: (f32, f32) = (560., 320.);
const CELL_FRAME: (f32, f32) = (280., 160.);

const EDGES: [SlidePanelEdge; 6] = [
    SlidePanelEdge::Start,
    SlidePanelEdge::End,
    SlidePanelEdge::Left,
    SlidePanelEdge::Right,
    SlidePanelEdge::Top,
    SlidePanelEdge::Bottom,
];

fn size_config(edge: SlidePanelEdge) -> SlidePanelSizeConfig {
    SlidePanelSizeConfig::new(0., if edge.is_horizontal_main_axis() { 280. } else { 160. }, 720.)
}

/// The drawer's body, its spacing `scale` times its actual size.
fn content(scale: f32, cx: &App) -> gpui::Div {
    let right = ReadingDirection::of(cx) == LayoutDirection::RightToLeft
        && !cx.text_system().paragraph_support().supports_bidi();
    div()
        .size_full()
        .p(px(16. * scale))
        .text_color(ThemeTokens::default().palette.surface.panel.foreground)
        .flex()
        .flex_col()
        .gap(px(12. * scale))
        .text_left()
        .when(right, |body| body.text_right())
        .child(
            div()
                .debug_selector(|| "workshop-slide-heading".into())
                .child(cx.tr_message(msg_slide_panel_heading())),
        )
}

fn binding(control: &'static str, theme: &Theme) -> StyleBinding {
    StyleBinding::new(control, ThemeSource::Fixed(theme.clone()))
}

/// A drawer state open at `edge`, sized from `theme`'s `slide_panel.lss`. It opens at once; `motion` then
/// decides whether later opening and closing slide.
fn open_state(theme: &Theme, edge: SlidePanelEdge, focus: FocusHandle, motion: bool) -> SlidePanelState {
    let mut state = SlidePanelState::new(SlidePanelTopAnchor::WindowEdge, SlidePanelSizeConfig::new(0., 0., 10_000.))
        .motion_enabled(false)
        .with_geometry(SlidePanelGeometry::from_binding(&binding("slide_panel", theme)));
    state.set_backdrop_click_closes(false);
    state.open(edge, focus);
    state.set_motion_enabled(motion);
    state
}

/// The drawer in `state` inside a `frame`, drawn from `theme`, with inert handlers.
fn drawer(theme: &Theme, state: &SlidePanelState, frame: (f32, f32), cx: &App) -> AnyElement {
    let panels = StyledResizablePanelsTheme::new(binding("resizable_panels", theme));
    let look =
        xgpui_luma::controls::resizable_panels::resolve_resizable_panels(&panels.style(), InteractionState::default());
    let palette = ThemeTokens::default().palette.surface;
    let scale = theme.length_scale();
    let content = ZoomedText { scale, child: content(scale, cx).into_any_element() }.into_any_element();
    let handlers =
        SlidePanelOverlayHandlers { key_down: Box::new(|_, _, _| {}), backdrop_mouse_down: Box::new(|_, _, _| {}) };
    let resize = SlidePanelResizeHandlers {
        mouse_down: Box::new(|_, _, _| {}),
        drag_move: Box::new(|_, _, _| {}),
        mouse_up: Box::new(|_, _, _| {}),
        mouse_up_out: Box::new(|_, _, _| {}),
        hover: Box::new(|_, _, _| {}),
    };
    div()
        .w(px(frame.0))
        .h(px(frame.1))
        .bg(palette.subtle.background)
        .child(render_slide_panel_surface(
            palette.panel.background,
            &look,
            state,
            size(px(frame.0), px(frame.1)),
            content,
            handlers,
            resize,
            cx,
        ))
        .into_any_element()
}

struct SlidePanelHost {
    theme: Option<Theme>,
    edge: SlidePanelEdge,
    trigger: Entity<Button>,
    switch: Entity<Button>,
    close: Entity<Button>,
    state: SlidePanelState,
    preview: Option<SlidePanelState>,
    reopen: bool,
}

impl SlidePanelHost {
    fn new(cx: &mut Context<Self>) -> Self {
        let edge = SlidePanelEdge::End;
        let trigger = Button::new("workshop-slide-open")
            .label(msg_slide_panel_open())
            .on_activate(cx, |host: &mut Self, cx| host.open(cx))
            .spawn(cx);
        let switch = Button::new("workshop-slide-language")
            .label(msg_slide_panel_language())
            .on_activate(cx, |_, cx| {
                let tag = if cx.locale().is_some_and(|locale| locale.language_tag() == "ar") {
                    "en"
                } else {
                    "ar"
                };
                l10n::set_locale(tag.parse().expect("known workshop locale"), cx);
            })
            .spawn(cx);
        let close = Button::new("workshop-slide-close")
            .label(msg_slide_panel_close())
            .on_activate(cx, |host: &mut Self, cx| host.dismiss(cx))
            .spawn(cx);
        let state = SlidePanelState::new(SlidePanelTopAnchor::WindowEdge, size_config(edge))
            .aria_label(msg_slide_panel_heading())
            .aria_description(msg_slide_panel_body())
            .resize_handle(msg_slide_panel_resize(), cx, |host| &mut host.state);
        Self { theme: None, edge, trigger, switch, close, state, preview: None, reopen: false }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        self.state.open(self.edge, self.trigger.focus_handle(cx));
        cx.notify();
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.state.request_close() {
            cx.notify();
        }
    }

    fn replay(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.preview.as_mut()
            && state.request_close()
        {
            self.reopen = true;
            cx.notify();
        }
    }

    fn resize_handlers(cx: &Context<Self>) -> SlidePanelResizeHandlers {
        let finish = |host: &mut Self, _: &gpui::MouseUpEvent, _: &mut Window, cx: &mut Context<Self>| {
            if host.state.finish_resize() {
                cx.notify();
            }
        };
        SlidePanelResizeHandlers {
            mouse_down: Box::new(cx.listener(|host, event: &gpui::MouseDownEvent, window, cx| {
                if host.state.begin_resize(event.position, window.viewport_size(), cx) {
                    if let Some(focus) = host.state.resize_focus_handle() {
                        focus.focus(window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            })),
            drag_move: Box::new(cx.listener(|host, event: &gpui::DragMoveEvent<SlidePanelResizeDrag>, window, cx| {
                if host.state.update_resize(event.event.position, window.viewport_size(), cx) {
                    cx.notify();
                }
            })),
            mouse_up: Box::new(cx.listener(finish)),
            mouse_up_out: Box::new(cx.listener(finish)),
            hover: Box::new(cx.listener(|host, hovered: &bool, _, cx| {
                if host.state.set_resize_handle_hovered(*hovered) {
                    cx.notify();
                }
            })),
        }
    }
}

impl Render for SlidePanelHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = &self.theme else { return div() };
        if let Some(state) = &mut self.preview {
            state.sync_animation();
            if self.reopen && state.active_edge().is_none() {
                self.reopen = false;
                state.open(self.edge, self.trigger.focus_handle(cx));
            }
            state.schedule_animation_frame(window, cx);
            let frame = (FRAME.0 * theme.length_scale(), FRAME.1 * theme.length_scale());
            return div()
                .debug_selector(|| "workshop-sdk-slide-panel".into())
                .w(px(frame.0))
                .h(px(frame.1))
                .child(drawer(theme, state, frame, cx));
        }

        self.state.sync_animation();
        self.state.schedule_animation_frame(window, cx);
        self.state.schedule_pending_focus(window, cx, self.close.focus_handle(cx));
        let root = div().child(self.trigger.clone());
        if self.state.active_edge().is_none() {
            return root;
        }
        let panels = StyledResizablePanelsTheme::new(binding("resizable_panels", theme));
        let look = xgpui_luma::controls::resizable_panels::resolve_resizable_panels(
            &panels.style(),
            InteractionState::default(),
        );
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .map(|row| match ReadingDirection::of(cx) {
                LayoutDirection::LeftToRight => row.justify_end(),
                LayoutDirection::RightToLeft => row.flex_row_reverse().justify_start(),
            })
            .child(self.switch.clone())
            .child(self.close.clone());
        let body = content(1., cx).child(cx.tr_message(msg_slide_panel_body())).child(actions);
        let handlers = SlidePanelOverlayHandlers {
            key_down: Box::new(cx.listener(|host, event: &gpui::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => {
                        if host.state.handle_escape(window, cx) {
                            cx.notify();
                        }
                    }
                    "tab" => {
                        host.state.handle_tab_navigation(
                            host.close.focus_handle(cx),
                            &[host.switch.focus_handle(cx)],
                            event,
                            window,
                            cx,
                        );
                    }
                    _ => {}
                }
            })),
            backdrop_mouse_down: Box::new(cx.listener(|host, _, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                host.dismiss(cx);
            })),
        };
        let overlay = render_slide_panel_overlay(
            ThemeTokens::default().palette.surface.panel.background,
            &look,
            &self.state,
            window.viewport_size(),
            body.into_any_element(),
            handlers,
            Self::resize_handlers(cx),
            cx,
        );
        root.child(gpui::deferred(overlay).with_priority(10))
    }
}

pub(super) struct SlidePanelSurface {
    host: Entity<SlidePanelHost>,
    edge_picker: Choice,
    replay: Entity<Button>,
}

impl SlidePanelSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let host = cx.new(SlidePanelHost::new);
        let target = host.clone();
        let edge_picker = Choice::new(
            "slide-panel-edge",
            crate::language::messages::msg_wss_panel_edge(),
            look,
            labels(&["Start", "End", "Left", "Right", "Top", "Bottom"]),
            1,
            cx,
            move |_, index, cx| {
                target.update(cx, |host, cx| {
                    let edge = EDGES[index];
                    if host.edge.is_horizontal_main_axis() != edge.is_horizontal_main_axis() {
                        host.state.set_size_config(size_config(edge));
                    }
                    host.edge = edge;
                    if let Some(preview) = &mut host.preview {
                        preview.open(edge, host.trigger.focus_handle(cx));
                        host.reopen = false;
                    }
                    cx.notify();
                });
                cx.notify();
            },
        );
        let target = host.clone();
        let replay = look
            .button("workshop-surface-slide-panel-replay")
            .content(|_, _| div().child(crate::language::label(crate::language::messages::msg_wss_replay)))
            .on_activate(cx, move |_: &mut ControlSide, cx| target.update(cx, |host, cx| host.replay(cx)))
            .spawn(cx);
        super::group_surface::localize_options(
            &edge_picker,
            &[
                crate::language::messages::msg_wss_start,
                crate::language::messages::msg_wss_end,
                crate::language::messages::msg_wss_left,
                crate::language::messages::msg_wss_right,
                crate::language::messages::msg_wss_top,
                crate::language::messages::msg_wss_bottom,
            ],
            cx,
        );
        crate::language::Named::named(
            replay.clone(),
            crate::language::text(crate::language::messages::msg_wss_replay),
            cx,
        );
        Box::new(Self { host, edge_picker, replay })
    }
}

impl SurfaceControl for SlidePanelSurface {
    fn title(&self) -> &'static str {
        "Slide Panel"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.host.update(cx, |host, cx| {
            host.state.set_geometry(SlidePanelGeometry::from_binding(&binding("slide_panel", &theme)));
            host.preview = pinned.map(|_| open_state(&theme, host.edge, host.trigger.focus_handle(cx), true));
            host.theme = Some(theme);
            host.reopen = false;
            cx.notify();
        });
    }

    /// Design mode replaces the live trigger with a preview.
    fn set_enabled(&self, _enabled: bool, _cx: &mut App) {}

    fn template_states(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, _on_event: OnSurfaceEvent) -> Subscription {
        cx.observe(&self.host, |_, _, cx| cx.notify())
    }

    fn cell(&self, theme: &Theme, _id: SharedString, _states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let host = self.host.read(cx);
        drawer(theme, &open_state(theme, host.edge, host.trigger.focus_handle(cx), false), CELL_FRAME, cx)
    }

    fn options(&self) -> Option<AnyElement> {
        Some(div().flex().items_center().gap(px(12.)).child(self.edge_picker.clone()).into_any_element())
    }

    fn design_options(&self) -> Option<AnyElement> {
        Some(self.replay.clone().into_any_element())
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn live_drawer_resizes_mirrors_and_returns_focus() {
        use gpui::{point, MouseButton};
        let mut app = TestAppContext::single();
        app.update(xgpui_luma::focus::bind_default_focus_keys);
        let (page, cx) = open_surface(&mut app, "slide-panel");
        let host =
            cx.update(|_, cx| page.read(cx).side().read(cx).control_as::<SlidePanelSurface>().unwrap().host.clone());
        host.update(cx, |host, _| host.state.set_motion_enabled(false));
        let open = cx.debug_bounds("workshop-slide-open-face").unwrap();
        cx.simulate_click(open.center(), Default::default());
        cx.run_until_parked();
        let initial = cx.debug_bounds("slide-panel-shell").unwrap();
        assert!((initial.right() - cx.update(|window, _| window.viewport_size().width)).abs() <= px(1.));
        assert!(cx.update(|window, cx| host.read(cx).close.focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| host.read(cx).state.resize_focus_handle().unwrap().is_focused(window)));
        cx.simulate_keystrokes("left");
        cx.run_until_parked();
        let resized = cx.debug_bounds("slide-panel-shell").unwrap();
        assert_eq!(resized.size.width, initial.size.width + px(10.));
        cx.simulate_keystrokes("tab tab enter");
        cx.run_until_parked();
        let mirrored = cx.debug_bounds("slide-panel-shell").unwrap();
        assert!(mirrored.left().abs() <= px(1.));
        assert_eq!(mirrored.size, resized.size);
        assert!(cx.update(|window, cx| host.read(cx).switch.focus_handle(cx).is_focused(window)));
        let start = cx.debug_bounds("slide-panel-splitter").unwrap().center();
        assert!((start.x - mirrored.right()).abs() <= px(1.));
        let end = point(start.x + px(38.), start.y);
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(point(start.x + px(12.), start.y), MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("slide-panel-shell").unwrap().size.width, mirrored.size.width + px(38.));
        assert!(cx.update(|_, cx| !host.read(cx).state.is_resizing()));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("slide-panel-shell").is_none());
        assert!(cx.update(|window, cx| host.read(cx).trigger.focus_handle(cx).is_focused(window)));
    }

    #[test]
    fn physical_edges_stay_fixed_and_arrows_move_each_divider() {
        let mut app = TestAppContext::single();
        app.update(xgpui_luma::focus::bind_default_focus_keys);
        let (page, cx) = open_surface(&mut app, "slide-panel");
        let (host, picker) = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<SlidePanelSurface>().unwrap();
            (surface.host.clone(), surface.edge_picker.clone())
        });
        host.update(cx, |host, _| host.state.set_motion_enabled(false));
        let viewport = cx.update(|window, _| window.viewport_size());
        use SlidePanelEdge::*;
        for (edge, key) in [(Top, "down"), (Bottom, "up"), (Left, "right"), (Right, "left")] {
            cx.update(|_, cx| picker.select(EDGES.iter().position(|item| *item == edge).unwrap(), cx));
            cx.run_until_parked();
            let open = cx.debug_bounds("workshop-slide-open-face").unwrap();
            cx.simulate_click(open.center(), Default::default());
            cx.run_until_parked();
            let initial = cx.debug_bounds("slide-panel-shell").unwrap();
            let switch = cx.debug_bounds("workshop-slide-language-face").unwrap();
            cx.simulate_click(switch.center(), Default::default());
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("slide-panel-shell"), Some(initial));
            let gap = match edge {
                Top => initial.top(),
                Bottom => viewport.height - initial.bottom(),
                Left => initial.left(),
                Right => viewport.width - initial.right(),
                _ => unreachable!(),
            };
            assert!(gap.abs() <= px(1.), "{edge:?}: {initial:?}");
            let size = |bounds: gpui::Bounds<gpui::Pixels>| {
                if edge.is_horizontal_main_axis() {
                    bounds.size.width
                } else {
                    bounds.size.height
                }
            };
            if matches!(edge, Bottom | Right) {
                assert_eq!(size(initial), px(720.), "same axis retains its size");
            }
            cx.simulate_keystrokes("tab home");
            cx.run_until_parked();
            let minimum = if edge.is_horizontal_main_axis() {
                px(280.)
            } else {
                px(160.)
            };
            assert_eq!(size(cx.debug_bounds("slide-panel-shell").unwrap()), minimum);
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            assert_eq!(size(cx.debug_bounds("slide-panel-shell").unwrap()), minimum + px(10.), "{edge:?}");
            cx.simulate_keystrokes("end");
            cx.run_until_parked();
            assert_eq!(size(cx.debug_bounds("slide-panel-shell").unwrap()), px(720.));
            let close = cx.debug_bounds("workshop-slide-close-face").unwrap();
            cx.simulate_click(close.center(), Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds("slide-panel-shell").is_none());
        }
    }

    #[test]
    fn the_slide_panel_page_draws_the_open_drawer() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "slide-panel");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<SlidePanelSurface>().is_some()));
        side.update(cx, |side, cx| side.choose_work_mode(crate::workshop::surface_page::WorkMode::Design, cx));
        cx.run_until_parked();
        let drawn = cx.debug_bounds("workshop-sdk-slide-panel").expect("the drawer is drawn");
        assert_eq!(drawn.size.width, px(FRAME.0), "in its frame");

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "the matrix draws the drawer");
    }
}

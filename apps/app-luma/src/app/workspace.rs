//! Workspace navigation: the gestures and keys shared by App Luma's pages, and the list of input
//! actions the Settings screen shows.
//!
//! GPUI cannot visually transform an arbitrary view, so pages pan and reset; only the Workshop control
//! stage zooms, by drawing its control at the new size.
use gpui::{
    AnyView, App, Context, Global, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Render, Window, actions, div, point, prelude::*, px,
};
use xgpui_luma_l10n::Message;

use crate::language::messages::*;

actions!(workspace, [ResetView, ZoomIn, ZoomOut]);

/// Reset, zoom in and zoom out, with the command modifier.
pub(crate) const KEYS: [&str; 3] = if cfg!(target_os = "macos") {
    ["cmd-0", "cmd-=", "cmd--"]
} else {
    ["ctrl-0", "ctrl-=", "ctrl--"]
};

/// Bind the navigation keys.
pub(crate) fn init(cx: &mut App) {
    let [reset, zoom_in, zoom_out] = KEYS;
    cx.bind_keys([
        KeyBinding::new(reset, ResetView, None),
        KeyBinding::new(zoom_in, ZoomIn, None),
        KeyBinding::new(zoom_out, ZoomOut, None),
    ]);
}

/// Whether Space is held, which turns a left drag into a pan.
#[derive(Default)]
pub(crate) struct SpaceHeld(pub bool);

impl Global for SpaceHeld {}

pub(crate) fn space_held(cx: &App) -> bool {
    cx.try_global::<SpaceHeld>().is_some_and(|held| held.0)
}

/// Whether a press starts a pan: the middle button, or the left one while Space is held.
pub(crate) fn starts_pan(button: MouseButton, cx: &App) -> bool {
    button == MouseButton::Middle || (button == MouseButton::Left && space_held(cx))
}

/// One input action, as Settings lists it.
pub(crate) struct InputAction {
    pub action: fn() -> Message<'static>,
    pub place: fn() -> Message<'static>,
    pub gesture: fn() -> Message<'static>,
}

macro_rules! input {
    ($action:ident, $place:ident, $gesture:ident) => {
        InputAction { action: $action, place: $place, gesture: $gesture }
    };
}

pub(crate) const INPUT_ACTIONS: [InputAction; 10] = [
    input!(msg_settings_input_pan, msg_settings_input_place_pages, msg_settings_input_pan_keys),
    input!(msg_settings_input_reset, msg_settings_input_place_pages, msg_settings_input_reset_keys),
    input!(msg_settings_input_stage_pan, msg_settings_input_place_stage, msg_settings_input_stage_pan_keys),
    input!(msg_settings_input_zoom, msg_settings_input_place_stage, msg_settings_input_zoom_keys),
    input!(msg_settings_input_resize, msg_settings_input_place_stage, msg_settings_input_resize_keys),
    input!(msg_settings_input_sidebar, msg_settings_input_place_sidebar, msg_settings_input_sidebar_keys),
    input!(msg_settings_input_divider, msg_settings_input_place_sidebar, msg_settings_input_divider_keys),
    input!(msg_settings_input_move, msg_settings_input_place_window, msg_settings_input_move_keys),
    input!(msg_settings_input_maximize, msg_settings_input_place_window, msg_settings_input_maximize_keys),
    input!(msg_settings_input_focus, msg_settings_input_place_keyboard, msg_settings_input_focus_keys),
];

/// A page that pans as a whole.
pub(crate) struct WorkspacePan {
    content: AnyView,
    pan: Point<Pixels>,
    /// Where the drag in progress started, and the pan then.
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
}

impl WorkspacePan {
    pub(crate) fn new(content: AnyView) -> Self {
        Self { content, pan: Point::default(), drag: None }
    }

    /// Show another page, unpanned.
    pub(crate) fn show(&mut self, content: AnyView, cx: &mut Context<Self>) {
        self.content = content;
        self.reset(cx);
    }

    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) {
        self.pan = Point::default();
        self.drag = None;
        cx.notify();
    }
}

impl Render for WorkspacePan {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("workspace-pan")
            .size_full()
            .overflow_hidden()
            // Before the page's own controls, so a pan never presses one.
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if starts_pan(event.button, cx) {
                    this.drag = Some((event.position, this.pan));
                    cx.stop_propagation();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                let Some((start, pan)) = this.drag else {
                    return;
                };
                if event.pressed_button.is_none() {
                    this.drag = None;
                    return;
                }
                // Keep part of the page in the window.
                let limit = window.viewport_size();
                let (x, y) = (f32::from(limit.width) * 0.75, f32::from(limit.height) * 0.75);
                let moved = pan + (event.position - start);
                this.pan = point(px(f32::from(moved.x).clamp(-x, x)), px(f32::from(moved.y).clamp(-y, y)));
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| this.drag = None))
            .on_mouse_up(MouseButton::Middle, cx.listener(|this, _: &MouseUpEvent, _, _| this.drag = None))
            .child(
                div()
                    .debug_selector(|| "workspace-page".into())
                    .relative()
                    .left(self.pan.x)
                    .top(self.pan.y)
                    .size_full()
                    .child(self.content.clone()),
            )
    }
}

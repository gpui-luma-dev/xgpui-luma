use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

use gpui::{
    AnyWindowHandle, App, Bounds, Context, CursorStyle, DispatchPhase, Div, FocusHandle, Global, KeyDownEvent,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, ScrollEvent, Stateful, Subscription,
    WeakEntity, Window, canvas, prelude::*,
};

use super::{
    NavigationContext, NavigationSource, Navigation, SurfacePreferences, SurfaceTool,
    gesture::Gesture,
    policy::{Common, Navigator, Tool},
};
use crate::interaction::ScrollBoundaryPolicy;

// Space can go down before a surface gets focus. Key-up may go to a different
// control, so observe the focus scope without consuming either key event.
struct HeldSpace {
    window: AnyWindowHandle,
    _activation: Subscription,
    _focus_lost: Subscription,
}
impl Global for HeldSpace {}

/// Whether Space is held in this window's surface scope.
pub fn space_held(window: &Window, cx: &App) -> bool {
    cx.try_global::<HeldSpace>().is_some_and(|key| key.window == window.window_handle())
}

fn release_space(window: &Window, cx: &mut App) {
    if space_held(window, cx) {
        cx.remove_global::<HeldSpace>();
    }
}

type Project<V, M> = fn(&mut V) -> &mut M;

/// One retained input binding. The owner keeps the model and supplies it at attachment time.
pub struct Surface<M, T = ()> {
    // GPUI retains multiple listeners across frames. They share a gesture and never own the model.
    state: Rc<State<M, T>>,
}

pub(super) struct State<M, T> {
    pub(super) tool: Tool<M, T>,
    pub(super) gesture: Cell<Gesture<T>>,
    navigate_camera: Navigator<M>,
    pub(super) double_click: Option<fn(&mut M, Point<Pixels>)>,
    zoom_only: bool,
    preferences: Cell<SurfacePreferences>,
    boundary: ScrollBoundaryPolicy,
    focus: FocusHandle,
    bounds: Cell<Bounds<Pixels>>,
    observers: OnceCell<[Subscription; 2]>,
}

impl<M, T: Copy> Surface<M, T> {
    pub(super) fn new(cx: &mut App, common: Common<M>, tool: Tool<M, T>) -> Self {
        Self {
            state: Rc::new(State {
                tool,
                gesture: Cell::default(),
                navigate_camera: common.navigate,
                double_click: common.double_click,
                zoom_only: common.zoom_only,
                preferences: Cell::new(common.preferences),
                boundary: common.boundary,
                focus: cx.focus_handle(),
                bounds: Cell::default(),
                observers: OnceCell::new(),
            }),
        }
    }

    /// The persistent editor tool, unaffected by temporary panning. Other surfaces return `None`.
    pub fn tool(&self) -> Option<SurfaceTool> {
        self.state.editor_tool().map(Cell::get)
    }

    /// Switch tools, rolling back an unfinished edit on the bound model. Notify the view after switching.
    /// Re-selecting the current tool or calling this on a non-editor leaves the gesture alone.
    pub fn set_tool(&self, tool: SurfaceTool, model: &mut M) {
        if let Some(cancel) = self.change_tool(tool) {
            cancel(model);
        }
    }

    /// Like [`Self::set_tool`] when the model itself owns the surface.
    pub fn set_tool_on(model: &mut M, surface: fn(&M) -> &Self, tool: SurfaceTool) {
        if let Some(cancel) = surface(model).change_tool(tool) {
            cancel(model);
        }
    }

    fn change_tool(&self, tool: SurfaceTool) -> Option<fn(&mut M)> {
        if self.state.editor_tool()?.replace(tool) == tool {
            return None;
        }
        self.state.take_cancel()
    }

    /// Apply preferences to subsequent scroll and pinch events without rebinding.
    pub fn set_preferences(&self, preferences: SurfacePreferences) {
        self.state.preferences.set(preferences);
    }

    /// Release gesture ownership and run the registered rollback for an active edit.
    pub fn cancel(&self, model: &mut M) {
        if let Some(cancel) = self.state.take_cancel() {
            cancel(model);
        }
    }

    /// Cancel when the model itself owns the binding. The borrow ends before rollback.
    pub fn cancel_on(model: &mut M, surface: fn(&M) -> &Self) {
        if let Some(cancel) = surface(model).state.take_cancel() {
            cancel(model);
        }
    }

    /// True from a claimed press until release or cancellation.
    pub fn is_active(&self) -> bool {
        self.state.gesture.get().button().is_some()
    }
}

impl<M: 'static, T: Copy + 'static> State<M, T> {
    fn listener<V: 'static, E>(
        self: &Rc<Self>,
        cx: &Context<V>,
        handle: impl Fn(&Rc<Self>, &mut V, &E, &mut Window, &mut Context<V>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let state = Rc::clone(self);
        cx.listener(move |view, event, window, cx| handle(&state, view, event, window, cx))
    }

    // A drag survives redraws and releases over other elements. Install before
    // the press, as the first move can arrive before the next paint.
    fn capture<V: 'static>(self: Rc<Self>, owner: WeakEntity<V>, model: Project<V, M>, window: &mut Window) {
        let mover = owner.clone();
        let drag = Rc::clone(&self);
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase != DispatchPhase::Capture || drag.gesture.get().button().is_none() {
                return;
            }
            let _ = mover.update(cx, |view, cx| {
                if event.pressed_button == drag.gesture.get().button() {
                    drag.advance(model(view), event.position, event.modifiers, false, cx);
                    cx.stop_propagation();
                    cx.notify();
                } else {
                    drag.cancel(model(view), cx);
                }
            });
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && self.gesture.get().button() == Some(event.button) {
                let _ = owner.update(cx, |view, cx| {
                    self.advance(model(view), event.position, event.modifiers, true, cx);
                    cx.stop_propagation();
                    cx.notify();
                });
            }
        });
    }

    fn cancel<V: 'static>(&self, model: &mut M, cx: &mut Context<V>) -> bool {
        if self.gesture.get().button().is_none() {
            return false;
        }
        if let Some(cancel) = self.take_cancel() {
            cancel(model);
        }
        cx.notify();
        true
    }

    fn observe<V: 'static>(self: &Rc<Self>, window: &mut Window, cx: &mut Context<V>, model: Project<V, M>) {
        self.observers.get_or_init(|| {
            let blur = Rc::downgrade(self);
            let activation = Rc::downgrade(self);
            [
                cx.on_blur(&self.focus, window, move |owner, _, cx| {
                    if let Some(state) = blur.upgrade() {
                        state.cancel(model(owner), cx);
                    }
                }),
                cx.observe_window_activation(window, move |owner, window, cx| {
                    if !window.is_window_active()
                        && let Some(state) = activation.upgrade()
                    {
                        state.cancel(model(owner), cx);
                    }
                }),
            ]
        });
    }
}

impl<M, T: Copy> State<M, T> {
    pub(super) fn editor_tool(&self) -> Option<&Cell<SurfaceTool>> {
        match &self.tool {
            Tool::Editor(editor) => Some(&editor.active),
            _ => None,
        }
    }

    pub(super) fn apply_navigation(
        &self,
        model: &mut M,
        request: Navigation,
        source: NavigationSource,
        cx: &mut App,
    ) -> bool {
        match self.navigate_camera {
            Navigator::Model(apply) => apply(model, request),
            Navigator::Viewport(apply) => {
                apply(model, request, NavigationContext { bounds: self.bounds.get(), source, app: cx })
            }
        }
    }
}

impl<M: 'static, T: Copy + 'static> State<M, T> {
    fn navigate<V: 'static>(
        &self,
        model: &mut M,
        request: Option<Navigation>,
        source: NavigationSource,
        cx: &mut Context<V>,
    ) {
        let Some(request) = request else { return };
        self.cancel(model, cx);
        let moved = self.apply_navigation(model, request, source, cx);
        if self.boundary.consumes(moved) {
            cx.stop_propagation();
        }
        if moved {
            cx.notify();
        }
    }
}

/// Apply surface input to an identified GPUI div, leaving its layout and paint unchanged.
pub trait SurfaceExt: Sized {
    /// Observe Space on a common ancestor so it can be held before the first click.
    /// A standalone focused surface also tracks Space itself.
    fn surface_scope<V: 'static>(self, cx: &Context<V>) -> Self;

    /// Bind navigation and the active tool. Children such as minimaps can consume
    /// presses, scroll and pinch before they reach the viewport.
    fn surface<V: 'static, M: 'static, T: Copy + 'static>(
        self,
        surface: &Surface<M, T>,
        model: fn(&mut V) -> &mut M,
        cx: &Context<V>,
    ) -> Self;
}

impl SurfaceExt for Stateful<Div> {
    fn surface_scope<V: 'static>(self, cx: &Context<V>) -> Self {
        self.capture_key_down(cx.listener(|_, key: &KeyDownEvent, window, cx| {
            if key.keystroke.key == "space" && !space_held(window, cx) {
                let activation = cx.observe_window_activation(window, |_, window, cx| release_space(window, cx));
                let focus_lost = cx.on_focus_lost(window, |_, window, cx| release_space(window, cx));
                cx.set_global(HeldSpace {
                    window: window.window_handle(),
                    _activation: activation,
                    _focus_lost: focus_lost,
                });
            }
        }))
        .capture_key_up(|key, window, cx| {
            if key.keystroke.key == "space" {
                release_space(window, cx);
            }
        })
    }

    fn surface<V: 'static, M: 'static, T: Copy + 'static>(
        self,
        surface: &Surface<M, T>,
        model: fn(&mut V) -> &mut M,
        cx: &Context<V>,
    ) -> Self {
        let surface_tool = surface.tool();
        let state = &surface.state;
        let gesture = state.gesture.get();
        let surface = self.when(!state.zoom_only, |div| div.track_focus(&state.focus).surface_scope(cx));
        let surface = match gesture {
            Gesture::Pan { .. } => surface.cursor(CursorStyle::ClosedHand),
            _ if !state.zoom_only && (matches!(state.tool, Tool::Viewer) || surface_tool == Some(SurfaceTool::Pan)) => {
                surface.cursor(CursorStyle::OpenHand)
            }
            _ => surface,
        };
        let layout = Rc::clone(state);
        let capture = Rc::clone(state);
        let owner = cx.weak_entity();
        surface
            .on_any_mouse_down(state.listener(cx, move |press, view, event: &MouseDownEvent, window, cx| {
                if press.zoom_only || !press.begin(model(view), event, space_held(window, cx)) {
                    return;
                }
                press.observe(window, cx, model);
                press.focus.focus(window, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .capture_key_down(state.listener(cx, move |state, view, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && state.cancel(model(view), cx) {
                    cx.stop_propagation();
                }
            }))
            .on_scroll(state.listener(cx, move |state, view, event: &ScrollEvent, _, cx| {
                if state.zoom_only && !event.modifiers.control && !event.modifiers.platform {
                    return;
                }
                state.navigate(
                    model(view),
                    state.preferences.get().scroll(event, state.bounds.get().center()),
                    NavigationSource::Scroll,
                    cx,
                );
            }))
            .on_pinch(state.listener(cx, move |state, view, event: &PinchEvent, _, cx| {
                let zoom = state.preferences.get().zoom(
                    event.position,
                    state.bounds.get().center(),
                    (1. + f64::from(event.delta)).max(0.01),
                );
                state.navigate(model(view), zoom, NavigationSource::Pinch, cx);
            }))
            .child(
                canvas(
                    move |bounds, _, _| layout.bounds.set(bounds),
                    move |_, _, window, _| capture.capture(owner, model, window),
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
    }
}

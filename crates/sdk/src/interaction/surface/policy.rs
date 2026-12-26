use std::cell::Cell;
use gpui::{App, Bounds, Modifiers, Pixels, Point};
use super::{EditorSurface, Navigation, Surface, SurfacePreferences, SurfaceTool};
use crate::interaction::ScrollBoundaryPolicy;

type Position = Point<Pixels>;

/// The GPUI input that produced the current camera request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationSource {
    Drag,
    Scroll,
    Pinch,
}

/// Per-event data for surfaces that share a camera, report gestures or synchronize controls.
pub struct NavigationContext<'a> {
    pub bounds: Bounds<Pixels>,
    pub source: NavigationSource,
    pub app: &'a mut App,
}

/// Build a viewport using [`Self::viewer`], [`Self::editor`] or [`Self::drawing`].
/// Tool-specific callbacks are available only on their corresponding builder.
#[must_use]
pub struct SurfacePolicy<M, B = ()> {
    common: Common<M>,
    bindings: B,
}

pub(super) struct Common<M> {
    pub preferences: SurfacePreferences,
    pub boundary: ScrollBoundaryPolicy,
    pub navigate: Navigator<M>,
    pub double_click: Option<fn(&mut M, Position)>,
    pub zoom_only: bool,
}

pub(super) enum Navigator<M> {
    Model(fn(&mut M, Navigation) -> bool),
    Viewport(fn(&mut M, Navigation, NavigationContext<'_>) -> bool),
}

pub(super) enum Tool<M, T> {
    Viewer,
    Editor(EditorBindings<M, T>),
    Drawing(DrawingBindings<M>),
}

/// Editor operations. The boolean on selection and drag start means additive selection.
/// The boolean on movement and release means free movement without snapping.
pub struct EditorBindings<M, T> {
    pub(super) active: Cell<SurfaceTool>,
    pub(super) marquee: bool,
    pub(super) marquee_when: fn(Modifiers) -> bool,
    pub(super) background_click: Option<fn(&mut M, Position)>,
    pub(super) additive: fn(Modifiers) -> bool,
    pub(super) free: fn(Modifiers) -> bool,
    pub(super) pick: fn(&M, Position) -> Option<T>,
    pub(super) select: fn(&mut M, Option<T>, bool),
    pub(super) move_start: fn(&mut M, T, Position, bool),
    pub(super) marquee_start: fn(&mut M, Position, bool),
    pub(super) drag: fn(&mut M, Position, bool),
    pub(super) release: fn(&mut M, Position, bool),
    pub(super) cancel: fn(&mut M),
}

/// Drawing operations. A press starts a stroke immediately, including a single dab.
pub struct DrawingBindings<M> {
    pub(super) start: fn(&mut M, Position),
    pub(super) drag: fn(&mut M, Position),
    pub(super) release: fn(&mut M, Position),
    pub(super) cancel: fn(&mut M),
    pub(super) secondary: Option<fn(&mut M, Position)>,
}

impl<M, B> SurfacePolicy<M, B> {
    fn new(bindings: B) -> Self {
        Self {
            common: Common {
                preferences: SurfacePreferences::default(),
                boundary: ScrollBoundaryPolicy::Contain,
                navigate: Navigator::Model(|_, _| false),
                double_click: None,
                zoom_only: false,
            },
            bindings,
        }
    }

    /// Override default scroll and zoom behavior.
    pub fn preferences(mut self, preferences: SurfacePreferences) -> Self {
        self.common.preferences = preferences;
        self
    }

    /// Use `Chain` to pass unhandled scroll or pinch to an ancestor. Defaults to `Contain`.
    pub fn scroll_boundary(mut self, boundary: ScrollBoundaryPolicy) -> Self {
        self.common.boundary = boundary;
        self
    }

    /// Apply camera requests. Return whether the camera moved for scroll chaining.
    pub fn on_navigate(mut self, navigate: fn(&mut M, Navigation) -> bool) -> Self {
        self.common.navigate = Navigator::Model(navigate);
        self
    }

    /// Apply navigation with the initiating viewport's bounds and access to GPUI controls.
    pub fn on_navigate_in(mut self, navigate: fn(&mut M, Navigation, NavigationContext<'_>) -> bool) -> Self {
        self.common.navigate = Navigator::Viewport(navigate);
        self
    }

    /// Handle a primary double-click before starting a tool or background pan.
    pub fn on_double_click(mut self, action: fn(&mut M, Position)) -> Self {
        self.common.double_click = Some(action);
        self
    }
}

impl<M> SurfacePolicy<M> {
    /// Primary drag pans. Middle drag and Space + primary drag pan in every preset.
    pub fn viewer() -> Self {
        Self::new(())
    }

    /// Drag content to manipulate it. Empty space pans unless marquee is enabled.
    pub fn editor<T: Copy>() -> SurfacePolicy<M, EditorBindings<M, T>> {
        SurfacePolicy::new(EditorBindings {
            active: Cell::new(SurfaceTool::Select),
            marquee: false,
            marquee_when: |_| false,
            background_click: None,
            additive: |keys| keys.shift,
            free: |keys| keys.alt,
            pick: |_, _| None,
            select: |_, _, _| {},
            move_start: |_, _, _, _| {},
            marquee_start: |_, _, _| {},
            drag: |_, _, _| {},
            release: |_, _, _| {},
            cancel: |_| {},
        })
    }

    /// Primary press begins a stroke.
    pub fn drawing() -> SurfacePolicy<M, DrawingBindings<M>> {
        SurfacePolicy::new(DrawingBindings {
            start: |_, _| {},
            drag: |_, _| {},
            release: |_, _| {},
            cancel: |_| {},
            secondary: None,
        })
    }

    /// For a scrollable gallery, reserve pinch and modified scroll for zoom.
    /// Leave plain scrolling, pointer presses and keyboard focus to the enclosing controls.
    pub fn zoom_only(mut self) -> Self {
        self.common.zoom_only = true;
        self
    }

    /// Allocate the retained focus and gesture state for one viewer.
    pub fn bind(self, cx: &mut App) -> Surface<M> {
        Surface::new(cx, self.common, Tool::Viewer)
    }
}

impl<M, T: Copy> SurfacePolicy<M, EditorBindings<M, T>> {
    /// Choose the starting tool. Editors default to [`SurfaceTool::Select`].
    pub fn initial_tool(mut self, tool: SurfaceTool) -> Self {
        *self.bindings.active.get_mut() = tool;
        self
    }

    /// Start a marquee on an empty-space drag instead of panning.
    pub fn background_marquee(mut self) -> Self {
        self.bindings.marquee = true;
        self
    }

    /// Give a modified marquee drag priority over picked objects and background panning.
    pub fn marquee_when(mut self, matches: fn(Modifiers) -> bool) -> Self {
        self.bindings.marquee_when = matches;
        self
    }

    /// Distinguish an empty-space click from a background pan, e.g. to sample a pixel.
    pub fn on_background_click(mut self, click: fn(&mut M, Position)) -> Self {
        self.bindings.background_click = Some(click);
        self
    }

    /// Override Shift for additive selection and Alt for free movement.
    pub fn modifiers(mut self, additive: fn(Modifiers) -> bool, free: fn(Modifiers) -> bool) -> Self {
        self.bindings.additive = additive;
        self.bindings.free = free;
        self
    }

    /// Pick once at the initial press. Return `None` for empty space.
    pub fn hit_test(mut self, pick: fn(&M, Position) -> Option<T>) -> Self {
        self.bindings.pick = pick;
        self
    }

    /// Handle a click that never crossed the drag threshold.
    pub fn on_select(mut self, select: fn(&mut M, Option<T>, bool)) -> Self {
        self.bindings.select = select;
        self
    }

    /// Start moving the picked object at the original press position.
    pub fn on_move_start(mut self, start: fn(&mut M, T, Position, bool)) -> Self {
        self.bindings.move_start = start;
        self
    }

    /// Begin a marquee at the original press position.
    pub fn on_marquee_start(mut self, start: fn(&mut M, Position, bool)) -> Self {
        self.bindings.marquee_start = start;
        self
    }

    /// Move the active selection or marquee.
    pub fn on_drag(mut self, drag: fn(&mut M, Position, bool)) -> Self {
        self.bindings.drag = drag;
        self
    }

    /// Finish a drag at its final position, including an outside release.
    pub fn on_release(mut self, release: fn(&mut M, Position, bool)) -> Self {
        self.bindings.release = release;
        self
    }

    /// Roll back an interrupted edit.
    pub fn on_cancel(mut self, cancel: fn(&mut M)) -> Self {
        self.bindings.cancel = cancel;
        self
    }

    /// Allocate the retained focus and gesture state for one editor.
    pub fn bind(self, cx: &mut App) -> EditorSurface<M, T> {
        Surface::new(cx, self.common, Tool::Editor(self.bindings))
    }
}

impl<M> SurfacePolicy<M, DrawingBindings<M>> {
    /// Start a stroke at the press position.
    pub fn on_stroke_start(mut self, start: fn(&mut M, Position)) -> Self {
        self.bindings.start = start;
        self
    }

    /// Continue the current stroke.
    pub fn on_drag(mut self, drag: fn(&mut M, Position)) -> Self {
        self.bindings.drag = drag;
        self
    }

    /// Finish a stroke at the release position.
    pub fn on_release(mut self, release: fn(&mut M, Position)) -> Self {
        self.bindings.release = release;
        self
    }

    /// End an interrupted stroke.
    pub fn on_cancel(mut self, cancel: fn(&mut M)) -> Self {
        self.bindings.cancel = cancel;
        self
    }

    /// Optionally handle a secondary press, for example to inspect a pixel.
    pub fn on_secondary(mut self, secondary: fn(&mut M, Position)) -> Self {
        self.bindings.secondary = Some(secondary);
        self
    }

    /// Allocate the retained focus and gesture state for one drawing surface.
    pub fn bind(self, cx: &mut App) -> Surface<M> {
        Surface::new(cx, self.common, Tool::Drawing(self.bindings))
    }
}

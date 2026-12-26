//! Typed input policies for pannable viewers, editors and drawing tools.
//!
//! Bind once per viewport, then attach the retained surface to its element on each render.
//! Callbacks receive the model selected by the attachment and logical window coordinates.
//! Use [`SurfaceExt::surface_scope`] on the window root to support Space before the first click.
//!
//! ```
//! use gpui::{Context, IntoElement, div, prelude::*};
//! use xgpui_luma::interaction::surface::{EditorSurface, SurfaceExt, SurfacePolicy};
//!
//! struct View {
//!     selected: Option<u32>,
//!     input: EditorSurface<Option<u32>, u32>,
//! }
//!
//! impl View {
//!     fn new(cx: &mut Context<Self>) -> Self {
//!         Self {
//!             selected: None,
//!             input: SurfacePolicy::editor()
//!                 .background_marquee()
//!                 .hit_test(|_, at| (at.x.as_f32() < 50.).then_some(1))
//!                 .on_select(|selected, id, _| *selected = id)
//!                 .bind(cx),
//!         }
//!     }
//!
//!     fn viewport(&self, cx: &Context<Self>) -> impl IntoElement {
//!         div().id("view").size_full().surface(&self.input, |view| &mut view.selected, cx)
//!     }
//! }
//! ```
mod element;
mod gesture;
mod policy;

use gpui::{Pixels, Point, ScrollEvent, px};
pub use element::{Surface, SurfaceExt, space_held};
pub use policy::{NavigationContext, NavigationSource, SurfacePolicy, EditorBindings, DrawingBindings};

/// A bound editor whose hit test returns a stable, copyable object key.
pub type EditorSurface<M, T> = Surface<M, T>;

/// Primary drag behavior for an editor. Scroll, pinch and temporary pan stay available in either tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfaceTool {
    /// Drag anywhere to navigate without changing the selection.
    Pan,
    /// Use the editor's hit testing, selection and drag callbacks.
    #[default]
    Select,
}

/// A camera request. Positive pan deltas move the content right and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Navigation {
    /// Translate by a distance in screen pixels.
    Pan(Point<Pixels>),
    /// Multiply scale while keeping the source point under the anchor fixed.
    Zoom { anchor: Point<Pixels>, factor: f64 },
}

/// Interpretation of unmodified scroll input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollPreference {
    /// Treat precise deltas as pan and line deltas as wheel zoom.
    #[default]
    Automatic,
    Pan,
    Zoom,
}

/// The point kept fixed during wheel and pinch zoom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoomAnchor {
    #[default]
    Pointer,
    Center,
}

/// Control or Command always forces scroll to zoom. Pinch always zooms.
/// User choices are independent of the active editing tool. Native gesture recognition
/// (including macOS three-finger zoom) is configured on the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfacePreferences {
    pub scroll: ScrollPreference,
    pub zoom_anchor: ZoomAnchor,
}

impl SurfacePreferences {
    fn zoom(self, at: Point<Pixels>, center: Point<Pixels>, factor: f64) -> Option<Navigation> {
        let anchor = match self.zoom_anchor {
            ZoomAnchor::Pointer => at,
            ZoomAnchor::Center => center,
        };
        (factor.is_finite() && factor > 0. && factor != 1.).then_some(Navigation::Zoom { anchor, factor })
    }

    fn scroll(self, event: &ScrollEvent, center: Point<Pixels>) -> Option<Navigation> {
        let delta = event.delta.pixel_delta(px(24.));
        if !delta.x.as_f32().is_finite() || !delta.y.as_f32().is_finite() {
            return None;
        }
        let pan = match self.scroll {
            ScrollPreference::Automatic => event.delta.precise(),
            ScrollPreference::Pan => true,
            ScrollPreference::Zoom => false,
        };
        if pan && !event.modifiers.control && !event.modifiers.platform {
            return (delta != Point::default()).then_some(Navigation::Pan(delta));
        }
        self.zoom(event.position, center, (f64::from(delta.y.as_f32()) * 0.005).clamp(-1., 1.).exp())
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests;

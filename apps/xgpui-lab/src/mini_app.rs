//! The contract between the Lab shell and the mini apps it hosts.
//!
//! The shell owns window chrome, navigation and mounting. A mini app owns its pages, its state and
//! any work that runs while it is visible. The shell talks to a mini app only through this module:
//!
//! * [`MiniApp`] is implemented on the mini app's own view type, in terms of `Context<Self>`.
//! * [`Mounted`] is the object-safe handle the shell stores. It is implemented once, for every
//!   `Entity<T: MiniApp>`, so a mini app never writes any glue.
//!
//! # Lifecycle
//!
//! The shell constructs a mini app on the first visit to one of its pages and keeps it for the life
//! of the window. Each navigation is `leave` on the page being left, then `enter` on the page being
//! shown, one call each; the same mini app receives both when navigating between its own pages.
//! `leave` is where a mini app stops animations and cancels or parks background work.
#[cfg(all(test, feature = "test-support"))]
use std::any::Any;

use std::sync::Arc;

use std::{collections::HashMap, hash::Hash};

use gpui::{AnyView, App, Context, Entity, IntoElement, Render, Window, WindowColorMode, div, prelude::*};
use xgpui_luma_look_radix::Look;

/// What a mini app needs from the window's colour pipeline while it is visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ColorRequirement {
    /// Whatever the user negotiated: wide gamut when the display supports it.
    #[default]
    Any,
    /// Effects that capture the frame, which is only supported in SDR.
    Sdr,
    /// Explicitly wide-gamut SDR, for pages that compare presentation modes.
    WideGamut,
}

impl ColorRequirement {
    /// The window colour mode this requirement forces, or `None` to leave the user's choice.
    fn window_mode(self) -> Option<WindowColorMode> {
        match self {
            Self::Any => None,
            Self::Sdr => Some(WindowColorMode::Default),
            Self::WideGamut => Some(WindowColorMode::WideGamutSdr),
        }
    }
}

/// Window-level presentation a mini app asks the shell to apply. The shell is the only code that
/// changes the window's colour mode, and it restores the user's choice when a mini app stops
/// asking. A page that offers a mode switch of its own keeps that choice as state and reports it
/// here; it never calls `Window::set_color_mode` itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Presentation {
    pub color: ColorRequirement,
    /// Opt the window into macOS three-finger vertical-drag zoom (delivered as pinch events, with
    /// pinch itself suppressed). Other platforms ignore it. Like the colour mode, only the shell
    /// changes it, and it is switched off again when the page is left.
    pub three_finger_zoom: bool,
    /// Hide native and Lab title bar controls while a window overlay is open.
    pub hide_titlebar: bool,
    /// Let an appearance diagnostic control the window chrome while visible.
    pub controls_appearance: bool,
}

impl Presentation {
    const STANDARD: Self = Self {
        color: ColorRequirement::Any,
        three_finger_zoom: false,
        hide_titlebar: false,
        controls_appearance: false,
    };
    pub(crate) const SDR: Self = Self { color: ColorRequirement::Sdr, ..Self::STANDARD };
    pub(crate) const WIDE_GAMUT: Self = Self { color: ColorRequirement::WideGamut, ..Self::STANDARD };
    pub(crate) const THREE_FINGER_ZOOM: Self = Self { three_finger_zoom: true, ..Self::STANDARD };
}

/// Applies mini apps' colour requirements to one window and restores the user's negotiated mode.
///
/// The first override remembers the mode the user had; later overrides replace the forced mode
/// without touching that memory, and dropping every requirement restores it. A mode the platform
/// rejects (such as wide gamut on an SDR display) counts as applied, so the shell does not retry
/// every frame; the window's own colour status then shows what is effective.
#[derive(Debug, Default)]
pub(crate) struct ColorOverride {
    user: Option<WindowColorMode>,
    applied: Option<WindowColorMode>,
}

impl ColorOverride {
    /// Whether the window already reflects `requirement`.
    pub(crate) fn is_settled(&self, requirement: ColorRequirement) -> bool {
        self.applied == requirement.window_mode()
    }

    pub(crate) fn apply(&mut self, requirement: ColorRequirement, window: &mut Window) {
        let wanted = requirement.window_mode();
        match wanted {
            Some(mode) => {
                self.user.get_or_insert_with(|| window.color_status().requested());
                let _ = window.set_color_mode(mode);
            }
            None => {
                if let Some(user) = self.user.take() {
                    let _ = window.set_color_mode(user);
                }
            }
        }
        self.applied = wanted;
    }
}

/// Identifies a registered mini app. Created only by a mini app's own [`Definition`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Workspace(&'static str);

impl Workspace {
    pub(crate) const fn new(id: &'static str) -> Self {
        Self(id)
    }
}

/// Which navigation list a mini app appears in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    /// The standalone introduction above the workspace folders.
    Introduction,
    /// The lab's own screens.
    Lab,
    /// Screens that exercise an XGPUI extension crate.
    Extension,
}

/// What the shell hands a mini app when it mounts it.
#[derive(Clone)]
pub(crate) struct Services {
    pub look: Arc<Look>,
    /// Why wide-gamut presentation could not be negotiated at startup, if it could not.
    pub p3_error: Option<String>,
}

/// A mini app's registration: its identity, the pages it serves and how to build it.
///
/// The mini app declares this next to its own code. The shell lists every definition once, in
/// `app::REGISTRY`, and derives the sidebar, `--open`, `--list-pages` and `--demo-check` from it,
/// so adding a page touches only the mini app and adding a mini app adds one line to the registry.
pub(crate) struct Definition {
    pub id: Workspace,
    /// The section heading in the sidebar, and the prefix in `section/page` specs.
    pub label: &'static str,
    pub group: Group,
    /// `(id, title)` of each page, in navigation order. Ids are what `enter` receives.
    pub pages: &'static [(&'static str, &'static str)],
    /// Work that can run before the window exists, started when this mini app holds the start page:
    /// building shader programs or tables its first frame needs. Runs on a spare thread, so it must
    /// not touch GPUI state.
    pub warm: Option<fn()>,
    /// Build the mini app. Called at most once per window, on the first visit to one of its pages.
    pub mount: fn(&Services, &mut App) -> Box<dyn Mounted>,
}
/// A self-contained workspace the shell can mount.
pub(crate) trait MiniApp: Render + Sized + 'static {
    /// Show `page`. The previously shown page has already been left.
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>);

    /// Stop everything that must not run while hidden: animations, timers, pending work.
    /// Retained state (selections, scroll, entities) stays.
    fn leave(&mut self, cx: &mut Context<Self>);

    /// The window presentation the currently shown page needs.
    fn presentation(&self, _cx: &App) -> Presentation {
        Presentation::default()
    }

    /// Whether the page has finished loading what a capture should include.
    fn ready_for_capture(&self, _cx: &App) -> bool {
        true
    }
}

/// A mounted mini app, as the shell sees it.
pub(crate) trait Mounted {
    fn view(&self) -> AnyView;
    fn enter(&self, page: &'static str, cx: &mut App);
    fn leave(&self, cx: &mut App);
    fn presentation(&self, cx: &App) -> Presentation;
    fn ready_for_capture(&self, cx: &App) -> bool;
    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn Any;
}

impl<T: MiniApp> Mounted for Entity<T> {
    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn enter(&self, page: &'static str, cx: &mut App) {
        self.update(cx, |app, cx| app.enter(page, cx));
    }

    fn leave(&self, cx: &mut App) {
        self.update(cx, |app, cx| app.leave(cx));
    }

    fn presentation(&self, cx: &App) -> Presentation {
        self.read(cx).presentation(cx)
    }

    fn ready_for_capture(&self, cx: &App) -> bool {
        self.read(cx).ready_for_capture(cx)
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// How a workspace maps its page ids to the page entities that serve them.
///
/// Several page ids may share one entity (the tabs of one control, say), and a few pages are
/// entities of their own. A `PageSet` is the key that tells them apart.
pub(crate) trait PageSet: Copy + Eq + Hash + 'static {
    /// The entity that serves `page`, one of the ids the workspace's [`Definition`] declares.
    fn for_page(page: &'static str) -> Self;

    /// Construct the page. Called at most once per key.
    fn build(self, services: &Services, cx: &mut App) -> Box<dyn Mounted>;
}

/// A mini app made of lazily built pages, each a mini app of its own.
///
/// The router builds a page on the first visit to it and forwards `enter`, `leave`, `presentation`
/// and `ready_for_capture` to the page being shown, so every page owns its state and lifecycle.
pub(crate) struct Router<S: PageSet> {
    services: Services,
    pages: HashMap<S, Box<dyn Mounted>>,
    current: Option<S>,
}

impl<S: PageSet> Router<S> {
    pub(crate) fn new(services: Services) -> Self {
        Self { services, pages: HashMap::new(), current: None }
    }

    fn current_page(&self) -> Option<&dyn Mounted> {
        self.pages.get(&self.current?).map(|page| &**page)
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn is_built(&self, page: &'static str) -> bool {
        self.pages.contains_key(&S::for_page(page))
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn page_as<T: MiniApp>(&self, page: &'static str) -> Option<Entity<T>> {
        self.pages.get(&S::for_page(page))?.as_any().downcast_ref::<Entity<T>>().cloned()
    }
}

impl<S: PageSet> MiniApp for Router<S> {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        let slot = S::for_page(page);
        let services = &self.services;
        self.pages.entry(slot).or_insert_with(|| slot.build(services, cx)).enter(page, cx);
        self.current = Some(slot);
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.current_page() {
            page.leave(cx);
        }
    }

    fn presentation(&self, cx: &App) -> Presentation {
        self.current_page().map(|page| page.presentation(cx)).unwrap_or_default()
    }

    fn ready_for_capture(&self, cx: &App) -> bool {
        self.current_page().is_none_or(|page| page.ready_for_capture(cx))
    }
}

impl<S: PageSet> Render for Router<S> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().min_w_0().flex().flex_col().child(
            div()
                .flex_1()
                .min_h_0()
                .children(self.current_page().map(|page| div().size_full().child(page.view()))),
        )
    }
}
/// Defers a page's expensive first paint by one frame.
///
/// Some pages pay a one-time cost inside their first paint that the page cannot avoid or move off
/// the render thread, such as compiling a GPU pipeline. Left alone, that stalls the frame in which
/// the user clicked, so the window looks frozen on the old page. A page holds a `FirstPaint` and
/// asks [`FirstPaint::ready`] while rendering: until it returns `true` the page renders a cheap
/// placeholder, which lets the shell present the navigation change first. The next frame then does
/// the expensive paint. The gate opens once and stays open.
#[derive(Clone, Debug, Default)]
pub(crate) struct FirstPaint(std::rc::Rc<std::cell::Cell<Gate>>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Gate {
    #[default]
    Closed,
    /// The placeholder frame has been rendered; the next call opens the gate.
    Opening,
    Open,
}

impl FirstPaint {
    /// Whether the page may do its expensive paint in this frame. Call once per render.
    pub(crate) fn ready(&self, window: &mut gpui::Window) -> bool {
        match self.0.get() {
            Gate::Open => true,
            Gate::Closed => {
                self.0.set(Gate::Opening);
                // Guarantee the follow-up frame even if nothing else invalidates the window.
                window.request_animation_frame();
                false
            }
            Gate::Opening => {
                self.0.set(Gate::Open);
                true
            }
        }
    }

    /// Whether the expensive paint has been allowed, so a capture would not show the placeholder.
    pub(crate) fn is_open(&self) -> bool {
        self.0.get() == Gate::Open
    }

    /// Close the gate again. Call when the page is shown if its expensive paint can recur on a
    /// later visit (a pipeline rebuilt after a colour-mode switch, say), so every click is answered
    /// with the placeholder before the stall.
    pub(crate) fn reset(&self) {
        self.0.set(Gate::Closed);
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    struct Probe {
        gate: FirstPaint,
        seen: Vec<bool>,
        /// Reset the gate after this many renders, as if the page was left then.
        reset_after: Option<usize>,
    }

    impl Render for Probe {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.seen.push(self.gate.ready(window));
            if self.reset_after == Some(self.seen.len()) {
                self.gate.reset();
            }
            div()
        }
    }

    #[test]
    fn first_paint_defers_one_frame_then_stays_open() {
        let mut app = TestAppContext::single();
        let (probe, cx) =
            app.add_window_view(|_, _| Probe { gate: FirstPaint::default(), seen: Vec::new(), reset_after: None });
        cx.run_until_parked();
        for _ in 0..10 {
            probe.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        probe.update(cx, |probe, _| {
            assert_eq!(probe.seen.first(), Some(&false), "the first frame is the placeholder");
            assert_eq!(probe.seen.last(), Some(&true), "a later frame paints for real");
            let opened = probe.seen.iter().position(|ready| *ready).expect("gate opens");
            assert!(probe.seen[opened..].iter().all(|ready| *ready), "once open it stays open");
        });
    }

    #[test]
    fn first_paint_reset_brings_the_placeholder_back() {
        let mut app = TestAppContext::single();
        let (probe, cx) =
            app.add_window_view(|_, _| Probe { gate: FirstPaint::default(), seen: Vec::new(), reset_after: Some(1) });
        cx.run_until_parked();
        for _ in 0..10 {
            probe.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        probe.update(cx, |probe, _| {
            // Placeholder, reset (left early), placeholder again, then the expensive paint.
            assert_eq!(&probe.seen[..3], [false, false, true]);
            assert!(probe.seen[2..].iter().all(|ready| *ready));
            assert!(probe.gate.is_open());
            // A later visit resets an open gate: placeholder, then the expensive paint again.
            probe.gate.reset();
            probe.seen.clear();
            probe.reset_after = None;
        });
        for _ in 0..10 {
            probe.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        probe.update(cx, |probe, _| {
            assert_eq!(&probe.seen[..2], [false, true]);
            assert!(probe.gate.is_open());
        });
    }

    #[test]
    fn color_override_restores_the_users_mode_across_rapid_switches() {
        use ColorRequirement::{Any, Sdr, WideGamut};
        let mut app = TestAppContext::single();
        let (_, cx) =
            app.add_window_view(|_, _| Probe { gate: FirstPaint::default(), seen: Vec::new(), reset_after: None });
        cx.update(|window, _| {
            let user = window.color_status().requested();
            let mut color = ColorOverride::default();
            assert!(color.is_settled(Any), "nothing to apply at the start");
            for requirement in [Sdr, WideGamut, Sdr, Any, WideGamut, Any, Sdr, Any] {
                assert!(!color.is_settled(requirement), "{requirement:?} is a change");
                color.apply(requirement, window);
                assert!(color.is_settled(requirement));
                // The user's mode is remembered once, however many overrides follow.
                assert_eq!(color.user, (requirement != Any).then_some(user), "{requirement:?}");
            }
            assert_eq!(window.color_status().requested(), user, "the user's mode is back");
        });
    }
}

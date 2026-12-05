//! The `xgpui-curve` workspace, ported from `xgpui-ext-lab`'s curve lab one panel per page.
//!
//! Zeta Mapping lives here: a straight grid deforms into ζ(z), then the critical-line image
//! ζ(½ + it) draws on top as a fitted, measured curve you can scrub, navigate and inspect. The
//! graph is the page's hero; the rest is the lab's usual screen around it.
//!
//! * `zeta.rs`: the model (evaluator, grid, trace, fitting, zero detection), free of any window.
//! * `graph.rs`: painting the graph and the source inset.
//! * `camera.rs`: the graph's pan and zoom.
//! * `controls.rs`: the Radix controls and the screen they sit in.
//! * `draw.rs`: painting helpers shared by every page.
//! * `stroke_pick.rs`: the Stroke Picking page.
//! * `frames.rs`: the Contour Frames page.
//! * `nodes.rs`: the Node Editor page.
//! * `series.rs`: the Series Curves page.
//! * `shapes.rs`: the Shapes & Strokes page.
//! * `func.rs`: the Functions & Easing page.
//! * `aces_log.rs`: the ACES Log page.
//! * `mesh.rs`: the Mesh Lattice page.
//! * `spine.rs`: the Spine Inspector page.
//! * `surface.rs`: a canvas that edits with the left button and pans and zooms otherwise.
mod aces_log;
mod camera;
mod controls;
mod draw;
mod frames;
mod func;
mod graph;
mod mesh;
mod nodes;
mod palette;
mod series;
mod shapes;
mod spine;
mod stroke_pick;
mod surface;
mod zeta;

use std::{rc::Rc, sync::Arc, time::Instant};

use gpui::{
    Context, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, Render,
    ScrollEvent, Window, canvas, div, prelude::*, px,
};
use xgpui_luma_look_radix::Look;

use crate::mini_app::{MiniApp, Presentation};
use camera::Camera;
use controls::Controls;
use draw::{Area, area};
use graph::{Frame, Inset};
use zeta::{FIT_TOLERANCE, TRACE_MAX, TRACE_STEPS, Trace, Wire, grid, trace_t};

/// Height of the graph. Wide monitors show the graph, its caption and the controls above the fold.
const GRAPH_HEIGHT: f32 = 560.;
/// Seconds for the grid to deform, and for the trace to draw.
const GRID_SECONDS: f64 = 20.;
const TRACE_SECONDS: f64 = 60.;

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("xgpui-curve"),
    label: "xgpui-curve",
    group: crate::mini_app::Group::Extension,
    pages: &[
        ("Zeta Mapping", "Zeta Mapping"),
        ("Stroke Picking", "Stroke Picking"),
        ("Contour Frames", "Contour Frames"),
        ("Node Editor", "Node Editor"),
        ("Series Curves", "Series Curves"),
        ("Shapes & Strokes", "Shapes & Strokes"),
        ("Functions & Easing", "Functions & Easing"),
        ("ACES Log", "ACES Log"),
        ("Mesh Lattice", "Mesh Lattice"),
        ("Spine Inspector", "Spine Inspector"),
    ],
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|_| crate::mini_app::Router::<Slot>::new(services.clone())))
    },
};

/// The workspace's pages, each an entity of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Slot {
    Zeta,
    StrokePicking,
    ContourFrames,
    NodeEditor,
    Series,
    Shapes,
    Functions,
    AcesLog,
    Mesh,
    Spine,
}

impl crate::mini_app::PageSet for Slot {
    fn for_page(page: &'static str) -> Self {
        match page {
            "Stroke Picking" => Self::StrokePicking,
            "Contour Frames" => Self::ContourFrames,
            "Node Editor" => Self::NodeEditor,
            "Series Curves" => Self::Series,
            "Shapes & Strokes" => Self::Shapes,
            "Functions & Easing" => Self::Functions,
            "ACES Log" => Self::AcesLog,
            "Mesh Lattice" => Self::Mesh,
            "Spine Inspector" => Self::Spine,
            _ => Self::Zeta,
        }
    }

    fn build(self, services: &crate::mini_app::Services, cx: &mut gpui::App) -> Box<dyn crate::mini_app::Mounted> {
        use gpui::AppContext as _;
        let look = services.look.clone();
        match self {
            Self::Zeta => Box::new(cx.new(|cx| ZetaLab::new(look, cx))),
            Self::StrokePicking => Box::new(cx.new(|cx| stroke_pick::StrokePickLab::new(look, cx))),
            Self::ContourFrames => Box::new(cx.new(|cx| frames::ContourFramesLab::new(look, cx))),
            Self::NodeEditor => Box::new(cx.new(|cx| nodes::NodeEditorLab::new(look, cx))),
            Self::Series => Box::new(cx.new(|cx| series::SeriesLab::new(look, cx))),
            Self::Shapes => Box::new(cx.new(|cx| shapes::ShapesLab::new(look, cx))),
            Self::Functions => Box::new(cx.new(|cx| func::FunctionsLab::new(look, cx))),
            Self::AcesLog => Box::new(cx.new(|cx| aces_log::AcesLogLab::new(look, cx))),
            Self::Mesh => Box::new(cx.new(|cx| mesh::MeshLab::new(look, cx))),
            Self::Spine => Box::new(cx.new(|cx| spine::SpineLab::new(look, cx))),
        }
    }
}

pub(crate) struct ZetaLab {
    look: Arc<Look>,
    controls: Controls,
    active: bool,
    trace: Option<Rc<Trace>>,
    wires: Option<Rc<Vec<Wire>>>,
    /// The real part of the source line, `s = σ + it`.
    sigma: f64,
    source_area: Area,
    source_drag: bool,
    /// The graph's bounds, recorded while painting.
    area: Area,
    view: Camera,
    /// Timeline position from 0 to 1.
    phase: f64,
    playing: bool,
    last: Option<Instant>,
    /// Background-grid simplification tolerance in pixels.
    tolerance: f64,
    dots: bool,
    source_width: f32,
    trace_width: f32,
    tip_guides: bool,
    bezier: bool,
    constant_speed: bool,
    inspector: bool,
    compare: bool,
    /// The source `t` to keep when σ changes while the trace is showing.
    pending_t: Option<f64>,
    /// The phase last pushed to the timeline slider, so a frame does not echo it back.
    synced_phase: f64,
}

impl ZetaLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        Self {
            controls: Controls::new(&look, cx),
            look,
            active: false,
            trace: None,
            wires: None,
            sigma: 0.5,
            source_area: area(),
            source_drag: false,
            area: area(),
            view: Camera::default(),
            phase: 0.,
            playing: true,
            last: None,
            tolerance: 0.6,
            dots: false,
            source_width: 1.,
            trace_width: 1.25,
            tip_guides: true,
            bezier: true,
            constant_speed: true,
            inspector: true,
            compare: false,
            pending_t: None,
            synced_phase: -1.,
        }
    }

    fn pause_at(&mut self, phase: f64) {
        self.phase = phase.clamp(0., 1.);
        self.playing = false;
        self.last = None;
    }

    fn toggle_playback(&mut self) {
        if self.phase >= 1. {
            self.phase = 0.;
        }
        self.playing = !self.playing;
        self.last = None;
    }

    fn move_source(&mut self, at: Point<Pixels>) {
        let bounds = self.source_area.get();
        let (left, right, ..) = graph::inset_plot(bounds);
        let x = f64::from(f32::from(at.x));
        let sigma = (((x - left) / (right - left).max(1.)).clamp(0.1, 0.9) * 40.).round() / 40.;
        self.set_sigma(sigma);
    }

    fn set_sigma(&mut self, sigma: f64) {
        if (sigma - self.sigma).abs() > 1e-9 {
            if self.phase >= 0.5
                && let Some(trace) = &self.trace
            {
                self.pending_t = Some(if self.constant_speed {
                    trace.fitted.t_at_s(((self.phase - 0.5) * 2.).clamp(0., 1.) * trace.fitted.measured.length())
                } else {
                    trace_t(self.phase)
                });
            }
            self.sigma = sigma;
            self.trace = None;
            // Keep the current t while comparing source lines.
            self.phase = self.phase.max(0.5);
            self.last = None;
        }
    }

    fn set_constant_speed(&mut self, enabled: bool) {
        if self.constant_speed == enabled {
            return;
        }
        if self.phase >= 0.5
            && let Some(trace) = &self.trace
        {
            let progress = ((self.phase - 0.5) * 2.).clamp(0., 1.);
            let source_t = if self.constant_speed {
                trace.fitted.t_at_s(progress * trace.fitted.measured.length())
            } else {
                trace_t(self.phase)
            };
            self.phase = 0.5
                + 0.5
                    * if enabled {
                        trace.fitted.s_at_t(source_t) / trace.fitted.measured.length()
                    } else {
                        source_t / TRACE_MAX
                    };
        }
        self.constant_speed = enabled;
    }

    fn reset_view(&mut self) {
        self.view.reset();
    }

    /// Advance the timeline by the time since the last frame.
    fn advance(&mut self, window: &mut Window, reduce_motion: bool) {
        let now = Instant::now();
        if self.playing && !reduce_motion {
            if let Some(last) = self.last {
                let duration = if self.phase < 0.5 { GRID_SECONDS } else { TRACE_SECONDS };
                self.phase = (self.phase + now.duration_since(last).as_secs_f64().min(0.1) / duration).min(1.);
            }
            if self.phase >= 1. {
                self.playing = false;
            } else {
                window.request_animation_frame();
            }
            self.last = Some(now);
        } else {
            self.last = None;
        }
    }

    /// The source parameter `t` and arc-length position `s` of the drawing tip.
    fn tip(&self, trace: &Trace) -> (f64, f64) {
        let total = trace.fitted.measured.length();
        let progress = ((self.phase - 0.5) * 2.).clamp(0., 1.);
        if self.constant_speed {
            (trace.fitted.t_at_s(progress * total), progress * total)
        } else {
            let t = trace_t(self.phase);
            (t, trace.fitted.s_at_t(t))
        }
    }
}

impl MiniApp for ZetaLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        self.active = true;
        cx.notify();
    }

    /// Stop the animation; returning does not resume it.
    fn leave(&mut self, _cx: &mut Context<Self>) {
        self.active = false;
        self.playing = false;
        self.last = None;
        self.source_drag = false;
        self.view.pan_from = None;
    }

    fn presentation(&self, _cx: &gpui::App) -> Presentation {
        Presentation::THREE_FINGER_ZOOM
    }
}

impl Render for ZetaLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.active {
            return div().into_any_element();
        }
        let sigma = self.sigma;
        let wires = self.wires.get_or_insert_with(|| Rc::new(grid())).clone();
        let trace = self.trace.get_or_insert_with(|| Rc::new(Trace::new(sigma))).clone();
        if let Some(current) = self.pending_t.take() {
            let progress = if self.constant_speed {
                trace.fitted.s_at_t(current) / trace.fitted.measured.length()
            } else {
                current / TRACE_MAX
            };
            self.phase = 0.5 + 0.5 * progress;
        }
        let reduce_motion = cx.reduce_motion();
        self.advance(window, reduce_motion);
        let (t, s) = self.tip(&trace);
        let frame = Frame {
            wires,
            trace: trace.clone(),
            view: self.view,
            phase: self.phase,
            t,
            s,
            tolerance: self.tolerance,
            dots: self.dots,
            bezier: self.bezier,
            compare: self.compare,
            inspector: self.inspector,
            tip_guides: self.tip_guides,
            trace_width: self.trace_width,
            reduce_motion,
            mono: crate::screen::mono_family(&self.look),
        };
        let inset = Inset { sigma, t, phase: self.phase, source_width: self.source_width, mono: frame.mono.clone() };
        self.sync_controls(cx);
        let plot = self.graph_element(frame, inset, cx);
        self.screen(plot, &trace, t, s, cx).into_any_element()
    }
}

impl ZetaLab {
    /// The graph: the hero of the page. Pointer input here pans and zooms; the inset edits σ.
    fn graph_element(&self, frame: Frame, inset: Inset, cx: &mut Context<Self>) -> gpui::AnyElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let (scroll_area, pinch_area) = (self.area.clone(), self.area.clone());
        let source = div()
            .id("zeta-source")
            .debug_selector(|| "zeta-source".into())
            .absolute()
            .top_2()
            .right_2()
            .w(px(220.))
            .h(px(245.))
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|lab, event: &MouseDownEvent, _, cx| {
                    lab.source_drag = true;
                    lab.move_source(event.position);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|lab, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    lab.source_drag = false;
                }
                if lab.source_drag {
                    lab.move_source(event.position);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|lab, _, _, cx| {
                    lab.source_drag = false;
                    cx.stop_propagation();
                }),
            )
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_pinch(|_, _, cx| cx.stop_propagation())
            .child(
                canvas(
                    {
                        let area = self.source_area.clone();
                        move |bounds, _, _| area.set(bounds)
                    },
                    move |bounds, _, window, cx| graph::paint_inset(bounds, &inset, window, cx),
                )
                .size_full(),
            );
        div()
            .id("zeta-plot")
            .debug_selector(|| "zeta-plot".into())
            .relative()
            .w_full()
            .h(px(GRAPH_HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|lab, event: &MouseDownEvent, _, cx| {
                    lab.view.pan_from = Some(camera::kp(event.position));
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|lab, event: &MouseDownEvent, _, _| lab.view.pan_from = Some(camera::kp(event.position))),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|lab, event: &MouseDownEvent, _, _| lab.view.pan_from = Some(camera::kp(event.position))),
            )
            .on_mouse_move(cx.listener(|lab, event: &MouseMoveEvent, _, cx| {
                if let Some(from) = lab.view.pan_from {
                    if event.pressed_button.is_none() {
                        lab.view.pan_from = None;
                        return;
                    }
                    let to = camera::kp(event.position);
                    lab.view.pan_by(to.x - from.x, to.y - from.y);
                    lab.view.pan_from = Some(to);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|lab, _: &MouseUpEvent, _, _| lab.view.pan_from = None))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|lab, _: &MouseUpEvent, _, _| lab.view.pan_from = None))
            .on_mouse_up(MouseButton::Middle, cx.listener(|lab, _: &MouseUpEvent, _, _| lab.view.pan_from = None))
            .on_mouse_up(MouseButton::Right, cx.listener(|lab, _: &MouseUpEvent, _, _| lab.view.pan_from = None))
            .on_scroll(cx.listener(move |lab, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(24.));
                let (dx, dy) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
                // Ctrl or ⌘ with any scroll, and a mouse wheel, zoom; a trackpad's two-finger scroll pans.
                if event.modifiers.control || event.modifiers.platform || !event.delta.precise() {
                    lab.view.zoom_at(scroll_area.get(), event.position, (dy * 0.01).clamp(-1., 1.).exp());
                } else {
                    lab.view.pan_by(dx, dy);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_pinch(cx.listener(move |lab, event: &PinchEvent, _, cx| {
                lab.view.zoom_at(pinch_area.get(), event.position, (1. + f64::from(event.delta)).max(0.01));
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                canvas(
                    {
                        let area = self.area.clone();
                        move |bounds, _, _| area.set(bounds)
                    },
                    move |bounds, _, window, cx| graph::paint_plot(bounds, &frame, window, cx),
                )
                .size_full(),
            )
            .child(source)
            .into_any_element()
    }
}

/// A fit summary line: `tolerance met`, `segment limit reached` or `tolerance not met`.
fn fit_status(trace: &Trace) -> &'static str {
    let diagnostics = trace.fitted.fit.diagnostics();
    if diagnostics.tolerance_met {
        "tolerance met"
    } else if diagnostics.segment_limit_reached {
        "segment limit reached"
    } else {
        "tolerance not met"
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests;

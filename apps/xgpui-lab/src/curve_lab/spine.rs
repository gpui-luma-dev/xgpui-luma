//! Spine Inspector: a quadratic `xgpui_curve::spine::CurveSpine` with its projection field drawn on
//! the GPU by `CURVE_SPINE_WGSL` (or on the CPU in f64), the inner-bend seam rule, trimming, the
//! tangent and normal frame and the arrowhead. The difference view checks the GPU projection
//! against the CPU f64 one, tile by tile. Ported from `xgpui-ext-lab`'s curve lab (`spine.rs`).
use crate::language::LabLabel as _;
use std::sync::Arc;

use gpui::{
    Bounds, Context, Entity, ImageSource, IntoElement, MouseMoveEvent, Pixels, Point, Render, RenderImage, Window,
    canvas, hsla, img, point, prelude::*, px, rgb, size,
};
use lucide_svg_static::Icon;
use xgpui_curve::{
    geom::{self, Affine, BezPath, PathSeg, Point as P},
    gpui_paint,
    spine::{CURVE_SPINE_WGSL, CurveSpine, SpinePoint},
};
use xgpui_luma::controls::{button::Button, slider::Slider, switch::Switch};
use xgpui_luma_look_radix::{self as radix, Badge, BadgeVariant, Look};
use xgpui_shader::{
    WindowShaderExt,
    instanced::{InstanceField, ShaderInstance, ShaderProgram},
};

use xgpui_luma::interaction::surface::{EditorSurface, SurfaceExt, SurfacePolicy};
use super::{
    camera::{Camera, kp},
    draw::{Area, area, dot, handle, line, stroke_in, unit},
    palette,
};
use crate::lab_controls::{Choice, labels};
use crate::mini_app::{FirstPaint, MiniApp};
use crate::screen::{Hero, LabCard, LabScreen, Param, ParametersPanel, TextRole, labeled_control, text};

/// Trim ranges in t.
const TRIMS: [(f64, f64); 4] = [(0., 1.), (0.2, 0.8), (0., 0.5), (0.35, 1.)];
/// Kernel radius, and the seam rule's minimum reach, in pixels.
const RADIUS: f64 = 70.;
/// Difference view: tile size and the agreement tolerance, in screen pixels.
const DIFF_TILE: f64 = 8.;
const DIFF_TOLERANCE: f64 = 0.5;
/// How close a press must be to pick a control point, in pixels.
const POINT_HIT: f64 = 18.;
/// Control points stay this far inside the canvas, in canvas units.
const POINT_MARGIN: f64 = 0.02;
/// Frame arm and arrowhead lengths, in model pixels.
const FRAME_LENGTH: f64 = 40.;
const ARROW_LENGTH: f64 = 16.;
const ARROW_HALF_ANGLE: f64 = 0.45;
const START_POINTS: [(f64, f64); 3] = [(0.18, 0.7), (0.5, 0.05), (0.84, 0.62)];
const START_FRAME_T: f64 = 0.35;

const FIELDS: [&str; 3] = ["Signed distance", "(s, perp) texture", "Bent field"];
const RENDERERS: [&str; 2] = ["GPU (CURVE_SPINE_WGSL)", "CPU f64 (half resolution)"];

const NOTE: &str = "Drag the three control points. Pan by dragging empty space, using Space-drag, dragging with the middle button or scrolling with two fingers. Pinch or use the wheel to zoom. The seam rule limits the bend so the spine's reach stays at least the kernel radius. In the difference view grey is the GPU f32 against CPU f64 distance error on a log scale (white at the tolerance), magenta exceeds the tolerance, and amber marks an equidistant tie at the seam.";

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct SpineInstance {
    a: [f32; 4],
    b: [f32; 4],
    style: [f32; 4],
    reference: [f32; 4],
}

impl ShaderInstance for SpineInstance {
    const FIELDS: &'static [InstanceField] = &[
        InstanceField { name: "a", offset: std::mem::offset_of!(Self, a), components: 4 },
        InstanceField { name: "b", offset: std::mem::offset_of!(Self, b), components: 4 },
        InstanceField { name: "style", offset: std::mem::offset_of!(Self, style), components: 4 },
        InstanceField { name: "reference", offset: std::mem::offset_of!(Self, reference), components: 4 },
    ];
}

fn compile() -> Result<ShaderProgram<SpineInstance>, String> {
    ShaderProgram::new(&format!("{CURVE_SPINE_WGSL}\n{}", include_str!("spine_field.wgsl")))
        .map_err(|e| format!("{e:#}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Bands,
    Texture,
    Bent,
}

impl Field {
    const ALL: [Self; 3] = [Self::Bands, Self::Texture, Self::Bent];

    /// The mode index `spine_field.wgsl` reads.
    fn index(self) -> f32 {
        match self {
            Self::Bands => 0.,
            Self::Texture => 1.,
            Self::Bent => 2.,
        }
    }
}

/// CPU mirror of `spine_field.wgsl`.
fn shade(field: Field, d: f64, along: f64) -> [f64; 3] {
    let mix = |a: [f64; 3], b: [f64; 3], t: f64| {
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
    };
    match field {
        Field::Bands => {
            let side = if d > 0. { [1., 0.55, 0.25] } else { [0.25, 0.55, 1.] };
            let k = (1. - (-d.abs() / 90.).exp()) * (0.78 + 0.22 * (d.abs() * 0.35).cos());
            side.map(|c| c * k)
        }
        Field::Texture => {
            let cells = (along * 12.).floor() + (d / 22.).floor();
            let parity = cells - 2. * (cells * 0.5).floor();
            let c = mix([0.93, 0.80, 0.45], [0.18, 0.30, 0.52], parity);
            let fade = (-d.abs() / (3. * RADIUS)).exp();
            c.map(|v| v * fade)
        }
        Field::Bent => {
            let w = (-(d * d) / (RADIUS * RADIUS) - ((along - 0.5) / 0.6).powi(2)).exp();
            mix([0.03, 0.04, 0.07], mix([1., 0.35, 0.45], [0.3, 0.8, 1.], along), w)
        }
    }
}

/// What the page shows. Every field is a control.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Settings {
    field: Field,
    gpu: bool,
    diff: bool,
    limit: bool,
    trim: usize,
    frame_t: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { field: Field::Bands, gpu: true, diff: false, limit: false, trim: 0, frame_t: START_FRAME_T }
    }
}

impl Settings {
    /// The difference view always draws on the GPU.
    fn uses_gpu(self) -> bool {
        self.gpu || self.diff
    }
}

/// The spine's control points and how they are viewed. Free of any window, so it can be tested.
struct Editor {
    /// Control points in 0..1 of the canvas.
    points: [P; 3],
    drag: Option<usize>,
    view: Camera,
}

impl Default for Editor {
    fn default() -> Self {
        Self { points: START_POINTS.map(|(x, y)| P::new(x, y)), drag: None, view: Camera::default() }
    }
}

impl Editor {
    fn pick(&self, bounds: Bounds<Pixels>, at: Point<Pixels>) -> Option<usize> {
        let t = self.view.around(bounds) * unit(bounds);
        let distance = |i: usize| (t * self.points[i] - kp(at)).hypot();
        (0..3).min_by(|&a, &b| distance(a).total_cmp(&distance(b))).filter(|&i| distance(i) <= POINT_HIT)
    }

    fn drag_to(&mut self, bounds: Bounds<Pixels>, at: Point<Pixels>) {
        if let Some(i) = self.drag {
            let m = (self.view.around(bounds) * unit(bounds)).inverse() * kp(at);
            let range = POINT_MARGIN..=1. - POINT_MARGIN;
            self.points[i] = P::new(m.x.clamp(*range.start(), *range.end()), m.y.clamp(*range.start(), *range.end()));
        }
    }

    /// Window point to unzoomed canvas-local pixels, the space the spine lives in.
    fn world(&self, bounds: Bounds<Pixels>, at: Point<Pixels>) -> P {
        (self.view.around(bounds) * Affine::translate(kp(bounds.origin).to_vec2())).inverse() * kp(at)
    }
}

/// The spine in pixels relative to the canvas origin, after the seam rule.
fn spine_in(points: [P; 3], limit: bool, bounds: Bounds<Pixels>) -> Option<CurveSpine> {
    let (w, h) = (f64::from(f32::from(bounds.size.width)), f64::from(f32::from(bounds.size.height)));
    let scale = |p: P| P::new(p.x * w, p.y * h);
    let mut spine = CurveSpine::new(scale(points[0]), scale(points[1]), scale(points[2])).ok()?;
    if limit {
        spine.limit_bend(RADIUS);
    }
    Some(spine)
}

/// A cached CPU rendering and the state it was drawn for.
struct CpuFrame {
    key: (Vec<f64>, [f64; 6], Bounds<Pixels>, Field, bool, usize),
    image: Arc<RenderImage>,
}

/// The CPU rendering of the field at half resolution. BGRA, as GPUI render images expect.
fn cpu_image(editor: &Editor, settings: Settings, bounds: Bounds<Pixels>) -> Option<Arc<RenderImage>> {
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if w < 2. || h < 2. {
        return None;
    }
    let (iw, ih) = ((w / 2.).ceil() as u32, (h / 2.).ceil() as u32);
    let spine = spine_in(editor.points, settings.limit, bounds)?;
    let (lo, hi) = TRIMS[settings.trim];
    // Canvas-local pixel to unzoomed spine space.
    let o = kp(bounds.origin).to_vec2();
    let inverse = (Affine::translate(-o) * editor.view.around(bounds) * Affine::translate(o)).inverse();
    let mut bytes = Vec::with_capacity((iw * ih * 4) as usize);
    for y in 0..ih {
        for x in 0..iw {
            let p = inverse * P::new(f64::from(x) * 2. + 1., f64::from(y) * 2. + 1.);
            let hit = spine.project_range(p, lo, hi);
            let [r, g, b] = shade(settings.field, hit.distance, hit.s);
            bytes.extend([b, g, r].map(|v| (v.clamp(0., 1.) * 255.).round() as u8));
            bytes.push(255);
        }
    }
    let buffer = image::ImageBuffer::from_raw(iw, ih, bytes)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// The page's controls. Each one's look and callback are declared together in `Controls::new`.
struct Controls {
    field: Choice,
    renderer: Choice,
    trim: Choice,
    diff: Switch,
    limit: Switch,
    frame_t: Slider,
    reset_view: Entity<Button>,
}

impl Controls {
    fn new(look: &Look, settings: Settings, cx: &mut Context<SpineLab>) -> Self {
        let mut choice =
            |id: &str, label: &str, options: Vec<String>, selected: usize, set: fn(&mut Settings, usize)| {
                Choice::new(
                    format!("spine-{id}"),
                    label,
                    look,
                    options,
                    selected,
                    cx,
                    move |lab: &mut SpineLab, index, cx| {
                        set(&mut lab.settings, index);
                        cx.notify();
                    },
                )
            };
        let field = choice("field", "Field", labels(&FIELDS), 0, |s, index| s.field = Field::ALL[index]);
        let renderer = choice("renderer", "Renderer", labels(&RENDERERS), 0, |s, index| s.gpu = index == 0);
        let trim = choice(
            "trim",
            "Trim",
            TRIMS.iter().map(|(lo, hi)| format!("{lo:.2}–{hi:.2}")).collect(),
            settings.trim,
            |s, index| s.trim = index,
        );
        let mut switch = |id: &str, label: String, on: bool, set: fn(&mut Settings, bool)| {
            radix::Switch::new(format!("spine-{id}"))
                .look(look)
                .lab_label(label)
                .checked(on)
                .on_value_changed(cx, move |lab: &mut SpineLab, on, cx| {
                    set(&mut lab.settings, on);
                    cx.notify();
                })
                .spawn(cx)
        };
        let diff = switch("diff", "CPU vs GPU difference".into(), settings.diff, |s, on| s.diff = on);
        let limit =
            switch("limit", format!("Seam rule: reach ≥ {RADIUS:.0} px"), settings.limit, |s, on| s.limit = on);
        let frame_t = radix::Slider::new("spine-frame-t")
            .look(look)
            .size(radix::SliderSize::One)
            .range(0. ..1.)
            .step(0.01)
            .value(settings.frame_t as f32)
            .on_value_changed(cx, |lab: &mut SpineLab, _, value, cx| {
                lab.settings.frame_t = f64::from(value);
                cx.notify();
            })
            .spawn(cx);
        let reset_view = radix::Button::new("spine-reset-view")
            .look(look)
            .outline()
            .lab_label("Reset view")
            .on_activate(cx, |lab: &mut SpineLab, cx| {
                lab.editor.view.reset();
                cx.notify();
            })
            .spawn(cx);
        Self { field, renderer, trim, diff, limit, frame_t, reset_view }
    }
}

pub(crate) struct SpineLab {
    look: Arc<Look>,
    controls: Controls,
    settings: Settings,
    editor: Editor,
    /// The pointer in unzoomed canvas-local pixels.
    hover: Option<P>,
    program: Option<Result<ShaderProgram<SpineInstance>, String>>,
    cpu: Option<CpuFrame>,
    /// Compiling the field shader stalls a frame, so the first paint shows a placeholder first.
    first_paint: FirstPaint,
    area: Area,
    surface: EditorSurface<Self, usize>,
}

impl SpineLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let settings = Settings::default();
        Self {
            controls: Controls::new(&look, settings, cx),
            look,
            settings,
            editor: Editor::default(),
            hover: None,
            program: None,
            cpu: None,
            first_paint: FirstPaint::default(),
            area: area(),
            surface: SurfacePolicy::editor()
                .on_navigate_in(|lab: &mut Self, request, input| lab.editor.view.navigate(input.bounds, request))
                .hit_test(|lab, at| lab.editor.pick(lab.area.get(), at))
                .on_move_start(|lab, target, _, _| lab.editor.drag = Some(target))
                .on_drag(|lab, at, _| lab.editor.drag_to(lab.area.get(), at))
                .on_release(|lab, at, _| {
                    lab.editor.drag_to(lab.area.get(), at);
                    lab.editor.drag = None;
                })
                .on_cancel(|lab| lab.editor.drag = None)
                .bind(cx),
        }
    }

    fn program(&mut self) -> Result<ShaderProgram<SpineInstance>, String> {
        self.program.get_or_insert_with(compile).clone()
    }

    /// The CPU rendering, cached per state.
    fn cpu_image(&mut self, bounds: Bounds<Pixels>) -> Option<Arc<RenderImage>> {
        let key = (
            self.editor.points.iter().flat_map(|p| [p.x, p.y]).collect(),
            self.editor.view.around(bounds).as_coeffs(),
            bounds,
            self.settings.field,
            self.settings.limit,
            self.settings.trim,
        );
        if let Some(frame) = &self.cpu
            && frame.key == key
        {
            return Some(frame.image.clone());
        }
        let image = cpu_image(&self.editor, self.settings, bounds)?;
        self.cpu = Some(CpuFrame { key, image: image.clone() });
        Some(image)
    }

    fn canvas(
        &self,
        program: Option<Result<ShaderProgram<SpineInstance>, String>>,
        cpu: Option<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let (hover_area, record) = (self.area.clone(), self.area.clone());
        let (settings, points, view) = (self.settings, self.editor.points, self.editor.view);
        let hover = self.hover;
        gpui::div()
            .id("spine-canvas")
            .relative()
            .surface(&self.surface, |lab| lab, cx)
            .debug_selector(|| "spine-canvas".into())
            .on_mouse_move(cx.listener(move |lab, event: &MouseMoveEvent, _, cx| {
                let bounds = hover_area.get();
                if bounds.contains(&event.position) {
                    lab.hover = Some(lab.editor.world(bounds, event.position));
                    cx.notify();
                }
            }))
            .size_full()
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .bg(rgb(palette::PLATE))
            .when_some(cpu, |el, image| el.child(img(ImageSource::Render(image)).absolute().inset_0().size_full()))
            .child(
                canvas(
                    move |bounds, window, _| {
                        // Readouts and the CPU image use the previous frame's measured size.
                        if record.replace(bounds).size != bounds.size {
                            window.request_animation_frame();
                        }
                    },
                    move |bounds, _, window, _| paint(bounds, points, view, settings, program.as_ref(), hover, window),
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
    }

    fn screen(&self, spine: Option<&CurveSpine>, renderer: Result<(), &str>, hero: impl IntoElement) -> LabScreen {
        let look = &self.look;
        let settings = self.settings;
        let (lo, hi) = TRIMS[settings.trim];
        let hover: Option<SpinePoint> = spine.zip(self.hover).map(|(s, h)| s.project_range(h, lo, hi));
        let reach = spine.map(CurveSpine::reach);
        let fmt = |v: Option<f64>, unit: &str| {
            v.map_or("—".into(), |v| {
                if v.is_finite() {
                    format!("{v:.1}{unit}")
                } else {
                    "∞".into()
                }
            })
        };
        let badge = match (renderer, settings.uses_gpu()) {
            (Err(_), true) => Badge::new(look, crate::language::ui("failed")).variant(BadgeVariant::Outline),
            (_, true) => Badge::new(look, "GPU").variant(BadgeVariant::Soft),
            (_, false) => Badge::new(look, "CPU f64").variant(BadgeVariant::Soft),
        };
        let choice = |choice: &Choice| labeled_control(look, choice.clone().into_element());
        LabScreen::new("spine", look.clone())
            .crumb("xgpui-curve", "Spine Inspector")
            .title("Spine Inspector")
            .lede("A quadratic spine and the projection field around it, drawn on the GPU by xgpui-curve's CURVE_SPINE_WGSL or on the CPU in f64, with the seam rule, trimming, the tangent and normal frame and the arrowhead.")
            .hero(Hero::viewport(hero, None))
            .caption(match (settings.diff, hover) {
                (true, _) => format!("Difference view: {DIFF_TILE:.0} px tiles, tolerance {DIFF_TOLERANCE} px"),
                (false, Some(h)) => format!("Pointer: t {:.3}, s {:.3}, perp {:+.1} px", h.t, h.s, h.distance),
                (false, None) => "Hover the field for t, s and the perpendicular distance".to_owned(),
            })
            .notice(renderer.err().filter(|_| settings.uses_gpu()).map(|e| format!("GPU program failed: {e}")))
            .control(choice(&self.controls.field))
            .control(choice(&self.controls.renderer))
            .control(choice(&self.controls.trim))
            .control(self.controls.diff.clone())
            .control(self.controls.limit.clone())
            .action(self.controls.reset_view.clone())
            .cards([
                LabCard::new("Spine").icon(Icon::Spline).subtitle("CurveSpine, after the seam rule").values([
                    ("length", fmt(spine.map(CurveSpine::length), " px")),
                    ("max curvature", spine.map_or("—".into(), |s| format!("{:.4}/px", s.max_curvature()))),
                    ("reach", fmt(reach, " px")),
                ]),
                LabCard::new("Pointer").icon(Icon::MousePointer).subtitle("project_range within the trim").values([
                    ("t", hover.map_or("—".into(), |h| format!("{:.3}", h.t))),
                    ("s", hover.map_or("—".into(), |h| format!("{:.3}", h.s))),
                    ("perp", hover.map_or("—".into(), |h| format!("{:+.1} px", h.distance))),
                ]),
                LabCard::new("Renderer").icon(Icon::Cpu).subtitle(RENDERERS[usize::from(!settings.gpu)]).badge(badge).values([
                    ("view", if settings.diff { "difference" } else { "field" }.to_owned()),
                    ("zoom", format!("{:.0}%", self.editor.view.zoom() * 100.)),
                ]),
            ])
            .section_panel(
                ParametersPanel::new("Frame").subtitle("Tangent (red) and normal (green) at t.").params([Param::new(
                    "t",
                    text(look, TextRole::Value, format!("{:.2}", settings.frame_t)),
                    self.controls.frame_t.clone(),
                )
                .range("0–1")]),
            )
            .note(NOTE)
    }
}

/// Paint the field on the GPU when asked, then the spine, its trim, frame, arrowhead and handles.
fn paint(
    bounds: Bounds<Pixels>,
    points: [P; 3],
    view: Camera,
    settings: Settings,
    program: Option<&Result<ShaderProgram<SpineInstance>, String>>,
    hover: Option<P>,
    window: &mut Window,
) {
    let Some(spine) = spine_in(points, settings.limit, bounds) else {
        return;
    };
    let (lo, hi) = TRIMS[settings.trim];
    // Unzoomed canvas-local pixels to window, through the camera.
    let t = view.around(bounds) * Affine::translate(kp(bounds.origin).to_vec2());
    let q = spine.quad();
    if settings.uses_gpu()
        && let Some(Ok(program)) = program
    {
        // Fill the visible canvas; the spine goes in camera space (canvas-local pixels after pan
        // and zoom) and the shader divides distances by the zoom so the pattern scales with it.
        let local = Affine::translate(-kp(bounds.origin).to_vec2()) * t;
        let [p0, c, p1] = [q.p0, q.p1, q.p2].map(|p| local * p);
        let a = [p0.x as f32, p0.y as f32, c.x as f32, c.y as f32];
        let b = [p1.x as f32, p1.y as f32, lo as f32, hi as f32];
        if settings.diff {
            paint_difference(window, bounds, program, a, b);
        } else {
            let instance = SpineInstance {
                a,
                b,
                style: [settings.field.index(), RADIUS as f32, view.zoom() as f32, 0.],
                reference: [0.; 4],
            };
            if let Err(e) = window.paint_custom_shader(bounds, program, instance) {
                log::error!("spine field: {e:#}");
            }
        }
    }
    let mut full = BezPath::new();
    full.move_to(q.p0);
    full.quad_to(q.p1, q.p2);
    stroke_in(window, &full, t, 1., hsla(0., 0., 1., 0.35));
    let part = q.subsegment(lo..hi);
    let mut trimmed = BezPath::new();
    trimmed.move_to(part.p0);
    trimmed.quad_to(part.p1, part.p2);
    let contrast = |window: &mut Window, path: &BezPath| {
        gpui_paint::paint_contrasting_path(window, path, t, (5., hsla(0., 0., 0., 0.6)), (2.5, hsla(0., 0., 1., 0.92)));
    };
    contrast(window, &trimmed);
    let mut polygon = line(q.p0, q.p1);
    polygon.line_to(q.p2);
    stroke_in(window, &polygon, t, 1., hsla(0.6, 0.6, 0.8, 0.6));
    if let Some([l, tip, r]) = spine.arrowhead(ARROW_LENGTH, ARROW_HALF_ANGLE) {
        let mut head = line(l, tip);
        head.line_to(r);
        contrast(window, &head);
    }
    let seg = PathSeg::Quad(q);
    let p = q.eval(settings.frame_t);
    if let (Some(tangent), Some(normal)) = (geom::tangent(seg, settings.frame_t), geom::normal(seg, settings.frame_t)) {
        stroke_in(window, &line(p, p + tangent * FRAME_LENGTH), t, 2.5, rgb(palette::FRAME_TANGENT));
        stroke_in(window, &line(p, p + normal * FRAME_LENGTH), t, 2.5, rgb(palette::FRAME_NORMAL));
        dot(window, t * p, 4., rgb(palette::SAMPLE));
    }
    for (i, c) in [q.p0, q.p1, q.p2].into_iter().enumerate() {
        let control = i == 1;
        handle(
            window,
            t * c,
            if control { 5. } else { 7. },
            rgb(if control { palette::NODE_HANDLE } else { palette::SAMPLE }),
        );
    }
    for end in [q.eval(lo), q.eval(hi)] {
        dot(window, t * end, 4., rgb(palette::TRIM_END));
    }
    if let Some(h) = hover {
        dot(window, t * spine.project_range(h, lo, hi).point, 3., rgb(palette::TIP));
    }
}

/// One shader instance per tile. The CPU projects the tile centre in f64 onto the spine exactly as
/// the GPU receives it (f32 inputs), and the shader projects the same point and shades the
/// disagreement.
fn paint_difference(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    program: &ShaderProgram<SpineInstance>,
    a: [f32; 4],
    b: [f32; 4],
) {
    let f = |x: f32, y: f32| P::new(f64::from(x), f64::from(y));
    let Ok(spine) = CurveSpine::new(f(a[0], a[1]), f(a[2], a[3]), f(b[0], b[1])) else {
        return;
    };
    let (w, h) = (f64::from(f32::from(bounds.size.width)), f64::from(f32::from(bounds.size.height)));
    let (cols, rows) = ((w / DIFF_TILE).ceil() as usize, (h / DIFF_TILE).ceil() as usize);
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = (col as f64 * DIFF_TILE, row as f64 * DIFF_TILE);
            let centre = [(x + DIFF_TILE / 2.) as f32, (y + DIFF_TILE / 2.) as f32];
            let hit = spine.project_range(f(centre[0], centre[1]), f64::from(b[2]), f64::from(b[3]));
            let tile = Bounds::new(
                bounds.origin + point(px(x as f32), px(y as f32)),
                size(px(DIFF_TILE.min(w - x) as f32), px(DIFF_TILE.min(h - y) as f32)),
            );
            let instance = SpineInstance {
                a,
                b,
                style: [3., RADIUS as f32, 1., DIFF_TOLERANCE as f32],
                reference: [centre[0], centre[1], hit.distance as f32, hit.s as f32],
            };
            if let Err(e) = window.paint_custom_shader(tile, program, instance) {
                log::error!("spine difference: {e:#}");
                return;
            }
        }
    }
}

impl MiniApp for SpineLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        EditorSurface::cancel_on(self, |lab| &lab.surface);
        self.hover = None;
    }

    fn ready_for_capture(&self, _cx: &gpui::App) -> bool {
        self.first_paint.is_open()
    }
}

impl Render for SpineLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = self.area.get();
        let ready = self.first_paint.ready(window);
        let program = (ready && self.settings.uses_gpu()).then(|| self.program());
        let cpu = if self.settings.uses_gpu() {
            None
        } else {
            self.cpu_image(bounds)
        };
        let spine = spine_in(self.editor.points, self.settings.limit, bounds);
        let renderer = match &program {
            Some(Err(e)) => Err(e.clone()),
            _ => Ok(()),
        };
        let hero = self.canvas(program, cpu, cx);
        self.screen(spine.as_ref(), renderer.as_ref().map(|_| ()).map_err(String::as_str), hero)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(20.), px(40.)), size(px(1000.), px(560.)))
    }

    #[test]
    fn the_field_shader_compiles_with_the_difference_mode() {
        compile().expect("spine_field.wgsl with CURVE_SPINE_WGSL");
    }

    #[test]
    fn control_points_drag_inside_the_canvas_and_misses_pan() {
        let mut editor = Editor::default();
        let t = unit(bounds());
        let at = |p: P| {
            let p = t * p;
            point(px(p.x as f32), px(p.y as f32))
        };
        editor.drag = editor.pick(bounds(), at(editor.points[1]));
        assert!(editor.drag.is_some());
        assert_eq!(editor.drag, Some(1));
        editor.drag_to(bounds(), at(P::new(0.4, 0.3)));
        assert!((editor.points[1] - P::new(0.4, 0.3)).hypot() < 1e-4);
        editor.drag_to(bounds(), at(P::new(2., -1.)));
        assert_eq!(editor.points[1], P::new(1. - POINT_MARGIN, POINT_MARGIN));
        assert!(editor.pick(bounds(), at(P::new(0.5, 0.95))).is_none(), "far from every point");
    }

    #[test]
    fn the_seam_rule_keeps_the_reach_at_least_the_radius() {
        // Endpoints close together under a far control point: a hairpin.
        let points = [P::new(0.45, 0.8), P::new(0.5, 0.05), P::new(0.55, 0.8)];
        let bent = spine_in(points, false, bounds()).unwrap();
        let limited = spine_in(points, true, bounds()).unwrap();
        assert!(bent.reach() < RADIUS, "the sharp bend reaches less than the radius: {}", bent.reach());
        assert!(limited.reach() >= RADIUS - 1e-6, "{}", limited.reach());
    }

    #[test]
    fn the_cpu_image_covers_the_canvas_at_half_resolution() {
        let editor = Editor::default();
        let b = Bounds::new(point(px(0.), px(0.)), size(px(120.), px(80.)));
        for field in Field::ALL {
            let image = cpu_image(&editor, Settings { field, gpu: false, ..Settings::default() }, b).unwrap();
            let frame = image.as_bytes(0).expect("one frame");
            assert_eq!(frame.len(), 60 * 40 * 4, "{field:?}");
        }
        assert!(cpu_image(&editor, Settings::default(), Bounds::default()).is_none(), "no bounds, no image");
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn the_page_renders_with_the_canvas_spanning_the_hero() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| SpineLab::new(crate::theme::default_look(), cx));
        lab.update(cx, |lab, cx| lab.enter("Spine Inspector", cx));
        cx.run_until_parked();
        for slot in ["spine-title", "spine-hero", "spine-cards", "spine-canvas"] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot}");
        }
        super::super::tests::check_curve_viewport(cx, "spine-hero", "spine-canvas");
        lab.update(cx, |lab, cx| {
            lab.settings.gpu = false;
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_resize(size(px(900.), px(1200.)));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let lab = lab.read(cx);
            assert_eq!(lab.cpu.as_ref().expect("CPU image").key.2.size, lab.area.get().size);
        });
    }
}

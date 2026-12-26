//! The Gradients workshop owns its palette, selections and variations. The curve
//! example supplies the Hermite editor and exact wire geometry.
use super::*;
use crate::{
    color_stop::swatch_name,
    gradient_builder::{
        ImageAdjustments, MeshOutput, OutputSpace, encode_rgba, fit_texture::paint_gradient, preview::GradientPreview,
        toolbar,
    },
    language::ui,
    screen::{TextRole, control_row, readout, text},
    theme::ColorVizLookExt,
};
use gpui::{App, Div, Focusable, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, div, relative};
use std::time::{Duration, Instant};
use xgpui_luma::{
    color::ColorValue,
    controls::{slider::SliderControl, tooltip::Tooltip},
    infra::{attachments::TooltipEntityExt, icon::lucide_icon},
    prelude::HasPresenter,
};
use xgpui_luma_color::{ColorSwatchButtonTemplate, ColorSwatchData};

mod motion;
mod picker;
use picker::Picker;

const COUNT: usize = ROWS * COLS;
type Palette = [ColorValue; COUNT];
type Content = Arc<dyn gpui::CustomContent>;
const AFTERGLOW: [u32; COUNT] = [
    0x6526df, 0xfc3981, 0xff753b, 0xffe580, 0x2456f7, 0xbe98ff, 0xff5979, 0xffbf8b, 0x102c9f, 0x6029eb, 0xc51cb6,
    0xfa345d,
];
const LAGOON: [u32; COUNT] = [
    0x0f7197, 0x07d7cc, 0xaded9c, 0xe4ffae, 0x1642ab, 0x75dbff, 0x14c1a2, 0x16a9cc, 0x17147a, 0x6044f7, 0x2879ed,
    0x09588a,
];

fn channels(color: ColorValue, space: OutputSpace) -> [f32; 3] {
    let [r, g, b, _] = encode_rgba(color, space);
    [r, g, b]
}

fn hex(color: [f32; 3]) -> String {
    let [r, g, b] = color.map(|c| (c * 255.).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn palette(values: [u32; COUNT]) -> Palette {
    values.map(|v| {
        let c = rgb(v);
        ColorValue::srgb(c.r, c.g, c.b, 1.)
    })
}

fn shape(bend: f64) -> MeshLattice {
    let points = [
        (6, 17),
        (34, 7),
        (66, 15),
        (94, 6),
        (9, 57),
        (32, 41),
        (63, 57),
        (91, 40),
        (5, 94),
        (35, 83),
        (60, 93),
        (95, 82),
    ]
    .into_iter()
    .map(|(x, y)| {
        let x = f64::from(x) / 100.;
        P::new(x, (f64::from(y) / 100. + bend * (7. * x).sin()).clamp(0.035, 0.965))
    })
    .collect();
    MeshLattice::new(ROWS, COLS, points).expect("finite workshop lattice")
}

#[derive(Clone, PartialEq)]
struct Variation {
    lattice: MeshLattice,
    colors: Palette,
    saturation: f32,
}

impl Variation {
    fn preset(lattice: MeshLattice, colors: Palette) -> Self {
        Self { lattice, colors, saturation: 0. }
    }

    // Each row pairs canvas coordinates (percent) with packed Display P3 channels.
    fn p3_mesh(rows: [[(u8, u8, u32); COLS]; ROWS]) -> Self {
        let nodes = rows.as_flattened();
        let points = nodes.iter().map(|&(x, y, _)| P::new(f64::from(x) / 100., f64::from(y) / 100.)).collect();
        let colors = std::array::from_fn(|i| {
            let c = rgb(nodes[i].2);
            ColorValue::display_p3(c.r, c.g, c.b, 1.)
        });
        Self::preset(MeshLattice::new(ROWS, COLS, points).expect("finite workshop lattice"), colors)
    }

    fn presets() -> [(&'static str, Self); 7] {
        [
            ("Afterglow", Self::preset(shape(0.), palette(AFTERGLOW))),
            ("Spectrum", Self::preset(shape(0.06), COLORS.map(|[r, g, b]| ColorValue::srgb(r, g, b, 1.)))),
            ("Lagoon", Self::preset(shape(-0.055), palette(LAGOON))),
            (
                "Solar Flare",
                Self::p3_mesh([
                    [(7, 34, 0x390623), (37, 8, 0xfe3314), (69, 11, 0xac073e), (94, 30, 0x290b32)],
                    [(5, 67, 0xef1640), (36, 39, 0xfff9c2), (67, 49, 0xff9700), (95, 72, 0xff3314)],
                    [(12, 94, 0x4d0928), (33, 80, 0xff5700), (62, 76, 0xbe0526), (89, 92, 0x34061e)],
                ]),
            ),
            (
                "Firefly",
                Self::p3_mesh([
                    [(6, 12, 0x0d122d), (34, 24, 0x073c48), (66, 18, 0x00b269), (94, 6, 0x172f36)],
                    [(12, 59, 0x00864a), (33, 63, 0xcaff23), (68, 40, 0x35ffc0), (88, 42, 0x005864)],
                    [(5, 94, 0x142626), (34, 91, 0x006558), (64, 80, 0x151342), (94, 88, 0x080a22)],
                ]),
            ),
            (
                "Pearl",
                Self::p3_mesh([
                    [(8, 7, 0xffb499), (36, 24, 0xffeed6), (64, 24, 0x8bdadf), (92, 7, 0x7062ce)],
                    [(5, 49, 0xfdb9dc), (32, 48, 0xb99afe), (68, 52, 0xfffef1), (95, 51, 0xffc7a6)],
                    [(8, 93, 0x5579bc), (36, 76, 0x8eeada), (64, 76, 0xfac6ef), (92, 93, 0xc484b9)],
                ]),
            ),
            (
                "Cobalt Ink",
                Self::p3_mesh([
                    [(14, 8, 0x050c39), (42, 14, 0x0a40ff), (72, 30, 0xc8edff), (95, 13, 0x3473ff)],
                    [(12, 43, 0x132ce1), (35, 43, 0xf6ffff), (65, 61, 0x1438e6), (88, 52, 0x050f43)],
                    [(5, 76, 0x8fd6ff), (28, 66, 0x045aff), (55, 89, 0x030938), (84, 88, 0x142ad9)],
                ]),
            ),
        ]
    }

    // Apply saturation after hue animation, before mapping to the display gamut.
    // The picker and saved variation keep the original node colors.
    fn output_colors(&self, space: OutputSpace) -> [[f32; 3]; COUNT] {
        let adjust = ImageAdjustments { saturation: self.saturation, ..Default::default() };
        self.colors.map(|color| channels(adjust.adjust_color(color), space))
    }

    fn grid(&self, space: OutputSpace) -> Option<MeshGrid> {
        grid_for(&self.lattice.controls(), self.output_colors(space))
    }
}

struct Thumbnail {
    snapshot: Variation,
    button: Entity<Button<Option<(OutputSpace, Content)>>>,
}

impl Thumbnail {
    fn new(label: &str, index: usize, snapshot: Variation, look: &Look, cx: &mut Context<LatticeWorkshop>) -> Self {
        let button = radix::Button::new(format!("lattice-variation-{index}"))
            .look(look)
            .content_only()
            .typed(None::<(OutputSpace, Content)>)
            .with_template_modifier(move |row, model| {
                let gradient = model.data.clone();
                let preview = canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        if let Some((space, gradient)) = gradient {
                            paint_gradient(bounds, gradient, space, window)
                        }
                    },
                )
                .absolute()
                .inset_0()
                .size_full();
                row.relative()
                    .w(px(90.))
                    .h(px(54.))
                    .p_0()
                    .child(preview)
                    .debug_selector(move || format!("lattice-variation-{index}"))
            })
            .on_activate(cx, move |lab, cx| lab.recall(index, cx))
            .spawn(cx);
        let button = button.tooltip(Tooltip::new(ui(label.to_owned())), cx);
        button.update(cx, |button, cx| button.set_aria_label(Some(ui(label.to_owned())), cx));
        Self { snapshot, button }
    }

    fn sync(&self, output: &MeshOutput, space: OutputSpace, cx: &mut App) {
        if self.button.read(cx).data().as_ref().is_some_and(|(cached, _)| *cached == space) {
            return;
        }
        let content = self
            .snapshot
            .grid(space)
            .and_then(|grid| MeshGradient::new(grid, SUBDIVISIONS).ok())
            .map(|gradient| (space, output.present(Arc::new(gradient), space)));
        self.button.update(cx, |b, cx| b.set_data(content, cx));
    }
}

pub(crate) struct LatticeWorkshop {
    look: Arc<Look>,
    editor: Editor,
    colors: Palette,
    saturation: f32,
    selected: usize,
    focus_pin: bool,
    press: Option<Point<Pixels>>,
    bounds: Area,
    gradient: Option<Arc<MeshGradient>>,
    output: MeshOutput,
    space: OutputSpace,
    content: Option<Content>,
    prep: Duration,
    preview: bool,
    inspect_button: Area,
    inspecting: bool,
    benchmarks: bool,
    curved: bool,
    controls: Controls,
    playback: motion::Playback,
    picker: Picker,
    variations: Vec<Thumbnail>,
    previous: Option<Variation>,
}

struct Controls {
    edges: Choice,
    saturation: Entity<SliderControl>,
    p3: Switch,
    wires: Switch,
    tangents: Switch,
    swatches: Vec<Entity<Button<ColorSwatchData>>>,
    pin: Entity<Button<ColorValue>>,
    reset: Entity<Button>,
    reset_mesh: Entity<Button>,
    reset_tangents: Entity<Button>,
    reset_node: Entity<Button>,
    preview: GradientPreview<LatticeWorkshop>,
    inspect: Entity<Button>,
    save: Entity<Button>,
    undo: Entity<Button>,
    bench: Entity<Button<bool>>,
}

impl Controls {
    fn new(look: &Look, colors: Palette, cx: &mut Context<LatticeWorkshop>) -> Self {
        let edges =
            Choice::new("lattice-edges", "Edges", look, labels(&["Curved", "Straight"]), 0, cx, |lab, i, cx| {
                lab.curved = i == 0;
                lab.controls.wires.update(cx, |s, cx| s.set_data(true, cx));
                cx.notify();
            });
        let saturation = toolbar::saturation_slider("lattice-saturation-slider", look)
            .on_value_changed(cx, |lab, _, value, cx| {
                lab.saturation = value;
                cx.notify();
            })
            .spawn(cx);
        let p3 = radix::Switch::new("lattice-display-p3")
            .look(look)
            .lab_label("Display P3")
            .enabled(MeshOutput::SUPPORTED)
            .checked(cfg!(target_os = "macos"))
            .on_value_changed(cx, |_, _, cx| cx.notify())
            .spawn(cx);
        let wires = radix::Switch::new("lattice-wires")
            .look(look)
            .lab_label("Show wires")
            .checked(true)
            .on_value_changed(cx, |lab, on, cx| {
                if !on {
                    lab.controls.tangents.update(cx, |s, cx| s.set_data(false, cx));
                }
                cx.notify();
            })
            .spawn(cx);
        let tangents = radix::Switch::new("lattice-tangents")
            .look(look)
            .lab_label("Tangents")
            .on_value_changed(cx, |lab, on, cx| {
                if on {
                    lab.controls.wires.update(cx, |s, cx| s.set_data(true, cx));
                }
                cx.notify();
            })
            .spawn(cx);
        let swatches = colors
            .into_iter()
            .enumerate()
            .map(|(i, color)| {
                Button::new(format!("lattice-swatch-{i}"))
                    .typed(ColorSwatchData { color, size: 22., radius: 11., open: false, checkerboard: false })
                    .aria_label(swatch_name(color))
                    .template(Arc::new(ColorSwatchButtonTemplate))
                    .with_template_modifier(move |row, _| row.debug_selector(move || format!("lattice-swatch-{i}")))
                    .on_activate(cx, move |lab, cx| lab.edit(i, cx))
                    .spawn(cx)
            })
            .collect();
        let pin = radix::Button::new("lattice-pin")
            .look(look)
            .surface()
            .gray()
            .typed(ColorValue::srgb(0., 0., 0., 1.))
            .content(|face, _| {
                let [r, g, b] = channels(face.data, OutputSpace::Srgb);
                let label = if let ColorValue::DisplayP3([pr, pg, pb, _]) = face.data {
                    format!(
                        "P3 {} {} {}",
                        (pr * 255.).round() as u8,
                        (pg * 255.).round() as u8,
                        (pb * 255.).round() as u8
                    )
                } else {
                    hex([r, g, b])
                };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(12.)).rounded_full().bg(gpui::Rgba { r, g, b, a: 1. }))
                    .child(label)
                    .child(lucide_icon(Icon::ChevronDown, face.foreground(), 12.))
            })
            .on_focus_changed(cx, |_, _, cx| cx.notify())
            .on_activate(cx, |lab, cx| lab.edit(lab.selected, cx))
            .spawn(cx);
        let mut button = |id: &str, label: &str, action: fn(&mut LatticeWorkshop, &mut Context<LatticeWorkshop>)| {
            radix::Button::new(format!("lattice-{id}"))
                .look(look)
                .outline()
                .lab_label(label.to_owned())
                .on_activate(cx, move |lab, cx| {
                    action(lab, cx);
                    cx.notify()
                })
                .spawn(cx)
        };
        let reset_mesh = button("reset-mesh", "Reset mesh", |lab, _| lab.editor.lattice = shape(0.));
        let reset_tangents = button("reset-tangents", "Reset tangents", |lab, _| lab.editor.lattice.reset_tangents());
        let reset_node = button("reset-node", "Reset node tangents", |lab, _| {
            for axis in [Axis::U, Axis::V] {
                let _ = lab.editor.lattice.set_tangent(lab.selected / COLS, lab.selected % COLS, axis, Tangent::Auto);
            }
        });

        let inspect = button("inspect", "Inspect", |lab, _| {
            lab.picker.open = false;
            lab.inspecting = !lab.inspecting;
            if lab.inspecting {
                lab.picker.focus_pending = true;
            }
        });
        let undo = button("undo", "Undo switch", |lab, cx| {
            if let Some(v) = lab.previous.take() {
                lab.load(v, cx)
            }
        });
        let preview = GradientPreview::new("lattice-preview", look, cx, |lab, open, _| {
            lab.preview = open;
            if open {
                lab.cancel_drag();
                lab.inspecting = false;
                lab.focus_pin = false;
                lab.picker.open = false;
            }
        });
        let reset = crate::theme::icon_button("lattice-reset", Icon::RotateCcw)
            .look(look)
            .ghost()
            .gray()
            .on_activate(cx, |lab, cx| {
                lab.reset(cx);
                cx.notify()
            })
            .spawn(cx)
            .tooltip(Tooltip::new(ui("Reset")), cx);
        reset.update(cx, |b, cx| b.set_aria_label(Some(ui("Reset")), cx));
        let bench = radix::Button::new("lattice-bench")
            .look(look)
            .ghost()
            .gray()
            .typed(false)
            .content(|face, _| {
                let icon = if face.data {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(lucide_icon(icon, face.foreground(), 14.))
                    .child(crate::language::display("Renderer benchmarks"))
            })
            .on_activate(cx, |lab, cx| {
                lab.benchmarks = !lab.benchmarks;
                lab.controls.bench.update(cx, |b, cx| b.set_data(lab.benchmarks, cx));
                cx.notify()
            })
            .spawn(cx);
        bench.update(cx, |b, cx| b.set_aria_label(Some(ui("Renderer benchmarks")), cx));
        let save = crate::theme::icon_button("lattice-save", Icon::Plus)
            .look(look)
            .outline()
            .on_activate(cx, LatticeWorkshop::save)
            .spawn(cx)
            .tooltip(Tooltip::new(ui("Save variation")), cx);
        save.update(cx, |b, cx| b.set_aria_label(Some(ui("Save variation")), cx));
        Self {
            edges,
            saturation,
            p3,
            wires,
            tangents,
            swatches,
            pin,
            reset,
            reset_mesh,
            reset_tangents,
            reset_node,
            preview,
            inspect,
            save,
            undo,
            bench,
        }
    }
}

impl LatticeWorkshop {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        crate::language::install_messages(cx).expect("validated lab messages");
        let variations = Variation::presets()
            .into_iter()
            .enumerate()
            .map(|(i, (label, v))| Thumbnail::new(label, i, v, &look, cx))
            .collect::<Vec<_>>();
        let first = &variations[0].snapshot;
        let selected = 6;
        let controls = Controls::new(&look, first.colors, cx);
        let playback = motion::Playback::new(&look, cx);
        let picker = Picker::new(&look, first.colors[selected], cx);
        Self {
            editor: Editor { lattice: first.lattice.clone(), drag: None, view: Camera::default() },
            colors: first.colors,
            saturation: first.saturation,
            selected,
            focus_pin: false,
            look,
            controls,
            playback,
            picker,
            variations,
            previous: None,
            press: None,
            bounds: area(),
            gradient: None,
            output: MeshOutput::default(),
            space: OutputSpace::Srgb,
            content: None,
            prep: Duration::ZERO,
            preview: false,
            inspect_button: area(),
            inspecting: false,
            benchmarks: false,
            curved: true,
        }
    }

    fn snapshot(&self) -> Variation {
        Variation { lattice: self.editor.lattice.clone(), colors: self.colors, saturation: self.saturation }
    }

    fn load(&mut self, v: Variation, cx: &mut App) {
        self.saturation = v.saturation;
        self.controls.saturation.update(cx, |slider, cx| slider.set_value(v.saturation, cx));
        self.colors = v.colors;
        self.editor.lattice = v.lattice;
        self.cancel_drag();
        self.inspecting = false;
        self.picker.open = false;
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.playback.reset(cx);
        self.load(self.variations[0].snapshot.clone(), cx);
        self.previous = None;
        self.selected = 6;
        self.curved = true;
        self.controls.edges.sync(labels(&["Curved", "Straight"]), 0, cx);
        self.controls.wires.update(cx, |s, cx| s.set_data(true, cx));
        self.controls.tangents.update(cx, |s, cx| s.set_data(false, cx));
        self.inspecting = false;
        self.benchmarks = false;
        self.controls.bench.update(cx, |b, cx| b.set_data(false, cx));
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.playback.frame(self.snapshot());
        if self.variations.iter().any(|v| v.snapshot == snapshot) {
            return;
        }
        let index = self.variations.len();
        self.variations
            .push(Thumbnail::new(&format!("Variation {}", index + 1), index, snapshot, &self.look, cx));
        cx.notify();
    }

    fn recall(&mut self, i: usize, cx: &mut Context<Self>) {
        let snapshot = self.snapshot();
        if self.variations[i].snapshot != snapshot {
            self.previous = Some(snapshot);
            self.load(self.variations[i].snapshot.clone(), cx);
            cx.notify();
        }
    }

    fn selected_point(&self) -> P {
        self.editor.lattice.point(self.selected / COLS, self.selected % COLS)
    }

    fn edit(&mut self, index: usize, cx: &mut Context<Self>) {
        self.inspecting = false;
        self.selected = index;
        self.picker.show(self.colors[index], self.selected_point(), cx);
        cx.notify();
    }

    fn cancel_drag(&mut self) {
        self.editor.drag = None;
        self.press = None;
    }

    fn down(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.picker.open = false;
        self.cancel_drag();
        if self.preview || self.playback.running() || !self.controls.wires.read(cx).data() {
            return;
        }
        self.editor.drag = self.editor.pick(self.bounds.get(), at);
        match self.editor.drag {
            Some(Drag::Node(r, c)) => {
                self.selected = r * COLS + c;
                self.press = Some(at);
            }
            Some(Drag::Wire { .. }) if !self.curved => self.cancel_drag(),
            _ => {}
        }
        cx.notify();
    }

    fn drag(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.editor.drag.is_none() {
            return;
        }
        let bounds = self.bounds.get();
        if let Some(press) = self.press {
            if (kp(at) - kp(press)).hypot() < 3. {
                return;
            }
            self.press = None;
        }
        if let Some(Drag::Node(r, c)) = self.editor.drag {
            let p = unit(bounds).inverse() * kp(at);
            let _ = self.editor.lattice.set_point(r, c, P::new(p.x.clamp(0.03, 0.97), p.y.clamp(0.04, 0.96)));
        } else {
            self.editor.drag_to(bounds, at);
        }
        cx.notify();
    }

    fn up(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(start) = self.press {
            if (kp(at) - kp(start)).hypot() < 3. {
                self.edit(self.selected, cx);
            } else {
                self.drag(at, cx)
            }
        }
        self.focus_pin = matches!(self.editor.drag, Some(Drag::Node(..))) && !self.picker.open;
        self.cancel_drag();
        cx.notify();
    }

    // The shader caches device pipelines. Keep them across edits and retain the
    // output texture on unrelated renders, including pointer hover and focus.
    fn prepare(&mut self, frame: &Variation, space: OutputSpace) {
        let start = Instant::now();
        let changed = self.space != space;
        self.space = space;
        let Some(grid) = frame.grid(space) else {
            self.content = None;
            self.gradient = None;
            return;
        };
        if !changed && self.gradient.as_ref().is_some_and(|g| g.grid() == &grid) {
            return;
        }
        self.gradient = match &self.gradient {
            None => MeshGradient::new(grid, SUBDIVISIONS),
            Some(old) => old.with_grid(grid),
        }
        .ok()
        .map(Arc::new);
        self.content = self.gradient.as_ref().map(|gradient| self.output.present(gradient.clone(), space));
        self.prep = start.elapsed();
    }

    fn canvas(&mut self, frame: Variation, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let stage = div().relative().size_full();
        let gradient = self.content.clone();
        let space = self.space;
        if self.preview {
            // Present the prepared frame once, without editor input, guides or a second GPU surface.
            let artwork = canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if let Some(gradient) = gradient {
                        paint_gradient(bounds, gradient, space, window);
                    }
                },
            )
            .size_full();
            let surface = div().size_full().debug_selector(|| "lattice-preview-artwork".into()).child(artwork);
            let surface =
                self.playback.player.bar(self.playback.running(), "Animate mesh").stop().editor().attach(surface);
            return stage.child(self.controls.preview.overlay(surface, &self.look, window, cx));
        }
        self.controls.preview.restore_focus(window, cx);
        let record = self.bounds.clone();
        let owner = cx.weak_entity();
        let show = *self.controls.wires.read(cx).data();
        let tangents = *self.controls.tangents.read(cx).data();
        let curved = self.curved;
        // GPUI's wire handles use ordinary sRGB fills even on a P3 surface.
        let colors = frame.output_colors(OutputSpace::Srgb);
        let lattice = frame.lattice;
        let selected = self.selected;
        let surface = div()
            .id("gradient-lattice-editor")
            .size_full()
            .debug_selector(|| "gradient-lattice-canvas".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|lab, event: &MouseDownEvent, _, cx| lab.down(event.position, cx)),
            )
            .on_mouse_move(cx.listener(|lab, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    lab.drag(event.position, cx)
                } else if lab.editor.drag.is_some() {
                    lab.cancel_drag();
                    cx.notify()
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|lab, event: &MouseUpEvent, _, cx| lab.up(event.position, cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|lab, _, _, cx| {
                    if lab.editor.drag.is_some() {
                        lab.cancel_drag();
                        cx.notify();
                    }
                }),
            )
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if record.replace(bounds).size != bounds.size {
                            let _ = owner.update(cx, |_, cx| cx.notify());
                        }
                    },
                    move |bounds, _, window, _| {
                        if let Some(gradient) = gradient {
                            paint_gradient(bounds, gradient, space, window);
                        }
                        if show {
                            paint_wires(unit(bounds), &lattice, curved, tangents, Some((&colors, selected)), window);
                        }
                    },
                )
                .size_full(),
            );
        // Selection survives a click elsewhere. The tag only lives while its button has focus.
        let pin_focus = self.controls.pin.focus_handle(cx);
        if std::mem::take(&mut self.focus_pin) {
            window.focus(&pin_focus, cx);
        }
        let p = self.selected_point();
        let mut stage = stage.child(surface);
        if self.picker.open || self.inspecting {
            let inspector = self.inspecting.then(|| self.inspector());
            stage =
                stage.child(self.picker.overlay(self.selected, self.bounds.get(), &self.look, inspector, window, cx));
        } else if show && !self.playback.running() && self.editor.drag.is_none() && pin_focus.is_focused(window) {
            // Align the chip inward at the outside columns, away from the node.
            let pin = div()
                .debug_selector(|| "lattice-pin".into())
                .on_mouse_down_out(move |_, window, cx| {
                    if pin_focus.is_focused(window) {
                        window.blur(cx);
                    }
                })
                .capture_key_down(|event, window, cx| {
                    if event.keystroke.key == "escape" {
                        window.blur(cx);
                        cx.stop_propagation();
                    }
                })
                .absolute()
                .top(relative(p.y as f32))
                .mt(px(if p.y < 0.15 { 20. } else { -52. }))
                .when(p.x < 0.18, |v| v.left(relative(p.x as f32)))
                .when((0.18..=0.82).contains(&p.x), |v| v.left(relative(p.x as f32)).ml(px(-58.)))
                .when(p.x > 0.82, |v| v.right(relative(1. - p.x as f32)))
                .child(self.controls.pin.clone());
            stage = stage.child(pin);
        }
        stage
    }

    fn sync_colors(&self, cx: &mut App) {
        for (i, button) in self.controls.swatches.iter().enumerate() {
            let color = self.colors[i];
            let open = self.picker.open && i == self.selected;
            let data = button.read(cx).data();
            if color != data.color || data.open != open {
                button.update(cx, |b, cx| {
                    b.set_data(ColorSwatchData { color, open, ..b.data().clone() }, cx);
                    b.set_aria_label(Some(swatch_name(color)), cx);
                });
            }
        }
        let selected = self.colors[self.selected];
        if *self.controls.pin.read(cx).data() != selected {
            self.controls.pin.update(cx, |b, cx| {
                b.set_data(selected, cx);
                b.set_aria_label(Some(swatch_name(selected)), cx);
            });
        }
    }

    fn toolbar(&self) -> Div {
        let c = &self.controls;
        let saturation = toolbar::saturation(&self.look, &c.saturation, self.saturation, "lattice-saturation");
        if self.playback.running() {
            return self.playback.toolbar(&self.look, &c.wires, saturation);
        }
        let trigger = self.inspect_button.clone();
        let inspect = div()
            .relative()
            .child(c.inspect.clone())
            .child(canvas(move |bounds, _, _| trigger.set(bounds), |_, _, _, _| ()).absolute().inset_0().size_full());
        control_row()
            .justify_between()
            .gap_2()
            .child(
                control_row()
                    .gap_2()
                    .child(labeled_control(&self.look, c.edges.clone().into_element()))
                    .child(c.reset_tangents.clone()),
            )
            .child(saturation)
            .child(control_row().gap_2().child(c.wires.clone()).child(c.tangents.clone()).child(inspect))
    }

    fn inspector(&self) -> Div {
        let look = &self.look;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .debug_selector(|| "lattice-inspector".into())
            .child(text(look, TextRole::Name, "Mesh Lattice"))
            .child(readout(
                look,
                [
                    ("Grid", format!("{ROWS} × {COLS}")),
                    ("Hermite patches", ((ROWS - 1) * (COLS - 1)).to_string()),
                    ("Subdivisions", SUBDIVISIONS.to_string()),
                    ("Explicit tangents", format!("{} / {COUNT}", self.editor.explicit_nodes())),
                ],
            ))
            .child(text(look, TextRole::Name, format!("Node {}", self.selected + 1)))
            .child(readout(
                look,
                [("Row", (self.selected / COLS + 1).to_string()), ("Column", (self.selected % COLS + 1).to_string())],
            ))
            .child(self.controls.reset_node.clone())
    }

    fn variations(&self, cx: &mut App) -> Div {
        let chrome = self.look.chrome();
        let heading = control_row()
            .child(text(&self.look, TextRole::Name, "Variations"))
            .when(self.previous.is_some(), |row| row.child(div().flex_1()).child(self.controls.undo.clone()));
        let current = self.variations.iter().position(|v| {
            v.snapshot.saturation == self.saturation
                && v.snapshot.colors == self.colors
                && v.snapshot.lattice == self.editor.lattice
        });
        let can_save = self.playback.running() || current.is_none();
        if self.controls.save.read(cx).is_enabled() != can_save {
            self.controls.save.update(cx, |b, cx| b.set_enabled(can_save, cx));
        }
        let items = self.variations.iter().enumerate().map(|(i, v)| {
            v.sync(&self.output, self.space, cx);
            let active = current == Some(i);
            div()
                .border_1()
                .rounded_md()
                .border_color(if active {
                    chrome.title_text
                } else {
                    gpui::transparent_black()
                })
                .child(v.button.clone())
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(heading)
            .child(control_row().children(items).child(self.controls.save.clone()))
    }
}

impl MiniApp for LatticeWorkshop {
    fn presentation(&self, _: &App) -> crate::mini_app::Presentation {
        crate::mini_app::Presentation { hide_titlebar: self.preview, ..Default::default() }
    }

    fn enter(&mut self, _: &'static str, cx: &mut Context<Self>) {
        cx.notify()
    }
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.preview = false;
        self.playback.player.leave(cx);
        self.playback.play(false);
        self.focus_pin = false;
        self.cancel_drag();
        self.inspecting = false;
        self.picker.open = false
    }
}

impl Render for LatticeWorkshop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let playing = self.playback.running();
        if playing {
            self.playback.tick(Instant::now(), cx);
            window.request_animation_frame();
        } else {
            self.sync_colors(cx);
        }
        // Paint both the shader and the guides from this exact sample.
        let frame = self.playback.frame(self.snapshot());
        let requested = *self.controls.p3.read(cx).data();
        let status = window.color_status();
        self.prepare(&frame, OutputSpace::wide(requested && MeshOutput::available(&status)));
        let canvas = self.canvas(frame, window, cx).when(!self.preview, |stage| {
            self.playback.player.bar(playing, "Animate mesh").stop().editor().attach(stage)
        });
        let mut footer = div().flex().flex_col().gap_3().w_full();
        let c = &self.controls;
        let look = &self.look;
        if !playing {
            footer = footer.child(
                control_row()
                    .gap_1()
                    .children(c.swatches.iter().enumerate().map(|(i, swatch)| {
                        div()
                            .border_1()
                            .p(px(2.))
                            .rounded_full()
                            .border_color(if i == self.selected {
                                look.chrome().title_text
                            } else {
                                gpui::transparent_black()
                            })
                            .child(swatch.clone())
                    }))
                    .child(div().flex_1())
                    .child(control_row().gap_2().child(c.reset_mesh.clone()).child(text(
                        look,
                        TextRole::Label,
                        "xgpui-curve · MeshLattice",
                    ))),
            );
        }
        let hero = Hero::editor_viewport(canvas, self.toolbar(), footer.child(self.variations(cx)));
        let bounds = self.bounds.get();
        let gamut = match self.space {
            OutputSpace::DisplayP3 => "Display P3",
            OutputSpace::Srgb if requested => "sRGB (Display P3 unavailable)",
            OutputSpace::Srgb => "sRGB",
        };
        let mut screen = LabScreen::new("gradient-lattice", look.clone())
            .crumb("Gradients", "Mesh Lattice")
            .title("Mesh Lattice")
            .title_actions(
                control_row()
                    .gap_2()
                    .child(div().debug_selector(|| "lattice-p3-switch".into()).child(c.p3.clone()))
                    .child(c.reset.clone())
                    .child(c.preview.button.clone()),
            )
            .hero(hero)
            .caption(format!(
                "12 nodes · 3 × 4 · {:.0} × {:.0} · {gamut}",
                f32::from(bounds.size.width),
                f32::from(bounds.size.height)
            ));
        if requested {
            screen = screen.notice(crate::display_output::clamp_warning(&status));
        }
        if self.gradient.is_none() {
            screen = screen.notice(Some("Unable to prepare the mesh gradient."))
        }
        screen = screen
            .lede(if playing {
                "Use + to save the current frame as a variation. Stop to return to your mesh."
            } else if self.curved {
                "Pull a wire to bend a patch. Drag a node to move it or click to edit its color."
            } else {
                "Straight lines connect the nodes. Select Curved to bend the patch edges."
            })
            .section(control_row().child(c.bench.clone()));
        if self.benchmarks {
            screen = screen.section(readout(
                look,
                [
                    ("Renderer", "xgpui-shader MeshGradient".to_owned()),
                    ("Hermite patches", "6".to_owned()),
                    ("Subdivisions", SUBDIVISIONS.to_string()),
                    ("Last CPU prep", format!("{:.3} ms", self.prep.as_secs_f64() * 1000.)),
                ],
            ));
        }
        screen
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;

    #[test]
    fn saturation_round_trips_with_the_variation_without_changing_wide_colors() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| LatticeWorkshop::new(crate::theme::default_look(), cx));
        cx.simulate_resize(gpui::size(px(720.), px(1100.)));
        let original = lab.update(cx, |lab, cx| {
            lab.recall(4, cx);
            lab.snapshot()
        });
        cx.run_until_parked();
        let track = cx.debug_bounds("lattice-saturation").unwrap();
        let left = point(track.left(), track.center().y);
        cx.simulate_mouse_down(track.center(), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(track.center() - point(px(12.), px(0.)), MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(left, MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.simulate_mouse_up(left, MouseButton::Left, Default::default());
        cx.run_until_parked();
        lab.update(cx, |lab, cx| {
            assert_eq!(lab.saturation, -100.);
            assert_eq!(lab.colors, original.colors);
            for space in [OutputSpace::Srgb, OutputSpace::DisplayP3] {
                for [r, g, b] in lab.snapshot().output_colors(space) {
                    assert!((r - g).abs() < 1e-5 && (g - b).abs() < 1e-5);
                }
            }
            assert!(lab.controls.save.read(cx).is_enabled());
            lab.save(cx);
            let saved = lab.variations.len() - 1;
            lab.reset(cx);
            assert_eq!(lab.controls.saturation.read(cx).value(), 0.);
            lab.recall(saved, cx);
            assert_eq!(lab.controls.saturation.read(cx).value(), -100.);
            lab.playback.play(true);
        });
        cx.run_until_parked();
        let neutral = cx.debug_bounds("lattice-saturation").unwrap().center();
        cx.simulate_click(neutral, Default::default());
        cx.run_until_parked();
        lab.update(cx, |lab, cx| {
            assert!(lab.playback.running());
            assert!(lab.snapshot() == original);
            lab.leave(cx);
        });
    }

    #[test]
    fn preview_keeps_the_live_mesh_and_restores_editor_controls() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| LatticeWorkshop::new(crate::theme::default_look(), cx));
        cx.simulate_resize(gpui::size(px(1000.), px(1100.)));
        cx.run_until_parked();
        let click = |cx: &mut gpui::VisualTestContext, selector: &'static str| {
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
        };
        click(cx, "lattice-variation-4");
        let original = lab.update(cx, |lab, _| lab.snapshot());
        for playing in [false, true] {
            if playing {
                click(cx, "lattice-animate");
            }
            click(cx, "lattice-preview");
            assert!(cx.debug_bounds("lattice-preview-artwork").is_some());
            for hidden in ["gradient-lattice-canvas", "lattice-pin", "lattice-picker", "lattice-inspector"] {
                assert!(cx.debug_bounds(hidden).is_none(), "{hidden}");
            }
            lab.update(cx, |lab, _| {
                assert_eq!(lab.playback.running(), playing);
                let frame = lab.playback.frame(lab.snapshot());
                assert_eq!(lab.gradient.as_ref().unwrap().grid(), &frame.grid(lab.space).unwrap());
            });
            if playing {
                cx.simulate_keystrokes("escape");
                cx.run_until_parked();
            } else {
                click(cx, "gradient-close-preview");
            }
            assert!(cx.debug_bounds("gradient-preview-overlay").is_none());
            assert!(cx.debug_bounds("gradient-lattice-canvas").is_some());
            lab.update(cx, |lab, _| {
                assert!(lab.snapshot() == original);
                assert_eq!(lab.playback.running(), playing);
            });
        }
        click(cx, "lattice-preview");
        lab.update(cx, |lab, cx| {
            lab.leave(cx);
            assert!(!lab.presentation(cx).hide_titlebar);
        });
    }

    #[test]
    fn preset_thumbnails_load_their_geometry_and_colors() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| LatticeWorkshop::new(crate::theme::default_look(), cx));
        cx.simulate_resize(gpui::size(px(720.), px(1100.)));
        cx.run_until_parked();
        let selectors = ["lattice-variation-3", "lattice-variation-4", "lattice-variation-5", "lattice-variation-6"];
        for (selector, (name, preset)) in selectors.into_iter().zip(Variation::presets().into_iter().skip(3)) {
            let thumb = cx.debug_bounds(selector).expect(name);
            assert!(thumb.left() >= px(0.) && thumb.right() <= px(720.), "{name}");
            cx.simulate_click(thumb.center(), Default::default());
            cx.run_until_parked();
            lab.update(cx, |lab, cx| {
                assert!(lab.snapshot() == preset, "{name}");
                assert!(!lab.controls.save.read(cx).is_enabled());
                for space in [OutputSpace::Srgb, OutputSpace::DisplayP3] {
                    let grid = preset.grid(space).expect(name);
                    assert!(MeshGradient::new(grid, SUBDIVISIONS).is_ok(), "{name}");
                }
            });
        }
    }

    #[test]
    fn direct_edits_and_variations_keep_color_and_geometry_together() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| LatticeWorkshop::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        for height in [700., 2400., 1100.] {
            cx.simulate_resize(gpui::size(px(1050.), px(height)));
            cx.run_until_parked();
            let canvas = cx.debug_bounds("gradient-lattice-canvas").unwrap();
            assert_eq!(canvas, cx.update(|_, cx| lab.read(cx).bounds.get()));
            match height {
                700. => assert_eq!(canvas.size.height, px(400.)),
                2400. => assert_eq!(canvas.size.height, canvas.size.width),
                _ => assert!(canvas.size.height > px(400.) && canvas.size.height < canvas.size.width),
            }
        }
        let bounds = cx.debug_bounds("gradient-lattice-canvas").unwrap();
        let hero = cx.debug_bounds("gradient-lattice-hero").unwrap();
        assert!(bounds.size.width >= hero.size.width - px(1.));
        assert!(cx.debug_bounds("lattice-pin").is_none());
        assert!(cx.debug_bounds("lattice-picker").is_none());
        let at = |p: P| {
            let p = unit(bounds) * p;
            point(px(p.x as f32), px(p.y as f32))
        };
        let original = lab.update(cx, |lab, _| lab.snapshot());

        for (r, c) in [(0, 3), (2, 0)] {
            let node = at(original.lattice.point(r, c));
            cx.simulate_click(node, Default::default());
            cx.run_until_parked();
            let picker = cx.debug_bounds("lattice-picker").expect("clicking a node opens the picker");
            let size = cx.update(|w, _| w.viewport_size());
            assert!(
                picker.left() >= px(0.)
                    && picker.top() >= px(0.)
                    && picker.right() <= size.width
                    && picker.bottom() <= size.height,
                "{picker:?} {size:?}"
            );
            assert!(!picker.contains(&node), "the selected node stays visible");
            lab.update(cx, |lab, _| assert_eq!(lab.selected, r * COLS + c));
            let done = cx.debug_bounds("lattice-done").unwrap().center();
            cx.simulate_click(done, Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds("lattice-picker").is_none());
            assert!(cx.debug_bounds("lattice-pin").is_some());
            if r == 0 {
                cx.simulate_click(at(P::new(0.5, 0.02)), Default::default());
            } else {
                let preview = lab.update(cx, |lab, cx| lab.controls.preview.button.focus_handle(cx));
                cx.update(|window, cx| window.focus(&preview, cx));
            }
            cx.run_until_parked();
            assert!(cx.debug_bounds("lattice-pin").is_none(), "moving focus should dismiss the tag");
            lab.update(cx, |lab, _| assert_eq!(lab.selected, r * COLS + c));
        }

        let start = at(original.lattice.point(1, 1));
        let end = start + point(px(22.), px(14.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("lattice-picker").is_none());
        let pin = cx.debug_bounds("lattice-pin").expect("dragging a node focuses it");
        assert!((pin.top() - (end.y - px(52.))).abs() < px(1.));
        cx.simulate_click(pin.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("lattice-picker").is_some());
        cx.simulate_click(at(P::new(0.5, 0.02)), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("lattice-picker").is_none());
        assert!(cx.debug_bounds("lattice-pin").is_none());
        let mid = lab.update(cx, |lab, _| {
            assert!((kp(at(lab.selected_point())) - kp(end)).hypot() < 1.);
            at(lab.editor.lattice.edge(1, 1, Axis::U).eval(0.5))
        });
        let target = mid + point(px(0.), px(10.));
        cx.simulate_mouse_down(mid, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(target, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(target, MouseButton::Left, Default::default());
        cx.run_until_parked();
        let swatch = cx.debug_bounds("lattice-swatch-3").unwrap();
        cx.simulate_click(swatch.center(), Default::default());
        cx.run_until_parked();
        let old = lab.update(cx, |lab, _| lab.gradient.clone().unwrap());
        let plane = cx.debug_bounds("lattice-plane").unwrap();
        cx.simulate_click(plane.center(), Default::default());
        cx.run_until_parked();
        lab.update(cx, |lab, cx| {
            assert_eq!(lab.editor.explicit_nodes(), 2);
            assert!(lab.picker.open);
            assert_eq!(lab.selected, 3);
            assert_ne!(lab.colors[3], original.colors[3]);
            assert!(matches!(lab.colors[3], ColorValue::DisplayP3(_)));
            assert!(lab.controls.save.read(cx).is_enabled());
            let paint = lab.gradient.clone().unwrap();
            assert!(!Arc::ptr_eq(&old, &paint));
            assert_eq!(paint.grid().points()[3].color, channels(lab.colors[3], lab.space));
            lab.prepare(&lab.snapshot(), lab.space);
            assert!(Arc::ptr_eq(&paint, lab.gradient.as_ref().unwrap()));
            let edited = lab.snapshot();
            let saved = lab.variations.len();
            lab.save(cx);
            lab.save(cx);
            assert_eq!(lab.variations.len(), saved + 1);
            lab.recall(0, cx);
            assert!(lab.snapshot() == original);
            assert!(lab.previous.as_ref() == Some(&edited));
            lab.recall(saved, cx);
            assert!(lab.snapshot() == edited);
            assert!(!lab.picker.open);
        });
    }

    #[test]
    fn output_changes_preserve_wide_sources_and_saved_variations() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| LatticeWorkshop::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        let switch = cx.debug_bounds("lattice-p3-switch").unwrap();
        if MeshOutput::SUPPORTED {
            let before = lab.update(cx, |lab, cx| *lab.controls.p3.read(cx).data());
            cx.simulate_click(switch.center(), Default::default());
            cx.run_until_parked();
            lab.update(cx, |lab, cx| assert_ne!(*lab.controls.p3.read(cx).data(), before));
        }
        lab.update(cx, |lab, cx| {
            assert_eq!(lab.space, OutputSpace::Srgb, "headless window has no wide display");
            let red = ColorValue::display_p3(1., 0., 0., 1.);
            lab.colors[0] = red;
            lab.colors[1] = ColorValue::srgb(1., 0., 0., 1.);
            let original = lab.snapshot();
            let wide = original.grid(OutputSpace::DisplayP3).unwrap();
            let narrow = original.grid(OutputSpace::Srgb).unwrap();
            assert_eq!(wide.points()[0].color, [1., 0., 0.]);
            assert_ne!(wide.points()[1].color, [1., 0., 0.]);
            assert_ne!(wide.points()[0].color, narrow.points()[0].color);
            assert_eq!(narrow.points()[1].color, [1., 0., 0.]);
            lab.save(cx);
            let saved = lab.variations.len() - 1;
            for space in [OutputSpace::Srgb, OutputSpace::DisplayP3, OutputSpace::Srgb] {
                if space == OutputSpace::DisplayP3 && !MeshOutput::SUPPORTED {
                    continue;
                }
                lab.prepare(&original, space);
                let grid = lab.gradient.as_ref().unwrap().grid();
                assert_eq!(grid, if space == OutputSpace::Srgb { &narrow } else { &wide });
                let thumb = &lab.variations[saved];
                thumb.sync(&lab.output, space, cx);
                assert_eq!(thumb.button.read(cx).data().as_ref().unwrap().0, space);
                assert!(lab.snapshot() == original && thumb.snapshot == original);
            }
            lab.recall(0, cx);
            lab.recall(saved, cx);
            assert_eq!(lab.colors[0], red);
        });
    }

    #[test]
    fn small_window_keeps_the_picker_visible_and_escape_returns_to_the_editor() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (lab, cx) = app.add_window_view(|_, cx| LatticeWorkshop::new(crate::theme::default_look(), cx));
        cx.simulate_resize(gpui::size(px(720.), px(480.)));
        cx.run_until_parked();
        let inspect = lab.update(cx, |lab, _| lab.inspect_button.get().center());
        for visible in [true, false] {
            cx.simulate_click(inspect, Default::default());
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("lattice-inspector").is_some(), visible);
        }
        for node in [0, 3, 8, 11] {
            lab.update(cx, |lab, cx| lab.edit(node, cx));
            cx.run_until_parked();
            let panel = cx.debug_bounds("lattice-picker").unwrap();
            assert!(
                panel.left() >= px(0.)
                    && panel.right() <= px(720.)
                    && panel.top() >= px(0.)
                    && panel.bottom() <= px(480.),
                "{panel:?}"
            );
            let done = cx.debug_bounds("lattice-done").unwrap();
            assert!(panel.contains(&done.center()), "{done:?} outside {panel:?}");
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            assert!(cx.debug_bounds("lattice-picker").is_none());
        }
    }
}

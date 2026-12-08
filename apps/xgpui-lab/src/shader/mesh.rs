//! Mesh Brush Editor: an xgpui-shader Hermite mesh brush, edited on the brush itself. Drag points, the
//! selected point's tangent handles, or a curved patch edge; every edit stops at the brush's
//! distortion limit, shown by a meter. The same brush then fills text, a border and a panel.
use super::*;
use crate::lab_controls::{Choice, labels};
use crate::screen::Number;
use crate::screen::{Hero, LabScreen, PanelShell, ParametersPanel, TextRole, labeled_control, text};
use std::{cell::Cell, rc::Rc};
use xgpui_luma::controls::slider::{SliderControl, SliderEvent, SliderEventExt as _};
use xgpui_luma_color::color_slider::color_spec::RgbaSpec;
use xgpui_luma_color::color_slider::{
    ChannelDelegate, ColorSliderBuilder, ColorSliderDomainRenderer, refresh_color_slider, update_domain_delegate,
};
use super::hermite::{DISTORTION_LIMIT, HermiteEditor, PRESETS};
pub(super) use super::mesh_tangent::MeshTangent;

#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    HermiteX,
    HermiteY,
    Red,
    Green,
    Blue,
    HermiteUAngle,
    HermiteULength,
    HermiteVAngle,
    HermiteVLength,
}
impl Control {
    fn label(self) -> &'static str {
        match self {
            Self::HermiteX => "Point X",
            Self::HermiteY => "Point Y",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::HermiteUAngle => "U angle (°)",
            Self::HermiteULength => "U length",
            Self::HermiteVAngle => "V angle (°)",
            Self::HermiteVLength => "V length",
        }
    }

    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Self::HermiteUAngle | Self::HermiteVAngle => (0., 360., 1.),
            Self::HermiteULength | Self::HermiteVLength => (0., 2., 0.01),
            _ => (0., 1., 0.01),
        }
    }
}

/// The selected point's numeric properties; color has its own sliders.
const NUMBERS: [Control; 6] = [
    Control::HermiteX,
    Control::HermiteY,
    Control::HermiteUAngle,
    Control::HermiteULength,
    Control::HermiteVAngle,
    Control::HermiteVLength,
];
const CHANNELS: [(Control, &str); 3] =
    [(Control::Red, RgbaSpec::RED), (Control::Green, RgbaSpec::GREEN), (Control::Blue, RgbaSpec::BLUE)];
const GRIDS: [&str; 2] = ["2×2", "3×3"];
/// The editing surface's height; the mesh fills it inside `INSET` so edge points can be grabbed.
const SURFACE_HEIGHT: f32 = 360.;
const INSET: f32 = 14.;
/// How close a press must be to a point, handle or edge, in pixels.
const REACH: f64 = 10.;
const POINT_RADIUS: f32 = 5.;
const HANDLE_RADIUS: f32 = 4.;

/// One color channel slider, its track showing the selected point's color across that channel.
struct ChannelSlider {
    control: Control,
    channel: &'static str,
    slider: Entity<SliderControl>,
    domain: Arc<ColorSliderDomainRenderer>,
}

pub(super) struct MeshPane {
    look: Arc<Look>,
    editor: HermiteEditor,
    grid: Choice,
    preset: Choice,
    reset: Entity<Button>,
    numbers: Vec<Number>,
    /// The sliders behind `numbers`, in the same order.
    sliders: Vec<(Control, Slider)>,
    channels: Vec<ChannelSlider>,
    meter: xgpui_luma::controls::progress::Progress,
    /// The mesh area of the editing surface, recorded while painting.
    area: Rc<Cell<Bounds<Pixels>>>,
}

/// The selected point's color as an RGBA spec for the channel sliders (0..255 channels).
fn rgba(color: [f32; 4]) -> RgbaSpec {
    RgbaSpec { r: color[0] * 255., g: color[1] * 255., b: color[2] * 255., a: 1. }
}

/// A window position as normalized mesh coordinates in `area`.
fn to_mesh(area: Bounds<Pixels>, at: Point<Pixels>) -> xgpui_curve::geom::Point {
    let (w, h) = (f32::from(area.size.width).max(1.), f32::from(area.size.height).max(1.));
    xgpui_curve::geom::Point::new(
        f64::from(f32::from(at.x - area.origin.x) / w),
        f64::from(f32::from(at.y - area.origin.y) / h),
    )
}

impl MeshPane {
    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let editor = HermiteEditor::new(0);
        let grid = Choice::new("hermite-grid", "Grid", &look, labels(&GRIDS), 0, cx, |this: &mut Self, index, cx| {
            this.editor.set_side(index as u32 + 2);
            this.sync(cx);
            cx.notify();
        });
        let preset =
            Choice::new("hermite-preset", "Preset", &look, labels(&PRESETS), 0, cx, |this: &mut Self, index, cx| {
                this.editor.load_preset(index as u8);
                this.sync(cx);
                cx.notify();
            });
        let reset = radix::Button::new("hermite-reset")
            .look(look.as_ref())
            .outline()
            .label("Reset point")
            .on_activate(cx, |this: &mut Self, cx| {
                this.editor.reset_selected();
                this.sync(cx);
                cx.notify();
            })
            .spawn(cx);
        let sliders: Vec<_> = NUMBERS
            .into_iter()
            .map(|control| {
                let (min, max, step) = control.range();
                let slider = radix::Slider::new(format!("hermite-{control:?}"))
                    .look(look.as_ref())
                    .range(min..max)
                    .step(step)
                    .on_value_changed(cx, move |this: &mut Self, _, value, cx| {
                        this.editor.set(control, value);
                        cx.notify();
                    })
                    .spawn(cx);
                (control, slider)
            })
            .collect();
        let color = editor.points()[0].color;
        let channels = CHANNELS
            .into_iter()
            .map(|(control, channel)| {
                let builder =
                    ColorSliderBuilder::channel(format!("hermite-{control:?}"), color[0] * 255., rgba(color), channel)
                        .expect("RGBA channel delegate")
                        .min(0.)
                        .max(255.)
                        .edge_to_edge();
                let domain = builder.domain_renderer();
                let slider = builder.spawn(cx);
                slider.clone().on_event(cx, move |this: &mut Self, event: &SliderEvent, cx| {
                    if let SliderEvent::ValueChanged { value, .. } | SliderEvent::Commit { value, .. } = event {
                        this.editor.set(control, *value / 255.);
                        this.sync_channels(cx);
                        cx.notify();
                    }
                });
                ChannelSlider { control, channel, slider, domain }
            })
            .collect();
        let meter = radix::Progress::new("hermite-distortion").look(&look).value(0.).spawn(cx);
        let mut pane = Self {
            look: look.clone(),
            editor,
            grid,
            preset,
            reset,
            numbers: Vec::new(),
            sliders,
            channels,
            meter,
            area: Rc::default(),
        };
        pane.numbers = pane
            .sliders
            .iter()
            .map(|(control, slider)| {
                let control = *control;
                Number::attach(
                    &format!("hermite-{control:?}"),
                    control.label(),
                    control.range(),
                    pane.editor.value(control),
                    slider.clone(),
                    &look,
                    cx,
                    move |this: &mut Self, value, _| {
                        this.editor.set(control, value);
                        this.editor.value(control)
                    },
                )
            })
            .collect();
        pane.sync(cx);
        pane
    }

    /// Bring every control in line with the editor: choices, numbers, color sliders and meter.
    fn sync(&mut self, cx: &mut Context<Self>) {
        self.grid.sync(labels(&GRIDS), self.editor.side as usize - 2, cx);
        self.preset.sync(labels(&PRESETS), self.editor.preset as usize, cx);
        for ((control, slider), number) in self.sliders.iter().zip(&self.numbers) {
            let value = self.editor.value(*control);
            slider.update(cx, |slider, cx| slider.set_value(value, cx));
            number.sync(value, cx);
        }
        self.sync_channels(cx);
    }

    /// Rebuild each channel slider's track for the selected point's color and set its value.
    fn sync_channels(&self, cx: &mut Context<Self>) {
        let color = self.editor.points()[self.editor.selected].color;
        for channel in &self.channels {
            let delegate = ChannelDelegate::new(rgba(color), channel.channel.into()).expect("RGBA channel delegate");
            update_domain_delegate(&channel.domain, Arc::new(delegate), channel.domain.context());
            let value = self.editor.value(channel.control) * 255.;
            channel.slider.update(cx, |slider, cx| slider.set_value(value, cx));
            refresh_color_slider(&channel.slider, cx);
        }
    }

    /// The brush with its points, the selected point's handles and the curved edges drawn on top.
    /// Press a handle, point or edge and drag it.
    fn surface(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use xgpui_shader::painted;
        let chrome = self.look.chrome();
        let wires = self.editor.wireframe();
        let points: Vec<_> = self.editor.points().iter().map(|p| p.position).collect();
        let selected = self.editor.selected;
        let handles = self.editor.handles();
        let (down, drag, record) = (self.area.clone(), self.area.clone(), self.area.clone());
        let brush = match &self.editor.brush {
            Ok(brush) => painted().size_full().bg_brush(brush.clone()).into_any_element(),
            Err(error) => text(&self.look, TextRole::Caption, format!("Brush unavailable: {error}")).into_any_element(),
        };
        div()
            .id("hermite-surface")
            .debug_selector(|| "hermite-surface".into())
            .relative()
            .w_full()
            .h(px(SURFACE_HEIGHT))
            .rounded_md()
            .border_1()
            .border_color(chrome.border)
            .bg(chrome.panel_background)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let area = down.get();
                    let size = (f64::from(f32::from(area.size.width)), f64::from(f32::from(area.size.height)));
                    if this.editor.press(to_mesh(area, event.position), size, REACH) {
                        this.sync(cx);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if this.editor.grab.is_none() {
                    return;
                }
                if event.pressed_button == Some(MouseButton::Left) {
                    this.editor.drag(to_mesh(drag.get(), event.position));
                    this.sync(cx);
                    cx.notify();
                } else {
                    this.editor.release();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.editor.release()))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.editor.release()))
            .child(div().absolute().inset(px(INSET)).child(brush))
            .child(
                canvas(
                    move |bounds, _, _| record.set(bounds),
                    move |area, _, window, _| {
                        use xgpui_curve::gpui_paint::{bounds_transform, paint_contrasting_path};
                        let transform = bounds_transform(area);
                        let halo = (3.5, hsla(0., 0., 0., 0.55));
                        let line = (1.5, hsla(0., 0., 1., 0.85));
                        paint_contrasting_path(window, &wires, transform, halo, line);
                        let at = |p: [f32; 2]| {
                            point(area.origin.x + area.size.width * p[0], area.origin.y + area.size.height * p[1])
                        };
                        let knob = |window: &mut Window, center: Point<Pixels>, radius: f32, fill: Hsla| {
                            let r = px(radius);
                            window.paint_quad(
                                gpui::fill(Bounds::new(center - point(r, r), size(r * 2., r * 2.)), fill)
                                    .corner_radii(r)
                                    .border_widths(px(1.5))
                                    .border_color(hsla(0., 0., 0., 0.7)),
                            );
                        };
                        // The selected point's tangent handles: a line to each Bézier control.
                        let mut arms = xgpui_curve::geom::BezPath::new();
                        let origin = points[selected];
                        for (_, _, end) in &handles {
                            arms.move_to((f64::from(origin[0]), f64::from(origin[1])));
                            arms.line_to(*end);
                        }
                        paint_contrasting_path(window, &arms, transform, halo, (1.5, hsla(0.14, 0.95, 0.6, 1.)));
                        for (_, _, end) in &handles {
                            knob(window, at([end.x as f32, end.y as f32]), HANDLE_RADIUS, hsla(0.14, 0.95, 0.6, 1.));
                        }
                        for (i, p) in points.iter().enumerate() {
                            let (radius, fill) = if i == selected {
                                (POINT_RADIUS + 1.5, hsla(0.14, 0.95, 0.6, 1.))
                            } else {
                                (POINT_RADIUS, hsla(0., 0., 1., 0.95))
                            };
                            knob(window, at(*p), radius, fill);
                        }
                    },
                )
                .absolute()
                .inset(px(INSET)),
            )
    }
}

impl crate::mini_app::MiniApp for MeshPane {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        self.editor.release();
    }
}

impl Render for MeshPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use xgpui_shader::painted;
        self.editor.refresh();
        for (number, (control, _)) in self.numbers.iter().zip(&self.sliders) {
            number.observe(self.editor.value(*control), cx);
        }
        let distortion = self.editor.distortion();
        self.meter
            .update(cx, |meter, cx| meter.set_value((distortion / DISTORTION_LIMIT * 100.).min(100.), cx));
        let side = self.editor.side as usize;
        let (row, column) = (self.editor.selected / side + 1, self.editor.selected % side + 1);
        let meter = div()
            .flex()
            .items_center()
            .gap_3()
            .child(text(&self.look, TextRole::Label, "Distortion"))
            .child(div().flex_1().min_w(px(120.)).child(self.meter.clone()))
            .child(text(
                &self.look,
                TextRole::Caption,
                format!(
                    "{distortion:.2} of {DISTORTION_LIMIT:.1}{}",
                    if self.editor.at_limit { " · at the limit" } else { "" }
                ),
            ));
        let hero = div().flex().flex_col().gap_3().w_full().child(self.surface(cx)).child(meter);
        let colors = self.channels.iter().fold(PanelShell::new("Color"), |panel, channel| {
            panel.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().w(px(48.)).child(text(&self.look, TextRole::Label, channel.control.label())))
                    .child(div().flex_1().child(channel.slider.clone())),
            )
        });
        let mut screen = LabScreen::new("shader-mesh", self.look.clone())
            .crumb("xgpui-shader", "Mesh Brush Editor")
            .title("Mesh Brush Editor")
            .lede("A Hermite mesh brush, edited on the brush itself: drag a point, the selected point's tangent handles, or a curved edge.")
            .control(labeled_control(&self.look, self.grid.clone().into_element()))
            .control(labeled_control(&self.look, self.preset.clone().into_element()))
            .action(self.reset.clone())
            .hero(Hero::full(hero))
            .caption(format!(
                "{side}×{side} · {} · point row {row}, column {column}{}",
                PRESETS[self.editor.preset as usize],
                if self.editor.edited { " · edited" } else { "" }
            ))
            .panels(
                ParametersPanel::new(format!("Point · row {row}, column {column}"))
                    .params(self.numbers.iter().map(Number::param)),
                colors,
            );
        if let Ok(brush) = &self.editor.brush {
            screen = screen.section_panel(
                PanelShell::new("The same brush on text, a border and a panel")
                    .child(
                        TextRole::Title
                            .apply(&self.look, painted().w_full().text_brush(brush.clone()))
                            .text_size(px(48.))
                            .child("Hermite mesh brush"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .child(
                                painted().flex_1().h(px(96.)).rounded(px(12.)).border_8().border_brush(brush.clone()),
                            )
                            .child(painted().flex_1().h(px(96.)).rounded(px(24.)).bg_brush(brush.clone())),
                    ),
            );
        }
        screen
            .note("Handles sit at the Bézier control points, a third of each tangent from its point. The brush draws a patch only while its distortion stays within 0.5, the bound it certifies; edits stop there. xgpui-shader's MeshGradient paint takes stronger distortion and folds, but can't fill text.")
            .credits("Adapted from xgpui paint-lab/hermite_editor.rs, including its curved edges and wire dragging (xgpui-curve). The distortion measure follows xgpui-shader's brush/hermite.rs.")
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{Control, MeshPane};
    use gpui::{Modifiers, MouseButton, point};

    fn page(app: &mut gpui::TestAppContext) -> (gpui::Entity<MeshPane>, &mut gpui::VisualTestContext) {
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| MeshPane::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        (page, cx)
    }

    /// The window position of a normalized mesh point.
    fn at(
        page: &gpui::Entity<MeshPane>,
        cx: &mut gpui::VisualTestContext,
        p: xgpui_curve::geom::Point,
    ) -> gpui::Point<gpui::Pixels> {
        let area = cx.update(|_, cx| page.read(cx).area.get());
        point(area.origin.x + area.size.width * p.x as f32, area.origin.y + area.size.height * p.y as f32)
    }

    #[test]
    fn dragging_an_edge_bends_the_brush_and_the_point_controls_and_meter_follow() {
        let mut app = gpui::TestAppContext::single();
        let (page, cx) = page(&mut app);
        assert!(cx.debug_bounds("hermite-surface").is_some());
        let (grab, length, meter) = cx.update(|_, cx| {
            let page = page.read(cx);
            (
                super::super::hermite::tests::on_first_wire(&page.editor),
                page.editor.value(Control::HermiteULength),
                page.meter.read(cx).value(),
            )
        });
        let from = at(&page, cx, grab);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        let to = at(&page, cx, grab + xgpui_curve::geom::Vec2::new(0., 0.02));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert!(page.editor.edited && page.editor.grab.is_none() && page.editor.brush.is_ok());
            // The first edge starts at the selected corner, so its U length changed.
            let value = page.editor.value(Control::HermiteULength);
            assert_ne!(value, length);
            let (_, slider) = page.sliders.iter().find(|(c, _)| *c == Control::HermiteULength).unwrap();
            assert!((slider.read(cx).value() - value).abs() <= 0.005, "the slider follows (0.01 steps)");
            assert_ne!(page.meter.read(cx).value(), meter, "the meter follows");
        });
    }

    #[test]
    fn clicking_a_point_selects_it_and_its_color_sliders_edit_it() {
        let mut app = gpui::TestAppContext::single();
        let (page, cx) = page(&mut app);
        let corner = cx.update(|_, cx| page.read(cx).editor.points()[3].position);
        let p = at(&page, cx, xgpui_curve::geom::Point::new(f64::from(corner[0]), f64::from(corner[1])));
        cx.simulate_click(p, Modifiers::default());
        cx.run_until_parked();
        let green = cx.update(|_, cx| {
            let page = page.read(cx);
            assert_eq!(page.editor.selected, 3, "the clicked corner is selected");
            let x = page.numbers[0].field.read(cx).value();
            assert_eq!(x, format!("{:.3}", page.editor.value(Control::HermiteX)), "the numbers show it");
            page.channels[1].slider.clone()
        });
        green.update(cx, |slider, cx| slider.set_thumb_position(slider.primary_thumb_id(), 0.5, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let editor = &page.read(cx).editor;
            assert!((editor.points()[3].color[1] - 0.5).abs() < 0.01, "{:?}", editor.points()[3].color);
            assert!(editor.brush.is_ok());
        });
    }

    #[test]
    fn grid_preset_and_reset_reshape_the_mesh() {
        let mut app = gpui::TestAppContext::single();
        let (page, cx) = page(&mut app);
        let (grid, preset) = cx.update(|_, cx| (page.read(cx).grid.clone(), page.read(cx).preset.clone()));
        cx.update(|_, cx| grid.select(1, cx));
        cx.update(|_, cx| preset.select(2, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let editor = &page.read(cx).editor;
            assert_eq!((editor.side, editor.preset, editor.points().len()), (3, 2, 9));
            assert!(editor.brush.is_ok());
        });
    }
}

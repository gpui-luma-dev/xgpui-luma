//! XGPUI Lab white-point editor, adapted from xgpui color-lab.
mod diagram;
mod icc_export;

use crate::{
    lab_controls::Choice,
    language::LabLabel as _,
    mini_app::MiniApp,
    screen::{
        ComparePane, Hero, LabScreen, PanelShell, Param, ParametersPanel, TextRole, readout, text,
        value_field_overrides,
    },
};
use gpui::{prelude::*, *};
use icc_export::{ExportSpace, Exported};
use std::sync::Arc;
use xgpui_color::{
    BradfordAdaptation, RgbSpace, WhitePoint,
    cct::{Cct, daylight_xy},
};
use xgpui_luma::{
    color::ColorValue,
    controls::{button::Button, slider::Slider, switch::Switch, textfield::TextField},
};
use xgpui_luma_color::color_slider::{ColorSliderBuilder, GradientDelegate, primary_slider_value};
use xgpui_luma_look_radix::{self as radix, Look};

/// The light's own color on an sRGB display: its xy at the brightest
/// in-gamut luminance, not adapted.
fn light_color(xy: [f64; 2]) -> Option<Rgba> {
    let [x, y] = xy;
    let xyz = [x / y, 1., (1. - x - y) / y];
    let linear = xgpui_color::XyzD65::new(xyz).ok()?.to_linear(RgbSpace::Srgb).ok()?.components().map(|v| v.max(0.));
    let peak = linear.into_iter().fold(0., f64::max);
    if peak <= 0. {
        return None;
    }
    let encoded = xgpui_color::LinearRgb::new(RgbSpace::Srgb, linear.map(|v| v / peak))
        .ok()?
        .encode()
        .ok()?
        .components();
    let [r, g, b] = encoded.map(|v| v as f32);
    Some(Rgba { r, g, b, a: 1. })
}

/// Keep the exact pick. Converting through either CCT or display RGB loses information.
#[derive(Clone, Copy, Debug)]
struct Selection {
    xy: [f64; 2],
    cct: Cct,
    daylight: bool,
}

impl Selection {
    fn temperature(k: f64, duv: f64, daylight: bool) -> Self {
        let base = Cct::new(k, if daylight { 0. } else { duv }).expect("validated controls");
        if daylight && let Ok(xy) = daylight_xy(k) {
            // Daylight's nominal temperature can differ slightly from the measured CCT.
            let offset = Cct::from_xy(xy[0], xy[1]).map_or(0., |v| v.duv());
            return Self { xy, cct: Cct::new(k, offset).expect("valid daylight offset"), daylight };
        }
        Self { xy: base.to_xy(), cct: base, daylight }
    }

    fn pick(xy: [f64; 2]) -> Option<Self> {
        WhitePoint::from_xy(xy[0], xy[1]).ok()?;
        let cct = Cct::from_xy(xy[0], xy[1]).ok()?;
        Some(Self { xy, cct, daylight: false })
    }

    fn white(self) -> Option<WhitePoint> {
        WhitePoint::from_xy(self.xy[0], self.xy[1]).ok()
    }

    fn profile(self, space: ExportSpace, selected: bool) -> Result<Exported, String> {
        let white = if selected {
            Some((self.white().ok_or("Invalid white point")?, self.cct.kelvin(), self.cct.duv()))
        } else {
            None
        };
        icc_export::export(space, white, icc_export::utc_now())
    }
}

#[derive(Clone, Copy)]
enum Axis {
    Temperature,
    Duv,
}

impl Axis {
    const ALL: [Self; 2] = [Self::Temperature, Self::Duv];

    fn parse(self, s: &str) -> Option<f64> {
        let v = s.trim().parse().ok()?;
        match self {
            Self::Temperature => Cct::new(v, 0.),
            Self::Duv => Cct::new(5500., v),
        }
        .ok()
        .map(|_| v)
    }

    fn format(self, cct: Cct) -> String {
        match self {
            Self::Temperature => format!("{:.0}", cct.kelvin()),
            Self::Duv => format!("{:+.5}", cct.duv()),
        }
    }

    fn position(self, cct: Cct) -> f32 {
        match self {
            Self::Temperature => ((1000. - 1e6 / cct.kelvin()) / 960.) as f32,
            Self::Duv => (cct.duv() * 10. + 0.5) as f32,
        }
    }

    fn value(self, t: f32) -> f64 {
        let t = f64::from(t.clamp(0., 1.));
        match self {
            Self::Temperature => diagram::temperature(t).round(),
            Self::Duv => ((t - 0.5) * 1000.).round() / 10000.,
        }
    }

    fn change(self, current: Selection, v: f64) -> Selection {
        match self {
            Self::Temperature => Selection::temperature(v, current.cct.duv(), current.daylight),
            Self::Duv => Selection::temperature(current.cct.kelvin(), v, false),
        }
    }

    fn gradient(self) -> Arc<GradientDelegate> {
        let colors = (0..=32)
            .map(|i| {
                let v = self.value(i as f32 / 32.);
                let sample = self.change(Selection::temperature(5500., 0., false), v);
                let color = light_color(sample.xy).expect("valid slider sample");
                ColorValue::srgb(color.r, color.g, color.b, 1.)
            })
            .collect();
        Arc::new(GradientDelegate::from_colors(colors).expect("bounded gradient"))
    }
}

pub(crate) struct WhiteBalance {
    look: Arc<Look>,
    value: Selection,
    rejected: bool,
    bounds: [Bounds<Pixels>; 2],
    drag: Option<usize>,
    presets: Vec<Entity<Button>>,
    daylight: Switch,
    fields: [TextField; 2],
    sliders: [Slider; 2],
    _subscriptions: Vec<Subscription>,
    space: ExportSpace,
    choice: Choice,
    use_selected: Switch,
    selected: bool,
    preview: Result<Exported, String>,
    save: Entity<Button>,
    saving: bool,
    status: Option<String>,
}

impl WhiteBalance {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let value = Selection::temperature(5500., 0., false);
        let presets = [
            ("2856 K", Selection::temperature(2856., 0., false)),
            ("3200 K", Selection::temperature(3200., 0., false)),
            ("5600 K", Selection::temperature(5600., 0., false)),
            ("D50", Selection::pick(WhitePoint::D50.xy()).unwrap()),
            ("D65", Selection::pick(WhitePoint::D65.xy()).unwrap()),
            ("ACES white", Selection::pick(WhitePoint::ACES.xy()).unwrap()),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, pick))| {
            radix::Button::new(format!("wb-preset-{i}"))
                .look(&look)
                .outline()
                .size(radix::ButtonSize::One)
                .lab_label(name)
                .on_activate(cx, move |this: &mut Self, cx| this.apply(pick, None, cx))
                .spawn(cx)
        })
        .collect();
        let daylight = radix::Switch::new("wb-daylight")
            .look(&look)
            .lab_label("Daylight locus")
            .checked(false)
            .on_value_changed(cx, |this: &mut Self, on, cx| {
                this.apply(Selection::temperature(this.value.cct.kelvin(), 0., on), None, cx);
            })
            .spawn(cx);
        let fields = Axis::ALL.map(|axis| {
            radix::TextField::new(format!("wb-field-{}", axis as usize))
                .look(&look)
                .surface()
                .overrides(value_field_overrides(&look))
                .full_width(true)
                .value(axis.format(value.cct))
                .select_all_on_tab_focus(true)
                .validator(Arc::new(move |s| axis.parse(s).is_some()))
                .on_value_changed(cx, move |this: &mut Self, s, cx| {
                    if let Some(v) = axis.parse(s) {
                        this.apply(axis.change(this.value, v), Some(axis as usize), cx);
                    }
                })
                .on_focus_changed(cx, move |this: &mut Self, focused, cx| {
                    if !focused {
                        this.sync_field(axis, cx);
                    }
                })
                .on_submit(cx, move |this: &mut Self, _, cx| this.sync_field(axis, cx))
                .spawn(cx)
        });
        let mut subscriptions = Vec::new();
        let sliders = Axis::ALL.map(|axis| {
            let slider = ColorSliderBuilder::new(
                format!("wb-slider-{}", axis as usize),
                axis.position(value.cct),
                axis.gradient(),
            )
            .horizontal()
            .range(0. ..1.)
            .step(0.001)
            .track_thickness(14.)
            .thumb_small()
            .spawn(cx);
            subscriptions.push(cx.subscribe(&slider, move |this: &mut Self, _, event, cx| {
                if let Some(t) = primary_slider_value(event) {
                    this.apply(axis.change(this.value, axis.value(t)), None, cx);
                }
            }));
            slider
        });
        let space = ExportSpace::Srgb;
        let choice = Choice::new(
            "wb-space",
            "Color space",
            &look,
            ExportSpace::ALL.map(|s| s.label().to_owned()).to_vec(),
            0,
            cx,
            |this: &mut Self, i, cx| {
                this.space = ExportSpace::ALL[i];
                this.refresh(cx);
            },
        );
        let use_selected = radix::Switch::new("wb-selected")
            .look(&look)
            .lab_label("Use selected white")
            .checked(false)
            .on_value_changed(cx, |this: &mut Self, on, cx| {
                this.selected = on;
                this.refresh(cx);
            })
            .spawn(cx);
        let save = radix::Button::new("wb-save")
            .look(&look)
            .lab_label("Save ICC…")
            .on_activate(cx, |this: &mut Self, cx| this.save(cx))
            .spawn(cx);
        Self {
            look,
            value,
            rejected: false,
            bounds: Default::default(),
            drag: None,
            presets,
            daylight,
            fields,
            sliders,
            _subscriptions: subscriptions,
            space,
            choice,
            use_selected,
            selected: false,
            preview: value.profile(space, false),
            save,
            saving: false,
            status: None,
        }
    }

    fn sync_field(&self, axis: Axis, cx: &mut Context<Self>) {
        self.fields[axis as usize].update(cx, |field, cx| field.set_value(axis.format(self.value.cct), cx));
    }

    fn apply(&mut self, value: Selection, editing: Option<usize>, cx: &mut Context<Self>) {
        self.rejected = false;
        self.value = value;
        for axis in Axis::ALL {
            let i = axis as usize;
            if Some(i) != editing {
                self.sync_field(axis, cx);
            }
            self.sliders[i].update(cx, |slider, cx| slider.set_value(axis.position(value.cct), cx));
        }
        self.daylight.update(cx, |switch, cx| switch.set_data(value.daylight, cx));
        if self.selected {
            self.refresh(cx);
        } else {
            cx.notify();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.status = None;
        self.preview = self.value.profile(self.space, self.selected);
        self.sync_save(cx);
    }

    fn sync_save(&self, cx: &mut Context<Self>) {
        self.save.update(cx, |button, cx| button.set_enabled(!self.saving && self.preview.is_ok(), cx));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Ok(profile) = &self.preview else { return };
        if self.saving {
            return;
        }
        // Freeze the parsed bytes while the user chooses a destination.
        let bytes = profile.bytes.clone();
        let directory = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
        let picker = cx.prompt_for_new_path(&directory, Some(&profile.file_name));
        self.saving = true;
        self.status = None;
        self.sync_save(cx);
        cx.spawn(async move |this, cx| {
            let status = match picker.await {
                Ok(Ok(Some(path))) => {
                    cx.background_spawn(async move {
                        match std::fs::write(&path, bytes) {
                            Ok(()) => format!("Saved {}", path.display()),
                            Err(error) => format!("Export failed: {error}"),
                        }
                    })
                    .await
                }
                Ok(Ok(None)) => "Export canceled".to_owned(),
                Ok(Err(error)) => format!("Export failed: {error}"),
                Err(error) => format!("Export failed: {error}"),
            };
            let _ = this.update(cx, |this, cx| {
                this.status = Some(status);
                this.saving = false;
                this.sync_save(cx);
            });
        })
        .detach();
    }

    fn pick(&mut self, i: usize, view: diagram::View, p: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(value) = Selection::pick(view.unmap(self.bounds[i], p)) {
            self.apply(value, None, cx);
        } else {
            self.rejected = true;
            cx.notify();
        }
    }

    fn chart(&self, close: bool, cx: &mut Context<Self>) -> ComparePane {
        let i = usize::from(close);
        let view = if close { diagram::CLOSE_UP } else { diagram::OVERVIEW };
        let id = if close { "wb-close" } else { "wb-overview" };
        let weak = cx.entity().downgrade();
        let value = self.value;
        let active = value.daylight && value.cct.kelvin() >= 4000.;
        let plot = canvas(
            move |bounds, _, cx| {
                let _ = weak.update(cx, |this, _| this.bounds[i] = bounds);
            },
            move |bounds, _, window, cx| diagram::paint(view, close, value.xy, active, bounds, window, cx),
        )
        .size_full()
        .flex_shrink_0();
        let chart = div()
            .id(id)
            .debug_selector(move || id.into())
            .size_full()
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.drag = Some(i);
                    this.pick(i, view, event.position, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.drag = None;
                }
                if this.drag == Some(i) {
                    this.pick(i, view, event.position, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .child(plot);
        let keys: &[(&str, u32)] = if close {
            &[("Planckian", diagram::PLANCK), ("Daylight", diagram::DAYLIGHT)]
        } else {
            &[("sRGB", diagram::SRGB), ("AP0", diagram::AP0), ("AP1", diagram::AP1)]
        };
        let legend = div().flex().items_center().gap_3().children(keys.iter().map(|&(name, color)| {
            div().flex().items_center().gap_1().child(div().w(px(14.)).h(px(3.)).bg(rgb(color))).child(text(
                &self.look,
                TextRole::Detail,
                name,
            ))
        }));
        ComparePane::new(if close { "Locus close-up" } else { "CIE 1931 xy" }, chart).badge(legend)
    }

    fn adaptation(&self) -> PanelShell {
        let panel = PanelShell::new("Bradford adaptation to D65");
        let Some(white) = self.value.white() else {
            return panel.footer("Invalid white point");
        };
        let matrix = BradfordAdaptation::new(white, WhitePoint::D65).matrix();
        panel.child(div().flex().flex_col().gap_1().children(matrix.map(|[a, b, c]| {
            text(&self.look, TextRole::Value, format!("{a:+.6}   {b:+.6}   {c:+.6}")).whitespace_nowrap()
        })))
    }

    fn export_panel(&self) -> PanelShell {
        let white = if self.selected {
            "Selected white"
        } else if self.space == ExportSpace::AcesCg {
            "ACES white"
        } else {
            "D65"
        };
        let mut panel = PanelShell::new("ICC v4 export").action(self.save.clone()).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(self.choice.clone())
                .child(self.use_selected.clone())
                .child(text(&self.look, TextRole::Caption, white)),
        );
        panel = match &self.preview {
            Ok(profile) => {
                let [x, y, z] = profile.pcs_white;
                panel.child(readout(
                    &self.look,
                    [
                        ("Matrix/TRC", profile.description.clone()),
                        ("Bytes", profile.bytes.len().to_string()),
                        ("PCS XYZ", format!("{x:.5}, {y:.5}, {z:.5}")),
                        ("Max matrix error", format!("{:.2e}", profile.matrix_error)),
                    ],
                ))
            }
            Err(message) => panel.child(text(&self.look, TextRole::Caption, message.clone())),
        };
        if let Some(status) = &self.status {
            panel = panel.footer(status.clone());
        }
        panel
    }

    fn notice(&self) -> Option<&'static str> {
        if self.rejected {
            Some("Outside the CCT and Duv range. The last valid white is still selected.")
        } else if self.value.white().is_none() {
            Some("Invalid white point")
        } else if self.value.cct.kelvin() < 4000. {
            Some("Daylight starts at 4000 K. The diagram shows the Planckian locus and Duv offset.")
        } else {
            None
        }
    }
}

impl MiniApp for WhiteBalance {
    fn enter(&mut self, _: &'static str, _: &mut Context<Self>) {}
    fn leave(&mut self, _: &mut Context<Self>) {
        self.drag = None;
    }
}

impl Render for WhiteBalance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let [x, y] = self.value.xy;
        let swatch = div()
            .flex()
            .items_center()
            .gap_3()
            .children(light_color(self.value.xy).map(|color| div().w(px(62.)).h(px(26.)).rounded_md().bg(color)))
            .child(readout(&self.look, [("x", format!("{x:.6}")), ("y", format!("{y:.6}"))]));
        let params = ParametersPanel::new("White point")
            .params([
                Param::new("Temperature (K)", self.fields[0].clone(), self.sliders[0].clone()).range("1000–25000"),
                Param::new("Duv", self.fields[1].clone(), self.sliders[1].clone()).range("−0.05–+0.05"),
            ])
            .footer(swatch);
        let screen=LabScreen::new("white-balance",self.look.clone())
            .crumb("xgpui-color","White Balance").title("White Balance")
            .lede("Drag either diagram or adjust temperature and Duv to choose a white point. The swatch approximates the light in sRGB.")
            .hero(Hero::viewport_pair(self.chart(false,cx),self.chart(true,cx)))
            .action(self.daylight.clone());
        self.presets.iter().cloned().fold(screen,LabScreen::control)
            .notice(self.notice())
            .panels(params,self.adaptation())
            .section_panel(self.export_panel())
            .note("Changing Duv leaves the daylight locus. ICC export uses the original white of the color space unless you select the current white.")
            .credits("CIE 1931 2° spectral locus: CIE 2019, DOI 10.25039/CIE.DS.mifmy4x4, CC BY-SA 4.0. The plotted locus retains that license.")
    }
}

#[cfg(test)]
mod tests {
    use super::{Axis, ExportSpace, Selection, WhitePoint, daylight_xy};

    #[test]
    fn controls_and_picks_preserve_the_white_point() {
        for (k, d) in [(1000., 0.), (3200., -0.004), (5500., 0.05), (6500., -0.05), (25000., 0.)] {
            let value = Selection::temperature(k, d, false);
            let pick = Selection::pick(value.xy).unwrap();
            assert_eq!(pick.xy, value.xy);
            assert!((pick.cct.kelvin() - k).abs() < 0.001);
            assert!((pick.cct.duv() - d).abs() < 1e-8);
            for axis in Axis::ALL {
                let v = axis.value(axis.position(value.cct));
                assert_eq!(axis.parse(&axis.format(value.cct)), Some(v));
            }
        }
        for white in [WhitePoint::D65, WhitePoint::D50, WhitePoint::ACES] {
            assert_eq!(Selection::pick(white.xy()).unwrap().xy, white.xy());
        }
        for xy in [[0., 0.], [0.1, 0.8], [-0.1, 0.3], [f64::NAN, 0.3]] {
            assert!(Selection::pick(xy).is_none());
        }
        for (axis, values) in [(Axis::Temperature, ["999", "25001", "NaN"]), (Axis::Duv, ["-0.051", "0.051", "inf"])] {
            for s in values {
                assert!(axis.parse(s).is_none());
            }
        }
        let invalid = Selection::temperature(1000., 0.05, false);
        assert!(invalid.white().is_none());
        assert!(invalid.profile(ExportSpace::Srgb, true).is_err());
        assert!(invalid.profile(ExportSpace::Srgb, false).is_ok());
    }

    #[test]
    fn daylight_tracks_the_nominal_temperature_until_duv_is_edited() {
        let low = Selection::temperature(3999., 0., true);
        assert_eq!(low.xy, Selection::temperature(3999., 0., false).xy);
        for k in [4000., 6500., 25000.] {
            let daylight = Axis::Temperature.change(low, k);
            assert_eq!(daylight.xy, daylight_xy(k).unwrap());
            assert!(daylight.daylight);
            let tint = Axis::Duv.change(daylight, 0.003);
            assert!(!tint.daylight);
            assert_eq!(tint.xy, Selection::temperature(k, 0.003, false).xy);
        }
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn diagrams_sliders_and_save_dialog_share_one_preview() {
        use super::{WhiteBalance, diagram};
        use gpui::{MouseButton, TestAppContext, px, size};
        use xgpui_luma::controls::{button::ButtonEvent, switch::SwitchEvent};
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| WhiteBalance::new(crate::theme::default_look(), cx));
        for (width, height) in [(1400., 800.), (1400., 2000.), (640., 3200.), (1400., 1500.)] {
            cx.simulate_resize(size(px(width), px(height)));
            cx.run_until_parked();
            // Render the next frame with the newly measured column width.
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let [a, b] = ["wb-overview", "wb-close"].map(|id| cx.debug_bounds(id).unwrap());
            assert_eq!(a.size, b.size);
            assert_eq!(b.top() > a.bottom(), width < 800.);
            assert!(a.size.height >= px(400.) && a.size.height <= a.size.width);
            if height == 800. {
                assert_eq!(a.size.height, px(400.));
            }
            if height >= 2000. {
                assert!(a.size.height > px(500.), "{width} {height} {a:?} {b:?}");
            }
        }
        cx.run_until_parked();
        for (i, view) in [diagram::OVERVIEW, diagram::CLOSE_UP].into_iter().enumerate() {
            let bounds = cx.update(|_, cx| page.read(cx).bounds[i]);
            let pos = view.map(bounds);
            let target = WhitePoint::D50.xy();
            cx.simulate_mouse_down(pos(WhitePoint::D65.xy()), MouseButton::Left, Default::default());
            cx.simulate_mouse_move(pos(target), MouseButton::Left, Default::default());
            cx.simulate_mouse_up(pos(target), MouseButton::Left, Default::default());
            cx.run_until_parked();
            let xy = cx.update(|_, cx| page.read(cx).value.xy);
            for (a, b) in xy.into_iter().zip(target) {
                assert!((a - b).abs() < 1e-6);
            }
            cx.simulate_click(pos([0.25, 0.48]), Default::default());
            cx.update(|_, cx| {
                assert!(page.read(cx).rejected);
                assert_eq!(page.read(cx).value.xy, xy);
            });
        }
        let (slider, choice, switch, save) = cx.update(|_, cx| {
            let page = page.read(cx);
            (page.sliders[1].clone(), page.choice.clone(), page.use_selected.clone(), page.save.clone())
        });
        slider.update(cx, |slider, cx| crate::lab_controls::move_thumb(slider, 0.55, cx));
        cx.update(|_, cx| choice.select(3, cx));
        switch.update(cx, |_, cx| cx.emit(SwitchEvent::ValueChanged { on: true }));
        cx.run_until_parked();
        let bytes = cx.update(|_, cx| {
            let page = page.read(cx);
            assert!(!page.rejected);
            assert_eq!(page.value.cct.duv(), 0.005);
            let profile = page.preview.as_ref().unwrap();
            assert!(profile.file_name.starts_with("acescg-"));
            profile.bytes.clone()
        });
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profile.icc");
        for cancel in [true, false] {
            save.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
            cx.run_until_parked();
            assert!(cx.did_prompt_for_new_path());
            cx.simulate_new_path_selection(|_| (!cancel).then(|| file.clone()));
            cx.run_until_parked();
            assert_eq!(file.exists(), !cancel);
            cx.update(|_, cx| assert!(!page.read(cx).saving));
        }
        assert_eq!(std::fs::read(file).unwrap(), bytes);
    }
}

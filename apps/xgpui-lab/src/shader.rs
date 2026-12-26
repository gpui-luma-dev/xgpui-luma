//! Embedded paint-lab and shader-examples models, with Luma-owned controls.
mod corners;
mod editor;
pub(crate) mod grid;
pub(crate) mod seascape;
mod views;
mod wgsl_player;
mod core_screens;
mod palette;
#[cfg(all(test, feature = "test-support"))]
mod screen_tests;
mod typography;
mod gallery;
mod mesh;
mod hermite;
mod mesh_tangent;
mod mesh_paint;
use mesh_paint::MeshPaint;
mod shadows;
pub(crate) mod benchmarks;
mod lab;

pub(crate) use lab::ShaderLab;

/// The paint workbench pages (gradients, WGSL, instancing, brushes, layers) share one page entity.
impl crate::mini_app::MiniApp for ShaderPage {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.activate(page.into(), cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.transport.leave(cx);
        self.suspend(cx);
    }

    /// Brushes and Layer Effects capture the frame, which requires SDR.
    fn presentation(&self, _cx: &App) -> crate::mini_app::Presentation {
        if self.requires_sdr() {
            crate::mini_app::Presentation::SDR
        } else {
            crate::mini_app::Presentation::default()
        }
    }
}

/// The workspace's pages as `(id, label)`, in navigation order.
pub(crate) const PAGES: &[(&str, &str)] = &[
    ("Gradients", "Gradients"),
    ("Mesh Brush Editor", "Mesh Brush Editor"),
    ("Gradient Paints", "Gradient Paints"),
    ("WGSL Paints", "WGSL Paints"),
    ("Shader Depot: Grid", "Shader Depot: Grid"),
    ("Shadertoy: Seascape", "Shadertoy: Seascape"),
    ("Pastel Waves", "Pastel Waves"),
    ("Instancing", "Instancing"),
    ("Typography", "Typography"),
    ("Brushes", "Brushes"),
    ("Layer Effects", "Layer Effects"),
    ("Shadows", "Shadows"),
    ("Borders", "Borders"),
    ("Continuous Corners", "Continuous Corners"),
];

use crate::language::LabLabel as _;
use std::{sync::Arc, time::Instant};
use gpui::{prelude::*, *};
use xgpui_luma::{
    controls::{button::Button, slider::Slider, switch::Switch, textfield::TextField},
};
use xgpui_luma_look_radix::{self as radix, Look};
use xgpui_shader::{Gradient, GradientStop};
use xgpui_shader::instanced::{ShaderProgram, presets::*};
use crate::theme::ColorVizLookExt;
use editor::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    Mesh,
    Linear,
    Radial,
    Conic,
    Diamond,
}
impl Effect {
    fn label(self) -> &'static str {
        match self {
            Self::Mesh => "Hermite mesh",
            Self::Linear => "Linear",
            Self::Radial => "Radial",
            Self::Conic => "Conic",
            Self::Diamond => "Diamond",
        }
    }
}

fn gradient_stops() -> Vec<GradientStop> {
    palette::GRADIENT_STOPS
        .into_iter()
        .map(|(offset, color)| GradientStop::new(offset, color))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Effect,
    Stop,
    Add,
    Duplicate,
    Remove,
    Point,
    ResetTangents,
    Reset,
    Animate,
    Opacity,
    Clip,
    Native,
    Mode,
    Count,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parameter {
    Angle,
    CenterX,
    CenterY,
    RadiusX,
    RadiusY,
    Offset,
    Red,
    Green,
    Blue,
    Alpha,
    X,
    Y,
    MeshRed,
    MeshGreen,
    MeshBlue,
    UAngle,
    ULength,
    VAngle,
    VLength,
    Progress,
    ShaderAlpha,
}
impl Parameter {
    fn config(self) -> (&'static str, f32, f32) {
        match self {
            Self::Angle => ("Angle", 0., 360.),
            Self::CenterX => ("Center X", 0., 1.),
            Self::CenterY => ("Center Y", 0., 1.),
            Self::RadiusX => ("Radius X", 0.01, 2.),
            Self::RadiusY => ("Radius Y", 0.01, 2.),
            Self::Offset => ("Stop position", 0., 1.),
            Self::Red | Self::MeshRed => ("Red", 0., 1.),
            Self::Green | Self::MeshGreen => ("Green", 0., 1.),
            Self::Blue | Self::MeshBlue => ("Blue", 0., 1.),
            Self::Alpha | Self::ShaderAlpha => ("Alpha", 0., 1.),
            Self::X => ("Point X", 0., 1.),
            Self::Y => ("Point Y", 0., 1.),
            Self::UAngle => ("U angle (°)", 0., 360.),
            Self::VAngle => ("V angle (°)", 0., 360.),
            Self::ULength => ("U length", 0., 2.),
            Self::VLength => ("V length", 0., 2.),
            Self::Progress => ("Progress", -1., 1.),
        }
    }
}

struct Programs {
    wash: xgpui_shader::shader_paint::ShaderProgram,
    minimal: ShaderProgram<EffectInstance>,
    glow: ShaderProgram<EffectInstance>,
    particles: ShaderProgram<EffectInstance>,
    rounded: ShaderProgram<EffectInstance>,
}
impl Programs {
    fn new() -> anyhow::Result<Self> {
        Ok(Self {
            wash: xgpui_shader::shader_paint::ShaderProgram::new(include_str!("shader/portable-wash.wgsl"))?,
            minimal: ShaderProgram::new(include_str!("shader/minimal.wgsl"))?,
            glow: ShaderProgram::new(PULSE_GLOW)?,
            particles: ShaderProgram::new(PARTICLE)?,
            rounded: ShaderProgram::new(ROUNDED_BOX)?,
        })
    }
}

pub struct ShaderPage {
    transport: crate::lab_controls::playback::Player,
    look: Arc<Look>,
    gallery_buttons: Vec<(&'static str, Entity<Button>)>,
    gallery_switches: Vec<(&'static str, Switch)>,
    gallery_choices: Vec<(&'static str, crate::lab_controls::Choice)>,
    gallery_labels: std::cell::RefCell<std::collections::HashMap<&'static str, String>>,
    freeform_step: u8,
    backdrop_changed: bool,
    backdrop_moved: bool,
    backdrop_disabled: bool,
    direct_paths: bool,
    layer_blend_step: usize,
    layer_blur_step: usize,
    layer_blur_full_resolution: bool,
    layer_filter_step: usize,
    active_tab: SharedString,
    effect_index: usize,
    settings: Vec<Settings>,
    mesh: MeshPaint,
    use_mesh: bool,
    selected_point: usize,
    programs: anyhow::Result<Programs>,
    buttons: Vec<(Action, Entity<Button>)>,
    choices: Vec<(Action, crate::lab_controls::Choice)>,
    sliders: Vec<(Parameter, Slider)>,
    fields: Vec<(Parameter, TextField)>,
    core_switches: Vec<(Action, Switch)>,
    animated: bool,
    time: f32,
    last_frame: Instant,
    half_opacity: bool,
    clipped: bool,
    native: bool,
    mode: usize,
    count_index: usize,
    player: wgsl_player::Playback,
    progress: f32,
    shader_alpha: f32,
}

impl ShaderPage {
    const INSTANCING_MODES: [&str; 3] = ["Glow", "Particles", "Composition"];
    const EFFECTS: [Effect; 4] = [Effect::Linear, Effect::Radial, Effect::Conic, Effect::Diamond];

    fn mesh_active(&self) -> bool {
        self.active_tab == "Gradient Paints" && self.use_mesh
    }

    fn init_choices(&mut self, cx: &mut Context<Self>) {
        self.choices = [Action::Effect, Action::Stop, Action::Point, Action::Mode, Action::Count]
            .into_iter()
            .map(|action| {
                let (label, options, selected) = self.choice_options(action);
                let choice = crate::lab_controls::Choice::new(
                    format!("shader-{action:?}"),
                    label,
                    &self.look,
                    options,
                    selected,
                    cx,
                    move |this: &mut Self, index, cx| this.select_choice(action, index, cx),
                );
                (action, choice)
            })
            .collect();
    }
    fn sync_choices(&self, cx: &mut gpui::App) {
        for (action, choice) in &self.choices {
            let (_, options, selected) = self.choice_options(*action);
            choice.sync(options, selected, cx);
        }
    }
    fn choice_options(&self, action: Action) -> (&'static str, Vec<String>, usize) {
        match action {
            Action::Effect => {
                let mut options: Vec<_> = Self::EFFECTS.iter().map(|e| e.label().to_owned()).collect();
                if self.active_tab == "Gradient Paints" {
                    options.push(Effect::Mesh.label().to_owned());
                }
                let selected = if self.mesh_active() {
                    Self::EFFECTS.len()
                } else {
                    self.effect_index
                };
                ("Gradient type", options, selected)
            }
            Action::Stop => (
                "Selected stop",
                (0..self.settings[self.effect_index].stops.len()).map(|i| format!("Stop {}", i + 1)).collect(),
                self.settings[self.effect_index].selected,
            ),
            Action::Point => ("Mesh point", (1..=9).map(|i| format!("Point {i}")).collect(), self.selected_point),
            Action::Mode => ("Example", crate::lab_controls::labels(&Self::INSTANCING_MODES), self.mode),
            Action::Count => {
                ("Workload", crate::lab_controls::labels(&["100", "1000", "5000", "10000"]), self.count_index)
            }
            _ => unreachable!("action has no selector"),
        }
    }
    fn select_choice(&mut self, action: Action, index: usize, cx: &mut Context<Self>) {
        match action {
            Action::Effect => {
                self.freeze();
                if self.active_tab == "Gradient Paints" {
                    self.use_mesh = index == Self::EFFECTS.len();
                }
                if !self.mesh_active() {
                    self.effect_index = index;
                }
            }
            Action::Stop => {
                self.freeze();
                self.settings[self.effect_index].selected = index;
            }
            Action::Point => {
                self.selected_point = index;
            }
            Action::Mode => {
                self.mode = index;
                if index == 2 {
                    self.animated = false;
                }
            }
            Action::Count => {
                self.count_index = index;
            }
            _ => unreachable!("action has no selector"),
        }
        self.sync_sliders(cx);
        self.sync_fields_except(None, cx);
        cx.notify();
    }

    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let buttons = [
            (Action::Add, "Add stop"),
            (Action::Duplicate, "Duplicate stop"),
            (Action::Remove, "Remove stop"),
            (Action::Reset, "Reset"),
            (Action::ResetTangents, "Reset tangents"),
            (Action::Opacity, "Toggle opacity"),
            (Action::Clip, "Toggle clipping"),
            (Action::Native, "Toggle native coverage"),
        ]
        .map(|(action, label)| {
            let button = radix::Button::new(format!("shader-{action:?}"))
                .look(look.as_ref())
                .outline()
                .lab_label(label)
                .on_activate(cx, move |this: &mut Self, cx| this.action(action, cx))
                .spawn(cx);
            (action, button)
        })
        .to_vec();
        let sliders = core_screens::parameters()
            .map(|parameter| {
                let (_, min, max) = parameter.config();
                let slider = radix::Slider::new(format!("shader-{parameter:?}"))
                    .look(look.as_ref())
                    .size(radix::SliderSize::One)
                    .range(min..max)
                    .step(if parameter.is_angle() { 1. } else { 0.01 })
                    .on_value_changed(cx, move |this: &mut Self, _, value, cx| {
                        this.edit(parameter, value, cx);
                        this.sync_field(parameter, cx);
                    })
                    .spawn(cx);
                (parameter, slider)
            })
            .collect();
        let gallery_buttons = [
            ("backdrop-source", "Swap stripe colors"),
            ("backdrop-foreground", "Move marker"),
            ("backdrop-toggle", "Toggle blur"),
            ("layer-blur-quality", "Toggle blur quality"),
            ("path-route", "Toggle direct / native"),
        ]
        .into_iter()
        .map(|(id, label)| {
            let button = radix::Button::new(format!("gallery-{id}"))
                .look(look.as_ref())
                .outline()
                .lab_label(label)
                .on_activate(cx, move |this: &mut Self, cx| {
                    match id {
                        "backdrop-source" => this.backdrop_changed = !this.backdrop_changed,
                        "backdrop-foreground" => this.backdrop_moved = !this.backdrop_moved,
                        "backdrop-toggle" => this.backdrop_disabled = !this.backdrop_disabled,

                        "layer-blur-quality" => this.layer_blur_full_resolution = !this.layer_blur_full_resolution,
                        _ => this.direct_paths = !this.direct_paths,
                    }
                    cx.notify();
                })
                .spawn(cx);
            (id, button)
        })
        .collect();
        let gallery_choices = vec![
            (
                "freeform-points",
                crate::lab_controls::Choice::new(
                    "gallery-freeform-points",
                    "Freeform points",
                    &look,
                    crate::lab_controls::labels(&["4", "8", "16"]),
                    0,
                    cx,
                    |this: &mut Self, index, cx| {
                        this.freeform_step = index as _;
                        cx.notify();
                    },
                ),
            ),
            (
                "layer-filter-cycle",
                crate::lab_controls::Choice::new(
                    "gallery-layer-filter-cycle",
                    "Filter",
                    &look,
                    crate::lab_controls::labels(&["Invert 100%", "Invert 50%", "Saturation 2"]),
                    0,
                    cx,
                    |this: &mut Self, index, cx| {
                        this.layer_filter_step = index as _;
                        cx.notify();
                    },
                ),
            ),
            (
                "layer-blend-cycle",
                crate::lab_controls::Choice::new(
                    "gallery-layer-blend-cycle",
                    "Blend",
                    &look,
                    crate::lab_controls::labels(&[
                        "Normal",
                        "Multiply",
                        "Screen",
                        "Overlay",
                        "Color dodge",
                        "Soft light",
                        "Linear burn",
                    ]),
                    0,
                    cx,
                    |this: &mut Self, index, cx| {
                        this.layer_blend_step = index as _;
                        cx.notify();
                    },
                ),
            ),
            (
                "layer-blur-cycle",
                crate::lab_controls::Choice::new(
                    "gallery-layer-blur-cycle",
                    "Subtree blur",
                    &look,
                    crate::lab_controls::labels(&["0 px", "4 px", "8 px", "16 px"]),
                    0,
                    cx,
                    |this: &mut Self, index, cx| {
                        this.layer_blur_step = index as _;
                        cx.notify();
                    },
                ),
            ),
        ];
        let gallery_switches = [
            ("path-route", "Direct paths", true),
            ("backdrop-toggle", "Backdrop blur", true),
            ("layer-blur-quality", "Full blur quality", false),
        ]
        .map(|(id, label, checked)| {
            let switch = radix::Switch::new(format!("gallery-switch-{id}"))
                .look(&look)
                .lab_label(label)
                .checked(checked)
                .on_value_changed(cx, move |this: &mut Self, on, cx| {
                    match id {
                        "path-route" => this.direct_paths = on,
                        "backdrop-toggle" => this.backdrop_disabled = !on,
                        _ => this.layer_blur_full_resolution = on,
                    }
                    cx.notify();
                })
                .spawn(cx);
            (id, switch)
        })
        .to_vec();
        let mut page = Self {
            gallery_buttons,
            gallery_switches,
            gallery_choices,
            gallery_labels: Default::default(),
            freeform_step: 0,
            backdrop_changed: false,
            backdrop_moved: false,
            backdrop_disabled: false,
            direct_paths: true,
            layer_blend_step: 0,
            layer_blur_step: 0,
            layer_blur_full_resolution: false,
            layer_filter_step: 0,
            player: wgsl_player::Playback::new(&look, cx),
            transport: crate::lab_controls::playback::Player::new(
                "shader-animate",
                &look,
                cx,
                |page: &mut Self, cx| {
                    page.action(Action::Animate, cx);
                },
            ),
            look,
            active_tab: "Gradients".into(),
            effect_index: 1,
            settings: Self::EFFECTS.map(Settings::new).to_vec(),
            mesh: MeshPaint::new(),
            use_mesh: true,
            selected_point: 4,
            programs: Programs::new(),
            buttons,
            choices: Vec::new(),
            sliders,
            fields: Vec::new(),
            core_switches: Vec::new(),
            animated: false,
            time: 0.,
            last_frame: Instant::now(),
            half_opacity: false,
            clipped: false,
            native: false,
            mode: 0,
            count_index: 0,
            progress: 0.,
            shader_alpha: 1.,
        };
        page.init_choices(cx);
        page.init_core_controls(cx);
        page.sync_sliders(cx);
        page.sync_fields_except(None, cx);
        page
    }

    pub fn activate(&mut self, tab: SharedString, cx: &mut Context<Self>) {
        self.suspend(cx);
        self.active_tab = tab;
        self.last_frame = Instant::now();
        self.sync_sliders(cx);
        self.sync_fields_except(None, cx);
        cx.notify();
    }

    fn requires_sdr(&self) -> bool {
        matches!(self.active_tab.as_ref(), "Brushes" | "Layer Effects")
    }

    fn suspend(&mut self, cx: &mut App) {
        self.animated = false;
        self.player.control.leave(cx);
    }

    fn gallery_button(&self, id: &'static str, label: impl Into<String>, cx: &mut Context<Self>) -> gpui::AnyElement {
        if let Some((_, switch)) = self.gallery_switches.iter().find(|(key, _)| *key == id) {
            let on = match id {
                "path-route" => self.direct_paths,
                "backdrop-toggle" => !self.backdrop_disabled,
                _ => self.layer_blur_full_resolution,
            };
            if *switch.read(cx).data() != on {
                switch.update(cx, |switch, cx| switch.set_data(on, cx));
            }
            return switch.clone().into_any_element();
        }
        if let Some((_, choice)) = self.gallery_choices.iter().find(|(key, _)| *key == id) {
            return crate::screen::labeled_control(&self.look, choice.clone().into_element()).into_any_element();
        }
        let button = self.gallery_buttons.iter().find(|(key, _)| *key == id).unwrap().1.clone();
        let label = label.into();
        let changed = self.gallery_labels.borrow().get(id) != Some(&label);
        if changed {
            self.gallery_labels.borrow_mut().insert(id, label.clone());
            button.update(cx, |button, cx| button.set_label(crate::language::ui(label), cx));
        }
        button.into_any_element()
    }
    fn value(&self, parameter: Parameter) -> f32 {
        let s = &self.settings[self.effect_index];
        let stop = s.stops[s.selected];
        match parameter {
            Parameter::Angle => s.angle,
            Parameter::CenterX => s.center[0],
            Parameter::CenterY => s.center[1],
            Parameter::RadiusX => s.radius[0],
            Parameter::RadiusY => s.radius[1],
            Parameter::Offset => stop.offset,
            Parameter::Red => stop.color[0],
            Parameter::Green => stop.color[1],
            Parameter::Blue => stop.color[2],
            Parameter::Alpha => stop.color[3],
            Parameter::Progress => self.progress,
            Parameter::ShaderAlpha => self.shader_alpha,
            _ => self.mesh.value(self.selected_point, parameter),
        }
    }

    fn sync_sliders(&mut self, cx: &mut Context<Self>) {
        for (parameter, slider) in &self.sliders {
            let value = self.value(*parameter);
            slider.update(cx, |slider, cx| slider.set_value(value, cx));
        }
    }

    fn freeze(&mut self) {
        if self.mesh_active() {
            self.mesh.freeze();
        } else {
            self.settings[self.effect_index].freeze(Self::EFFECTS[self.effect_index], self.time);
            self.time = 0.;
        }
        self.animated = false;
    }

    fn action(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::Effect | Action::Stop | Action::Point | Action::Mode | Action::Count => {
                unreachable!("selector setting")
            }
            Action::Animate => {
                self.animated = !self.animated;
                self.last_frame = Instant::now();
            }
            Action::Opacity => self.half_opacity = !self.half_opacity,
            Action::Clip => self.clipped = !self.clipped,
            Action::Native => self.native = !self.native,
            Action::ResetTangents => {
                self.freeze();
                self.native = false;
                self.mesh.reset_tangents(self.selected_point);
            }
            Action::Reset if self.mesh_active() => {
                self.freeze();
                self.native = false;
                self.mesh = MeshPaint::new();
                self.selected_point = 4;
            }
            _ => {
                self.freeze();
                let s = &mut self.settings[self.effect_index];
                match action {
                    Action::Add => s.add(),
                    Action::Duplicate => s.duplicate(),
                    Action::Remove => s.remove(),
                    Action::Reset => *s = Settings::new(Self::EFFECTS[self.effect_index]),
                    _ => {}
                }
            }
        }
        self.sync_sliders(cx);
        self.sync_fields_except(None, cx);
        cx.notify();
    }

    fn edit(&mut self, parameter: Parameter, value: f32, cx: &mut Context<Self>) {
        if (self.value(parameter) - value).abs() < 0.0001 {
            return;
        }
        if !matches!(parameter, Parameter::Progress | Parameter::ShaderAlpha) {
            self.freeze();
        }
        let s = &mut self.settings[self.effect_index];
        let stop = &mut s.stops[s.selected];
        match parameter {
            Parameter::Angle => s.angle = value,
            Parameter::CenterX => s.center[0] = value,
            Parameter::CenterY => s.center[1] = value,
            Parameter::RadiusX => s.radius[0] = value,
            Parameter::RadiusY => s.radius[1] = value,
            Parameter::Offset => s.move_stop(value),
            Parameter::Red => stop.color[0] = value,
            Parameter::Green => stop.color[1] = value,
            Parameter::Blue => stop.color[2] = value,
            Parameter::Alpha => stop.color[3] = value,
            Parameter::Progress => self.progress = value,
            Parameter::ShaderAlpha => self.shader_alpha = value,
            _ => {
                self.native = false;
                self.mesh.edit(self.selected_point, parameter, value);
            }
        }
        self.sync_sliders(cx);
        self.sync_fields_except(Some(parameter), cx);
        cx.notify();
    }

    fn producer(&self) -> anyhow::Result<Arc<dyn CustomContent>> {
        if self.mesh_active() {
            return Ok(self.mesh.source.clone());
        }
        let effect = Self::EFFECTS[self.effect_index];
        let settings = &self.settings[self.effect_index];
        let kind = settings.kind(effect, self.time).ok_or_else(|| anyhow::anyhow!("missing analytic gradient"))?;
        Ok(Arc::new(Gradient::new(kind, settings.stops.clone())?))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{ShaderPage, Action, Parameter};
    use gpui::TestAppContext;
    use xgpui_luma::controls::button::ButtonEvent;

    #[test]
    fn stop_selector_tracks_edits_and_retains_each_gradient_selection() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(crate::theme::default_look(), cx));
        let choose = |action, index, cx: &mut gpui::VisualTestContext| {
            let choice =
                cx.update(|_, cx| page.read(cx).choices.iter().find(|(key, _)| *key == action).unwrap().1.clone());
            cx.update(|_, cx| choice.select(index, cx));
            cx.run_until_parked();
        };
        choose(Action::Effect, 3, cx);
        page.update(cx, |page, cx| {
            page.action(Action::Add, cx);
            page.action(Action::Add, cx);
            page.sync_choices(cx);
        });
        let last = cx.update(|_, cx| page.read(cx).settings[3].stops.len() - 1);
        choose(Action::Stop, last, cx);
        page.update(cx, |page, cx| {
            assert_eq!(page.settings[3].selected, last);
            page.action(Action::Remove, cx);
            page.sync_choices(cx);
            let selected = page.settings[3].selected;
            let choice = &page.choices.iter().find(|(key, _)| *key == Action::Stop).unwrap().1;
            assert_eq!(choice.selector.read(cx).selected_id().unwrap().as_ref(), selected.to_string());
            assert_eq!(selected, last - 1);
        });
        choose(Action::Effect, 0, cx);
        choose(Action::Effect, 3, cx);
        cx.update(|_, cx| assert_eq!(page.read(cx).settings[3].selected, last - 1));
    }

    #[test]
    fn shader_tabs_render_and_luma_controls_edit_retained_lab_state() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        cx.update(|_, cx| assert!(page.read(cx).programs.is_ok(), "lab WGSL must validate"));
        for tab in [
            "Gradients",
            "Gradient Paints",
            "WGSL Paints",
            "Shader Depot: Grid",
            "Shadertoy: Seascape",
            "Instancing",
            "Typography",
            "Brushes",
            "Layer Effects",
            "Shadows",
            "Borders",
        ] {
            page.update(cx, |page, cx| page.activate(tab.into(), cx));
            cx.run_until_parked();
        }
        page.update(cx, |page, cx| page.activate("Gradient Paints".into(), cx));
        let (next_point, x_slider) = cx.update(|_, cx| {
            let model = page.read(cx);
            assert!(model.mesh_active());
            assert_eq!(
                model.choice_options(Action::Effect).1,
                ["Linear", "Radial", "Conic", "Diamond", "Hermite mesh"]
            );
            assert_eq!(model.choice_options(Action::Point).1.len(), 9);
            let page = page.read(cx);
            (
                page.choices.iter().find(|(action, _)| *action == Action::Point).unwrap().1.clone(),
                page.sliders.iter().find(|(parameter, _)| *parameter == Parameter::X).unwrap().1.clone(),
            )
        });
        cx.update(|_, cx| next_point.select(1, cx));
        cx.run_until_parked();
        x_slider.update(cx, |slider, cx| {
            crate::lab_controls::move_thumb(slider, 0.6, cx);
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert_eq!(page.selected_point, 1);
            assert!((page.mesh.source.grid().points()[1].position[0] - 0.6).abs() < 0.001);
            assert!(page.producer().is_ok());
        });
        // Changing another tab must retain the edited mesh and separate analytic settings.
        page.update(cx, |page, cx| page.activate("Gradients".into(), cx));
        let add = cx
            .update(|_, cx| page.read(cx).buttons.iter().find(|(action, _)| *action == Action::Add).unwrap().1.clone());
        add.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert!(!page.mesh_active());
            assert_eq!(page.choice_options(Action::Effect).1.len(), 4);
            assert_eq!(page.settings[1].stops.len(), 6);
            assert_eq!(page.settings[0].stops.len(), 5);
            assert!((page.mesh.source.grid().points()[1].position[0] - 0.6).abs() < 0.001);
            assert!(page.producer().is_ok());
        });
    }
}

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("xgpui-shader"),
    label: "xgpui-shader",
    group: crate::mini_app::Group::Extension,
    pages: PAGES,
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|_| ShaderLab::new(services.clone())))
    },
};

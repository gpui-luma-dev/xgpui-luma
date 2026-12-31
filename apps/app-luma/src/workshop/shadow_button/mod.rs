//! Button Appearance lives at the original Shadow Button route.
mod button;
mod color;
mod css;
mod rust;
mod model;
mod view;
mod zoom;
#[cfg(all(test, feature = "test-support"))]
mod tests;
use std::{collections::HashMap, sync::Arc};
use gpui::{App, Context, Entity, Hsla, Render, Window, div, px, prelude::*};
use xgpui_luma::controls::{
    button::{Button, HasPresenter},
    slider, switch,
    textfield::{self, TextFieldEvent},
};
use xgpui_luma_l10n::L10nExt;
use button::Programs;
use crate::{
    lab_controls::Choice,
    language::{self, MessageFn, messages::*},
    theme::{ColorVizLookExt, Look, TextSize, TypographyExt},
};
use super::event_stream::ControlEventStream;
use button::{Preview, Demo, Guides};
use color::{parse_shadow_color_input, format_rgb_triplet};
use model::*;

const PRESETS: [MessageFn; 41] = [
    msg_appearance_original,
    msg_appearance_flat,
    msg_appearance_subtle,
    msg_appearance_material,
    msg_appearance_classic,
    msg_appearance_gloss,
    msg_appearance_recess,
    msg_appearance_soft,
    msg_appearance_glow,
    msg_appearance_design_9,
    msg_appearance_design_10,
    msg_appearance_design_11,
    msg_appearance_design_12,
    msg_appearance_design_13,
    msg_appearance_design_14,
    msg_appearance_design_15,
    msg_appearance_design_16,
    msg_appearance_design_17,
    msg_appearance_design_18,
    msg_appearance_design_19,
    msg_appearance_design_20,
    msg_appearance_design_21,
    msg_appearance_design_22,
    msg_appearance_design_23,
    msg_appearance_design_24,
    msg_appearance_design_25,
    msg_appearance_design_26,
    msg_appearance_design_27,
    msg_appearance_design_28,
    msg_appearance_design_29,
    msg_appearance_design_30,
    msg_appearance_design_31,
    msg_appearance_design_32,
    msg_appearance_design_33,
    msg_appearance_design_34,
    msg_appearance_design_35,
    msg_appearance_design_36,
    msg_appearance_design_37,
    msg_appearance_design_38,
    msg_appearance_design_39,
    msg_appearance_design_40,
];
const STATE_NAMES: [MessageFn; 5] = [
    msg_appearance_default,
    msg_appearance_hover,
    msg_appearance_press,
    msg_appearance_focus,
    msg_appearance_disabled,
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pick {
    Section,
    State,
    Layer,
    Fill,
    Border,
    Stop,
    Stage,
    Group,
    Ease,
    Compare,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Action {
    Reset,
    Copy,
    CopyRust,
    Add,
    Remove,
    Duplicate,
    Forward,
    Backward,
    AddStop,
    RemoveStop,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Flag {
    Rust,
    Shader,
    Ramp,
    Face,
    Hit,
    Extent,
    Override,
    Enabled,
    Inset,
    Ring,
    Highlight,
    Animate,
    Pause,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    X,
    Y,
    Blur,
    Spread,
    Opacity,
    Width,
    Gap,
    Dash,
    Position,
    Alpha,
    Angle,
    CenterX,
    CenterY,
    Radius,
    Height,
    Padding,
    Corner,
    Period,
    Smooth,
    Frost,
    Softness,
    Trail,
    Falloff,
}
use Field::*;

const FIELDS: [(Field, MessageFn, f32, f32, &str); 23] = [
    (X, msg_wsc_shadow_x, -20., 20., "px"),
    (Y, msg_wsc_shadow_y, -24., 24., "px"),
    (Blur, msg_wsc_shadow_blur, 0., 32., "px"),
    (Spread, msg_wsc_shadow_spread, -12., 20., "px"),
    (Opacity, msg_appearance_alpha, 0., 100., "%"),
    (Width, msg_appearance_width, 1., 10., "px"),
    (Gap, msg_appearance_gap, 0., 16., "px"),
    (Dash, msg_appearance_dash, 1., 24., "px"),
    (Position, msg_appearance_position, 0., 100., "%"),
    (Alpha, msg_appearance_alpha, 0., 100., "%"),
    (Angle, msg_appearance_angle, 0., 360., "°"),
    (CenterX, msg_appearance_center_x, 0., 100., "%"),
    (CenterY, msg_appearance_center_y, 0., 100., "%"),
    (Radius, msg_appearance_radius, 1., 150., "%"),
    (Height, msg_appearance_height, 30., 72., "px"),
    (Padding, msg_appearance_padding, 4., 48., "px"),
    (Corner, msg_appearance_radius, 0., 36., "px"),
    (Period, msg_appearance_period, 0.5, 10., "s"),
    (Smooth, msg_appearance_smooth, 0., 100., "%"),
    (Frost, msg_appearance_frost, 0., 32., "px"),
    (Softness, msg_appearance_softness, 0., 16., "px"),
    (Trail, msg_appearance_trail, 1., 50., "%"),
    (Falloff, msg_appearance_falloff, 0.25, 8., "×"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comparison {
    Off,
    Preset,
    Shadows,
}
pub(super) struct ShadowButtonSample {
    look: Arc<Look>,
    design: Design,
    program: Programs,
    demo: Demo,
    baseline: Demo,
    gallery: Vec<Demo>,
    section: Section,
    layer: usize,
    stop: usize,
    stage: usize,
    zoom: zoom::StageZoom,
    comparison: Comparison,
    show_rust: bool,
    group: usize,
    spectrum: xgpui_shader::Paint,
    guides: Guides,
    actions: HashMap<Action, Entity<Button>>,
    choices: HashMap<Pick, Choice>,
    flags: HashMap<Flag, switch::Switch>,
    sliders: HashMap<Field, slider::Slider>,
    color_field: textfield::TextField,
    foreground: textfield::TextField,
    color_valid: bool,
    text_valid: bool,
    clicks: usize,
    events: Entity<ControlEventStream>,
    width: f32,
}
impl ShadowButtonSample {
    pub(super) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let program = Programs::new().expect("bundled button shaders");
        let make = |index| {
            Preview::new(
                Style::preset(index).resolve(&look, State::Default, true),
                State::Default,
                Guides::default(),
                &program,
            )
        };
        let demo = button::builder("workshop-shadow-demo", &look, make(0), msg_wsc_shadow_action)
            .on_hover_changed(cx, |_: &mut Self, _, cx| cx.notify())
            .on_focus_changed(cx, |_: &mut Self, _, cx| cx.notify())
            .on_pressed_changed(cx, |_: &mut Self, _, _, cx| cx.notify())
            .on_activate(cx, |this: &mut Self, cx| {
                this.clicks += 1;
                this.record(msg_wsc_shadow_activated, cx);
            })
            .spawn(cx);
        let baseline = button::builder("appearance-baseline", &look, make(0), msg_wsc_shadow_action)
            .on_activate(cx, |this: &mut Self, cx| {
                this.clicks += 1;
                this.record(msg_wsc_shadow_activated, cx);
            })
            .spawn(cx);
        let gallery = (1..PRESETS.len())
            .map(|index| {
                let spec = Self::mini(&look, index);
                let preview = Preview::new(spec, State::Default, Guides::default(), &program);
                button::builder(&format!("appearance-preset-{index}"), &look, preview, PRESETS[index])
                    .on_activate(cx, move |this: &mut Self, cx| this.load(index, cx))
                    .spawn(cx)
            })
            .collect();
        let actions = [
            (Action::Reset, msg_appearance_reset as MessageFn),
            (Action::Copy, msg_appearance_copy),
            (Action::CopyRust, msg_appearance_copy_rust),
            (Action::Add, msg_appearance_add),
            (Action::Remove, msg_appearance_remove),
            (Action::Duplicate, msg_appearance_duplicate),
            (Action::Forward, msg_appearance_up),
            (Action::Backward, msg_appearance_down),
            (Action::AddStop, msg_appearance_stopadd),
            (Action::RemoveStop, msg_appearance_stopremove),
        ]
        .into_iter()
        .map(|(key, label)| {
            let button = look
                .button(format!("appearance-{key:?}"))
                .without_elevation()
                .label(language::text(label))
                .on_activate(cx, move |this: &mut Self, cx| this.act(key, cx))
                .spawn(cx);
            (key, button)
        })
        .collect();
        let choices = [
            (Pick::Section, msg_appearance_edit as MessageFn),
            (Pick::State, msg_appearance_state),
            (Pick::Layer, msg_appearance_layer),
            (Pick::Fill, msg_appearance_fill),
            (Pick::Border, msg_appearance_border),
            (Pick::Stop, msg_appearance_stop),
            (Pick::Stage, msg_appearance_stage),
            (Pick::Ease, msg_appearance_ease),
            (Pick::Group, msg_appearance_group),
            (Pick::Compare, msg_appearance_compare),
        ]
        .into_iter()
        .map(|(key, label)| {
            let choice = Choice::new(
                format!("appearance-{key:?}"),
                language::text(label),
                &look,
                vec!["1".into()],
                0,
                cx,
                move |this: &mut Self, i, cx| this.pick(key, i, cx),
            );
            (key, choice)
        })
        .collect();
        let flags = [
            (Flag::Shader, msg_appearance_shader as MessageFn),
            (Flag::Ramp, msg_appearance_ramp),
            (Flag::Rust, msg_appearance_rust),
            (Flag::Face, msg_appearance_bounds),
            (Flag::Hit, msg_appearance_hit),
            (Flag::Extent, msg_appearance_extent),
            (Flag::Override, msg_appearance_override),
            (Flag::Enabled, msg_appearance_enabled),
            (Flag::Inset, msg_appearance_inset),
            (Flag::Ring, msg_appearance_visible),
            (Flag::Highlight, msg_appearance_highlight),
            (Flag::Animate, msg_appearance_animate),
            (Flag::Pause, msg_appearance_pause),
        ]
        .into_iter()
        .map(|(key, label)| {
            let switch = switch::new(format!("appearance-{key:?}"))
                .template(look.switch_template())
                .label(language::text(label))
                .aria_label(language::text(label))
                .on_value_changed(cx, move |this: &mut Self, on, cx| this.toggle(key, on, cx))
                .spawn(cx);
            (key, switch)
        })
        .collect();
        let sliders = FIELDS
            .into_iter()
            .map(|(field, title, min, max, unit)| {
                let slider = slider::new(format!("appearance-{field:?}"))
                    .template(look.slider_template())
                    .aria_label(language::text(title))
                    .range(min..max)
                    .step(match field {
                        Period => 0.1,
                        Falloff => 0.25,
                        _ => 1.,
                    })
                    .on_value_changed(cx, move |this: &mut Self, _, value, cx| {
                        if let Some(target) = this.target(field)
                            && (*target - value).abs() > 0.001
                        {
                            *target = value;
                            let name = cx.tr_message(title()).to_string();
                            let line = cx.tr_message(msg_wsc_shadow_changed(name, format!("{value:.1} {unit}")));
                            this.events.update(cx, |events, cx| events.append_line(&line, cx));
                            cx.notify();
                        }
                    })
                    .spawn(cx);
                (field, slider)
            })
            .collect();
        let [color_field, foreground] = [false, true].map(|text| {
            let field = textfield::TextFieldBuilder::new(if text {
                "appearance-text"
            } else {
                "workshop-shadow-color"
            })
            .template(look.textfield_template())
            .aria_label(language::text(if text {
                msg_appearance_foreground
            } else {
                msg_appearance_color
            }))
            .validator(Arc::new(|v| v.trim().is_empty() || parse_shadow_color_input(v).is_some()))
            .spawn(cx);
            cx.subscribe(&field, move |this: &mut Self, _, event: &TextFieldEvent, cx| {
                if let TextFieldEvent::ValueChanged { value } | TextFieldEvent::Submit { value } = event {
                    let parsed = parse_shadow_color_input(value);
                    let valid = value.trim().is_empty() || parsed.is_some();
                    if text {
                        this.text_valid = valid;
                    } else {
                        this.color_valid = valid;
                    }
                    if valid {
                        if let Some(target) = this.color_target(text) {
                            *target = parsed;
                        }
                    }
                    cx.notify();
                }
            })
            .detach();
            field
        });
        let events = cx.new(|cx| {
            ControlEventStream::new(cx, look.clone(), "workshop-shadow-events", msg_wsc_shadow_events_intro)
                .without_card()
                .with_times()
        });
        let zoom = zoom::StageZoom::new(&look, cx);
        Self {
            look,
            design: Design::new(0),
            program,
            demo,
            baseline,
            gallery,
            section: Section::Elevation,
            layer: 0,
            stop: 0,
            stage: 0,
            zoom,
            comparison: Comparison::Off,
            show_rust: false,
            group: 0,
            spectrum: button::spectrum(),
            guides: Guides::default(),
            actions,
            choices,
            flags,
            sliders,
            color_field,
            foreground,
            color_valid: true,
            text_valid: true,
            clicks: 0,
            events,
            width: 1000.,
        }
    }
    fn mini(look: &Look, i: usize) -> Style {
        let mut style = Style::preset(i).resolve(look, State::Default, true);
        style.height = 34.;
        style.padding = 10.;
        // A frame supports four backdrop boundaries. Reserve live filters for
        // the two full-size previews, even when every thumbnail is visible.
        style.frost = 0.;
        style.animated = false;
        style
    }
    fn record(&mut self, label: MessageFn, cx: &mut Context<Self>) {
        let line = cx.tr_message(label());
        self.events.update(cx, |events, cx| events.append_line(&line, cx));
        cx.notify();
    }
    fn load(&mut self, index: usize, cx: &mut Context<Self>) {
        self.design = Design::new(index);
        self.layer = 0;
        self.stop = 0;
        self.section = match index {
            17..=24 => Section::Face,
            25..=32 => Section::Motion,
            34 | 37 | 40 => Section::Text,
            33..=39 => Section::Geometry,
            _ => Section::Elevation,
        };
        if (17..=24).contains(&index) {
            self.stage = 3;
        } else if self.stage == 3 {
            self.stage = 0;
        }
        self.demo.update(cx, |b, cx| b.set_enabled(true, cx));
        self.sync_inputs(cx);
        self.record(
            if index == 0 {
                msg_wsc_shadow_was_reset
            } else {
                PRESETS[index]
            },
            cx,
        );
    }
    fn color_target(&mut self, text: bool) -> Option<&mut Option<Hsla>> {
        let s = self.design.edit();
        if text {
            return Some(&mut s.foreground);
        }
        if self.section == Section::Elevation && (!s.shader || s.layers.get(self.layer)?.gradient.kind == Fill::Solid) {
            return Some(&mut s.layers.get_mut(self.layer)?.color);
        }
        Some(&mut s.ink_mut(self.section, self.layer).stops.get_mut(self.stop)?.color)
    }
    fn target(&mut self, f: Field) -> Option<&mut f32> {
        match f {
            Height => return Some(&mut self.design.base.height),
            Padding => return Some(&mut self.design.base.padding),
            Corner => return Some(&mut self.design.base.radius),
            Smooth => return Some(&mut self.design.base.smoothing),
            _ => {}
        }
        let s = self.design.edit();
        Some(match f {
            X | Y | Blur | Spread | Opacity => {
                let l = s.layers.get_mut(self.layer)?;
                match f {
                    X => &mut l.x,
                    Y => &mut l.y,
                    Blur => &mut l.blur,
                    Spread => &mut l.spread,
                    _ => &mut l.opacity,
                }
            }
            Width if self.section == Section::Ring => &mut s.ring_width,
            Width => &mut s.width,
            Gap if self.section == Section::Ring => &mut s.ring_gap,
            Gap => &mut s.gap,
            Dash => &mut s.dash,
            Period => &mut s.period,
            Frost => &mut s.frost,
            Softness => &mut s.softness,
            Trail => &mut s.trail,
            Falloff => &mut s.layers.get_mut(self.layer)?.falloff,
            _ => {
                let ink = s.ink_mut(self.section, self.layer);
                match f {
                    Position => &mut ink.stops.get_mut(self.stop)?.at,
                    Alpha => &mut ink.stops.get_mut(self.stop)?.alpha,
                    Angle => &mut ink.angle,
                    CenterX => &mut ink.x,
                    CenterY => &mut ink.y,
                    Radius => &mut ink.radius,
                    _ => unreachable!(),
                }
            }
        })
    }
    fn sync_inputs(&mut self, cx: &mut Context<Self>) {
        let s = self.design.source();
        self.layer = self.layer.min(s.layers.len().saturating_sub(1));
        let ink = s.ink(self.section, self.layer);
        self.stop = if ink.kind == Fill::Solid {
            0
        } else {
            self.stop.min(ink.stops.len() - 1)
        };
        for text in [false, true] {
            let value = self.color_target(text).copied().flatten().map(format_rgb_triplet).unwrap_or_default();
            let field = if text { &self.foreground } else { &self.color_field };
            field.update(cx, |v, cx| v.set_value(value, cx));
        }
        self.color_valid = true;
        self.text_valid = true;
        cx.notify();
    }
    fn pick(&mut self, key: Pick, i: usize, cx: &mut Context<Self>) {
        match key {
            Pick::State => {
                self.design.pin = i.checked_sub(1).map(|i| STATES[i]);
                self.demo.update(cx, |b, cx| b.set_enabled(self.design.pin != Some(State::Disabled), cx));
            }
            Pick::Section => {
                self.section = SECTIONS[i];
                self.stop = 0;
            }
            Pick::Stage => {
                self.stage = i;
                cx.notify();
                return;
            }
            Pick::Layer => {
                self.layer = i;
                self.stop = 0;
            }
            Pick::Group => {
                self.group = i;
                cx.notify();
                return;
            }
            Pick::Compare => {
                self.comparison = [Comparison::Off, Comparison::Preset, Comparison::Shadows][i];
                cx.notify();
                return;
            }
            Pick::Ease => self.design.edit().easing = i,
            Pick::Stop => self.stop = i,
            Pick::Fill => {
                self.design.edit().ink_mut(self.section, self.layer).kind = FILLS[i];
            }
            Pick::Border => {
                let s = self.design.edit();
                s.border = BORDERS[i];
                match s.border {
                    Border::Gradient => s.edge.kind = Fill::Linear,
                    Border::Solid => s.edge.kind = Fill::Solid,
                    _ => {}
                }
            }
        }
        self.sync_inputs(cx);
    }
    fn toggle(&mut self, key: Flag, on: bool, cx: &mut Context<Self>) {
        match key {
            Flag::Rust => self.show_rust = on,
            Flag::Shader => {
                self.design.edit().shader = on;
                self.sync_inputs(cx);
            }
            Flag::Ramp => {
                if let Some(layer) = self.design.edit().layers.get_mut(self.layer) {
                    layer.gradient.kind = if on { Fill::Linear } else { Fill::Solid };
                }
                self.stop = 0;
                self.sync_inputs(cx);
            }
            Flag::Face => self.guides.face = on,
            Flag::Hit => self.guides.hit = on,
            Flag::Extent => self.guides.extent = on,
            Flag::Override => {
                self.design.set_override(on);
                self.sync_inputs(cx);
            }
            Flag::Enabled | Flag::Inset => {
                if let Some(layer) = self.design.edit().layers.get_mut(self.layer) {
                    if key == Flag::Enabled {
                        layer.enabled = on;
                    } else {
                        layer.inset = on;
                    }
                }
            }
            Flag::Ring => self.design.edit().show_ring = on,
            Flag::Highlight => self.design.edit().illuminated = on,
            Flag::Animate => self.design.edit().animated = on,
            Flag::Pause => self.design.edit().paused = on,
        }
        cx.notify();
    }
    fn rust_source(&self, cx: &App) -> String {
        let data = self.demo.read(cx).data();
        data.style.rust(data.state, &cx.tr_message(msg_wsc_shadow_action()))
    }
    fn act(&mut self, key: Action, cx: &mut Context<Self>) {
        match key {
            Action::Reset => {
                self.reset_view(cx);
                self.guides = Guides::default();
                self.stage = 0;
                self.comparison = Comparison::Off;
                self.group = 0;
                self.load(0, cx);
                return;
            }
            Action::CopyRust => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.rust_source(cx)));
                self.record(msg_appearance_copy_rust, cx);
                return;
            }
            Action::Copy => {
                let data = self.demo.read(cx).data();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(data.style.css(data.state)));
                self.record(msg_appearance_copy, cx);
                return;
            }
            _ => {}
        }
        if self.section == Section::Elevation && !matches!(key, Action::AddStop | Action::RemoveStop) {
            let layers = &mut self.design.edit().layers;
            let i = self.layer;
            match key {
                Action::Add => {
                    self.layer = layers.len();
                    layers.push(Layer::original());
                }
                Action::Remove if i < layers.len() => {
                    layers.remove(i);
                }
                Action::Duplicate if i < layers.len() => {
                    layers.insert(i + 1, layers[i].clone());
                    self.layer += 1;
                }
                Action::Backward if i > 0 => {
                    layers.swap(i, i - 1);
                    self.layer -= 1;
                }
                Action::Forward if i + 1 < layers.len() => {
                    layers.swap(i, i + 1);
                    self.layer += 1;
                }
                _ => return,
            }
        } else {
            let ink = self.design.edit().ink_mut(self.section, self.layer);
            match key {
                Action::Add | Action::AddStop if ink.stops.len() < self.section.limit() => self.stop = ink.insert(),
                Action::Remove | Action::RemoveStop if ink.stops.len() > 2 => {
                    ink.stops.remove(self.stop);
                }
                _ => return,
            }
        }
        self.sync_inputs(cx);
    }
    pub(super) fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        self.look = look.clone();
        for (i, item) in self.gallery.iter().enumerate() {
            let data = Preview::new(Self::mini(&look, i + 1), State::Default, Guides::default(), &self.program);
            item.update(cx, |b, cx| b.set_data(data, cx));
        }
        self.events.update(cx, |e, cx| e.sync_look(look, cx));
        cx.notify();
    }
}

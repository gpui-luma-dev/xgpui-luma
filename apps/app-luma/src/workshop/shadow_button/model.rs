//! Source values are independent of the display theme. Only resolved snapshots reach paint and CSS.
use super::*;
use xgpui_luma::theme::InteractionState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Default,
    Hover,
    Press,
    Focus,
    Disabled,
}
pub const STATES: [State; 5] = [State::Default, State::Hover, State::Press, State::Focus, State::Disabled];
impl State {
    pub fn live(s: InteractionState) -> Self {
        if s.disabled {
            Self::Disabled
        } else if s.pressed {
            Self::Press
        } else if s.hovered {
            Self::Hover
        } else if s.focused {
            Self::Focus
        } else {
            Self::Default
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Elevation,
    Face,
    Border,
    Ring,
    Geometry,
    Motion,
    Text,
}
impl Section {
    pub fn limit(self) -> usize {
        match self {
            Self::Elevation => 4,
            Self::Text => 3,
            Self::Motion => 2,
            _ => 32,
        }
    }
}
pub const SECTIONS: [Section; 7] = [
    Section::Elevation,
    Section::Face,
    Section::Border,
    Section::Ring,
    Section::Geometry,
    Section::Motion,
    Section::Text,
];
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub enabled: bool,
    pub inset: bool,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Option<Hsla>,
    pub opacity: f32,
    pub gradient: Ink,
    pub falloff: f32,
}
impl Layer {
    fn new(y: f32, blur: f32, spread: f32, opacity: f32) -> Self {
        Self {
            gradient: Ink::solid(None),
            falloff: 1.,
            x: 0.,
            y,
            blur,
            spread,
            opacity,
            color: None,
            enabled: true,
            inset: false,
        }
    }
    pub fn original() -> Self {
        Self::new(5., 5., 0., 35.)
    }
    pub fn rgba(&self) -> Hsla {
        Hsla { a: self.opacity / 100., ..self.color.unwrap_or_else(gpui::black) }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub at: f32,
    pub color: Option<Hsla>,
    pub alpha: f32,
}
impl Stop {
    pub fn rgba(self) -> Hsla {
        Hsla { a: self.alpha / 100., ..self.color.unwrap_or_else(gpui::black) }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    Solid,
    Linear,
    Radial,
    Conic,
    Diamond,
}
pub const FILLS: [Fill; 5] = [Fill::Solid, Fill::Linear, Fill::Radial, Fill::Conic, Fill::Diamond];
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    pub kind: Fill,
    pub stops: Vec<Stop>,
    pub angle: f32,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}
impl Ink {
    fn new(colors: &[u32]) -> Self {
        let stops = colors
            .iter()
            .enumerate()
            .map(|(i, &color)| Stop {
                at: 100. * i as f32 / (colors.len() - 1) as f32,
                color: Some(gpui::rgb(color).into()),
                alpha: 100.,
            })
            .collect();
        Self { kind: Fill::Linear, stops, angle: 135., x: 50., y: 50., radius: 70. }
    }
    fn solid(color: Option<Hsla>) -> Self {
        let mut ink = Self::new(&[0x6349de, 0x0989c5]);
        ink.kind = Fill::Solid;
        ink.stops[0].color = color;
        ink
    }
    pub fn sorted(&self) -> Vec<Stop> {
        let mut stops = self.stops.clone();
        stops.sort_by(|a, b| a.at.total_cmp(&b.at));
        stops
    }
    pub fn insert(&mut self) -> usize {
        let stops = self.sorted();
        let pair = stops.windows(2).max_by(|a, b| (a[1].at - a[0].at).total_cmp(&(b[1].at - b[0].at))).unwrap();
        self.stops.push(Stop { at: ((pair[0].at + pair[1].at) / 2.).round(), ..pair[0] });
        self.stops.len() - 1
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    None,
    Solid,
    Gradient,
    Dashed,
}
pub const BORDERS: [Border; 4] = [Border::None, Border::Solid, Border::Gradient, Border::Dashed];
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub layers: Vec<Layer>,
    pub face: Ink,
    pub foreground: Option<Hsla>,
    pub border: Border,
    pub edge: Ink,
    pub width: f32,
    pub dash: f32,
    pub gap: f32,
    pub ring: Ink,
    pub show_ring: bool,
    pub ring_width: f32,
    pub ring_gap: f32,
    pub height: f32,
    pub padding: f32,
    pub radius: f32,
    pub illuminated: bool,
    pub animated: bool,
    pub paused: bool,
    pub period: f32,
    pub shader: bool,
    pub smoothing: f32,
    pub frost: f32,
    pub lettering: Ink,
    pub lights: Ink,
    pub softness: f32,
    pub trail: f32,
    pub easing: usize,
}
#[path = "showcase.rs"]
mod showcase;
impl Style {
    pub fn preset(index: usize) -> Self {
        let mut s = Self {
            layers: vec![Layer::original()],
            face: Ink::solid(None),
            foreground: None,
            border: Border::None,
            edge: Ink::solid(None),
            width: 2.,
            dash: 8.,
            gap: 5.,
            ring: Ink::solid(None),
            show_ring: false,
            ring_width: 2.,
            ring_gap: 4.,
            height: 44.,
            padding: 24.,
            radius: 10.,
            illuminated: false,
            animated: false,
            paused: false,
            period: 2.5,
            shader: false,
            smoothing: 0.,
            frost: 0.,
            lettering: Ink::solid(None),
            lights: Ink::new(&[0x2973ff, 0xff8029]),
            softness: 3.,
            trail: 15.,
            easing: 0,
        };
        let highlight = Layer { inset: true, color: Some(gpui::white()), ..Layer::new(1., 1., 0., 55.) };
        match index {
            1 => s.layers.clear(),
            2 => s.layers = vec![Layer::new(2., 4., -1., 20.)],
            3 => s.layers = vec![Layer::new(8., 14., -5., 28.), Layer::new(2., 4., 0., 18.)],
            4 => {
                s.face = Ink::new(&[0x8976f8, 0x583ac0]);
                s.face.angle = 180.;
                s.layers = vec![Layer::new(2., 3., 0., 22.), highlight];
            }
            5 => {
                s.foreground = Some(gpui::white());
                s.face = Ink::new(&[0x52bcff, 0x1267ca, 0x104597]);
                s.face.angle = 180.;
                s.face.stops[1].at = 48.;
                s.layers.push(highlight);
                s.radius = 24.;
            }
            6 => {
                s.layers = vec![Layer { inset: true, color: Some(gpui::black()), ..Layer::new(3., 6., 0., 48.) }];
            }
            7 => {
                s.face = Ink::solid(Some(gpui::rgb(0xe5eaf3).into()));
                s.foreground = Some(gpui::rgb(0x29405e).into());
                s.layers = vec![
                    Layer { x: -5., color: Some(gpui::white()), ..Layer::new(-5., 10., 0., 90.) },
                    Layer { x: 5., color: Some(gpui::rgb(0x526585).into()), ..Layer::new(5., 10., 0., 40.) },
                ];
            }
            8 => {
                s.face = Ink::new(&[0x131b42, 0x31245d, 0x111932]);
                s.border = Border::Gradient;
                s.edge = Ink::new(&[0x39dcff, 0x9270ff, 0xff78be]);
                s.ring = s.edge.clone();
                s.show_ring = true;
                s.ring_width = 1.;
                s.radius = 24.;
                s.illuminated = true;
                s.animated = true;
                s.layers = vec![
                    Layer { color: Some(gpui::rgb(0x6246ea).into()), ..Layer::new(6., 16., -2., 38.) },
                    Layer::new(2., 4., 0., 20.),
                    highlight,
                ];
            }
            9.. => s.showcase(index),
            _ => {}
        }
        s
    }
    pub fn smooth(&self) -> f32 {
        // Backdrop filters and BorderLoop use circular coverage.
        if self.frost > 0. || self.illuminated || self.border == Border::Dashed {
            0.
        } else {
            self.smoothing / 100.
        }
    }
    pub fn ink(&self, section: Section, layer: usize) -> &Ink {
        match section {
            Section::Elevation if self.shader && layer < self.layers.len() => &self.layers[layer].gradient,
            Section::Text => &self.lettering,
            Section::Motion => &self.lights,
            Section::Border => &self.edge,
            Section::Ring => &self.ring,
            _ => &self.face,
        }
    }
    pub fn ink_mut(&mut self, section: Section, layer: usize) -> &mut Ink {
        match section {
            Section::Elevation if self.shader && layer < self.layers.len() => &mut self.layers[layer].gradient,
            Section::Text => &mut self.lettering,
            Section::Motion => &mut self.lights,
            Section::Border => &mut self.edge,
            Section::Ring => &mut self.ring,
            _ => &mut self.face,
        }
    }
    fn inherit(&mut self, state: State) {
        for layer in self.layers.iter_mut().filter(|l| !l.inset) {
            match state {
                State::Hover => {
                    layer.y += if layer.y < 0. { -1. } else { 1. };
                    layer.opacity = (layer.opacity + 3.).min(100.);
                }
                State::Press => {
                    layer.y *= 0.55;
                    layer.opacity *= 0.82;
                }
                _ => {}
            }
        }
    }
    pub fn resolve(&self, look: &Look, state: State, inherited: bool) -> Self {
        let mut s = self.clone();
        if state == State::Focus {
            s.show_ring = true;
        }
        if inherited {
            s.inherit(state);
        }
        if state == State::Disabled {
            s.layers.clear();
            s.paused = true;
        }
        let shadow = if look.chrome().content_background.l < 0.35 {
            gpui::rgb(0xd1d1d1)
        } else {
            gpui::rgb(0x141414)
        };
        for layer in &mut s.layers {
            let base = *layer.color.get_or_insert(shadow.into());
            for stop in &mut layer.gradient.stops {
                stop.color.get_or_insert(base);
            }
        }
        for (ink, default) in
            [(&mut s.face, look.accent(9)), (&mut s.edge, look.accent(11)), (&mut s.ring, look.accent(9))]
        {
            for stop in &mut ink.stops {
                stop.color.get_or_insert(default);
            }
        }
        let c: gpui::Rgba = s.face.stops[0].rgba().into();
        s.foreground.get_or_insert(if c.r * 0.299 + c.g * 0.587 + c.b * 0.114 > 0.62 {
            gpui::black()
        } else {
            gpui::white()
        });
        for stop in &mut s.lettering.stops {
            stop.color.get_or_insert(s.foreground.unwrap());
        }
        for (stop, color) in s.lights.stops.iter_mut().zip([0x2973ff, 0xff8029]) {
            stop.color.get_or_insert(gpui::rgb(color).into());
        }
        s
    }
    pub fn projection(&self) -> [f32; 4] {
        let ring = if self.show_ring {
            self.ring_width + self.ring_gap
        } else {
            0.
        };
        let mut out = [ring.max(if self.illuminated { self.softness * 3. } else { 0. }); 4];
        for layer in self.layers.iter().filter(|l| l.enabled && !l.inset && l.opacity > 0.) {
            let reach = layer.blur * (if self.shader { 1. } else { 1.5 }) + layer.spread;
            for (side, offset) in out.iter_mut().zip([-layer.x, -layer.y, layer.x, layer.y]) {
                *side = side.max(reach + offset);
            }
        }
        out
    }
}
#[derive(Clone)]
pub struct Design {
    pub preset: usize,
    pub base: Style,
    pub pin: Option<State>,
    pub overrides: [Option<Style>; 5],
}
impl Design {
    pub fn new(preset: usize) -> Self {
        Self { preset, base: Style::preset(preset), pin: None, overrides: Default::default() }
    }
    pub fn overridden(&self) -> bool {
        self.pin.is_some_and(|p| self.overrides[p as usize].is_some())
    }
    pub fn edit(&mut self) -> &mut Style {
        if let Some(pin) = self.pin
            && let Some(style) = &mut self.overrides[pin as usize]
        {
            return style;
        }
        &mut self.base
    }
    pub fn source(&self) -> &Style {
        self.pin.and_then(|pin| self.overrides[pin as usize].as_ref()).unwrap_or(&self.base)
    }
    pub fn set_override(&mut self, on: bool) {
        if let Some(pin) = self.pin {
            self.overrides[pin as usize] = on.then(|| {
                let mut s = self.base.clone();
                s.inherit(pin);
                s
            });
        }
    }
    pub fn resolve(&self, look: &Look, state: State) -> Style {
        let custom = self.overrides[state as usize].as_ref();
        let mut style = custom.unwrap_or(&self.base).resolve(look, state, custom.is_none());
        // State edits never change the measured footprint.
        style.height = self.base.height;
        style.padding = self.base.padding;
        style.radius = self.base.radius;
        style.smoothing = self.base.smoothing;
        style
    }
}

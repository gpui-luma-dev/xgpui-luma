//! Paint the SDK face. The root owns hit testing and keyboard focus only.
use super::*;
use gpui::{App, BoxPainter, BoxShadow, PaintedBox, Painter, PathBuilder, point, rgb};
use xgpui_shader::{
    BackdropBlur, Brush, BrushStop, painted, BoxStyles, BorderLoop, Gradient, GradientStop, Paint, WindowPaintExt,
    instanced::{AnimatedBorder, AnimatedBorderStyle, ShadowPainter, ShadowLayer, ShadowStyle, ShadowStop},
};
use xgpui_luma::controls::button::ButtonBuilder;
use std::time::Duration;

/// Crisp transitions between colors make backdrop softness visible.
pub fn spectrum() -> Paint {
    let stops = [
        (0., 0x192653),
        (0.22, 0x2479ac),
        (0.34, 0x3bd6d6),
        (0.34, 0x4249ac),
        (0.48, 0x8f56d6),
        (0.48, 0xec739c),
        (0.56, 0xffac71),
        (0.56, 0x96377a),
        (0.72, 0x473688),
        (1., 0x1d7988),
    ]
    .into_iter()
    .map(|(at, c)| GradientStop::new(at, rgba(rgb(c).into())))
    .collect();
    Arc::new(Gradient::linear(118., stops).expect("ordered spectrum stops")).into()
}
pub(super) fn rgba(c: Hsla) -> [f32; 4] {
    let c: gpui::Rgba = c.into();
    [c.r, c.g, c.b, c.a].map(|v| v.clamp(0., 1.))
}
pub struct Programs {
    border: AnimatedBorder,
    shadow: ShadowPainter,
}
impl Programs {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self { border: AnimatedBorder::new()?, shadow: ShadowPainter::new()? })
    }
}
impl Layer {
    pub(super) fn shader_style(&self) -> ShadowStyle {
        let stops = if self.gradient.kind == Fill::Linear {
            self.gradient
                .sorted()
                .into_iter()
                .map(|stop| {
                    let mut color = rgba(stop.rgba());
                    color[3] *= self.opacity / 100.;
                    ShadowStop::new(stop.at / 100., color)
                })
                .collect()
        } else {
            vec![ShadowStop::new(0., rgba(self.rgba()))]
        };
        ShadowStyle {
            stops,
            angle: self.gradient.angle,
            offset: point(px(self.x), px(self.y)),
            blur_radius: px(self.blur),
            spread_radius: px(self.spread),
            falloff: self.falloff,
            inset: self.inset,
        }
    }
}
impl Ink {
    fn brush(&self) -> Option<Brush> {
        let stops = self.sorted().into_iter().map(|s| BrushStop::new(s.at / 100., rgba(s.rgba()))).collect();
        match self.kind {
            Fill::Linear => Brush::linear(self.angle, stops),
            Fill::Radial => Brush::radial([self.x / 100., self.y / 100.], [self.radius / 100.; 2], stops),
            _ => return None,
        }
        .ok()
    }
    fn paint(&self) -> Paint {
        let center = [self.x / 100., self.y / 100.];
        let stops = self.sorted().into_iter().map(|s| GradientStop::new(s.at / 100., rgba(s.rgba()))).collect();
        let gradient = match self.kind {
            Fill::Solid => return self.stops[0].rgba().into(),
            Fill::Linear => Gradient::linear(self.angle, stops),
            Fill::Radial => Gradient::radial(center, [self.radius / 100.; 2], stops),
            Fill::Diamond => Gradient::diamond(center, [self.radius / 100.; 2], self.angle, stops),
            Fill::Conic => Gradient::conic(center, self.angle, stops),
        };
        match gradient {
            Ok(g) => Arc::new(g).into(),
            Err(_) => self.stops[0].rgba().into(),
        }
    }
}
// The Rust example includes this same painter for custom dashes and rings.
include!("stroke.rs");
struct Guide(u32, [f32; 4]);
impl BoxPainter for Guide {
    fn paint(&self, a: &PaintedBox, w: &mut Window, _: &mut App) {
        let [left, top, right, bottom] = self.1.map(px);
        let b = a.bounds;
        let bounds = gpui::Bounds::new(
            b.origin - point(left, top),
            gpui::size(b.size.width + left + right, b.size.height + top + bottom),
        );
        w.paint_quad(gpui::quad(
            bounds,
            px(0.),
            gpui::transparent_black(),
            px(1.),
            rgb(self.0),
            gpui::BorderStyle::Dashed,
        ));
    }
}
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Guides {
    pub face: bool,
    pub hit: bool,
    pub extent: bool,
}
pub const GUIDE_COLORS: [u32; 3] = [0x00a4cd, 0xeb5942, 0x9961ef];

pub struct Preview {
    pub style: Style,
    pub zoom: f32,
    pub state: State,
    pub guides: Guides,
    background: Paint,
    edge: Paint,
    programmable: Vec<ShadowLayer>,
    lettering: Option<Brush>,
    behind: Vec<Painter>,
    above: Vec<Painter>,
    shadows: Vec<BoxShadow>,
}
pub type Demo = Entity<Button<Arc<Preview>>>;
impl Preview {
    pub fn new(style: Style, state: State, guides: Guides, program: &Programs) -> Arc<Self> {
        Self::zoomed(style, state, guides, program, 1.)
    }
    pub fn zoomed(original: Style, state: State, guides: Guides, program: &Programs, zoom: f32) -> Arc<Self> {
        // Resolve lengths for rendering only. Diagnostics and code export use the unscaled style.
        let mut style = std::borrow::Cow::Borrowed(&original);
        if zoom != 1. {
            let s = style.to_mut();
            for l in &mut s.layers {
                l.x *= zoom;
                l.y *= zoom;
                l.blur *= zoom;
                l.spread *= zoom;
            }
            for length in [&mut s.width, &mut s.dash, &mut s.gap, &mut s.ring_width, &mut s.ring_gap, &mut s.softness] {
                *length *= zoom;
            }
            // The backdrop shader accepts at most 32 logical pixels.
            s.frost = (s.frost * zoom).min(32.);
        }
        let mut above = Vec::new();
        let mut behind = Vec::new();
        if style.frost > 0.
            && let Ok(blur) = BackdropBlur::new(px(style.frost))
        {
            behind.push(blur.into());
        }
        let programmable = style
            .layers
            .iter()
            .filter(|l| l.enabled && style.shader)
            .filter_map(|l| program.shadow.layer(l.shader_style()).ok())
            .collect();
        let shadows = style
            .layers
            .iter()
            .filter(|l| l.enabled && !style.shader)
            .map(|l| BoxShadow {
                color: l.rgba(),
                offset: point(px(l.x), px(l.y)),
                blur_radius: px(l.blur),
                spread_radius: px(l.spread),
                inset: l.inset,
            })
            .collect();
        // Stroke the resolved outline rather than changing layout border widths.
        if style.border == Border::Dashed {
            above.push(
                Stroke {
                    paint: style.edge.paint(),
                    width: style.width,
                    offset: -style.width / 2.,
                    dash: Some([style.dash, style.gap]),
                }
                .into(),
            );
        }
        if style.illuminated {
            let highlight = AnimatedBorderStyle {
                width: px(style.width),
                track: [0.; 4],
                highlights: [0, 1].map(|i| rgba(style.lights.stops[i].rgba())),
                softness: px(style.softness),
                trail: style.trail / 100.,
            };
            if style.animated {
                if let Ok(looping) = BorderLoop::new(&program.border, highlight, Duration::from_secs_f32(style.period))
                {
                    use xgpui_curve::func::Easing;
                    let easing = [Easing::Linear, Easing::EASE_IN_OUT, Easing::EASE_IN, Easing::EASE_OUT];
                    above.push(looping.easing(easing[style.easing].clone()).paused(style.paused).into());
                }
            } else if let Ok(frame) = program.border.layer(highlight, 0.) {
                above.push(frame.into());
            }
        }
        if style.show_ring || state == State::Focus {
            above.push(
                Stroke {
                    width: style.ring_width,
                    offset: style.ring_gap + style.ring_width / 2.,
                    paint: style.ring.paint(),
                    dash: None,
                }
                .into(),
            );
        }
        if guides.face {
            above.push(Stroke { width: 1., offset: -0.5, paint: rgb(GUIDE_COLORS[0]).into(), dash: None }.into());
        }
        if guides.extent {
            above.push(Guide(GUIDE_COLORS[2], style.projection()).into());
        }
        Arc::new(Self {
            edge: style.edge.paint(),
            programmable,
            lettering: style.lettering.brush(),
            behind,
            background: style.face.paint(),
            style: original,
            zoom,
            state,
            guides,
            above,
            shadows,
        })
    }
}

pub fn builder(id: &str, look: &Look, data: Arc<Preview>, label: language::MessageFn) -> ButtonBuilder<Arc<Preview>> {
    // Keep the SDK focus reservation. A single contour on the face replaces
    // the template ring so changing the corner radius also changes the cue.
    use xgpui_luma::style::lss::{Color, Overrides, PartId, Prop};
    let clear = xgpui_luma::style::lss_color(gpui::transparent_black());
    let template = look
        .button_template::<Arc<Preview>>()
        .with_overrides(&Overrides::new().set(PartId::ROOT, Prop::<Color>::new("focus_border"), clear))
        .with_modifier(|face, m| {
            let d = &m.data;
            let s = &d.style;
            let mut above = d.above.clone();
            if m.state.focused && !m.state.disabled {
                // Solid experimental rings are also shown when pinned. Real keyboard
                // focus adds a contrasting dash along that same contour.
                let paint = if s.ring.stops[0].rgba().l > 0.55 {
                    gpui::black()
                } else {
                    gpui::white()
                };
                above.push(
                    Stroke {
                        width: 2. * d.zoom,
                        offset: (s.ring_gap + s.ring_width / 2.) * d.zoom,
                        paint: if s.show_ring { paint.into() } else { s.ring.paint() },
                        dash: Some([4. * d.zoom, 3. * d.zoom]),
                    }
                    .into(),
                );
            }
            let mut face = face;
            // The SDK face sets these from the active look in logical pixels.
            let text = face.text_style();
            if let Some(gpui::AbsoluteLength::Pixels(size)) = &mut text.font_size {
                *size *= d.zoom;
            }
            if let Some(gpui::DefiniteLength::Absolute(gpui::AbsoluteLength::Pixels(height))) = &mut text.line_height {
                *height *= d.zoom;
            }
            let mut face = face
                .flex_shrink_0()
                .h(px(s.height * d.zoom))
                .p_0()
                .rounded(px(s.radius * d.zoom))
                .border_0()
                .bg(gpui::transparent_black())
                .paint_behind(d.behind.clone())
                .paint_above(above);
            if !s.shader && s.smooth() == 0. {
                face = face.background_paint(d.background.clone()).shadow(d.shadows.clone());
            }
            // Keep stroke widths out of the SDK measurement and hit target.
            if matches!(s.border, Border::Solid | Border::Gradient) {
                if s.smooth() > 0. {
                    face = face.child(
                        painted()
                            .absolute()
                            .inset_0()
                            .rounded(px(s.radius * d.zoom))
                            .corner_smoothing(s.smooth())
                            .border(px(s.width * d.zoom))
                            .border_paint(d.edge.clone()),
                    );
                } else {
                    face = face.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(s.radius * d.zoom))
                            .border(px(s.width * d.zoom))
                            .border_paint(d.edge.clone()),
                    );
                }
            }
            face
        });
    Button::new(id.to_owned())
        .typed(data)
        .template(Arc::new(template))
        .without_elevation()
        .with_template_modifier(|root, m| {
            let id = m.id.clone();
            root.debug_selector(move || format!("{id}-hit"))
                .when(m.data.guides.hit, |v| v.paint_above(vec![Guide(GUIDE_COLORS[1], [0.; 4]).into()]))
        })
        .content(move |model, _| {
            let d = &model.data;
            let s = &d.style;
            let mut surface = painted()
                .flex()
                .items_center()
                .justify_center()
                .h(px(s.height * d.zoom))
                .px(px(s.padding * d.zoom))
                .text_color(s.foreground.unwrap_or_else(gpui::white));
            // Painted owns the exact content box for continuous corners and SDF shadows.
            if s.shader || s.smooth() > 0. {
                surface = surface
                    .rounded(px(s.radius * d.zoom))
                    .corner_smoothing(s.smooth())
                    .bg_paint(d.background.clone())
                    .shadow(d.shadows.clone());
                for layer in &d.programmable {
                    surface = surface.shadow_paint(layer.clone());
                }
            }
            if let Some(brush) = &d.lettering {
                surface = surface.text_brush(brush.clone());
            }
            surface.child(language::label(label))
        })
        .aria_label(language::text(label))
}

#[cfg(all(test, feature = "test-support"))]
#[test]
fn paint_resources_are_valid_for_every_preset() {
    let look = crate::theme::default_look();
    let programs = Programs::new().unwrap();
    for index in 0..PRESETS.len() {
        let s = Design::new(index).resolve(&look, State::Default);
        let preview = Preview::new(s.clone(), State::Default, Guides::default(), &programs);
        assert_eq!(preview.lettering.is_some(), s.lettering.kind != Fill::Solid);
        assert_eq!(preview.behind.len(), usize::from(s.frost > 0.));
        assert_eq!(preview.programmable.len() + preview.shadows.len(), s.layers.len());
        if s.illuminated {
            assert!(!preview.above.is_empty());
        }
        for layer in s.layers {
            let settings = layer.shader_style();
            assert!(settings.stops.windows(2).all(|p| p[0].position <= p[1].position));
            assert_eq!(settings.inset, layer.inset);
            programs.shadow.layer(settings).unwrap();
        }
    }
}

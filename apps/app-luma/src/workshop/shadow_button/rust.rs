//! Export one resolved appearance using only public GPUI, Luma and shader APIs.
use super::*;
use button::rgba;
use std::fmt::Write;

fn color(c: Hsla) -> String {
    format!("hsla({:?}, {:?}, {:?}, {:?})", c.h, c.s, c.l, c.a)
}

impl Ink {
    fn expression(&self, brush: bool) -> String {
        if self.kind == Fill::Solid {
            return format!("Paint::from({})", color(self.stops[0].rgba()));
        }
        let center = [self.x / 100., self.y / 100.];
        let radius = [self.radius / 100.; 2];
        let angle = self.angle;
        let args = match self.kind {
            Fill::Linear => format!("linear({angle:?}"),
            Fill::Radial => format!("radial({center:?}, {radius:?}"),
            Fill::Conic => format!("conic({center:?}, {angle:?}"),
            Fill::Diamond => format!("diamond({center:?}, {radius:?}, {angle:?}"),
            Fill::Solid => unreachable!(),
        };
        let name = if brush { "Brush" } else { "Gradient" };
        let mut expr = format!("{name}::{args}, vec![\n");
        for stop in self.sorted() {
            writeln!(expr, "        {name}Stop::new({:?}, {:?}),", stop.at / 100., rgba(stop.rgba())).unwrap();
        }
        expr.push_str("    ])?");
        if brush {
            expr
        } else {
            format!("Paint::from(Arc::new({expr}))")
        }
    }
}

impl Style {
    fn write_layers(&self, out: &mut String) {
        if self.shader {
            out.push_str("    let shader = ShadowPainter::new()?;\n");
        }
        for (i, l) in self.layers.iter().filter(|l| l.enabled).enumerate() {
            if self.shader {
                let spec = l.shader_style();
                writeln!(out, "    let layer_{i} = shader.layer(ShadowStyle {{\n        stops: vec![").unwrap();
                for stop in spec.stops {
                    writeln!(out, "            ShadowStop::new({:?}, {:?}),", stop.position, stop.color).unwrap();
                }
                writeln!(out, "        ],\n        angle: {:?}, falloff: {:?},", spec.angle, spec.falloff).unwrap();
            } else {
                writeln!(out, "    let layer_{i} = BoxShadow {{\n        color: {},", color(l.rgba())).unwrap();
            }
            writeln!(out, "        offset: point(px({:?}), px({:?})),", l.x, l.y).unwrap();
            writeln!(out, "        blur_radius: px({:?}), spread_radius: px({:?}),", l.blur, l.spread).unwrap();
            writeln!(out, "        inset: {},", l.inset).unwrap();
            out.push_str(if self.shader { "    })?;\n" } else { "    };\n" });
        }
    }

    fn write_light(&self, out: &mut String) {
        let [a, b] = [0, 1].map(|i| rgba(self.lights.stops[i].rgba()));
        writeln!(
            out,
            "    let border = AnimatedBorder::new()?;
    let light = AnimatedBorderStyle {{
        width: px({:?}), softness: px({:?}),
        track: [0.; 4], trail: {:?},
        highlights: [
            {a:?},
            {b:?},
        ],
    }};",
            self.width,
            self.softness,
            self.trail / 100.
        )
        .unwrap();
        if self.animated {
            let easing = ["Linear", "EASE_IN_OUT", "EASE_IN", "EASE_OUT"][self.easing];
            writeln!(
                out,
                "    let period = std::time::Duration::from_secs_f32({:?});
    let light = BorderLoop::new(&border, light, period)?
        .easing(xgpui_curve::func::Easing::{easing})
        .paused({});",
                self.period, self.paused
            )
            .unwrap();
        } else {
            out.push_str("    let light = border.layer(light, 0.)?;\n");
        }
    }

    pub(super) fn rust(&self, state: State, label: &str) -> String {
        let mut out = format!(
            "// {state:?} appearance · xgpui 10.1 + xgpui-luma 1.1
// xgpui-shader 0.12 with portable-shaders
// Construct once in the view, then attach on_activate and spawn:
// let button = sample_button(\"demo\", look.button_template())?.spawn(cx);
use std::sync::Arc;
use gpui::{{prelude::*, hsla, px}};
use xgpui_luma::controls::button::{{
    Button, ButtonBuilder, HasPresenter, StyledButtonTemplate,
}};
use xgpui_shader::{{painted, Paint}};
"
        );
        let surface = self.shader || self.smooth() > 0.;
        let edge = matches!(self.border, Border::Solid | Border::Gradient);
        let dashed = self.border == Border::Dashed;
        let ring = self.show_ring || state == State::Focus;
        let text = self.lettering.kind != Fill::Solid;
        let count = self.layers.iter().filter(|l| l.enabled).count();
        if !surface || self.frost > 0. || dashed || ring || self.illuminated || edge && self.smooth() == 0. {
            out.push_str("use xgpui_shader::BoxStyles;\n");
        }
        if self.face.kind != Fill::Solid
            || (edge || dashed) && self.edge.kind != Fill::Solid
            || ring && self.ring.kind != Fill::Solid
        {
            out.push_str("use xgpui_shader::{Gradient, GradientStop};\n");
        }
        if text {
            out.push_str("use xgpui_shader::{Brush, BrushStop};\n");
        }
        if count > 0 {
            out.push_str(if self.shader {
                "use gpui::point;\nuse xgpui_shader::instanced::{ShadowPainter, ShadowStyle, ShadowStop};\n"
            } else {
                "use gpui::{point, BoxShadow};\n"
            });
        }
        if self.illuminated {
            out.push_str("use xgpui_shader::instanced::{AnimatedBorder, AnimatedBorderStyle};\n");
            if self.animated {
                out.push_str("use xgpui_shader::BorderLoop;\n");
            }
        }
        if dashed || ring {
            out.push_str(
                "use gpui::{App, BoxPainter, PaintedBox, PathBuilder, Window};\nuse xgpui_shader::WindowPaintExt;\n",
            );
        }
        writeln!(
            out,
            "
pub fn sample_button(
    id: &'static str,
    template: StyledButtonTemplate<()>,
) -> anyhow::Result<ButtonBuilder> {{
    let label = {label:?};
    let height = px({:?});
    let radius = px({:?});
    let fill = {};",
            self.height,
            self.radius,
            self.face.expression(false)
        )
        .unwrap();
        if edge || dashed {
            writeln!(out, "    let edge = {};", self.edge.expression(false)).unwrap();
        }
        if ring {
            writeln!(out, "    let ring = {};", self.ring.expression(false)).unwrap();
        }
        if text {
            writeln!(out, "    let letters = {};", self.lettering.expression(true)).unwrap();
        }
        if self.frost > 0. {
            writeln!(out, "    let blur = xgpui_shader::BackdropBlur::new(px({:?}))?;", self.frost).unwrap();
        }
        if count > 0 {
            self.write_layers(&mut out);
        }
        if self.illuminated {
            self.write_light(&mut out);
        }
        let shadows = if !self.shader && count > 0 {
            let layers = (0..count).map(|i| format!("layer_{i}.clone()")).collect::<Vec<_>>().join(", ");
            format!("\n            .shadow(vec![{layers}])")
        } else {
            String::new()
        };
        out.push_str(
            "
    let template = template.with_modifier(move |face, _| {
        face.h(height).p_0().rounded(radius).border_0()
            .bg(gpui::transparent_black())",
        );
        if self.frost > 0. {
            out.push_str("\n            .paint_behind(vec![blur.clone().into()])");
        }
        if !surface {
            out.push_str("\n            .background_paint(fill.clone())");
            out.push_str(&shadows);
        }
        if edge {
            let base = if self.smooth() > 0. {
                format!("painted().corner_smoothing({:?})", self.smooth())
            } else {
                "gpui::div()".into()
            };
            write!(
                out,
                "
            .child({base}
                .absolute().inset_0().rounded(radius)
                .border(px({:?})).border_paint(edge.clone()))",
                self.width
            )
            .unwrap();
        }
        if dashed || ring || self.illuminated {
            out.push_str("\n            .paint_above(vec![\n");
            if dashed {
                writeln!(
                    out,
                    "                Stroke {{
                    paint: edge.clone(), width: {:?},
                    offset: {:?}, dash: Some([{:?}, {:?}]),
                }}.into(),",
                    self.width,
                    -self.width / 2.,
                    self.dash,
                    self.gap
                )
                .unwrap();
            }
            if self.illuminated {
                out.push_str("                light.clone().into(),\n");
            }
            if ring {
                writeln!(
                    out,
                    "                Stroke {{
                    paint: ring.clone(), width: {:?},
                    offset: {:?}, dash: None,
                }}.into(),",
                    self.ring_width,
                    self.ring_gap + self.ring_width / 2.
                )
                .unwrap();
            }
            out.push_str("            ])");
        }
        write!(
            out,
            "
    }});
    Ok(Button::new(id)
        .template(Arc::new(template))
        .without_elevation()
        .enabled({})
        .aria_label(label)
        .content(move |_, _| {{
            painted().flex().items_center().justify_center()
                .h(height).px(px({:?}))
                .text_color({})",
            state != State::Disabled,
            self.padding,
            color(self.foreground.unwrap_or_else(gpui::white))
        )
        .unwrap();
        if surface {
            write!(
                out,
                "\n                .rounded(radius).corner_smoothing({:?})\n                .bg_paint(fill.clone())",
                self.smooth()
            )
            .unwrap();
            out.push_str(&shadows.replace("\n            .", "\n                ."));
            if self.shader {
                for i in 0..count {
                    write!(out, "\n                .shadow_paint(layer_{i}.clone())").unwrap();
                }
            }
        }
        if text {
            out.push_str("\n                .text_brush(letters.clone())");
        }
        out.push_str("\n                .child(label)\n        }))\n}\n");
        if dashed || ring {
            out.push('\n');
            out.push_str(include_str!("stroke.rs"));
        }
        out
    }
}

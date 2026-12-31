use super::*;
fn color(c: Hsla) -> String {
    format!("rgba({}, {})", format_rgb_triplet(c), number(c.a))
}
fn number(n: f32) -> String {
    format!("{n:.3}").trim_end_matches('0').trim_end_matches('.').to_string()
}
impl Ink {
    fn css(&self) -> String {
        let name = match self.kind {
            Fill::Solid => return color(self.stops[0].rgba()),
            Fill::Linear => format!("linear-gradient({}deg", self.angle),
            Fill::Radial => {
                format!("radial-gradient(ellipse {}% {}% at {}% {}%", self.radius, self.radius, self.x, self.y)
            }
            Fill::Diamond => return color(self.sorted()[0].rgba()),
            Fill::Conic => format!("conic-gradient(from {}deg at {}% {}%", self.angle, self.x, self.y),
        };
        let stops = self
            .sorted()
            .into_iter()
            .map(|stop| format!("{} {}%", color(stop.rgba()), stop.at))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{name}, {stops})")
    }
}
impl Style {
    pub fn diagnostics(&self) -> String {
        let mut rows = vec![format!(
            "{} · {:?}",
            if self.shader || self.smooth() > 0. {
                "Painted::bg_paint"
            } else {
                "BoxStyles::background_paint"
            },
            self.face.kind
        )];
        if self.frost > 0. {
            rows.push(format!("BackdropBlur · {}px", self.frost));
        }
        if self.smooth() > 0. {
            rows.push(format!("Painted::corner_smoothing · {}%", self.smoothing));
        }
        if self.lettering.kind != Fill::Solid {
            rows.push(format!("Brush::{:?} · text_brush", self.lettering.kind));
        }
        for (i, l) in self.layers.iter().enumerate().filter(|(_, l)| l.enabled) {
            let kind = if l.inset { "inset" } else { "outset" };
            rows.push(if self.shader {
                format!("#{} ShadowPainter · {kind} · {}× · {:?}", i + 1, l.falloff, l.gradient.kind)
            } else {
                format!("#{} BoxShadow · {kind}", i + 1)
            });
        }
        match self.border {
            Border::None => {}
            Border::Dashed => rows.push("PathBuilder · dash_array".into()),
            _ => rows.push(format!("border_paint · {:?}", self.edge.kind)),
        }
        if self.show_ring {
            rows.push(format!("PaintedBox::trace · {:?}", self.ring.kind));
        }
        if self.illuminated {
            rows.push(if self.animated {
                format!("BorderLoop · {}s", self.period)
            } else {
                "AnimatedBorder · layer(0)".into()
            });
        }
        rows.join("\n")
    }
    pub fn css(&self, state: State) -> String {
        let mut lines = vec![
            format!("background: {};", self.face.css()),
            format!("color: {};", color(self.foreground.unwrap_or_else(gpui::white))),
            format!("height: {}px; padding: 0 {}px;", self.height, self.padding),
            format!("border-radius: {}px;", self.radius),
        ];
        if self.frost > 0. {
            lines.push(format!("backdrop-filter: blur({}px);", self.frost));
        }
        if self.smooth() > 0. {
            lines.push("/* circular radius approximates continuous corners */".into());
        }
        if self.lettering.kind != Fill::Solid {
            lines.push(format!(
                "/* label only: background: {}; background-clip: text; color: transparent; */",
                self.lettering.css()
            ));
        }
        if self.shader {
            lines.push("/* SDF falloff approximated; gradient shadows use one color */".into());
        }
        if self.face.kind == Fill::Diamond || self.edge.kind == Fill::Diamond {
            lines.push("/* diamond gradient uses first stop */".into());
        }
        if self.border == Border::None {
            lines.push("border: none;".into());
        } else {
            let kind = if self.border == Border::Dashed {
                "dashed"
            } else {
                "solid"
            };
            lines.push(format!("border: {}px {kind} {};", self.width, color(self.edge.stops[0].rgba())));
            if self.edge.kind != Fill::Solid {
                lines.push(format!("border-image: {} 1; /* rounded corners differ */", self.edge.css()));
            }
            if self.border == Border::Dashed {
                lines.push(format!("/* custom dash {}px / gap {}px */", self.dash, self.gap));
            }
        }
        if self.show_ring || state == State::Focus {
            lines.push(format!(
                "outline: {}px solid {};\noutline-offset: {}px;",
                self.ring_width,
                color(self.ring.stops[0].rgba()),
                self.ring_gap
            ));
            if self.ring.kind != Fill::Solid {
                lines.push("/* gradient outline uses first stop */".into());
            }
        }
        // GPUI paints back to front, CSS lists the frontmost layer first.
        let layers = self
            .layers
            .iter()
            .rev()
            .filter(|l| l.enabled)
            .map(|l| {
                format!(
                    "{}{}px {}px {}px {}px {}",
                    if l.inset { "inset " } else { "" },
                    number(l.x),
                    number(l.y),
                    l.blur,
                    l.spread,
                    color(if self.shader && l.gradient.kind == Fill::Linear {
                        let mut c = l.gradient.sorted()[0].rgba();
                        c.a *= l.opacity / 100.;
                        c
                    } else {
                        l.rgba()
                    })
                )
            })
            .collect::<Vec<_>>();
        lines.push(format!(
            "box-shadow: {};",
            if layers.is_empty() {
                "none".into()
            } else {
                layers.join(",\n  ")
            }
        ));
        if self.illuminated {
            lines.push("/* shader highlight omitted */".into());
        }
        lines.join("\n")
    }
}

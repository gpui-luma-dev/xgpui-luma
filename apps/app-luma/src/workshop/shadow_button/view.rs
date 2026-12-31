use super::*;
use xgpui_shader::BoxStyles;
use gpui::{Div, FontWeight, rgb};
use xgpui_luma::infra::ElementExt;
use super::super::sample_layout::{centered_ruled_background, page};

fn row() -> Div {
    div().flex().flex_wrap().items_center().gap_2().min_w_0()
}
fn column() -> Div {
    div().flex().flex_col().min_w_0().gap_3().flex_shrink_0()
}
fn names(constructors: &[MessageFn], cx: &App) -> Vec<String> {
    constructors.iter().map(|message| cx.tr_message(message()).to_string()).collect()
}
impl ShadowButtonSample {
    fn sync_controls(&mut self, cx: &mut Context<Self>) {
        let s = self.design.source();
        let ink = s.ink(self.section, self.layer);
        let mut states = names(&[msg_appearance_live], cx);
        states.extend(names(&STATE_NAMES, cx));
        let sync = |key, items, i, cx: &mut App| self.choices[&key].sync(items, i, cx);
        sync(Pick::State, states, self.design.pin.map_or(0, |p| 1 + p as usize), cx);
        sync(
            Pick::Section,
            names(
                &[
                    msg_appearance_elevation,
                    msg_appearance_face,
                    msg_appearance_border,
                    msg_appearance_ring,
                    msg_appearance_geometry,
                    msg_appearance_motion,
                    msg_appearance_text,
                ],
                cx,
            ),
            self.section as usize,
            cx,
        );
        sync(
            Pick::Compare,
            names(&[msg_appearance_none, msg_appearance_baseline, msg_appearance_engine], cx),
            self.comparison as usize,
            cx,
        );
        sync(
            Pick::Group,
            names(
                &[
                    msg_appearance_all,
                    msg_appearance_classicset,
                    msg_appearance_chroma,
                    msg_appearance_glass,
                    msg_appearance_neons,
                    msg_appearance_finish,
                ],
                cx,
            ),
            self.group,
            cx,
        );
        sync(
            Pick::Ease,
            names(
                &[msg_appearance_linear, msg_appearance_inout, msg_appearance_accelerate, msg_appearance_decelerate],
                cx,
            ),
            s.easing,
            cx,
        );
        sync(
            Pick::Stage,
            names(&[msg_appearance_auto, msg_appearance_light, msg_appearance_dark, msg_appearance_spectrum], cx),
            self.stage,
            cx,
        );
        sync(
            Pick::Layer,
            s.layers
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let suffix = if l.inset {
                        msg_appearance_inset
                    } else {
                        msg_appearance_elevation
                    };
                    format!("{} · {}", i + 1, cx.tr_message(suffix()))
                })
                .collect(),
            self.layer,
            cx,
        );
        sync(
            Pick::Fill,
            names(
                &[
                    msg_appearance_solid,
                    msg_appearance_linear,
                    msg_appearance_radial,
                    msg_appearance_conic,
                    msg_appearance_diamond,
                ][..if self.section == Section::Text { 3 } else { 5 }],
                cx,
            ),
            ink.kind as usize,
            cx,
        );
        sync(
            Pick::Border,
            names(&[msg_appearance_none, msg_appearance_solid, msg_appearance_gradient, msg_appearance_dashed], cx),
            s.border as usize,
            cx,
        );
        sync(
            Pick::Stop,
            ink.stops.iter().enumerate().map(|(i, stop)| format!("{} · {}%", i + 1, stop.at)).collect(),
            self.stop,
            cx,
        );
        let layer = s.layers.get(self.layer);
        for (key, on) in [
            (Flag::Rust, self.show_rust),
            (Flag::Shader, s.shader),
            (Flag::Ramp, layer.is_some_and(|l| l.gradient.kind == Fill::Linear)),
            (Flag::Face, self.guides.face),
            (Flag::Hit, self.guides.hit),
            (Flag::Extent, self.guides.extent),
            (Flag::Override, self.design.overridden()),
            (Flag::Enabled, layer.is_some_and(|l| l.enabled)),
            (Flag::Inset, layer.is_some_and(|l| l.inset)),
            (Flag::Ring, s.show_ring),
            (Flag::Highlight, s.illuminated),
            (Flag::Animate, s.animated),
            (Flag::Pause, s.paused),
        ] {
            let switch = &self.flags[&key];
            if *switch.read(cx).data() != on {
                switch.update(cx, |v, cx| v.set_data(on, cx));
            }
        }
        for (field, ..) in FIELDS {
            if let Some(&mut value) = self.target(field) {
                let slider = &self.sliders[&field];
                if (slider.read(cx).value() - value).abs() > 0.001 {
                    slider.update(cx, |v, cx| v.set_value(value, cx));
                }
            }
        }
    }
    fn heading(&self, label: MessageFn) -> Div {
        div()
            .typography_style(self.look.typography_scale(TextSize::Sm))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.look.chrome().title_text)
            .child(language::label(label))
    }
    fn note(&self, label: MessageFn) -> Div {
        div()
            .typography_style(self.look.typography_scale(TextSize::Xs))
            .text_color(self.look.chrome().muted_text)
            .child(language::label(label))
    }
    fn section(&self) -> Div {
        let c = self.look.chrome();
        column()
            .w_full()
            .rounded(px(self.look.radii().large))
            .border_1()
            .border_color(c.border)
            .bg(c.panel_background)
            .p_4()
    }
    fn numbers(&self, fields: &[Field], cx: &App) -> Div {
        column().children(fields.iter().map(|f| {
            let (_, label, _, _, unit) = FIELDS[*f as usize];
            let slider = &self.sliders[f];
            let value = slider.read(cx).value();
            let display = if *f == Falloff {
                format!("{value:.2}×")
            } else if *f == Period {
                format!("{value:.1} s")
            } else {
                format!("{value:.0}{unit}")
            };
            column()
                .gap_1()
                .child(
                    row().justify_between().child(language::label(label)).child(
                        div()
                            .font_family(crate::theme::MONO_FAMILY)
                            .text_color(self.look.chrome().title_text)
                            .child(display),
                    ),
                )
                .child(slider.clone())
        }))
    }
    fn color_editor(&self, text: bool, swatch: Hsla) -> Div {
        let (field, valid, title) = if text {
            (&self.foreground, self.text_valid, msg_appearance_foreground as MessageFn)
        } else {
            (&self.color_field, self.color_valid, msg_appearance_color as MessageFn)
        };
        column()
            .gap_1()
            .child(self.note(title))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div().size(px(26.)).rounded_md().border_1().border_color(self.look.chrome().border).bg(swatch),
                    )
                    .child(div().flex_1().min_w_0().child(field.clone())),
            )
            .when(!valid, |v| v.child(self.note(msg_wsc_shadow_color_invalid).text_color(rgb(0xe35449))))
    }
    fn inspector(&self, cx: &App) -> Div {
        let source = self.design.source();
        let spec = source.resolve(&self.look, State::Default, false);
        let choice = |key| self.choices[&key].clone();
        let flag = |key| self.flags[&key].clone();
        let action = |key| self.actions[&key].clone();
        let mut body = column()
            .gap_4()
            .child(row().justify_between().child(choice(Pick::Section)).child(action(Action::Reset)));
        if self.design.pin.is_some() && self.section != Section::Geometry {
            body = body.child(flag(Flag::Override));
        }
        match self.section {
            Section::Elevation => {
                let n = spec.layers.len();
                body = body.child(flag(Flag::Shader));
                body = body.child(row().when(n > 0, |v| v.child(choice(Pick::Layer))).child(action(Action::Add)));
                if let Some(l) = spec.layers.get(self.layer) {
                    body = body
                        .child(row().child(flag(Flag::Enabled)).child(flag(Flag::Inset)))
                        .child(self.numbers(&[X, Y, Blur, Spread, Opacity], cx))
                        .when(spec.shader, |v| v.child(self.numbers(&[Falloff], cx)).child(flag(Flag::Ramp)))
                        .child(if spec.shader && l.gradient.kind == Fill::Linear {
                            column()
                                .child(choice(Pick::Stop))
                                .child(
                                    row()
                                        .when(l.gradient.stops.len() < 4, |v| v.child(action(Action::AddStop)))
                                        .when(l.gradient.stops.len() > 2, |v| v.child(action(Action::RemoveStop))),
                                )
                                .child(self.color_editor(false, l.gradient.stops[self.stop].rgba()))
                                .child(self.numbers(&[Position, Alpha, Angle], cx))
                        } else {
                            self.color_editor(false, l.rgba())
                        })
                        .child(self.note(msg_appearance_help))
                        .child(
                            row()
                                .child(action(Action::Duplicate))
                                .child(action(Action::Remove))
                                .when(self.layer > 0, |v| v.child(action(Action::Backward)))
                                .when(self.layer + 1 < n, |v| v.child(action(Action::Forward))),
                        );
                }
            }
            Section::Geometry => {
                body = body
                    .child(self.numbers(&[Height, Padding, Corner, Smooth], cx))
                    .child(self.note(msg_appearance_shared))
                    .when(spec.smoothing > 0. && spec.smooth() == 0., |v| v.child(self.note(msg_appearance_circular)))
            }
            Section::Motion => {
                body = body.child(flag(Flag::Highlight));
                if spec.illuminated {
                    body = body
                        .child(flag(Flag::Animate))
                        .child(self.numbers(&[Width, Softness, Trail], cx))
                        .child(self.heading(msg_appearance_lights))
                        .child(choice(Pick::Stop))
                        .child(self.color_editor(false, spec.lights.stops[self.stop].rgba()))
                        .child(self.numbers(&[Alpha], cx));
                    if spec.animated {
                        body =
                            body.child(flag(Flag::Pause)).child(choice(Pick::Ease)).child(self.numbers(&[Period], cx));
                    }
                }
                if cx.reduce_motion() {
                    body = body.child(self.note(msg_appearance_reduced));
                }
            }
            section => {
                let ink = spec.ink(section, self.layer);
                if section == Section::Face {
                    body = body.child(self.numbers(&[Frost], cx));
                }
                if section == Section::Border {
                    body = body.child(choice(Pick::Border));
                    if spec.border == Border::None {
                        return body;
                    }
                    body = body.child(self.numbers(&[Width], cx));
                    if spec.border == Border::Dashed {
                        body = body.child(self.numbers(&[Dash, Gap], cx));
                    }
                }
                if section == Section::Ring {
                    body = body.child(flag(Flag::Ring)).child(self.numbers(&[Width, Gap], cx));
                }
                if section != Section::Border || spec.border != Border::Solid {
                    body = body.child(choice(Pick::Fill));
                }
                if section == Section::Text && ink.kind == Fill::Solid {
                    return body
                        .child(self.color_editor(true, spec.foreground.unwrap()))
                        .child(self.note(msg_appearance_help));
                }
                if ink.kind != Fill::Solid {
                    body = body
                        .child(
                            row()
                                .child(choice(Pick::Stop))
                                .when(ink.stops.len() < section.limit(), |v| v.child(action(Action::Add)))
                                .when(ink.stops.len() > 2, |v| v.child(action(Action::Remove))),
                        )
                        .child(self.numbers(&[Position], cx));
                }
                body =
                    body.child(self.color_editor(false, ink.stops[self.stop].rgba())).child(self.numbers(&[Alpha], cx));
                let geometry: &[Field] = match ink.kind {
                    Fill::Solid => &[],
                    Fill::Linear => &[Angle],
                    Fill::Radial => &[CenterX, CenterY, Radius],
                    Fill::Conic => &[Angle, CenterX, CenterY],
                    Fill::Diamond => &[Angle, CenterX, CenterY, Radius],
                };
                if !geometry.is_empty() {
                    body = body.child(self.numbers(geometry, cx));
                }
                if section == Section::Face && spec.lettering.kind == Fill::Solid {
                    body = body.child(self.color_editor(true, spec.foreground.unwrap()));
                }
                body = body.child(self.note(msg_appearance_help));
            }
        }
        body
    }
    fn stage(&self, narrow: bool, short: bool, state: State, cx: &Context<Self>) -> Div {
        let chrome = self.look.chrome();
        let bg = match self.stage {
            1 => rgb(0xf1f3f7).into(),
            2 => rgb(0x20232b).into(),
            3 => rgb(0x182543).into(),
            _ => chrome.content_background,
        };
        let button = |demo: &Demo, title, index| {
            column()
                .gap_2()
                .flex_1()
                .items_center()
                .justify_center()
                .h_full()
                .min_h_0()
                .child(self.zoom.slot(demo, index))
                .when(self.comparison != Comparison::Off, |v| {
                    v.child(self.note(title).text_color(if bg.l > 0.5 { gpui::black() } else { gpui::white() }))
                })
        };
        let status = if self.design.pin.is_some() {
            msg_appearance_pinned
        } else {
            msg_appearance_live
        };
        let comparing = self.comparison != Comparison::Off;
        let shader = self.demo.read(cx).data().style.shader;
        let (left, right) = match self.comparison {
            Comparison::Shadows if shader => (msg_appearance_native as MessageFn, msg_appearance_shader as MessageFn),
            Comparison::Shadows => (msg_appearance_shader as MessageFn, msg_appearance_native as MessageFn),
            _ => (msg_appearance_baseline as MessageFn, msg_appearance_edited as MessageFn),
        };
        let stage = div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .h(px(if short {
                116.
            } else if narrow {
                164.
            } else {
                220.
            }))
            .bg(bg)
            .border_y_1()
            .border_color(chrome.border)
            .flex()
            .items_center()
            .justify_center()
            .debug_selector(|| "workshop-shadow-stage".into())
            .child(centered_ruled_background(24. * self.zoom.scale, self.zoom.offset(), Some(bg)))
            .when(self.stage == 3, |v| v.child(div().absolute().inset_0().background_paint(self.spectrum.clone())))
            .when(comparing, |v| v.child(button(&self.baseline, left, 1)))
            .child(button(&self.demo, right, 0));
        column().gap_0().child(Self::navigable(stage, cx)).child(
            row()
                .px_4()
                .py_2()
                .justify_between()
                .border_b_1()
                .border_color(chrome.border)
                .child(div().text_color(self.look.chrome().title_text).child(format!(
                    "{} · {}",
                    cx.tr_message(status()),
                    cx.tr_message(STATE_NAMES[state as usize]())
                )))
                .child(self.zoom.toolbar())
                .child(div().text_color(chrome.muted_text).child(cx.tr_message(msg_wsc_shadow_clicks(self.clicks)))),
        )
    }
    fn tools(&self) -> Div {
        row()
            .gap_3()
            .child(self.choices[&Pick::State].clone())
            .child(self.choices[&Pick::Stage].clone())
            .child(self.choices[&Pick::Compare].clone())
            .child(self.flags[&Flag::Rust].clone())
    }
    fn rust_panel(&self, cx: &App) -> Div {
        let data = self.demo.read(cx).data();
        let chrome = self.look.chrome();
        let code = self.rust_source(cx);
        let mut highlights = Vec::new();
        let mut offset = 0;
        for line in code.split_inclusive('\n') {
            let comment = line.trim_start().starts_with("//");
            let len = if comment {
                line.trim_end().len()
            } else if line.starts_with("use ") {
                3
            } else if line.starts_with("pub fn ") {
                6
            } else {
                0
            };
            if len > 0 {
                let color = if comment {
                    chrome.muted_text
                } else {
                    self.look.accent(11)
                };
                highlights
                    .push((offset..offset + len, gpui::HighlightStyle { color: Some(color), ..Default::default() }));
            }
            offset += line.len();
        }
        self.section()
            .debug_selector(|| "workshop-shadow-rust".into())
            .child(
                row()
                    .justify_between()
                    .child(column().gap_1().child(self.heading(msg_appearance_rust)).child(
                        div().text_color(chrome.muted_text).child(format!(
                            "{} · {}",
                            cx.tr_message(PRESETS[self.design.preset]()),
                            cx.tr_message(STATE_NAMES[data.state as usize]())
                        )),
                    ))
                    .child(self.actions[&Action::CopyRust].clone()),
            )
            .child(self.note(msg_appearance_snapshot))
            .child(
                div()
                    .id("appearance-code")
                    .flex()
                    .w_full()
                    .min_w_0()
                    .overflow_x_scroll()
                    .bg(chrome.content_background)
                    .rounded_md()
                    .p_3()
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .font_family(crate::theme::MONO_FAMILY)
                            .typography_style(self.look.typography_scale(TextSize::Xs))
                            .text_color(chrome.body_text)
                            .child(gpui::StyledText::new(code).with_highlights(highlights)),
                    ),
            )
    }
    fn details(&self, cx: &App) -> Div {
        let chrome = self.look.chrome();
        let data = self.demo.read(cx).data();
        let gallery = row().gap_3().children(
            self.gallery.iter().enumerate().filter(|(i, _)| self.group == 0 || i / 8 + 1 == self.group).map(
                |(i, b)| {
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(125.))
                        .h(px(64.))
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .border_1()
                        .border_color(if self.design.preset == i + 1 {
                            self.look.accent(9)
                        } else {
                            chrome.border
                        })
                        .bg(chrome.content_background)
                        .child(b.clone())
                },
            ),
        );
        let guides =
            row()
                .gap_3()
                .children([Flag::Face, Flag::Hit, Flag::Extent].into_iter().zip(button::GUIDE_COLORS).map(
                    |(key, c)| {
                        row()
                            .gap_1()
                            .child(div().size(px(7.)).rounded_full().bg(rgb(c)))
                            .child(self.flags[&key].clone())
                    },
                ));
        column()
            .gap_4()
            .child(guides)
            .child(
                self.section()
                    .child(
                        row()
                            .justify_between()
                            .child(self.heading(msg_appearance_presets))
                            .child(self.choices[&Pick::Group].clone())
                            .child(self.note(PRESETS[self.design.preset])),
                    )
                    .child(gallery),
            )
            .child(
                self.section()
                    .child(self.heading(msg_appearance_diagnostics))
                    .child(
                        div()
                            .font_family(crate::theme::MONO_FAMILY)
                            .typography_style(self.look.typography_scale(TextSize::Xs))
                            .child(data.style.diagnostics()),
                    )
                    .when(data.style.smoothing > 0. && data.style.smooth() == 0., |v| {
                        v.child(self.note(msg_appearance_circular))
                    }),
            )
            .child(
                self.section()
                    .child(
                        row()
                            .justify_between()
                            .child(self.heading(msg_appearance_css))
                            .child(self.actions[&Action::Copy].clone()),
                    )
                    .child(
                        div()
                            .font_family(crate::theme::MONO_FAMILY)
                            .typography_style(self.look.typography_scale(TextSize::Xs))
                            .text_color(chrome.body_text)
                            .child(data.style.css(data.state)),
                    ),
            )
            .child(self.events.clone())
    }
}
impl Render for ShadowButtonSample {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let live = State::live(self.demo.read(cx).render_model(window).state);
        let state = self.design.pin.unwrap_or(live);
        let resolved = self.design.resolve(&self.look, state);
        let (baseline, baseline_state) = if self.comparison == Comparison::Shadows {
            let mut opposite = resolved.clone();
            opposite.shader = !resolved.shader;
            if !opposite.shader {
                for layer in &mut opposite.layers {
                    if layer.gradient.kind == Fill::Linear {
                        let first = layer.gradient.sorted()[0];
                        layer.color = first.color;
                        layer.opacity *= first.alpha / 100.;
                    }
                }
            }
            (opposite, state)
        } else {
            (Style::preset(self.design.preset).resolve(&self.look, State::Default, true), State::Default)
        };
        if self.baseline.read(cx).is_enabled() == (baseline_state == State::Disabled) {
            self.baseline.update(cx, |b, cx| b.set_enabled(baseline_state != State::Disabled, cx));
        }
        for (button, style, visual, guides) in [
            (&self.demo, resolved, state, self.guides),
            (&self.baseline, baseline, baseline_state, Guides::default()),
        ] {
            let current = button.read(cx).data();
            if current.state != visual
                || current.style != style
                || current.guides != guides
                || current.zoom != self.zoom.scale
            {
                let data = Preview::zoomed(style, visual, guides, &self.program, self.zoom.scale);
                button.update(cx, |button, cx| button.set_data(data, cx));
            }
        }
        self.sync_controls(cx);
        let narrow = self.width < 840.;
        let short = window.viewport_size().height < px(660.);
        let chrome = self.look.chrome();
        let header = column()
            .gap_1()
            .px_4()
            .py_3()
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(chrome.title_text)
                    .child(language::label(msg_wsc_control_shadow_button)),
            )
            .when(!short, |v| v.child(self.note(msg_appearance_desc)));
        let stage = self.stage(narrow, short, state, cx);
        let inspector = self.inspector(cx);
        let details = if self.show_rust {
            self.rust_panel(cx)
        } else {
            self.details(cx)
        };
        let owner = cx.entity();
        let root = div()
            .id("workshop-shadow-page")
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(chrome.content_background)
            .text_color(chrome.body_text)
            .typography_style(self.look.typography_scale(TextSize::Sm))
            .flex()
            .flex_col()
            .child(header)
            .on_prepaint(move |bounds, _, cx| {
                owner.update(cx, |this, cx| {
                    let w = f32::from(bounds.size.width);
                    if (this.width - w).abs() > 0.5 {
                        this.width = w;
                        cx.notify();
                    }
                })
            });
        if narrow {
            root.child(stage).child(div().flex_1().min_h_0().child(page(
                if self.show_rust {
                    "appearance-rust-narrow"
                } else {
                    "appearance-narrow"
                },
                if self.show_rust {
                    column().child(self.tools()).child(details).child(self.section().child(inspector))
                } else {
                    column().child(self.tools()).child(self.section().child(inspector)).child(details)
                },
            )))
        } else {
            root.child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(chrome.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(self.tools().px_4().py_3())
                            .child(stage)
                            .child(div().flex_1().min_h_0().child(page(
                                if self.show_rust {
                                    "appearance-rust-page"
                                } else {
                                    "appearance-details"
                                },
                                details.px_2(),
                            ))),
                    )
                    .child(
                        div()
                            .w(px(356.))
                            .flex_shrink_0()
                            .border_l_1()
                            .border_color(chrome.border)
                            .bg(chrome.panel_background)
                            .child(page("workshop-shadow-tuning", inspector.p_2())),
                    ),
            )
        }
    }
}

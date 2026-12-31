use crate::language::LabLabel as _;
use super::*;
use super::palette;
use crate::screen::Number;
use crate::screen::{ComparePane, Hero, LabScreen, PanelShell, ParametersPanel, TextRole, properties, text};
use gpui::{prelude::*, *};
use xgpui_luma::controls::button::StyledButtonTemplate;
use xgpui_shader::{
    instanced::{AnimatedBorder, ShadowPainter, ShadowStop, ShadowStyle},
    painted, BorderLoop, BoxStyles,
};

mod motion;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sweep {
    Loop { paused: bool },
    Fixed(f32),
}

const FIXED_PHASE: f32 = 0.125;
const BORDER_PERIOD_SECS: f32 = 2.5;

fn animated_border_button_template(
    look: &Look,
    border: AnimatedBorder,
    travel: BorderLoop,
) -> StyledButtonTemplate<Sweep> {
    radix::button_cell_template::<Sweep>(
        look,
        radix::ButtonVariant::Outline,
        radix::Paint::accent(),
        radix::ButtonSize::Four,
        radix::Radius::Full,
    )
    .with_modifier(move |face, model| {
        // Paint on the face inside Luma's focus ring. Keep the look's interaction fills.
        let idle = !model.state.hovered && !model.state.pressed && !model.state.disabled;
        let face = face.border_0().when(idle, |face| face.bg(rgb(palette::BORDER_SURFACE)));
        match model.data {
            Sweep::Loop { paused } => face.animated_border(travel.clone().paused(paused || model.state.disabled)),
            Sweep::Fixed(phase) => face.animated_border(border.layer(Default::default(), phase).expect("border frame")),
        }
    })
}

#[derive(Clone)]
pub struct ShadowDemo {
    painter: ShadowPainter,
    pub blur: f32,
    pub spread: f32,
    pub falloff: f32,
    pub offset: f32,
    pub gradient: bool,
    pub inset: bool,
    pub card_dim: bool,
    pub clicks: usize,
}
impl ShadowDemo {
    pub fn new() -> Self {
        Self {
            painter: ShadowPainter::new().expect("shadow shader"),
            blur: 24.,
            spread: 0.,
            falloff: 1.,
            offset: 12.,
            gradient: true,
            inset: false,
            card_dim: false,
            clicks: 0,
        }
    }
    fn style(&self) -> ShadowStyle {
        ShadowStyle {
            stops: if self.gradient {
                palette::SHADOW_STOPS.into_iter().map(|(offset, color)| ShadowStop::new(offset, color)).collect()
            } else {
                vec![ShadowStop::new(0., palette::SHADOW_SOLID)]
            },
            angle: 90.,
            offset: point(px(self.offset * 0.35), px(self.offset)),
            blur_radius: px(self.blur),
            spread_radius: px(self.spread),
            falloff: self.falloff,
            inset: self.inset,
        }
    }
    /// Both cards are real styled elements; no canvas or manual shadow paint calls.
    pub fn render(&self, opacity: f32, buttons: &[Entity<Button>], look: &Look) -> Stateful<Div> {
        let native_color = if self.gradient {
            rgba(palette::SHADOW_NATIVE_GRADIENT)
        } else {
            rgba(palette::SHADOW_NATIVE_SOLID)
        };
        let native = BoxShadow {
            color: native_color.into(),
            offset: point(px(self.offset * 0.35), px(self.offset)),
            blur_radius: px(self.blur),
            spread_radius: px(self.spread),
            inset: self.inset,
        };
        let layer = self.painter.layer(self.style()).expect("validated demo shadow style");
        let card_opacity = if self.card_dim { 0.5 } else { 1. };
        let native_button = buttons[0].clone();
        let helper_button = buttons[1].clone();
        let native_card = div()
            .w_full()
            .max_w(px(240.))
            .h(px(160.))
            .rounded(px(16.))
            .bg(rgb(palette::SHADOW_CARD))
            .shadow(vec![native])
            .opacity(card_opacity)
            .overflow_hidden()
            .p_4()
            .flex()
            .flex_col()
            .justify_between()
            .text_color(look.chrome().body_text)
            .child(text(look, TextRole::Name, "Standard GPUI"))
            .child(text(look, TextRole::Caption, "A normal styled div"))
            .child(native_button);
        let helper_card = painted()
            .w_full()
            .max_w(px(240.))
            .h(px(160.))
            .rounded(px(16.))
            .bg(rgb(palette::SHADOW_CARD))
            .shadow_paint(layer)
            .opacity(card_opacity)
            .overflow_hidden()
            .p_4()
            .flex()
            .flex_col()
            .justify_between()
            .text_color(look.chrome().body_text)
            .child(text(look, TextRole::Name, "Extension helper"))
            .child(text(look, TextRole::Caption, "painted().shadow_paint(layer)"))
            .child(helper_button);
        div()
            .id("shadow-helper-demo")
            .w_full()
            .flex_1()
            .min_h(px(280.))
            .overflow_hidden()
            .bg(rgb(palette::SHADOW_STAGE))
            .opacity(opacity)
            .flex()
            .flex_wrap()
            .gap_y_8()
            .py_8()
            .items_center()
            .child(div().flex_1().min_w(px(240.)).px_6().flex().justify_center().child(native_card))
            .child(div().flex_1().min_w(px(240.)).px_6().flex().justify_center().child(helper_card))
    }
}

pub(super) struct ShadowPane {
    transport: crate::lab_controls::playback::Player,
    look: Arc<Look>,
    sample_look: Arc<Look>,
    shadow: ShadowDemo,
    numbers: Vec<Number>,
    switches: Vec<Switch>,
    pub borders: bool,
    pub animated: bool,
    generate: Entity<Button<Sweep>>,
    hold: Entity<Button>,
    reveal: Entity<Button<bool>>,
    held: bool,
    fixed: Switch,
    travel: BorderLoop,
    border: AnimatedBorder,
    buttons: [Entity<Button>; 2],
    sliders: Vec<Slider>,
    last_clicks: usize,
}
impl ShadowPane {
    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let light = Arc::new(xgpui_luma_look_radix::Look::built_in());
        light.set_mode(xgpui_luma::theme::ThemeMode::Light);
        let buttons = [0, 1].map(|id| {
            radix::Button::new(format!("shadow-{id}"))
                .look(&light)
                .outline()
                .on_activate(cx, Self::count_click)
                .spawn(cx)
        });
        let border = AnimatedBorder::new().expect("border shader");
        let travel =
            BorderLoop::new(&border, Default::default(), std::time::Duration::from_secs_f32(BORDER_PERIOD_SECS))
                .expect("valid loop");
        let generate = Button::new("shadow-2")
            .typed(Sweep::Loop { paused: true })
            .template(Arc::new(animated_border_button_template(&light, border.clone(), travel.clone())))
            .label(crate::language::ui("Generate"))
            .on_activate(cx, Self::count_click)
            .spawn(cx);
        let hold = Button::new("border-hold")
            .template(Arc::new(
                radix::button_cell_template::<()>(
                    &light,
                    radix::ButtonVariant::Outline,
                    radix::Paint::accent(),
                    radix::ButtonSize::Three,
                    radix::Radius::Medium,
                )
                .with_modifier(|face, model| {
                    face.paint_above(vec![motion::Transition::Hover(model.state.hovered || model.state.focused).into()])
                }),
            ))
            .label(crate::language::ui("Hold Generate"))
            .on_activate(cx, |page: &mut Self, cx| {
                page.held = !page.held;
                let label = if page.held { "Release Generate" } else { "Hold Generate" };
                page.hold.update(cx, |button, cx| button.set_label(crate::language::ui(label), cx));
                cx.notify();
            })
            .spawn(cx);
        let reveal = Button::new("border-reveal")
            .typed(false)
            .template(Arc::new(
                radix::button_cell_template::<bool>(
                    &light,
                    radix::ButtonVariant::Outline,
                    radix::Paint::accent(),
                    radix::ButtonSize::Three,
                    radix::Radius::Medium,
                )
                .with_modifier(|face, model| face.paint_above(vec![motion::Transition::Frame(model.data).into()])),
            ))
            .label(crate::language::ui("Reveal frame"))
            .on_activate(cx, |page: &mut Self, cx| {
                page.reveal.update(cx, |button, cx| {
                    let expanded = !*button.data();
                    button.set_data(expanded, cx);
                    button.set_label(crate::language::ui(if expanded { "Collapse frame" } else { "Reveal frame" }), cx);
                });
            })
            .spawn(cx);
        let fixed = radix::Switch::new("border-fixed")
            .look(&look)
            .lab_label("Fixed frame")
            .on_value_changed(cx, |_: &mut Self, _, cx| cx.notify())
            .spawn(cx);
        let sliders = [(0., 64., 24.), (-12., 24., 0.), (0.5, 4., 1.), (0., 24., 12.)]
            .into_iter()
            .enumerate()
            .map(|(id, (min, max, value))| {
                radix::Slider::new(format!("shadow-value-{id}"))
                    .look(look.as_ref())
                    .range(min..max)
                    .value(value)
                    .step(0.5)
                    .on_value_changed(cx, move |this: &mut Self, _, value, cx| {
                        match id {
                            0 => this.shadow.blur = value,
                            1 => this.shadow.spread = value,
                            2 => this.shadow.falloff = value,
                            _ => this.shadow.offset = value,
                        }
                        cx.notify();
                    })
                    .spawn(cx)
            })
            .collect();
        let switches = [("Gradient shadow", true), ("Inset", false), ("50% card opacity", false)]
            .into_iter()
            .enumerate()
            .map(|(i, (label, checked))| {
                radix::Switch::new(format!("shadow-switch-{i}"))
                    .look(&look)
                    .lab_label(label)
                    .checked(checked)
                    .on_value_changed(cx, move |this: &mut Self, on, cx| {
                        match i {
                            0 => this.shadow.gradient = on,
                            1 => this.shadow.inset = on,
                            _ => this.shadow.card_dim = on,
                        }
                        cx.notify();
                    })
                    .spawn(cx)
            })
            .collect();
        let mut pane = Self {
            transport: crate::lab_controls::playback::Player::new(
                "borders-animate",
                &look,
                cx,
                |page: &mut Self, cx| {
                    page.animated = !page.animated;
                    cx.notify();
                },
            ),
            look: look.clone(),
            sample_look: light,
            numbers: Vec::new(),
            switches,
            shadow: ShadowDemo::new(),
            borders: false,
            animated: false,
            generate,
            hold,
            reveal,
            held: false,
            fixed,
            travel,
            border,
            buttons,
            sliders,
            last_clicks: usize::MAX,
        };
        pane.numbers = pane
            .sliders
            .iter()
            .enumerate()
            .map(|(i, slider)| {
                let (label, min, max, value) = [
                    ("Blur (px)", 0., 64., 24.),
                    ("Spread (px)", -12., 24., 0.),
                    ("Falloff", 0.5, 4., 1.),
                    ("Offset (px)", 0., 24., 12.),
                ][i];
                Number::attach(
                    &format!("shadow-{i}"),
                    label,
                    (min, max, 0.5),
                    value,
                    slider.clone(),
                    &look,
                    cx,
                    move |this: &mut Self, value, _| {
                        match i {
                            0 => this.shadow.blur = value,
                            1 => this.shadow.spread = value,
                            2 => this.shadow.falloff = value,
                            _ => this.shadow.offset = value,
                        };
                        value
                    },
                )
            })
            .collect();
        pane
    }

    fn count_click(&mut self, cx: &mut Context<Self>) {
        self.shadow.clicks += 1;
        cx.notify();
    }
}
/// One pane serves both the Shadows and Borders pages.
impl crate::mini_app::MiniApp for ShadowPane {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.borders = page == "Borders";
        cx.notify();
    }

    /// Stops the animated border; the pane keeps its settings.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.transport.leave(cx);
        self.animated = false;
    }
}

impl Render for ShadowPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.last_clicks != self.shadow.clicks {
            self.last_clicks = self.shadow.clicks;
            for button in &self.buttons {
                button.update(cx, |button, cx| {
                    button.set_label(crate::language::ui(format!("Child clicks: {}", self.shadow.clicks)), cx)
                });
            }
        }
        if cx.reduce_motion() {
            self.animated = false;
        }
        for (number, value) in
            self.numbers
                .iter()
                .zip([self.shadow.blur, self.shadow.spread, self.shadow.falloff, self.shadow.offset])
        {
            number.observe(value, cx);
        }
        for (switch, on) in self.switches.iter().zip([self.shadow.gradient, self.shadow.inset, self.shadow.card_dim]) {
            if *switch.read(cx).data() != on {
                switch.update(cx, |switch, cx| switch.set_data(on, cx));
            }
        }
        if self.borders {
            let fixed = *self.fixed.read(cx).data();
            let sweep = if fixed {
                Sweep::Fixed(FIXED_PHASE)
            } else {
                Sweep::Loop { paused: !self.animated || self.held }
            };
            if *self.generate.read(cx).data() != sweep {
                self.generate.update(cx, |button, cx| button.set_data(sweep, cx));
            }
            let stage = motion::gallery(self, self.animated && !fixed, fixed);
            let motion = PanelShell::new("Motion").child(properties(
                &self.look,
                [("Period", format!("{BORDER_PERIOD_SECS} s")), ("Highlights", "Soft blue and orange".into())],
            ));
            let interaction = PanelShell::new("Interaction").child(properties(
                &self.look,
                [("Type", "Retained Luma button".into()), ("Clicks", self.shadow.clicks.to_string())],
            ));
            let status = if fixed {
                "Fixed frame · 0.125 turns"
            } else if self.animated {
                "Animating"
            } else {
                "Paused"
            };
            LabScreen::new("shader-borders", self.look.clone()).crumb("xgpui-shader", "Borders").title("Borders")
                .lede("Explore moving highlights around an ordinary interactive button.")
                .hero(Hero::stage(ComparePane::new("Animated border", stage)))
                .caption(status)
                .control(self.fixed.clone())
                .player(self.transport.bar(self.animated && !fixed, "Animate border").dock(true).enabled(!cx.reduce_motion() && !fixed))
                .panels(motion, interaction)
                .note("Click Generate or press Space while focused. Hold Generate pauses only its sweep. Fixed frame compares both sweeps at one eighth of a turn.")
                .credits("Adapted from xgpui shader-examples/shadows.rs. The fixed light reference surface reveals the border signal in both themes. This page does not measure GPU time.")
        } else {
            let mut screen = LabScreen::new("shader-shadows", self.look.clone())
                .crumb("xgpui-shader", "Shadows")
                .title("Shadows")
                .lede("Compare a standard shadow with a gradient shadow around the same card.")
                .hero(Hero::full(self.shadow.render(1., &self.buttons, &self.sample_look)))
                .caption(format!(
                    "{} · {} · blur {:.1} px · spread {:.1} px · offset {:.1} px · card opacity {} · child clicks {}",
                    if self.shadow.gradient { "Gradient" } else { "Solid" },
                    if self.shadow.inset { "inset" } else { "outset" },
                    self.shadow.blur,
                    self.shadow.spread,
                    self.shadow.offset,
                    if self.shadow.card_dim { "50%" } else { "100%" },
                    self.shadow.clicks
                ));
            for switch in &self.switches {
                screen = screen.control(switch.clone());
            }
            screen.panels(ParametersPanel::new("Shadow parameters").params(self.numbers.iter().map(Number::param)),
                PanelShell::new("Comparison").child(properties(&self.look, [("Shared", "Blur, spread, offset and inset"), ("Extension", "Falloff and gradient stops"), ("Interaction", "Both child buttons are Luma controls")])))
                .note("Click either child button. Both cards receive the same geometric settings; extension falloff and gradient stops add capabilities beyond the native shadow.")
                .credits("Adapted from xgpui shader-examples/shadows.rs. Fixed light reference surfaces and shadow colors are preserved in both themes. Analytic softness differs from CSS blur; no GPU timing is measured.")
        }
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use xgpui_luma::controls::{button::ButtonEvent, switch::SwitchEvent, textfield::TextFieldEvent};
    #[::core::prelude::v1::test]
    fn shadow_numeric_controls_and_children_remain_live_in_both_views() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::key_handling::bind_default_control_keys(cx);
        });
        let (page, cx) = app.add_window_view(|_, cx| ShadowPane::new(crate::theme::default_look(), cx));
        let blur = cx.update(|_, cx| page.read(cx).numbers[0].field.clone());
        blur.update(cx, |field, cx| {
            field.set_value("40", cx);
            cx.emit(TextFieldEvent::ValueChanged { value: "40".into() });
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(page.read(cx).shadow.style().blur_radius, px(40.)));
        blur.update(cx, |field, cx| {
            field.set_value("1000", cx);
            cx.emit(TextFieldEvent::ValueChanged { value: "1000".into() });
        });
        cx.update(|_, cx| assert_eq!(page.read(cx).shadow.blur, 40.));
        for index in [0, 1] {
            let button = cx.update(|_, cx| page.read(cx).buttons[index].clone());
            button.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        }
        let gradient = cx.update(|_, cx| page.read(cx).switches[0].clone());
        gradient.update(cx, |switch, cx| {
            switch.set_data(false, cx);
            cx.emit(SwitchEvent::ValueChanged { on: false });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert_eq!(page.shadow.clicks, 2);
            assert_eq!(page.shadow.style().stops.len(), 1);
        });
        page.update(cx, |page, cx| {
            page.borders = true;
            page.fixed.update(cx, |switch, cx| switch.set_data(true, cx));
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("shader-borders-hero").is_some());
        let face = cx.debug_bounds("shadow-2-face").expect("Generate button face");
        // Just inside the 48 px pill, where the old wrapper only painted decoration.
        cx.simulate_click(face.center() - point(px(0.), px(22.)), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(page.read(cx).shadow.clicks, 3);
        });
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(page.read(cx).shadow.clicks, 4);
            assert!(matches!(*page.read(cx).generate.read(cx).data(), Sweep::Fixed(FIXED_PHASE)));
        });
    }

    #[::core::prelude::v1::test]
    fn hold_pauses_only_generate_and_reduced_motion_stops_playback() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| ShadowPane::new(crate::theme::default_look(), cx));
        cx.simulate_resize(size(px(1280.), px(1200.)));
        page.update(cx, |page, cx| {
            page.borders = true;
            page.animated = true;
            cx.notify();
        });
        let draw = |cx: &mut VisualTestContext| cx.update(|w, cx| w.draw(cx).clear(cx));
        draw(cx);
        for held in [true, false] {
            let center = cx.debug_bounds("border-hold-face").unwrap().center();
            cx.simulate_click(center, Default::default());
            draw(cx);
            cx.update(|_, cx| {
                let pane = page.read(cx);
                assert!(pane.animated);
                assert_eq!(*pane.generate.read(cx).data(), Sweep::Loop { paused: held });
            });
        }
        cx.update(|_, cx| cx.set_reduce_motion(true));
        draw(cx);
        cx.update(|_, cx| assert!(!page.read(cx).animated));
        let center = cx.debug_bounds("border-reveal-face").unwrap().center();
        cx.simulate_click(center, Default::default());
        draw(cx);
        cx.update(|_, cx| assert!(*page.read(cx).reveal.read(cx).data()));
        let generate = page.read_with(cx, |page, _| page.generate.clone());
        generate.update(cx, |button, cx| button.set_enabled(false, cx));
        draw(cx);
        let center = cx.debug_bounds("shadow-2-face").unwrap().center();
        cx.simulate_click(center, Default::default());
        cx.update(|_, cx| assert_eq!(page.read(cx).shadow.clicks, 0));
    }
}

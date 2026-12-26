//! Shared playback for the two WGSL previews. Keep its phase independent of the
//! gradient and instancing examples that share this ShaderPage.
use super::{Parameter, ShaderPage};
use crate::lab_controls::{
    Choice,
    playback::{Player, PlayerStyle},
};
use crate::language::ui;
use crate::screen::{TextRole, panel_surface, text};
use gpui::{App, Context, Div, Entity, div, prelude::*, px};
use lucide_svg_static::Icon;
use std::time::Instant;
use xgpui_luma::controls::button::Button;
use xgpui_luma_look_radix::{self as radix, Look};

const RATES: [f32; 5] = [0.25, 0.5, 1., 1.5, 2.];

pub(super) struct Playback {
    pub time: f32,
    pub control: Player,
    pub rate: f32,
    pub speed: Choice,
    pub restart: Entity<Button>,
    pub reset: Entity<Button>,
}

impl Playback {
    pub fn new(look: &Look, cx: &mut Context<ShaderPage>) -> Self {
        let style = PlayerStyle::new(look);
        let control = style
            .builder("wgsl-toggle")
            .toggle_min_width(px(120.))
            .on_toggle(cx, |page: &mut ShaderPage, cx| {
                page.animated = !page.animated;
                page.last_frame = Instant::now();
                cx.notify();
            })
            .spawn(cx);
        let restart = style
            .button("wgsl-restart")
            .icon(Icon::RotateCcw)
            .on_activate(cx, |page, cx| {
                page.player.time = 0.;
                page.animated = true;
                page.last_frame = Instant::now();
                cx.notify();
            })
            .spawn(cx);
        restart.update(cx, |button, cx| button.set_label(ui("Restart"), cx));
        let speed = Choice::new(
            "wgsl-rate",
            "Speed",
            style.look(),
            RATES.map(|rate| format!("{rate}×")).into(),
            2,
            cx,
            |page: &mut ShaderPage, index, cx| {
                page.player.rate = RATES[index];
                cx.notify();
            },
        );
        let reset = radix::Button::new("wgsl-reset")
            .look(look)
            .outline()
            .on_activate(cx, |page: &mut ShaderPage, cx| {
                page.progress = 0.;
                page.shader_alpha = 1.;
                page.sync_sliders(cx);
                page.sync_field(Parameter::Progress, cx);
                page.sync_field(Parameter::ShaderAlpha, cx);
                cx.notify();
            })
            .spawn(cx);
        reset.update(cx, |button, cx| button.set_label(ui("Reset parameters"), cx));
        Self { time: 0., control, rate: 1., speed, restart, reset }
    }
}

impl ShaderPage {
    pub(super) fn wash_progress(&self) -> f32 {
        self.progress + 0.25 * self.player.time.sin()
    }

    pub(super) fn comparison(&self, wash: Div, typed: Div, cx: &mut App) -> Div {
        let player = &self.player;
        let expanded = player.control.expanded(cx);
        let pane = |title, subtitle, surface: Div| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .when(!expanded, |pane| pane.flex_basis(px(300.)))
                .child(text(&self.look, TextRole::Name, title))
                .child(text(&self.look, TextRole::Caption, subtitle))
                .child(surface.mt_1())
        };
        let previews = div()
            .flex()
            .gap_4()
            .w_full()
            .when(!expanded, |row| row.flex_wrap())
            .when(expanded, |row| row.flex_1().min_h_0())
            .child(pane("Portable wash", "Reflected WGSL inputs", wash.debug_selector(|| "wgsl-wash".into())))
            .child(pane("Typed fragment", "Minimal shader", typed.debug_selector(|| "wgsl-typed".into())));
        let started = self.animated || player.time > 0.;
        let enabled = !cx.reduce_motion();
        if player.restart.read(cx).is_enabled() != enabled {
            player.restart.update(cx, |button, cx| button.set_enabled(enabled, cx));
        }
        let mut bar = player
            .control
            .bar(self.animated, if player.time > 0. { "Resume" } else { "Animate both" })
            .inline()
            .enabled(enabled)
            .debug_selector("wgsl-player");
        // Balance the rate and restart controls so Pause stays under the pointer.
        if started {
            bar = bar
                .leading(div().flex().items_center().justify_center().w(px(116.)).child(player.speed.selector.clone()))
                .trailing(player.restart.clone());
        }
        panel_surface(&self.look).w_full().when(expanded, |panel| panel.h_full()).child(previews).child(bar)
    }
}

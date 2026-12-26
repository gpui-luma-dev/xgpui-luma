//! Shared playback for the two WGSL previews. Keep its phase independent of the
//! gradient and instancing examples that share this ShaderPage.
use super::{Parameter, ShaderPage};
use crate::lab_controls::{Choice, playback::PlaybackVisibility};
use xgpui_luma::controls::selector::SelectorEvent;
use crate::language::{display, ui};
use crate::screen::{TextRole, panel_surface, text};
use gpui::{App, Context, Div, Entity, Window, Focusable, div, prelude::*, px};
use lucide_svg_static::Icon;
use std::time::Instant;
use xgpui_luma::{controls::button::Button, infra::icon::lucide_icon, prelude::HasPresenter, theme::ThemeMode};
use xgpui_luma_look_radix::{self as radix, Look};

const RATES: [f32; 5] = [0.25, 0.5, 1., 1.5, 2.];

pub(super) struct Player {
    activity: Entity<PlaybackVisibility>,
    menu_open: bool,
    visible: bool,
    pub time: f32,
    pub expanded: bool,
    pub rate: f32,
    pub speed: Choice,
    pub toggle: Entity<Button<&'static str>>,
    pub restart: Entity<Button>,
    pub expand: Entity<Button<&'static str>>,
    pub reset: Entity<Button>,
}

impl Player {
    pub fn new(look: &Look, cx: &mut Context<ShaderPage>) -> Self {
        // Keep the floating controls legible on the same charcoal surface in either theme.
        let dark = look.fork();
        dark.set_mode(ThemeMode::Dark);
        let button = |id: &'static str| {
            radix::Button::new(id)
                .look(&dark)
                .gray()
                .high_contrast(true)
                .ghost()
                .size(radix::ButtonSize::Three)
                .radius(radix::Radius::Full)
        };
        let toggle = button("wgsl-toggle")
            .typed("")
            .content(|face, _| {
                let icon = if face.data == "Pause" { Icon::Pause } else { Icon::Play };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(120.))
                    .justify_center()
                    .child(lucide_icon(icon, face.foreground(), face.icon_size()))
                    .child(display(face.data))
            })
            .with_template_modifier(|row, _| row.debug_selector(|| "wgsl-toggle".into()))
            .on_activate(cx, |page, cx| {
                page.animated = !page.animated;
                page.last_frame = Instant::now();
                page.player.activity.update(cx, PlaybackVisibility::reveal);
                cx.notify();
            })
            .spawn(cx);
        let restart = button("wgsl-restart")
            .icon(Icon::RotateCcw)
            .on_activate(cx, |page, cx| {
                page.player.time = 0.;
                page.animated = true;
                page.last_frame = Instant::now();
                page.player.activity.update(cx, PlaybackVisibility::reveal);
                cx.notify();
            })
            .spawn(cx);
        restart.update(cx, |button, cx| button.set_label(ui("Restart"), cx));
        let speed = Choice::new(
            "wgsl-rate",
            "Speed",
            &dark,
            RATES.map(|rate| format!("{rate}×")).into(),
            2,
            cx,
            |page: &mut ShaderPage, index, cx| {
                page.player.rate = RATES[index];
                cx.notify();
            },
        );
        cx.subscribe(&speed.selector, |page, _, event: &SelectorEvent, cx| {
            if let SelectorEvent::OpenChanged { open } = event {
                page.player.menu_open = *open;
                page.player.activity.update(cx, PlaybackVisibility::reveal);
                cx.notify();
            }
        })
        .detach();
        let expand = button("wgsl-expand")
            .typed("")
            .content(|face, _| {
                let icon = if face.data == "Expand" {
                    Icon::Maximize
                } else {
                    Icon::Minimize
                };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(lucide_icon(icon, face.foreground(), face.icon_size()))
                    .child(display(face.data))
            })
            .with_template_modifier(|row, _| row.debug_selector(|| "wgsl-expand".into()))
            .on_activate(cx, |page, cx| {
                page.player.expanded = !page.player.expanded;
                page.player.activity.update(cx, PlaybackVisibility::reveal);
                cx.notify();
            })
            .spawn(cx);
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
        Self {
            activity: PlaybackVisibility::new(cx),
            menu_open: false,
            visible: true,
            time: 0.,
            expanded: false,
            rate: 1.,
            speed,
            toggle,
            restart,
            expand,
            reset,
        }
    }

    pub fn sync(&mut self, playing: bool, window: &mut Window, cx: &mut App) {
        self.visible =
            !playing || self.menu_open || self.activity.read(cx).visible() || window.last_input_was_keyboard();
        let reduced = cx.reduce_motion();
        let play = if playing {
            "Pause"
        } else if self.time > 0. {
            "Resume"
        } else {
            "Animate both"
        };
        if self.expanded && *self.expand.read(cx).data() != "Collapse" {
            window.focus(&self.expand.focus_handle(cx), cx);
        }
        for (control, label) in
            [(&self.toggle, play), (&self.expand, if self.expanded { "Collapse" } else { "Expand" })]
        {
            if *control.read(cx).data() != label {
                control.update(cx, |button, cx| {
                    button.set_data(label, cx);
                    button.set_aria_label(Some(ui(label)), cx);
                });
            }
        }
        if self.toggle.read(cx).is_enabled() == reduced {
            self.toggle.update(cx, |button, cx| button.set_enabled(!reduced, cx));
            self.restart.update(cx, |button, cx| button.set_enabled(!reduced, cx));
        }
    }
}

impl ShaderPage {
    pub(super) fn wash_progress(&self) -> f32 {
        self.progress + 0.25 * self.player.time.sin()
    }

    pub(super) fn comparison(&self, wash: Div, typed: Div) -> Div {
        let player = &self.player;
        let pane = |title, subtitle, surface: Div| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .when(!player.expanded, |pane| pane.flex_basis(px(300.)))
                .child(text(&self.look, TextRole::Name, title))
                .child(text(&self.look, TextRole::Caption, subtitle))
                .child(surface.mt_1())
        };
        let previews = div()
            .flex()
            .gap_4()
            .w_full()
            .when(!player.expanded, |row| row.flex_wrap())
            .when(player.expanded, |row| row.flex_1().min_h_0())
            .child(pane("Portable wash", "Reflected WGSL inputs", wash.debug_selector(|| "wgsl-wash".into())))
            .child(pane("Typed fragment", "Minimal shader", typed.debug_selector(|| "wgsl-typed".into())));
        let started = self.animated || player.time > 0.;
        let bar = div()
            .debug_selector(|| "wgsl-player".into())
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_1()
            .max_w_full()
            .rounded_3xl()
            .p_1()
            .bg(gpui::rgb(0x29292e))
            .shadow_md()
            // Reveal one control on each side so Pause stays under the pointer.
            .when(started, |bar| {
                bar.child(div().flex().items_center().justify_center().w(px(116.)).child(player.speed.selector.clone()))
            })
            .child(player.toggle.clone())
            .when(started, |bar| bar.child(player.restart.clone()))
            .child(div().h(px(22.)).w(px(1.)).bg(gpui::white().opacity(0.35)))
            .child(player.expand.clone());
        panel_surface(&self.look)
            .w_full()
            .when(player.expanded, |panel| panel.h_full())
            .relative()
            .child(previews)
            // Reserve the dock's layout so hiding it cannot resize either shader.
            .child(
                div()
                    .flex()
                    .justify_center()
                    .flex_shrink_0()
                    .when(!player.visible, |dock| dock.invisible())
                    .child(bar),
            )
            .when(self.animated, |panel| panel.child(PlaybackVisibility::track(player.activity.clone())))
    }
}

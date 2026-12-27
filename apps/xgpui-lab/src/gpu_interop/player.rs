//! Engine launch choices and commands for the Boids and Workbench stages.
use super::{Kind, Page, poster};
use crate::{
    lab_controls::playback::{Player, PlayerBar, PlayerStyle},
    language::{display, ui},
    screen::{TextRole, text},
};
use gpui::{Context, Div, Entity, RenderImage, div, img, prelude::*, px};
use lucide_svg_static::Icon;
use std::sync::Arc;
use xgpui_luma::controls::button::Button;
use xgpui_luma_look_radix as radix;

pub(super) struct StageControls {
    poster: Option<Arc<RenderImage>>,
    start: Entity<Button>,
    manual: Option<Entity<Button>>,
    pub control: Player,
}

impl StageControls {
    pub fn new(kind: Kind, style: &PlayerStyle, cx: &mut Context<Page>) -> Self {
        let canvas = kind == Kind::Workbench;
        let start = style
            .button("interop-start")
            .solid()
            .size(radix::ButtonSize::Four)
            .icon(Icon::Play)
            .with_template_modifier(|row, _| row.debug_selector(|| "interop-start".into()))
            .on_activate(cx, |page: &mut Page, cx| page.launch(true, cx))
            .spawn(cx);
        start.update(cx, |b, cx| {
            b.set_label(
                ui(if canvas {
                    "Start demo strokes"
                } else {
                    "Start simulation"
                }),
                cx,
            )
        });
        let manual = canvas.then(|| {
            let manual = style
                .button("interop-manual")
                .outline()
                .size(radix::ButtonSize::Four)
                .icon(Icon::Pencil)
                .with_template_modifier(|row, _| row.debug_selector(|| "interop-manual".into()))
                .on_activate(cx, |page: &mut Page, cx| page.launch(false, cx))
                .spawn(cx);
            manual.update(cx, |b, cx| b.set_label(ui("Draw manually"), cx));
            manual
        });
        let control = style
            .builder("interop-toggle")
            .toggle_min_width(px(if canvas { 158. } else { 86. }))
            .on_toggle(cx, |page: &mut Page, cx| {
                if page.kind == Kind::Boids {
                    page.settings.paused = !page.settings.paused;
                } else {
                    page.settings.demo = !page.settings.demo;
                }
                page.send_settings();
                page.check_boids_pause(cx);
                page.show_player(cx);
                cx.notify();
            })
            .spawn(cx);
        Self { poster: poster::preview(kind), start, manual, control }
    }

    pub fn splash(&self, starting: bool, failed: bool) -> Div {
        let caption = if failed {
            "Engine unavailable. Choose a start option to retry."
        } else if self.manual.is_some() {
            "Either choice starts the engine."
        } else {
            "Starts the engine and sets the flock in motion."
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(gpui::black())
            .when_some(self.poster.clone(), |stage, image| stage.child(img(image).size_full()))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui::rgba(0x08091285))
                    .text_color(gpui::white())
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        div()
                            .absolute()
                            .top_3()
                            .left_3()
                            .rounded_full()
                            .px_3()
                            .py_1()
                            .bg(gpui::rgba(0x17171be0))
                            .text_sm()
                            .child(display("Preview")),
                    )
                    .when(starting, |stage| stage.child(display("Starting engine…")))
                    .when(!starting, |stage| {
                        stage
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .justify_center()
                                    .gap_3()
                                    .child(self.start.clone())
                                    .children(self.manual.clone()),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .rounded_full()
                                    .px_3()
                                    .py_1()
                                    .bg(gpui::rgba(0x111115a0))
                                    .child(display(caption)),
                            )
                    }),
            )
    }
}

impl Page {
    fn launch(&mut self, play: bool, cx: &mut Context<Self>) {
        self.settings.demo = self.kind == Kind::Workbench && play;
        self.settings.paused = false;
        self.start(cx);
        cx.notify();
    }

    pub(super) fn show_player(&self, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            player.control.reveal(cx);
        }
    }

    pub(super) fn player_bar(&self, player: &StageControls) -> PlayerBar {
        // Manual drawing also runs the engine. Keep the running overlay's
        // idle behavior while offering to start the demo again.
        let bar = player
            .control
            .bar(!self.settings.paused, "Resume")
            .debug_selector("interop-bar")
            .hidden(self.surface.is_active());
        if self.kind == Kind::Boids {
            bar.trailing(
                div()
                    .flex()
                    .items_center()
                    .gap_5()
                    .px_2()
                    .child(display("Speed"))
                    .child(div().w(px(142.)).child(self.sliders[0].clone()))
                    .child(div().w(px(48.)).child(display(format!("{:.2}×", self.settings.speed)))),
            )
            .trailing(self.buttons[6].clone())
        } else {
            let (label, icon) = if self.settings.demo {
                ("Stop demo strokes", Icon::Square)
            } else {
                ("Start demo strokes", Icon::Play)
            };
            bar.running(label, icon).trailing(self.buttons[5].clone())
        }
    }

    pub(super) fn engine_status(&self, live: bool, starting: bool, failed: bool) -> Div {
        let (label, color) = if failed {
            ("Engine error", 0xe5484d)
        } else if starting {
            ("Starting…", 0xf5a524)
        } else if live {
            ("Engine running", 0x30a46c)
        } else {
            ("Engine off", 0x888890)
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().size(px(8.)).rounded_full().bg(gpui::rgb(color)))
            .child(text(&self.look, TextRole::Caption, label))
            .when(live && !failed, |row| row.child(self.buttons[0].clone()))
    }
}

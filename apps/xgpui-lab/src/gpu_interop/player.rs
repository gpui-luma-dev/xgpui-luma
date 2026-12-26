//! Local spike for the two interop pages with a single interactive stage.
use super::{Kind, Page, poster};
use crate::{
    lab_controls::playback::PlaybackVisibility,
    language::{display, ui},
    screen::{TextRole, text},
};
use gpui::{Context, Div, Entity, Focusable, RenderImage, Window, div, img, prelude::*, px};
use lucide_svg_static::Icon;
use std::sync::Arc;
use xgpui_luma::{controls::button::Button, infra::icon::lucide_icon, prelude::HasPresenter};
use xgpui_luma_look_radix::{self as radix, Look};

pub(super) struct Player {
    poster: Option<Arc<RenderImage>>,
    start: Entity<Button>,
    manual: Option<Entity<Button>>,
    toggle: Entity<Button<&'static str>>,
    expand: Entity<Button<&'static str>>,
    pub expanded: bool,
    pub activity: Entity<PlaybackVisibility>,
}

pub(super) fn button(id: &'static str, dark: &Look) -> radix::Button {
    radix::Button::new(id)
        .look(dark)
        .gray()
        .high_contrast(true)
        .ghost()
        .size(radix::ButtonSize::Three)
        .radius(radix::Radius::Full)
}

impl Player {
    pub fn new(kind: Kind, dark: &Look, cx: &mut Context<Page>) -> Self {
        let canvas = kind == Kind::Workbench;
        let start = button("interop-start", dark)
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
            let manual = button("interop-manual", dark)
                .outline()
                .size(radix::ButtonSize::Four)
                .icon(Icon::Pencil)
                .with_template_modifier(|row, _| row.debug_selector(|| "interop-manual".into()))
                .on_activate(cx, |page: &mut Page, cx| page.launch(false, cx))
                .spawn(cx);
            manual.update(cx, |b, cx| b.set_label(ui("Draw manually"), cx));
            manual
        });
        let toggle = button("interop-toggle", dark)
            .typed("")
            .content(move |face, _| {
                let icon = match face.data {
                    "Pause" => Icon::Pause,
                    "Stop demo strokes" => Icon::Square,
                    _ => Icon::Play,
                };
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .min_w(px(if canvas { 158. } else { 86. }))
                    .child(lucide_icon(icon, face.foreground(), face.icon_size()))
                    .child(display(face.data))
            })
            .with_template_modifier(|row, _| row.debug_selector(|| "interop-toggle".into()))
            .on_activate(cx, |page: &mut Page, cx| {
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
        let expand = button("interop-expand", dark)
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
            .with_template_modifier(|row, _| row.debug_selector(|| "interop-expand".into()))
            .on_activate(cx, |page: &mut Page, cx| {
                if let Some(player) = &mut page.player {
                    player.expanded = !player.expanded;
                }
                page.show_player(cx);
                cx.notify();
            })
            .spawn(cx);
        Self {
            poster: poster::preview(kind),
            start,
            manual,
            toggle,
            expand,
            expanded: false,
            activity: PlaybackVisibility::new(cx),
        }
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
            player.activity.update(cx, PlaybackVisibility::reveal);
        }
    }

    pub(super) fn player_bar(&self, player: &Player, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let boids = self.kind == Kind::Boids;
        let label = match (boids, self.settings.paused, self.settings.demo) {
            (true, true, _) => "Resume",
            (true, false, _) => "Pause",
            (_, _, true) => "Stop demo strokes",
            _ => "Start demo strokes",
        };
        if player.expanded && *player.expand.read(cx).data() != "Collapse" {
            window.focus(&player.expand.focus_handle(cx), cx);
        }
        for (button, label) in
            [(&player.toggle, label), (&player.expand, if player.expanded { "Collapse" } else { "Expand" })]
        {
            if *button.read(cx).data() != label {
                button.update(cx, |b, cx| {
                    b.set_data(label, cx);
                    b.set_aria_label(Some(ui(label)), cx);
                });
            }
        }
        let visible = player.activity.read(cx).visible() || window.last_input_was_keyboard() || self.settings.paused;
        if !visible || self.surface.is_active() {
            // Keep Escape routed to the expanded stage when its buttons are offscreen.
            return div().absolute().when(player.expanded, |stage| stage.track_focus(&player.expand.focus_handle(cx)));
        }
        div().absolute().bottom_3().left_3().right_3().flex().justify_center().child(
            div()
                .id("interop-bar")
                .debug_selector(|| "interop-bar".into())
                .occlude()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .max_w_full()
                .bg(gpui::rgba(0x222228f2))
                .text_color(gpui::white())
                .text_sm()
                .rounded_3xl()
                .border_1()
                .border_color(gpui::rgba(0xffffff30))
                .shadow_md()
                .p_1()
                .gap_1()
                .child(player.toggle.clone())
                .when(boids, |bar| {
                    bar.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_5()
                            .px_2()
                            .child(display("Speed"))
                            .child(div().w(px(142.)).child(self.sliders[0].clone()))
                            .child(div().w(px(48.)).child(display(format!("{:.2}×", self.settings.speed)))),
                    )
                    .child(self.buttons[6].clone())
                })
                .when(!boids, |bar| bar.child(self.buttons[5].clone()))
                .child(div().w(px(1.)).h(px(22.)).bg(gpui::white().opacity(0.35)))
                .child(player.expand.clone()),
        )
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

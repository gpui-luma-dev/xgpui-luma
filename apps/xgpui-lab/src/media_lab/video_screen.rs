//! A shared immutable video frame, compared before and after sampling adjustments.
use gpui::{Context, IntoElement, Window, div, prelude::*, px};
use super::{Action, MediaPage, Parameter};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use xgpui_luma::infra::ElementExt;
use crate::screen::{Hero, LabScreen};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::screen::{ComparePane, PanelShell, properties};

impl MediaPage {
    pub(super) fn render_video(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        if self.video.is_none() && !self.video_stopped {
            match super::video_source::Demo::new(self.format) {
                Ok(video) => {
                    self.video = Some(video);
                    self.error = None;
                }
                Err(error) => {
                    self.error = Some(error.to_string());
                    self.video_stopped = true;
                }
            }
        }
        self.sync_switches(cx);
        let mut screen = LabScreen::new("media-video", self.look.clone())
            .crumb("xgpui-media", "Video Frames")
            .title("Video Frames")
            .lede("Compare the same moving frame before and after image adjustments and blur.");
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        {
            // Preserve the bounded blur target, including the compositor's halo allowance.
            let measured = f32::from(self.bounds[0].size.width);
            let pane_width = if measured > 1. { measured } else { 560. };
            let width = (1020. / window.scale_factor()
                - 2. * (16. + 8. / window.scale_factor()) * gpui::MAX_LAYER_GROUPS as f32)
                .clamp(80., 640.)
                .min(pane_width);
            // A failed custom draw can abort presentation. Stop submitting it so
            // the next frame can display the diagnostic and the Restart action.
            let problem = self.video.as_ref().and_then(|video| video.error());
            let frame = if problem.is_some() {
                if let Some(video) = &self.video {
                    video.stop();
                }
                self.video_stopped = true;
                None
            } else {
                self.video.as_ref().and_then(|video| video.stream.snapshot())
            };
            let stats = self.video.as_ref().map(|video| video.stream.stats());
            if !self.video_stopped && stats.as_ref().is_some_and(|stats| stats.playing && !stats.closed) {
                window.request_animation_frame();
            }
            let adjustments = self.adjustments(xgpui_media::pipeline::ImagePrimaries::Srgb);
            let blur = self.blur();
            let panes = [true, false].map(|adjusted| {
                let mut viewport = div()
                    .relative()
                    .w(px(width))
                    .h(px(width * 9. / 16.))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .rounded(px(self.values[4]))
                    .child(super::advanced::checker());
                if let Some(frame) = &frame {
                    let view = xgpui_media::video_frame(frame.clone());
                    let view = match (&adjustments, &blur) {
                        (Ok(adjustments), Ok(blur)) if adjusted => view.adjustments(*adjustments).blur(blur.clone()),
                        _ => view,
                    };
                    viewport = viewport.child(view.size_full().rounded(px(self.values[4])).opacity(self.values[3]));
                }
                let index = usize::from(!adjusted);
                let owner = cx.entity();
                div()
                    .w_full()
                    .on_prepaint(move |bounds, _, cx| {
                        owner.update(cx, |this, cx| {
                            let resized = this.bounds[index].size.width != bounds.size.width;
                            this.bounds[index] = bounds;
                            if resized {
                                cx.notify();
                            }
                        });
                    })
                    .child(viewport)
            });
            let [adjusted, original] = panes;
            screen = screen
                .hero(Hero::compare(
                    ComparePane::new("Adjusted preview", adjusted).subtitle("Linear light + bounded blur"),
                    ComparePane::new("Original reference", original).subtitle("Same immutable frame"),
                ))
                .caption(format!(
                    "{} · timestamp {:.3} s · {} · blur {} px · {} quality",
                    self.format.label(),
                    frame.as_ref().map_or(0., |frame| frame.timestamp().as_secs_f64()),
                    if self.video_stopped {
                        "stopped"
                    } else if self.video_paused {
                        "paused"
                    } else {
                        "playing"
                    },
                    [0, 4, 8, 16][self.blur_index],
                    if self.full_quality { "full" } else { "adaptive" }
                ))
                .notice(problem)
                .notice(adjustments.err().map(|error| format!("Adjustments unavailable: {error}")))
                .notice(blur.err().map(|error| format!("Blur unavailable: {error}")))
                .section_panel(PanelShell::new("Frame mailbox").child(properties(
                    &self.look,
                    [("State", stats.map_or("No source".into(), |stats| format!("{stats:?}")))],
                )));
            screen = self.screen_choices(screen, &[Action::Format, Action::Blur]);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            let _ = window;
            screen = screen
                .hero(Hero::full(div().h(px(200.))))
                .caption("Native video source unavailable on this platform")
                .notice(Some("The generated source requires macOS Metal, Windows D3D11 or Linux Vulkan DMA-BUF."));
        }
        screen = self.screen_switches(screen, &[Action::Quality]);
        let live = self.has_video() && !self.video_stopped;
        let mut bar = if live {
            screen = self.screen_actions(screen, &[Action::Reset, Action::VideoBurst]);
            self.video_player.bar(!self.video_paused, "Resume")
        } else {
            screen = self.screen_actions(screen, &[Action::Reset]);
            self.video_player.bar(false, "Start video").without_actions()
        };
        if !cx.reduce_motion() {
            let adjustments = self
                .adjust_player
                .bar(self.animate, "Animate adjustments")
                .running("Stop adjustments", lucide_svg_static::Icon::Square);
            bar = bar.trailing(adjustments.into_toggle(cx));
        }
        screen = screen.player(bar.dock(true));
        let parameters = [
            Parameter::Opacity,
            Parameter::Radius,
            Parameter::Exposure,
            Parameter::LinearContrast,
            Parameter::LinearSaturation,
            Parameter::Vignette,
        ];
        screen.notice(self.error.as_ref().map(|error| format!("Video error: {error}")))
            .panels(self.parameter_panel("Frame parameters", &parameters), self.adjustment_chain())
            .note("Stop retains the last frame. Restart replaces the source. Pause freezes presentation while the producer can continue publishing to the bounded mailbox.")
            .credits("Generated BGRA frames use Metal on macOS, D3D11 on Windows and Vulkan DMA-BUF on Linux. macOS also supports opaque NV12. Blur uses a bounded SDR target.")
    }
}

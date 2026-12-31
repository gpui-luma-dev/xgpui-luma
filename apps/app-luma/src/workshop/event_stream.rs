use std::sync::Arc;
use std::time::Instant;

use gpui::{Context, Entity, Render, ScrollHandle, Window, div, prelude::*, px};
use xgpui_parley::{TextDirection, typeset::typeset};
use xgpui_luma_l10n::{L10nExt, Message};

use super::pane_type;
use crate::theme::{ColorVizLookExt, Look};
use crate::language::{self, messages::*};

use super::event_log_view::{EventLogView, EventLogViewLookExt, look_event_log_theme};

enum EventOutput {
    Embedded(Entity<EventLogView>),
    Inspector { text: String, scroll: ScrollHandle },
}

pub struct ControlEventStream {
    look: Arc<Look>,
    log_id: &'static str,
    intro: fn() -> Message<'static>,
    output: EventOutput,
    next_index: usize,
    framed: bool,
    /// Whether each line shows its time since the first event (see [`ControlEventStream::with_times`]).
    times: bool,
    /// When the first event was logged.
    started: Option<Instant>,
}

impl ControlEventStream {
    pub fn new(cx: &mut Context<Self>, look: Arc<Look>, log_id: &'static str, intro: fn() -> Message<'static>) -> Self {
        let event_log = look
            .event_log_view(log_id)
            .placeholder(language::text(msg_wsc_events_placeholder))
            .full_width(true)
            .rows(6)
            .font_family(crate::theme::MONO_FAMILY)
            .spawn(cx);

        Self {
            look,
            log_id,
            intro,
            output: EventOutput::Embedded(event_log),
            next_index: 1,
            framed: true,
            times: false,
            started: None,
        }
    }

    pub(super) fn inspector(look: Arc<Look>) -> Self {
        Self {
            look,
            log_id: "workshop-surface-events",
            intro: msg_wsc_events_intro,
            output: EventOutput::Inspector { text: String::new(), scroll: ScrollHandle::new() },
            next_index: 1,
            framed: false,
            times: true,
            started: None,
        }
    }

    pub(super) fn without_card(mut self) -> Self {
        self.framed = false;
        self
    }

    /// Start each line with its time in seconds since the first event, e.g. `[3] 0.712s Change { … }`.
    pub(super) fn with_times(mut self) -> Self {
        self.times = true;
        self
    }

    pub fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        if let EventOutput::Embedded(log) = &self.output {
            log.update(cx, |log, cx| {
                log.set_theme(look_event_log_theme(look.clone()), cx);
                log.set_font_family(crate::theme::MONO_FAMILY, cx);
            });
        }
        self.look = look;
        cx.notify();
    }

    /// How many events have been logged.
    pub(super) fn count(&self) -> usize {
        self.next_index - 1
    }

    /// Everything logged, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn text(&self, cx: &gpui::App) -> String {
        match &self.output {
            EventOutput::Embedded(log) => log.read(cx).text().to_string(),
            EventOutput::Inspector { text, .. } => text.clone(),
        }
    }

    pub fn append_line(&mut self, line: &str, cx: &mut Context<Self>) {
        let line = if self.times {
            let seconds = self.started.get_or_insert_with(Instant::now).elapsed().as_secs_f64();
            format!("[{}] {} {line}", self.next_index, event_time(seconds))
        } else {
            format!("[{}] {line}", self.next_index)
        };
        self.next_index += 1;
        match &mut self.output {
            EventOutput::Embedded(log) => log.update(cx, |log, cx| log.append_line(&line, cx)),
            EventOutput::Inspector { text, scroll } => {
                // Follow new events only while the reader is at the end.
                if scroll.max_offset().y + scroll.offset().y <= px(0.5) {
                    scroll.scroll_to_bottom();
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&line);
            }
        }
        cx.notify();
    }
}

impl Render for ControlEventStream {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        match &self.output {
            EventOutput::Embedded(event_log) => {
                let layout = if self.framed {
                    super::sample_layout::card
                } else {
                    super::sample_layout::section
                };
                layout(
                    &self.look,
                    self.log_id,
                    language::text(msg_wsc_events_title),
                    language::text(self.intro),
                    1120.,
                    event_log.clone(),
                )
            }
            EventOutput::Inspector { text, scroll } => {
                let chrome = self.look.chrome();
                let id = self.log_id;
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .role(gpui::Role::Group)
                    .aria_label(cx.tr_message(msg_wsc_event_log()))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .px(px(self.look.space(12.)))
                    .py(px(self.look.space(6.)))
                    .text_color(chrome.muted_text)
                    .child(language::label(self.intro))
                    .child(
                        div()
                            .debug_selector(|| "lss-inspector-event-text".into())
                            .w_full()
                            .mt(px(self.look.space(6.)))
                            .font_family(pane_type::MONO)
                            .when(text.is_empty(), |d| d.child(language::label(msg_wsc_events_placeholder)))
                            .when(!text.is_empty(), |d| {
                                d.text_color(chrome.body_text).child(
                                    typeset(text.to_owned())
                                        .direction(TextDirection::LeftToRight)
                                        .selectable("lss-event-text"),
                                )
                            }),
                    )
                    .into_any_element()
            }
        }
    }
}

/// An event's time since the first event, to the millisecond: `0.000s`, `12.345s`.
fn event_time(seconds: f64) -> String {
    format!("{seconds:.3}s")
}

#[cfg(test)]
mod tests {
    use super::event_time;

    #[test]
    fn event_times_are_seconds_to_the_millisecond() {
        assert_eq!(event_time(0.0), "0.000s");
        assert_eq!(event_time(0.7123), "0.712s");
        assert_eq!(event_time(12.3456), "12.346s");
    }
}

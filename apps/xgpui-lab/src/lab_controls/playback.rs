//! Pointer activity for the Lab's playback controls, independent of GPU frame delivery.
use gpui::{
    AppContext, Context, Entity, IntoElement, MouseExitEvent, MouseMoveEvent, MouseDownEvent, MouseUpEvent, Pixels,
    Point, Styled, Task, canvas,
};
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(2);

pub(crate) struct PlaybackVisibility {
    last_move: Instant,
    pointer: Option<Point<Pixels>>,
    pressed: bool,
    idle: Option<Task<()>>,
}

impl PlaybackVisibility {
    pub fn new<T: 'static>(cx: &mut Context<T>) -> Entity<Self> {
        let activity =
            cx.new(|cx| Self { last_move: cx.background_executor().now(), pointer: None, pressed: false, idle: None });
        cx.observe(&activity, |_, _, cx| cx.notify()).detach();
        activity
    }

    pub fn visible(&self) -> bool {
        self.idle.is_some() || self.pressed
    }

    pub fn reveal(&mut self, cx: &mut Context<Self>) {
        self.last_move = cx.background_executor().now();
        if self.idle.is_some() {
            return;
        }
        // Extend a single timer instead of spawning a task for every mouse event.
        self.idle = Some(cx.spawn(async move |this, cx| {
            let mut remaining = IDLE;
            loop {
                cx.background_executor().timer(remaining).await;
                let Ok(next) = this.update(cx, |state, cx| {
                    let elapsed = cx.background_executor().now().saturating_duration_since(state.last_move);
                    if elapsed >= IDLE {
                        state.idle = None;
                        cx.notify();
                    }
                    IDLE.saturating_sub(elapsed)
                }) else {
                    break;
                };
                if next.is_zero() {
                    break;
                }
                remaining = next;
            }
        }));
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.pointer = None;
        if self.idle.take().is_some() {
            cx.notify();
        }
    }

    // Observe movement in capture without adding a hitbox. The controls can occlude
    // the drawing surface without generating a false "leave" on the way to a button.
    pub fn track(activity: Entity<Self>) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let bounds = bounds.intersect(&window.content_mask().bounds);
                let moving = activity.downgrade();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = moving.update(cx, |state, cx| {
                            if !bounds.contains(&event.position) {
                                state.leave(cx);
                            } else if state.pointer != Some(event.position) {
                                state.pointer = Some(event.position);
                                state.reveal(cx);
                            }
                        });
                    }
                });
                let down = activity.downgrade();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() && bounds.contains(&event.position) {
                        let _ = down.update(cx, |state, cx| {
                            state.pressed = true;
                            state.reveal(cx);
                        });
                    }
                });
                let up = activity.downgrade();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = up.update(cx, |state, cx| {
                            if std::mem::take(&mut state.pressed) {
                                if bounds.contains(&event.position) {
                                    state.reveal(cx);
                                }
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase.capture() {
                        activity.update(cx, |state, cx| {
                            state.pressed = false;
                            state.leave(cx);
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

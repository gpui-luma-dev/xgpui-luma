//! Pointer activity and reversible fades, independent of content frame delivery.
use gpui::{
    App, AppContext, Context, Window, Entity, IntoElement, MouseExitEvent, MouseMoveEvent, MouseDownEvent,
    MouseUpEvent, Pixels, Point, Styled, Task, canvas,
};
use std::time::{Duration, Instant};

use xgpui_luma::motion::{Easing, MotionSample, MotionState, RunningMotion, Transition};

/// Pointer inactivity before a running overlay fades away.
pub const IDLE: Duration = Duration::from_millis(1500);
/// Duration of a pointer-driven reveal.
pub const FADE_IN: Duration = Duration::from_millis(160);
/// Duration of a pointer-driven dismissal.
pub const FADE_OUT: Duration = Duration::from_millis(280);

/// Sample on the same clock as the idle timer, even when the GPU is idle.
struct Fade {
    start: Instant,
    showing: bool,
    motion: Box<dyn RunningMotion>,
}

impl Fade {
    fn new(start: Instant, showing: bool, from: MotionState) -> Self {
        let transition = if showing {
            Transition::timed(FADE_IN, Easing::OutCubic)
        } else {
            Transition::timed(FADE_OUT, Easing::InOutQuad)
        };
        Self { start, showing, motion: transition.start(from, if showing { 1. } else { 0. }) }
    }

    fn sample(&self, now: Instant) -> MotionSample {
        self.motion.sample(now.saturating_duration_since(self.start))
    }
}

pub(super) struct Activity {
    last_move: Instant,
    pointer: Option<Point<Pixels>>,
    pub expanded: bool,
    pub focus_pending: bool,
    pub auto_hide: bool,
    pressed: bool,
    idle: Option<Task<()>>,
    fade: Option<Fade>,
}

impl Activity {
    pub fn new<T: 'static>(cx: &mut Context<T>) -> Entity<Self> {
        let activity = cx.new(|cx| Self {
            last_move: cx.background_executor().now(),
            pointer: None,
            expanded: false,
            focus_pending: false,
            auto_hide: false,
            pressed: false,
            idle: None,
            fade: None,
        });
        cx.observe(&activity, |_, _, cx| cx.notify()).detach();
        activity
    }

    pub fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        self.expanded = expanded;
        self.focus_pending = expanded;
        if self.auto_hide {
            self.reveal(cx);
        }
        cx.notify();
    }

    fn fade_to(&mut self, showing: bool, now: Instant) {
        // Continue from the current opacity when pointer movement reverses a fade.
        let from = match &self.fade {
            Some(fade) if fade.showing == showing => return,
            Some(fade) => fade.sample(now).state,
            None if showing => return,
            None => MotionState { value: 1., velocity: 0. },
        };
        self.fade = Some(Fade::new(now, showing, from));
    }

    /// Remove fully hidden buttons from hit testing. Keep the bar mounted
    /// during the transition so it can be used as soon as the pointer returns.
    pub fn opacity(&self, pinned: bool, window: &mut Window, cx: &App) -> Option<f32> {
        if pinned || window.last_input_was_keyboard() {
            return Some(1.);
        }
        let Some(fade) = &self.fade else { return Some(1.) };
        if cx.reduce_motion() {
            return fade.showing.then_some(1.);
        }
        let sample = fade.sample(cx.background_executor().now());
        if !sample.complete {
            window.request_animation_frame();
        }
        let opacity = sample.state.value;
        (fade.showing || opacity > 0.).then_some(opacity)
    }

    pub fn reveal(&mut self, cx: &mut Context<Self>) {
        self.last_move = cx.background_executor().now();
        if self.idle.is_some() {
            return;
        }
        self.fade_to(true, self.last_move);
        // Extend a single timer instead of spawning a task for every mouse event.
        self.idle = Some(cx.spawn(async move |this, cx| {
            let mut remaining = IDLE;
            loop {
                cx.background_executor().timer(remaining).await;
                let Ok(next) = this.update(cx, |state, cx| {
                    let elapsed = cx.background_executor().now().saturating_duration_since(state.last_move);
                    if elapsed >= IDLE {
                        state.idle = None;
                        if !state.pressed {
                            state.fade_to(false, state.last_move + IDLE);
                        }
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

    pub fn reset(&mut self) {
        self.pointer = None;
        self.pressed = false;
        self.idle = None;
        self.fade = None;
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.pointer = None;
        self.idle = None;
        if !self.pressed && self.fade.as_ref().is_none_or(|fade| fade.showing) {
            self.fade_to(false, cx.background_executor().now());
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
                                } else {
                                    state.leave(cx);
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
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversal_starts_at_the_current_opacity_and_keeps_the_new_duration() {
        let start = Instant::now();
        let out = Fade::new(start, false, MotionState { value: 1., velocity: 0. });
        let reverse = start + FADE_OUT / 2;
        let halfway = out.sample(reverse).state;
        assert!((halfway.value - 0.5).abs() < 0.001);
        let reveal = Fade::new(reverse, true, halfway);
        assert_eq!(reveal.sample(reverse).state.value, halfway.value);
        let end = reveal.sample(reverse + FADE_IN);
        assert!(end.complete);
        assert_eq!(end.state.value, 1.);
    }
}

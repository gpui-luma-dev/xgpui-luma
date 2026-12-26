//! Pointer activity for the Lab's playback controls, independent of GPU frame delivery.
use gpui::{
    AppContext, Context, Entity, IntoElement, MouseExitEvent, MouseMoveEvent, MouseDownEvent, MouseUpEvent, Pixels,
    Point, Styled, Task, canvas,
};
use std::time::{Duration, Instant};

use xgpui_luma::motion::{Easing, MotionSample, MotionState, RunningMotion, Transition};

pub(crate) const IDLE: Duration = Duration::from_millis(1500);
pub(crate) const FADE_IN: Duration = Duration::from_millis(160);
pub(crate) const FADE_OUT: Duration = Duration::from_millis(280);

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

pub(crate) struct PlaybackVisibility {
    last_move: Instant,
    pointer: Option<Point<Pixels>>,
    expanded: bool,
    auto_hide: bool,
    pressed: bool,
    idle: Option<Task<()>>,
    fade: Option<Fade>,
}

impl PlaybackVisibility {
    pub fn new<T: 'static>(cx: &mut Context<T>) -> Entity<Self> {
        let activity = cx.new(|cx| Self {
            last_move: cx.background_executor().now(),
            pointer: None,
            expanded: false,
            auto_hide: false,
            pressed: false,
            idle: None,
            fade: None,
        });
        cx.observe(&activity, |_, _, cx| cx.notify()).detach();
        activity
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

    fn reset(&mut self) {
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

use crate::language::{display, ui};
use gpui::{App, Div, Focusable, RenderOnce, Window, div, px, prelude::*};
use lucide_svg_static::Icon;
use xgpui_luma::{controls::button::Button, infra::icon::lucide_icon, prelude::HasPresenter, theme::ThemeMode};
use xgpui_luma_look_radix::{self as radix, Look};

pub(crate) fn button(id: &'static str, dark: &Look) -> radix::Button {
    radix::Button::new(id)
        .look(dark)
        .gray()
        .high_contrast(true)
        .ghost()
        .size(radix::ButtonSize::Three)
        .radius(radix::Radius::Full)
}

type Control = Entity<Button<&'static str>>;

fn control<T: 'static>(
    id: &'static str,
    dark: &Look,
    cx: &mut Context<T>,
    action: impl Fn(&mut T, &mut Context<T>) + 'static,
) -> Control {
    button(id, dark)
        .typed("")
        .content(|face, _| {
            let icon = match face.data {
                "Pause" => Icon::Pause,
                "Cancel sweep" | "Stop" | "Stop source" | "Stop adjustments" => Icon::Square,
                "Expand" => Icon::Maximize,
                "Collapse" => Icon::Minimize,
                "Restart" | "Replay" => Icon::RotateCcw,
                _ => Icon::Play,
            };
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .min_w(px(86.))
                .child(lucide_icon(icon, face.foreground(), face.icon_size()))
                .child(display(face.data))
        })
        .with_template_modifier(move |row, _| row.debug_selector(move || id.into()))
        .on_activate(cx, action)
        .spawn(cx)
}

fn label(button: &Control, text: &'static str, cx: &mut App) {
    if *button.read(cx).data() != text {
        button.update(cx, |button, cx| {
            button.set_data(text, cx);
            button.set_aria_label(Some(ui(text)), cx);
        });
    }
}

/// The page owns the clock, motion policy and command semantics. The player
/// only owns control presentation, focus and the pointer idle timer.
#[derive(Clone)]
pub(crate) struct Player {
    activity: Entity<PlaybackVisibility>,
    toggle: Control,
    expand: Control,
    actions: Vec<(Control, &'static str)>,
}

impl Player {
    pub fn new<T: 'static>(
        id: &'static str,
        look: &Look,
        cx: &mut Context<T>,
        toggle: impl Fn(&mut T, &mut Context<T>) + 'static,
    ) -> Self {
        let dark = look.fork();
        dark.set_mode(ThemeMode::Dark);
        let activity = PlaybackVisibility::new(cx);
        let toggle = control(id, &dark, cx, toggle);
        let state = activity.clone();
        let expand = control("player-expand", &dark, cx, move |_, cx| {
            state.update(cx, |state, cx| {
                state.expanded = !state.expanded;
                if state.auto_hide {
                    state.reveal(cx);
                }
                cx.notify();
            });
        });
        Self { activity, toggle, expand, actions: Vec::new() }
    }

    pub fn action<T: 'static>(
        mut self,
        id: &'static str,
        title: &'static str,
        look: &Look,
        cx: &mut Context<T>,
        action: impl Fn(&mut T, &mut Context<T>) + 'static,
    ) -> Self {
        let dark = look.fork();
        dark.set_mode(ThemeMode::Dark);
        self.actions.push((control(id, &dark, cx, action), title));
        self
    }

    /// A cached page must reopen in its normal layout, even if the mouse
    /// was down or an expanded preview was open when navigating away.
    pub fn leave(&self, cx: &mut App) {
        self.activity.update(cx, |state, _| {
            state.expanded = false;
            state.auto_hide = false;
            state.reset();
        });
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn toggle(&self) -> Control {
        self.toggle.clone()
    }

    pub fn bar(&self, playing: bool, start: &'static str) -> PlayerBar {
        PlayerBar {
            player: self.clone(),
            playing,
            start,
            running: "Pause",
            placement: Placement::Overlay,
            expand: true,
            enabled: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Placement {
    Overlay,
    Above,
    Below,
}

#[derive(IntoElement)]
pub(crate) struct PlayerBar {
    player: Player,
    playing: bool,
    start: &'static str,
    running: &'static str,
    placement: Placement,
    expand: bool,
    enabled: bool,
}

impl PlayerBar {
    pub fn without_actions(mut self) -> Self {
        self.player.actions.clear();
        self
    }

    pub fn companion(mut self, other: &Player, title: &'static str) -> Self {
        self.player.actions.push((other.toggle.clone(), title));
        self
    }
    /// Wrapped comparisons can be several screens tall. Keep the shared
    /// control visible before scrolling through the first row of previews.
    pub fn above(mut self) -> Self {
        self.placement = Placement::Above;
        self
    }

    pub fn dock(mut self, dock: bool) -> Self {
        self.placement = if dock { Placement::Below } else { Placement::Overlay };
        self
    }
    /// Measured runs must keep a stable viewport and can only be cancelled.
    pub fn sweep(mut self) -> Self {
        self.running = "Cancel sweep";
        self.expand = false;
        self.placement = Placement::Below;
        self
    }

    pub fn stop(mut self) -> Self {
        self.running = "Stop";
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Editors already have an independent full-window preview command.
    pub fn editor(mut self) -> Self {
        self.expand = false;
        self
    }
    pub fn expanded(&self, cx: &App) -> bool {
        self.expand && self.player.activity.read(cx).expanded
    }
    pub fn dock_height(&self) -> Pixels {
        if self.placement == Placement::Overlay {
            px(0.)
        } else {
            px(72.)
        }
    }
    // Only a running overlay obscures the preview. Docks have dedicated space.
    fn auto_hide(&self) -> bool {
        self.playing && self.placement == Placement::Overlay
    }

    pub fn attach(self, stage: Div) -> Div {
        let reserve = self.dock_height();
        stage
            .relative()
            .when(self.placement == Placement::Above, |stage| stage.pt(reserve))
            .when(self.placement == Placement::Below, |stage| stage.pb(reserve))
            .when(self.auto_hide(), |stage| stage.child(PlaybackVisibility::track(self.player.activity.clone())))
            .child(self)
    }
    pub fn focus_view(&self, stage: Div, window: &mut Window, cx: &mut App) -> Div {
        if *self.player.expand.read(cx).data() != "Collapse" {
            window.focus(&self.player.expand.focus_handle(cx), cx);
        }
        let activity = self.player.activity.clone();
        stage.on_action(move |_: &xgpui_luma::focus::EscapeFocus, _, cx| {
            activity.update(cx, |state, cx| {
                state.expanded = false;
                if state.auto_hide {
                    state.reveal(cx);
                }
                cx.notify();
            });
            cx.stop_propagation();
        })
    }
}

impl RenderOnce for PlayerBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let expanded = self.expanded(cx);
        let auto_hide = self.auto_hide();
        let p = self.player;
        let title = if self.playing { self.running } else { self.start };
        if p.activity.read(cx).auto_hide != auto_hide {
            p.activity.update(cx, |state, cx| {
                state.auto_hide = auto_hide;
                if auto_hide {
                    state.reveal(cx);
                } else {
                    state.reset();
                }
            });
        }
        label(&p.toggle, title, cx);
        label(&p.expand, if expanded { "Collapse" } else { "Expand" }, cx);
        if p.toggle.read(cx).is_enabled() != self.enabled {
            p.toggle.update(cx, |b, cx| b.set_enabled(self.enabled, cx));
        }
        let Some(opacity) = p.activity.read(cx).opacity(!auto_hide, window, cx) else {
            return div().absolute().when(expanded, |stage| stage.track_focus(&p.expand.focus_handle(cx)));
        };
        let mut bar = div()
            .debug_selector(|| "animation-player".into())
            .opacity(opacity)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .flex_wrap()
            .max_w_full()
            .gap_1()
            .p_1()
            .rounded_3xl()
            .bg(gpui::rgba(0x222228f2))
            .border_1()
            .border_color(gpui::rgba(0xffffff30))
            .shadow_md()
            .child(p.toggle);
        for (button, title) in p.actions {
            label(&button, title, cx);
            bar = bar.child(button);
        }
        if self.expand {
            bar = bar.child(div().w(px(1.)).h(px(22.)).bg(gpui::white().opacity(0.35))).child(p.expand);
        }
        div()
            .absolute()
            .when_else(self.placement == Placement::Above, |d| d.top_3(), |d| d.bottom_3())
            .left_2()
            .right_2()
            .flex()
            .justify_center()
            .child(bar)
    }
}

/// Tests have a virtual clock but no display link. Deliver the requested
/// frame so assertions see the opacity sampled at the end of the interval.
#[cfg(all(test, feature = "test-support"))]
pub(crate) fn advance_frame(cx: &mut gpui::VisualTestContext, elapsed: Duration) {
    cx.run_until_parked();
    cx.executor().advance_clock(elapsed);
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

/// Presentation time for GPU workers. A resize during pause can redraw the
/// held pose, and resuming excludes the entire paused interval.
pub(crate) struct PlaybackClock {
    origin: Instant,
    held: Option<Instant>,
}

impl PlaybackClock {
    pub fn new() -> Self {
        Self { origin: Instant::now(), held: None }
    }
    pub fn set_paused(&mut self, paused: bool) {
        self.set_paused_at(paused, Instant::now());
    }
    fn set_paused_at(&mut self, paused: bool, now: Instant) {
        match (self.held, paused) {
            (None, true) => self.held = Some(now),
            (Some(at), false) => {
                self.origin += now - at;
                self.held = None;
            }
            _ => {}
        }
    }
    pub fn paused(&self) -> bool {
        self.held.is_some()
    }
    pub fn seconds(&self) -> f32 {
        (self.held.unwrap_or_else(Instant::now) - self.origin).as_secs_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pausing_twice_and_resizing_cannot_advance_a_gpu_scene() {
        let mut clock = PlaybackClock::new();
        let start = clock.origin;
        for (second, paused) in [(1, true), (3, true), (5, false), (7, true)] {
            clock.set_paused_at(paused, start + Duration::from_secs(second));
            if paused {
                assert_eq!(clock.seconds(), if second == 7 { 3. } else { 1. });
            }
        }
    }
}

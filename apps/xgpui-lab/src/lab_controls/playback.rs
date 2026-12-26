//! Shared Lab playback control. Pages supply commands, clocks and optional controls.
mod activity;
mod style;
use activity::Activity;
#[cfg(all(test, feature = "test-support"))]
pub(crate) use activity::{IDLE, FADE_IN, FADE_OUT};
pub(crate) use style::PlayerStyle;
use crate::language::{display, ui};
use gpui::{
    AnyElement, App, Context, Div, Entity, Focusable, Window, Pixels, SharedString, RenderOnce, div, px, prelude::*,
};
use lucide_svg_static::Icon;
use std::time::Instant;
#[cfg(test)]
use std::time::Duration;
use xgpui_luma::{controls::button::Button, infra::icon::lucide_icon, prelude::HasPresenter};
use xgpui_luma_look_radix::{self as radix, Look};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlayerFace {
    pub label: &'static str,
    icon: Icon,
}

type Control = Entity<Button<PlayerFace>>;

fn button(style: &PlayerStyle, id: SharedString) -> radix::Button<PlayerFace> {
    style
        .button(id.clone())
        .typed(PlayerFace { label: "", icon: Icon::Play })
        .with_template_modifier(move |row, _| {
            let id = id.clone();
            row.debug_selector(move || id.to_string())
        })
}

fn content(builder: radix::Button<PlayerFace>, width: Pixels) -> radix::Button<PlayerFace> {
    builder.content(move |face, _| {
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .min_w(width)
            .child(lucide_icon(face.data.icon, face.foreground(), face.icon_size()))
            .child(display(face.data.label))
    })
}

fn sync(control: &Control, title: &'static str, icon: Icon, enabled: bool, cx: &mut App) {
    let face = PlayerFace { label: title, icon };
    let current = control.read(cx);
    let changed = current.data() != &face;
    if changed || current.is_enabled() != enabled {
        control.update(cx, |button, cx| {
            if changed {
                button.set_aria_label(Some(ui(title)), cx);
                button.set_data(face, cx);
            }
            if button.is_enabled() != enabled {
                button.set_enabled(enabled, cx);
            }
        });
    }
}

/// Build a player with the same Radix look for its buttons and any extra commands.
pub(crate) struct PlayerBuilder {
    style: PlayerStyle,
    toggle: radix::Button<PlayerFace>,
    expand: radix::Button<PlayerFace>,
    width: Pixels,
}

impl PlayerStyle {
    pub fn builder(&self, id: &'static str) -> PlayerBuilder {
        PlayerBuilder {
            style: self.clone(),
            toggle: button(self, id.into()),
            expand: button(self, format!("{id}-expand").into()),
            width: px(86.),
        }
    }
}

impl PlayerBuilder {
    pub fn toggle_min_width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    pub fn on_toggle<T: 'static>(
        mut self,
        cx: &Context<T>,
        action: impl Fn(&mut T, &mut Context<T>) + 'static,
    ) -> Self {
        self.toggle = self.toggle.on_activate(cx, action);
        self
    }

    pub fn spawn<T: 'static>(self, cx: &mut Context<T>) -> Player {
        let activity = Activity::new(cx);
        let state = activity.clone();
        let expand = content(self.expand, px(86.))
            .on_activate(cx, move |_, cx| {
                state.update(cx, |s, cx| s.set_expanded(!s.expanded, cx));
            })
            .spawn(cx);
        let toggle = content(self.toggle, self.width).spawn(cx);
        Player { activity, toggle, expand, style: self.style, actions: Vec::new() }
    }
}

#[derive(Clone)]
pub(crate) struct Player {
    activity: Entity<Activity>,
    toggle: Control,
    expand: Control,
    style: PlayerStyle,
    actions: Vec<Entity<Button>>,
}

impl Player {
    pub fn new<T: 'static>(
        id: &'static str,
        look: &Look,
        cx: &mut Context<T>,
        toggle: impl Fn(&mut T, &mut Context<T>) + 'static,
    ) -> Self {
        PlayerStyle::new(look).builder(id).on_toggle(cx, toggle).spawn(cx)
    }

    pub fn action<T: 'static>(
        mut self,
        id: &'static str,
        title: &'static str,
        icon: Icon,
        cx: &mut Context<T>,
        action: impl Fn(&mut T, &mut Context<T>) + 'static,
    ) -> Self {
        let button = self
            .style
            .button(id)
            .icon(icon)
            .with_template_modifier(move |row, _| row.debug_selector(move || id.into()))
            .on_activate(cx, action)
            .spawn(cx);
        button.update(cx, |button, cx| button.set_label(ui(title), cx));
        self.actions.push(button);
        self
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn toggle(&self) -> Control {
        self.toggle.clone()
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(crate) fn expand(&self) -> Control {
        self.expand.clone()
    }

    pub fn expanded(&self, cx: &App) -> bool {
        self.activity.read(cx).expanded
    }

    /// Reveal a running overlay after an external command or a stage change.
    pub fn reveal(&self, cx: &mut App) {
        self.activity.update(cx, Activity::reveal);
    }

    /// Cancel pending pointer activity and close the expanded view on navigation.
    pub fn leave(&self, cx: &mut App) {
        self.activity.update(cx, |state, _| {
            state.expanded = false;
            state.focus_pending = false;
            state.auto_hide = false;
            state.reset();
        });
    }

    /// Route Escape through the expanded stage, including while the bar is hidden.
    pub fn focus_view(&self, stage: Div, window: &mut Window, cx: &mut App) -> Div {
        if self.activity.read(cx).focus_pending {
            self.activity.update(cx, |state, _| state.focus_pending = false);
            window.focus(&self.expand.focus_handle(cx), cx);
        }
        let activity = self.activity.clone();
        stage.on_action(move |_: &xgpui_luma::focus::EscapeFocus, _, cx| {
            activity.update(cx, |state, cx| state.set_expanded(false, cx));
            cx.stop_propagation();
        })
    }

    pub fn bar(&self, playing: bool, start: &'static str) -> PlayerBar {
        PlayerBar {
            player: self.clone(),
            playing,
            title: if playing { "Pause" } else { start },
            icon: if playing { Icon::Pause } else { Icon::Play },
            placement: Placement::Overlay,
            expand: true,
            enabled: true,
            hidden: false,
            leading: None,
            trailing: Vec::new(),
            selector: "animation-player",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Placement {
    Overlay,
    Above,
    Below,
    Inline,
}

/// Per-frame configuration. Use [`Self::attach`] for a stage or [`Self::inline`]
/// as a normal child when the host already reserves space.
#[derive(IntoElement)]
pub(crate) struct PlayerBar {
    player: Player,
    playing: bool,
    title: &'static str,
    icon: Icon,
    placement: Placement,
    expand: bool,
    enabled: bool,
    hidden: bool,
    leading: Option<AnyElement>,
    trailing: Vec<AnyElement>,
    selector: &'static str,
}

impl PlayerBar {
    pub fn debug_selector(mut self, id: &'static str) -> Self {
        self.selector = id;
        self
    }
    /// Place one host-supplied element before the toggle.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }
    /// Append a host-supplied element between the toggle and expansion control.
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing.push(element.into_any_element());
        self
    }

    pub fn start_icon(mut self, icon: Icon) -> Self {
        if !self.playing {
            self.icon = icon;
        }
        self
    }

    pub fn running(mut self, title: &'static str, icon: Icon) -> Self {
        if self.playing {
            self.title = title;
            self.icon = icon;
        }
        self
    }

    pub fn stop(self) -> Self {
        self.running("Stop", Icon::Square)
    }

    /// Keep measured runs in a fixed viewport.
    pub fn sweep(mut self) -> Self {
        self.expand = false;
        self.running("Cancel sweep", Icon::Square).dock(true)
    }

    pub fn without_actions(mut self) -> Self {
        self.player.actions.clear();
        self
    }

    /// Reserve space above the stage.
    pub fn above(mut self) -> Self {
        self.placement = Placement::Above;
        self
    }
    /// Reserve space below the stage, or use an overlay when false.
    pub fn dock(mut self, dock: bool) -> Self {
        self.placement = if dock { Placement::Below } else { Placement::Overlay };
        self
    }
    /// Place the bar in normal layout flow without any auto-hide behavior.
    pub fn inline(mut self) -> Self {
        self.placement = Placement::Inline;
        self
    }
    /// Disable only the primary command. Auxiliary controls own their enabled states.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Omit expansion when the host must preserve its viewport.
    pub fn editor(mut self) -> Self {
        self.expand = false;
        self
    }
    /// Temporarily remove the overlay from hit testing during direct manipulation.
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }
    pub fn expanded(&self, cx: &App) -> bool {
        self.expand && self.player.expanded(cx)
    }
    /// Vertical space reserved by an attached dock.
    pub fn dock_height(&self) -> Pixels {
        match self.placement {
            Placement::Above | Placement::Below => px(72.),
            _ => px(0.),
        }
    }
    fn auto_hide(&self) -> bool {
        self.playing && self.placement == Placement::Overlay
    }
    /// Add the bar and any required pointer tracking to a stage.
    pub fn attach(self, stage: Div) -> Div {
        let reserve = self.dock_height();
        stage
            .relative()
            .when(self.placement == Placement::Above, |stage| stage.pt(reserve))
            .when(self.placement == Placement::Below, |stage| stage.pb(reserve))
            .when(self.auto_hide(), |stage| stage.child(Activity::track(self.player.activity.clone())))
            .child(self)
    }
    pub fn focus_view(&self, stage: Div, window: &mut Window, cx: &mut App) -> Div {
        self.player.focus_view(stage, window, cx)
    }

    fn sync_toggle(&self, cx: &mut App) {
        sync(&self.player.toggle, self.title, self.icon, self.enabled, cx);
    }

    /// Use just this player's command inside another toolbar.
    pub fn into_toggle(self, cx: &mut App) -> Control {
        self.sync_toggle(cx);
        self.player.toggle
    }
}

impl RenderOnce for PlayerBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let expanded = self.expanded(cx);
        let auto_hide = self.auto_hide();
        self.sync_toggle(cx);
        let p = self.player;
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

        if self.expand {
            let (label, icon) = if expanded {
                ("Collapse", Icon::Minimize)
            } else {
                ("Expand", Icon::Maximize)
            };
            sync(&p.expand, label, icon, true, cx);
        }
        let state = p.activity.read(cx);
        let Some(opacity) = state.opacity(!auto_hide, window, cx).filter(|_| !self.hidden) else {
            return div().absolute().when(expanded, |stage| stage.track_focus(&p.expand.focus_handle(cx)));
        };
        let bar = div()
            .debug_selector(move || self.selector.to_string())
            .opacity(opacity)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .flex_wrap()
            .max_w_full()
            .children(self.leading)
            .child(p.toggle)
            .children(p.actions)
            .children(self.trailing)
            .when(self.expand, |row| row.child(p.style.divider()).child(p.expand));
        div()
            .flex()
            .justify_center()
            .when_else(
                self.placement == Placement::Inline,
                |row| row.flex_shrink_0(),
                |row| {
                    row.absolute().left_2().right_2().when_else(
                        self.placement == Placement::Above,
                        |d| d.top_3(),
                        |d| d.bottom_3(),
                    )
                },
            )
            .child(p.style.surface(bar))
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
    #[cfg(feature = "test-support")]
    #[test]
    fn player_uses_a_local_dark_look_and_forwards_the_toggle_to_the_page() {
        use gpui::{Render, TestAppContext};
        use xgpui_luma::theme::ThemeMode;
        struct Preview {
            player: Player,
            playing: bool,
        }
        impl Render for Preview {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.player.bar(self.playing, "Start").attach(div().size_full())
            }
        }
        let look = Look::built_in();
        look.set_mode(ThemeMode::Light);
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_, cx| Preview {
            player: Player::new("transport", &look, cx, |view: &mut Preview, cx| {
                view.playing = !view.playing;
                cx.notify();
            }),
            playing: false,
        });
        cx.run_until_parked();
        let at = cx.debug_bounds("transport").unwrap().center();
        cx.simulate_click(at, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let view = view.read(cx);
            assert!(view.playing);
            assert_eq!(look.mode(), ThemeMode::Light);
            assert_eq!(view.player.style.look().mode(), ThemeMode::Dark);
            let face = view.player.toggle.read(cx).data();
            assert_eq!(face, &PlayerFace { label: "Pause", icon: Icon::Pause });
        });
    }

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

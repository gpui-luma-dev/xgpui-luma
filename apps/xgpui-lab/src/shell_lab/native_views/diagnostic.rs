//! A single, separately focused SDR window. Nothing is attached to the Lab shell.
use super::appkit::{self, Controls, Field};
use crate::{
    language::ui,
    screen::{TextRole, properties, readout, text},
    theme::ColorVizLookExt,
};
use gpui::{prelude::*, *};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use xgpui_luma::controls::{
    button::{Button, ButtonEvent},
    resizable_panels::{ResizablePanelSpec, ResizablePanels},
    textfield::TextField,
};
use xgpui_luma_look_radix::{self as radix, Look};

actions!(
    native_views,
    [
        NextInput,
        PreviousInput,
        Reserved,
        Ordinary,
        ShowOverlay,
        DismissOverlay,
        MenuCut,
        MenuCopy,
        MenuPaste,
        MenuSelectAll
    ]
);

const CONTEXT: &str = "NativeViews";
const OVERLAY: &str = "NativeViewsOverlay";

pub(crate) fn bind_keys(cx: &mut App) {
    // No element sets the menu context. It supplies key equivalents for AppKit
    // without intercepting the SDK inputs' own editing bindings.
    let menu = Some("NativeViewsMenuOnly");
    cx.bind_keys([
        KeyBinding::new("tab", NextInput, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PreviousInput, Some(CONTEXT)),
        KeyBinding::new("cmd-k", Reserved, Some(CONTEXT)),
        KeyBinding::new("f3", Ordinary, Some(CONTEXT)),
        KeyBinding::new("cmd-shift-p", ShowOverlay, Some(CONTEXT)),
        KeyBinding::new("escape", DismissOverlay, Some(OVERLAY)),
        KeyBinding::new("cmd-x", MenuCut, menu),
        KeyBinding::new("cmd-c", MenuCopy, menu),
        KeyBinding::new("cmd-v", MenuPaste, menu),
        KeyBinding::new("cmd-a", MenuSelectAll, menu),
    ]);
}

fn edit_menu(active: bool, cx: &App) {
    if active {
        let label = |s| ui(s).resolve(cx);
        cx.set_menus([
            crate::app_menu(),
            Menu::new(label("Edit")).items([
                MenuItem::os_action(label("Cut"), MenuCut, OsAction::Cut),
                MenuItem::os_action(label("Copy"), MenuCopy, OsAction::Copy),
                MenuItem::os_action(label("Paste"), MenuPaste, OsAction::Paste),
                MenuItem::os_action(label("Select All"), MenuSelectAll, OsAction::SelectAll),
            ]),
        ]);
    } else {
        cx.set_menus([crate::app_menu()]);
    }
}

pub(super) fn open(look: Arc<Look>, cx: &mut App) -> anyhow::Result<()> {
    if let Some(handle) = cx
        .windows()
        .iter()
        .filter_map(|w| w.downcast::<Diagnostic>())
        .find(|handle| handle.read(cx).is_ok_and(|lab| Arc::ptr_eq(&lab.look, &look)))
    {
        return handle.update(cx, |_, window, _| window.activate_window());
    }
    let bounds = Bounds::centered(None, size(px(1100.), px(780.)), cx);
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(880.), px(710.))),
            use_display_p3: false,
            ..Default::default()
        },
        |window, cx| {
            window.set_window_title(&ui("Native Views").resolve(cx));
            cx.new(|cx| Diagnostic::new(look, window, cx))
        },
    )?;
    handle.update(cx, |lab, window, cx| {
        if let Err(error) = lab.attach(window, cx) {
            window.remove_window();
            return Err(error);
        }
        cx.observe_window_activation(window, |_, window, cx| edit_menu(window.is_window_active(), cx))
            .detach();
        cx.on_release(|_, cx| edit_menu(false, cx)).detach();
        edit_menu(true, cx);
        window.activate_window();
        window.focus(&lab.before.focus_handle(cx), cx);
        Ok(())
    })?
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Command {
    Visibility,
    Field,
    Box,
    Corners,
    Background,
    Wide,
    Default,
    Badge,
    Overlay,
}

struct Diagnostic {
    look: Arc<Look>,
    before: TextField,
    after: TextField,
    field: Option<Field>,
    controls: Option<Controls>,
    panels: Entity<ResizablePanels>,
    buttons: Vec<(Command, Entity<Button>)>,
    scroll: ScrollHandle,
    overlay: FocusHandle,
    restore: Option<FocusHandle>,
    hidden: bool,
    rounded: bool,
    background: usize,
    motion: Option<Instant>,
    transport: crate::lab_controls::playback::Player,
    reserved: usize,
    ordinary: usize,
    badge_hits: usize,
    overlay_hits: usize,
    responder: String,
    values: Option<(bool, f64)>,
    status: String,
    _poll: Option<Task<()>>,
}

impl Diagnostic {
    fn new(look: Arc<Look>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |id: &'static str, label: &'static str| {
            radix::TextField::new(id)
                .look(&look)
                .surface()
                .placeholder(ui(label))
                .aria_label(ui(label))
                .full_width(true)
                .spawn(cx)
        };
        let before = input("native-before", "First GPUI input");
        let after = input("native-after", "Second GPUI input");
        let pane = |keyboard| {
            let owner = cx.weak_entity();
            ResizablePanelSpec::new_render_with(move |cx| {
                let Some(owner) = owner.upgrade() else { return div() };
                let lab = owner.read(cx);
                if keyboard {
                    lab.keyboard(owner.downgrade(), cx)
                } else {
                    lab.compositing(cx)
                }
            })
            .min(px(365.))
        };
        let panels = radix::resizable_panels_builder(&look, "native-panes")
            .handle_grip(true)
            .panels([pane(true).size(px(470.)), pane(false)])
            .spawn(cx);
        let buttons = [
            Command::Visibility,
            Command::Field,
            Command::Box,
            Command::Corners,
            Command::Background,
            Command::Wide,
            Command::Default,
            Command::Badge,
            Command::Overlay,
        ]
        .map(|command| {
            let button = radix::Button::new(format!("native-{command:?}"))
                .look(&look)
                .with_template_modifier(move |root, _| root.debug_selector(move || format!("native-{command:?}")));
            let button = match command {
                Command::Badge | Command::Overlay => button.solid(),
                _ => button.outline(),
            }
            .spawn(cx);
            cx.subscribe_in(&button, window, move |lab: &mut Self, _, event: &ButtonEvent, window, cx| {
                if matches!(event, ButtonEvent::Activate) {
                    lab.command(command, window, cx);
                }
            })
            .detach();
            (command, button)
        })
        .to_vec();
        let handle = window.window_handle();
        xgpui_luma::theme::observe_theme_revision(cx, move |lab: &mut Self, cx| {
            let mode = lab.look.mode();
            lab.apply_background(cx);
            lab.panels.update(cx, |_, cx| cx.notify());
            cx.notify();
            if !cx.is_test() {
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, _| {
                        if let Err(error) = crate::native_appearance::sync(window, mode) {
                            log::warn!("could not synchronize native appearance: {error:#}");
                        }
                        window.refresh();
                    });
                });
            }
        })
        .detach();
        let lab = Self {
            look: look.clone(),
            before,
            after,
            field: None,
            controls: None,
            panels,
            buttons,
            scroll: ScrollHandle::new(),
            overlay: cx.focus_handle(),
            restore: None,
            hidden: false,
            rounded: false,
            background: 0,
            motion: None,
            transport: crate::lab_controls::playback::Player::new("native-Motion", &look, cx, |lab, cx| {
                lab.motion = lab.motion.is_none().then(Instant::now);
                cx.notify();
            }),
            reserved: 0,
            ordinary: 0,
            badge_hits: 0,
            overlay_hits: 0,
            responder: "—".into(),
            values: None,
            status: "Default SDR".into(),
            _poll: None,
        };
        lab.sync_buttons(cx);
        lab
    }

    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<()> {
        if let Err(error) = crate::native_appearance::sync(window, self.look.mode()) {
            log::warn!("could not synchronize native appearance: {error:#}");
        }
        self.add_field(window, cx)?;
        self.add_box(window, cx)?;
        self.apply_background(cx);
        self.sync_buttons(cx);
        // AppKit updates these controls outside GPUI's event stream.
        self._poll = Some(cx.spawn_in(window, async move |owner, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                if owner
                    .update(cx, |lab, cx| {
                        let responder = appkit::responder(lab.field.as_ref(), lab.controls.as_ref());
                        let values = lab.controls.as_ref().map(Controls::values);
                        if lab.responder != responder || values != lab.values {
                            lab.responder = responder;
                            lab.values = values;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
        Ok(())
    }

    fn add_field(&mut self, window: &mut Window, cx: &mut App) -> anyhow::Result<()> {
        let field = Field::new(window, cx)?;
        Self::reserve(&field.handle);
        self.field = Some(field);
        Ok(())
    }

    fn add_box(&mut self, window: &mut Window, cx: &mut App) -> anyhow::Result<()> {
        let controls = Controls::new(window, cx)?;
        Self::reserve(&controls.handle);
        controls.round(self.rounded);
        self.controls = Some(controls);
        Ok(())
    }

    fn reserve(view: &NativeView) {
        view.reserve_action::<NextInput>();
        view.reserve_action::<PreviousInput>();
        view.reserve_action::<Reserved>();
        view.reserve_action::<ShowOverlay>();
    }

    fn sync_buttons(&self, cx: &mut App) {
        for (command, button) in &self.buttons {
            let label = match command {
                Command::Visibility => {
                    if self.hidden {
                        "Show views"
                    } else {
                        "Hide views"
                    }
                }
                Command::Field => {
                    if self.field.is_some() {
                        "Detach field"
                    } else {
                        "Create field"
                    }
                }
                Command::Box => {
                    if self.controls.is_some() {
                        "Detach box"
                    } else {
                        "Create box"
                    }
                }
                Command::Corners => {
                    if self.rounded {
                        "Square corners"
                    } else {
                        "Round corners"
                    }
                }
                Command::Background => "Cycle background",
                Command::Wide => "Request wide SDR",
                Command::Default => "Restore SDR",
                Command::Badge => "GPUI badge",
                Command::Overlay => "Test overlay",
            };
            button.update(cx, |b, cx| b.set_label(ui(label), cx));
        }
    }

    fn apply_background(&self, cx: &mut App) {
        let panel = self.look.chrome().panel_background;
        let color = match self.background {
            0 => panel,
            1 => rgb(0xff00ff).into(),
            _ => Hsla::transparent_black(),
        };
        if let Some(field) = &self.field {
            field.set_panel_color(panel);
            field.handle.set_background(color, cx);
        }
        if let Some(controls) = &self.controls {
            controls.set_panel_color(panel);
            controls.handle.set_background(color, cx);
        }
    }

    fn command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = self.apply(command, window, cx) {
            self.status = match command {
                Command::Wide if self.field.is_some() || self.controls.is_some() => {
                    "Wide SDR refused while native views are attached".into()
                }
                Command::Field | Command::Box if window.color_status().requested() == WindowColorMode::WideGamutSdr => {
                    "Restore default SDR to attach a native view".into()
                }
                _ => format!("{} · {error:#}", ui("Refused").resolve(cx)),
            };
        }
        if self.hidden || self.controls.is_none() {
            self.motion = None;
        }
        if matches!(command, Command::Field | Command::Box | Command::Visibility | Command::Corners) {
            self.sync_buttons(cx);
        }
        cx.notify();
    }

    fn apply(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<()> {
        match command {
            Command::Field => {
                if self.field.take().is_none() {
                    self.add_field(window, cx)?;
                    self.apply_background(cx);
                }
            }
            Command::Box => {
                if self.controls.take().is_none() {
                    self.add_box(window, cx)?;
                    self.apply_background(cx);
                }
                self.values = self.controls.as_ref().map(Controls::values);
            }
            Command::Wide | Command::Default => {
                let mode = if command == Command::Wide {
                    WindowColorMode::WideGamutSdr
                } else {
                    WindowColorMode::Default
                };
                let status = window.set_color_mode(mode)?;
                self.status = format!("{:?}", status.requested());
            }
            Command::Visibility => self.hidden = !self.hidden,
            Command::Corners => {
                self.rounded = !self.rounded;
                if let Some(controls) = &self.controls {
                    controls.round(self.rounded);
                }
            }
            Command::Background => {
                self.background = (self.background + 1) % 3;
                self.apply_background(cx);
            }
            Command::Badge => self.badge_hits += 1,
            Command::Overlay => self.overlay_hits += 1,
        }
        Ok(())
    }

    fn focus_ring(&self, cx: &App) -> Vec<(&'static str, FocusHandle)> {
        let mut ring = vec![("First GPUI input", self.before.focus_handle(cx))];
        if !self.hidden
            && let Some(field) = &self.field
        {
            ring.push(("NSTextField", field.handle.focus_handle(cx)));
        }
        ring.push(("Second GPUI input", self.after.focus_handle(cx)));
        ring
    }

    fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        // NativeView's focus handle cannot itself be a tab stop.
        let ring = self.focus_ring(cx);
        let current = ring.iter().position(|(_, handle)| handle.is_focused(window));
        let index = match (current, forward) {
            (Some(i), true) => (i + 1) % ring.len(),
            (Some(i), false) => (i + ring.len() - 1) % ring.len(),
            (None, true) => 0,
            (None, false) => ring.len() - 1,
        };
        self.restore = None;
        window.focus(&ring[index].1, cx);
        cx.notify();
    }

    fn toggle_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.restore.take() {
            window.focus(&handle, cx);
        } else {
            self.restore = Some(window.focused(cx).unwrap_or_else(|| self.before.focus_handle(cx)));
            window.focus(&self.overlay, cx);
        }
        cx.notify();
    }

    fn button(&self, command: Command) -> Entity<Button> {
        self.buttons.iter().find(|(id, _)| *id == command).expect("registered button").1.clone()
    }

    fn pane(&self, title: &'static str) -> Div {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(self.look.chrome().panel_background)
            .child(text(&self.look, TextRole::Section, title))
    }

    fn keyboard(&self, owner: WeakEntity<Self>, cx: &App) -> Div {
        let chrome = self.look.chrome();
        let field = self.field.as_ref().filter(|_| !self.hidden);
        let mut slot = div().relative().h(px(32.)).w_full().flex_none().debug_selector(|| "native-slot".into());
        if let Some(field) = field {
            slot = slot.child(field.handle.clone());
        } else {
            slot =
                slot.child(text(&self.look, TextRole::Label, if self.field.is_some() { "Hidden" } else { "Detached" }));
        }
        if self.restore.is_some() {
            slot = slot.child(
                div().absolute().inset_0().child(
                    deferred(
                        div()
                            .id("native-overlay")
                            .key_context(OVERLAY)
                            .track_focus(&self.overlay)
                            .debug_selector(|| "native-overlay".into())
                            .on_mouse_down_out(move |_, window, cx| {
                                let _ = owner.update(cx, |lab, cx| {
                                    if lab.restore.is_some() {
                                        lab.toggle_overlay(window, cx);
                                    }
                                });
                            })
                            .occlude()
                            .w_full()
                            .h(px(42.))
                            .px_2()
                            .rounded_md()
                            .shadow_lg()
                            .flex()
                            .items_center()
                            .gap_2()
                            .bg(chrome.content_background)
                            .child(self.button(Command::Overlay))
                            .child(text(&self.look, TextRole::Label, "Escape restores focus"))
                            .child(self.overlay_hits.to_string()),
                    )
                    .with_priority(1),
                ),
            );
        }
        self.pane("Keyboard and focus")
            .child(text(
                &self.look,
                TextRole::Caption,
                "Tab and Shift-Tab move through the three inputs. Try Select All, Copy and Paste in each.",
            ))
            .child(self.before.clone())
            .child(slot)
            .child(self.after.clone())
            .child(text(
                &self.look,
                TextRole::Caption,
                "Command-K reaches GPUI first. F3 reaches GPUI only if the native control passes it on.",
            ))
            .child(properties(
                &self.look,
                [
                    ("Command-K", self.reserved.to_string()),
                    ("F3", self.ordinary.to_string()),
                    ("First responder", self.responder.clone()),
                ],
            ))
            .child(text(
                &self.look,
                TextRole::Caption,
                "Command-Shift-P opens a GPUI overlay above the native field. Escape restores focus.",
            ))
            .child(readout(&self.look, [("Overlay clicks", self.overlay_hits.to_string())]))
            .when(cx.reduce_motion(), |pane| pane.child(text(&self.look, TextRole::Label, "Reduce Motion is on")))
    }

    fn compositing(&self, cx: &App) -> Div {
        let chrome = self.look.chrome();
        let view = self.controls.as_ref().filter(|_| !self.hidden);
        let row = |index: usize| {
            div()
                .h(px(30.))
                .flex_none()
                .px_3()
                .flex()
                .items_center()
                .when(index.is_multiple_of(2), |row| row.bg(chrome.content_background))
                .child(text(&self.look, TextRole::Label, format!("GPUI · {index:02}")))
        };
        let inset = self.motion.map_or(0., |start| 64. * (start.elapsed().as_secs_f32() * 3.).sin().abs());
        let specimen = div().flex_none().h(px(152.)).pl(px(16. + inset)).pr_6().py_4().child(
            div()
                .relative()
                .size_full()
                .bg(rgb(0xd64545))
                .when_some(view, |slot, controls| slot.child(controls.handle.clone()))
                .child(div().absolute().top(px(-10.)).right(px(-12.)).occlude().child(self.button(Command::Badge))),
        );
        let values = match self.values {
            Some((checked, value)) => readout(
                &self.look,
                [
                    ("AppKit checkbox", if checked { "On".to_owned() } else { "Off".to_owned() }),
                    ("AppKit slider", format!("{value:.0}")),
                ],
            ),
            None => text(&self.look, TextRole::Label, "Detached"),
        };
        self.pane("Clipping and compositing")
            .debug_selector(|| "native-right".into())
            .child(text(&self.look, TextRole::Caption, "Scroll over a GPUI row to clip the box. The native view covers the red layer. The GPUI badge stays above it and takes clicks."))
            .child(self.transport.bar(self.motion.is_some(), "Animate box").stop().editor().dock(true).enabled(view.is_some() && !cx.reduce_motion()).attach(div().child(div().id("native-scroll").flex().flex_col().overflow_y_scroll().track_scroll(&self.scroll)
                .h(px(278.)).rounded_xl().border_1().border_color(chrome.border)
                .children((1..4).map(row)).child(specimen).children((4..18).map(row)))))
            .child(values)
            .child(readout(&self.look, [("Badge clicks", self.badge_hits.to_string()),
                ("Catch-up background", ["Panel color","Magenta","None"][self.background].to_owned())]))
    }
}

impl Render for Diagnostic {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.motion.is_some() {
            if cx.reduce_motion() {
                self.motion = None;
                self.sync_buttons(cx);
            } else if !self.hidden && self.controls.is_some() {
                window.request_animation_frame();
            }
        }
        let focus = self
            .focus_ring(cx)
            .into_iter()
            .find(|(_, h)| h.is_focused(window))
            .map(|(label, _)| label)
            .unwrap_or(if self.restore.is_some() { "Overlay" } else { "—" });
        let chrome = self.look.chrome();
        let state = |attached: bool| {
            if !attached {
                "Detached"
            } else if self.hidden {
                "Hidden"
            } else {
                "Visible"
            }
        };
        let toolbar = div().flex().flex_wrap().gap_2().children(
            self.buttons
                .iter()
                .filter(|(cmd, _)| !matches!(cmd, Command::Badge | Command::Overlay))
                .map(|(_, b)| b.clone()),
        );
        div().key_context(CONTEXT).size_full().flex().flex_col().p_4().gap_3().bg(chrome.content_background)
            .text_color(chrome.body_text)
            .on_action(cx.listener(|lab, _: &NextInput, w, cx| lab.move_focus(true, w, cx)))
            .on_action(cx.listener(|lab, _: &PreviousInput, w, cx| lab.move_focus(false, w, cx)))
            .on_action(cx.listener(|lab, _: &Reserved, _, cx| { lab.reserved += 1; cx.notify(); }))
            .on_action(cx.listener(|lab, _: &Ordinary, _, cx| { lab.ordinary += 1; cx.notify(); }))
            .on_action(cx.listener(|lab, _: &ShowOverlay, w, cx| lab.toggle_overlay(w, cx)))
            .on_action(cx.listener(|lab, _: &DismissOverlay, w, cx| lab.toggle_overlay(w, cx)))
            .child(text(&self.look, TextRole::Title, "Native Views"))
            .child(toolbar)
            .child(readout(&self.look, [
                ("Focus", focus),
                ("NSTextField", state(self.field.is_some())),
                ("NSBox", state(self.controls.is_some())),
            ]))
            .child(div().flex_1().min_h_0().w_full().child(self.panels.clone()))
            .child(readout(&self.look, [("Color request", self.status.clone()),
                ("Effective mode",format!("{:?}",window.color_status().effective()))]))
            .child(text(&self.look, TextRole::Caption, "Hiding a native view keeps it attached. Wide SDR requires both views to be detached. Restore default SDR before recreating them."))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn detached_window_routes_keys_and_overlay_clicks_without_appkit() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::focus::bind_default_focus_keys(cx);
            xgpui_luma::key_handling::bind_default_control_keys(cx);
            bind_keys(cx);
        });
        let (lab, cx) = app.add_window_view(|window, cx| Diagnostic::new(crate::theme::default_look(), window, cx));
        cx.simulate_resize(size(px(880.), px(710.)));
        lab.read_with(cx, |lab, cx| assert_eq!(lab.focus_ring(cx).len(), 2));
        cx.run_until_parked();
        let pane = cx.debug_bounds("native-right").unwrap();
        for mode in [xgpui_luma::theme::ThemeMode::Light, xgpui_luma::theme::ThemeMode::Dark] {
            use xgpui_luma::theme::LumaThemeSyncExt as _;
            let panel = cx.update(|_, cx| {
                let look = lab.read(cx).look.clone();
                look.set_mode(mode);
                cx.bump_luma_theme_revision();
                look.chrome().panel_background
            });
            cx.run_until_parked();
            cx.update(|window, _| {
                let sample = (pane.origin + point(px(4.), px(4.))).scale(window.scale_factor());
                assert!(
                    window
                        .painted_quads()
                        .iter()
                        .any(|quad| quad.bounds.contains(&sample) && quad.background.as_solid() == Some(panel)),
                    "pane follows {mode:?}"
                );
            });
        }
        let start = point(pane.left(), pane.center().y);
        let end = start - point(px(60.), px(0.));
        let old_width = cx.debug_bounds("native-slot").unwrap().size.width;
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("native-slot").unwrap().size.width < old_width);
        cx.update(|window, cx| window.focus(&lab.read(cx).before.focus_handle(cx), cx));
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| assert!(lab.read(cx).after.focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("shift-tab cmd-k f3 cmd-shift-p");
        cx.run_until_parked();
        let overlay = cx.debug_bounds("native-overlay").unwrap();
        assert!(overlay.contains(&cx.debug_bounds("native-slot").unwrap().center()));
        let button = cx.debug_bounds("native-Overlay").unwrap();
        cx.simulate_click(button.center(), Default::default());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("native-overlay").is_none());
        cx.update(|window, cx| {
            let lab = lab.read(cx);
            assert!(lab.before.focus_handle(cx).is_focused(window));
            assert_eq!((lab.reserved, lab.ordinary, lab.overlay_hits), (1, 1, 1));
        });
        for name in ["native-Badge", "native-Visibility", "native-Background", "native-Corners"] {
            let button = cx.debug_bounds(name).unwrap();
            cx.simulate_click(button.center(), Default::default());
            cx.run_until_parked();
        }
        lab.read_with(cx, |lab, _| {
            assert!(lab.hidden && lab.rounded);
            assert_eq!((lab.background, lab.badge_hits), (1, 1));
        });
    }
}

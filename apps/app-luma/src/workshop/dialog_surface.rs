//! Test mode opens the live overlay. Design and the matrix preview the shell and backdrop inline.
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, Focusable, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::controls::button::{Button, ButtonEvent};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::overlay_window::{
    OverlayWindow, OverlayWindowBuilder, OverlayWindowEvent, OverlayWindowElementRenderer, OverlayWindowMode,
    OverlayWindowPosition, OverlayWindowRenderModel, OverlayWindowTemplate, OverlayWindowTemplateHandlers,
    OverlayWindowTemplateParts, StyledOverlayWindowTheme, ThemedOverlayWindowTemplate,
};
use xgpui_luma::infra::{label::ReadingDirection, popup_placement::LayoutDirection};
use xgpui_luma_l10n::{self as l10n, L10nExt};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::choice_labels::{messages::*};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use crate::lab_controls::{Choice, labels};
use super::surface_page::ControlSide;
use crate::theme::Look;

const POSITIONS: [OverlayWindowPosition; 5] = [
    OverlayWindowPosition::Center,
    OverlayWindowPosition::Start,
    OverlayWindowPosition::End,
    OverlayWindowPosition::Left,
    OverlayWindowPosition::Right,
];

/// The heading and body, their spacing `scale` times its actual size.
fn content(scale: f32, cx: &App) -> gpui::Div {
    // Both messages start in the language's own script. Parley already aligns
    // each paragraph to its reading start. The native backend uses physical edges.
    let right = ReadingDirection::of(cx) == LayoutDirection::RightToLeft
        && !cx.text_system().paragraph_support().supports_bidi();
    div()
        .flex()
        .flex_col()
        .gap(px(12. * scale))
        .text_left()
        .when(right, |body| body.text_right())
        .child(
            div()
                .debug_selector(|| "workshop-dialog-heading".into())
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(cx.tr_message(msg_dialog_heading())),
        )
        .child(cx.tr_message(msg_dialog_body()))
}

/// The frame standing for the page behind the window: room around a window at its widest.
const FRAME_WIDTH: f32 = 600.;
const FRAME_HEIGHT: f32 = 280.;

/// The variant option's items.
const MODELESS: &str = "modeless";
const MODAL: &str = "modal";

/// The overlay window template for the `overlay_window` control in `theme`.
fn template(theme: Theme) -> ThemedOverlayWindowTemplate {
    let binding = StyleBinding::new("overlay_window", ThemeSource::Fixed(theme));
    ThemedOverlayWindowTemplate::new(Arc::new(StyledOverlayWindowTheme::new(binding)))
}

/// Handlers that do nothing: the window is drawn, not opened.
fn inert_handlers() -> OverlayWindowTemplateHandlers {
    OverlayWindowTemplateHandlers {
        key_down: Box::new(|_, _, _| {}),
        header_mouse_down: Box::new(|_, _, _| {}),
        shell_mouse_down: Box::new(|_, _, _| {}),
        shell_mouse_down_out: Box::new(|_, _, _| {}),
    }
}

/// The window open in its frame, drawn from `theme` in `mode`: Modal fills the frame with the backdrop.
fn dialog(id: SharedString, theme: &Theme, mode: OverlayWindowMode, window: &mut Window, cx: &mut App) -> AnyElement {
    let template = template(theme.clone());
    let resolved = template.resolve_style(mode);
    let look = resolved.root();
    let scale = theme.length_scale();
    let content: OverlayWindowElementRenderer = Arc::new(move |_, _, cx| content(scale, cx).into_any_element());
    let model = OverlayWindowRenderModel {
        id: &id,
        mode,
        position: OverlayWindowPosition::Center,
        dismiss: xgpui_luma::infra::popup_dismiss::PopupDismiss::CLICK_OUTSIDE,
        draggable: false,
        width: None,
        focused: false,
        content: &content,
    };
    let parts = OverlayWindowTemplateParts { header_drag_handle: None, handlers: inert_handlers() };
    let backdrop = match mode {
        OverlayWindowMode::Modal => {
            use xgpui_luma::style::PartRead;
            look.color("backdrop")
        }
        OverlayWindowMode::Modeless => gpui::transparent_black(),
    };
    div()
        .w(px(FRAME_WIDTH * scale))
        .h(px(FRAME_HEIGHT * scale))
        .flex()
        .items_center()
        .justify_center()
        .bg(backdrop)
        .child(template.render(&model, look, parts, window, cx))
        .into_any_element()
}

/// Keep the same dialog and its controls across theme and language changes.
struct DialogHost {
    dialog: OverlayWindow,
    trigger: Entity<Button>,
    design: bool,
    theme: Option<Theme>,
    mode: OverlayWindowMode,
}

impl Render for DialogHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.design {
            return div().child(self.trigger.clone()).child(self.dialog.clone());
        }
        div().debug_selector(|| "workshop-sdk-dialog".into()).children(
            self.theme.as_ref().map(|theme| dialog("workshop-sdk-dialog".into(), theme, self.mode, window, cx)),
        )
    }
}

pub(super) struct DialogSurface {
    host: Entity<DialogHost>,
    dialog: OverlayWindow,
    position: Choice,
    /// Toggle group: Modeless · Modal (the `.lss` variant).
    variant_picker: ControlGroup<ControlGroupItem>,
}

impl DialogSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let trigger = Button::new("workshop-dialog-open").label(msg_dialog_open()).spawn(cx);
        let switch = Button::new("workshop-dialog-language")
            .label(msg_dialog_language())
            .on_activate(cx, |_, cx| {
                let tag = if cx.locale().is_some_and(|locale| locale.language_tag() == "ar") {
                    "en"
                } else {
                    "ar"
                };
                l10n::set_locale(tag.parse().expect("known workshop locale"), cx);
            })
            .spawn(cx);
        let close = Button::new("workshop-dialog-close").label(msg_dialog_close()).spawn(cx);
        let close_button = close.clone();
        let dialog = OverlayWindowBuilder::new("workshop-dialog-live")
            .mode(OverlayWindowMode::Modeless)
            .aria_label(msg_dialog_heading())
            .aria_description(msg_dialog_body())
            .content(move |_, _, cx| {
                let actions = div()
                    .flex()
                    .gap(px(12.))
                    .map(|row| match ReadingDirection::of(cx) {
                        LayoutDirection::LeftToRight => row.justify_end(),
                        LayoutDirection::RightToLeft => row.flex_row_reverse().justify_start(),
                    })
                    .child(switch.clone())
                    .child(close_button.clone());
                content(1., cx).child(actions).into_any_element()
            })
            .spawn(cx);
        let target = dialog.clone();
        cx.subscribe(&trigger, move |_, opener, event: &ButtonEvent, cx| {
            if event.is_activate() {
                let focus = opener.focus_handle(cx);
                target.update(cx, |dialog, cx| dialog.open_from(Some(focus), cx));
            }
        })
        .detach();
        let target = dialog.clone();
        cx.subscribe(&close, move |_, _, event: &ButtonEvent, cx| {
            if event.is_activate() {
                target.update(cx, |dialog, cx| dialog.dismiss(cx));
            }
        })
        .detach();
        let target = dialog.clone();
        let position = Choice::new(
            "dialog-position",
            crate::language::messages::msg_wss_position(),
            look,
            labels(&["Center", "Start", "End", "Left", "Right"]),
            0,
            cx,
            move |_, index, cx| target.update(cx, |dialog, cx| dialog.set_position(POSITIONS[index], cx)),
        );
        super::group_surface::localize_options(
            &position,
            &[
                crate::language::messages::msg_wss_center,
                crate::language::messages::msg_wss_start,
                crate::language::messages::msg_wss_end,
                crate::language::messages::msg_wss_left,
                crate::language::messages::msg_wss_right,
            ],
            cx,
        );
        let host = cx.new(|_| DialogHost {
            dialog: dialog.clone(),
            trigger,
            design: false,
            theme: None,
            mode: OverlayWindowMode::Modeless,
        });
        let variant_picker = crate::lab_controls::toggle_group(look.as_ref(), "workshop-surface-dialog-variant")
            .horizontal()
            .single_required()
            .items([
                ControlGroupItem::new(MODELESS).label(crate::language::messages::msg_wss_modeless()),
                ControlGroupItem::new(MODAL).label(crate::language::messages::msg_wss_modal()),
            ])
            .selected_ids([MODELESS])
            .spawn(cx);
        let target = host.clone();
        cx.subscribe(&variant_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let ControlGroupEvent::SelectionChanged { selected_ids, .. } = event
                && let Some(id) = selected_ids.first()
            {
                let mode = if id.as_ref() == MODAL {
                    OverlayWindowMode::Modal
                } else {
                    OverlayWindowMode::Modeless
                };
                target.update(cx, |host, cx| {
                    host.mode = mode;
                    host.dialog.update(cx, |dialog, cx| dialog.set_mode(mode, cx));
                    cx.notify();
                });
                // The matrix draws the picked variant too.
                cx.notify();
            }
        })
        .detach();
        Box::new(Self { host, dialog, position, variant_picker })
    }

    /// The picked variant, for tests.
    #[cfg(all(test, feature = "test-support"))]
    fn mode(&self, cx: &App) -> OverlayWindowMode {
        self.host.read(cx).mode
    }

    /// The variant option, for tests.
    #[cfg(all(test, feature = "test-support"))]
    fn variant_picker(&self) -> ControlGroup<ControlGroupItem> {
        self.variant_picker.clone()
    }
}

impl SurfaceControl for DialogSurface {
    fn title(&self) -> &'static str {
        "Dialog"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.position.selector.update(cx, |position, cx| position.set_enabled(pinned.is_none(), cx));
        self.dialog.update(cx, |dialog, cx| {
            if pinned.is_some() {
                dialog.dismiss(cx);
            }
            dialog.set_template(
                Arc::new(
                    template(theme.clone())
                        .with_modifier(|shell, _| shell.debug_selector(|| "workshop-dialog-shell".into())),
                ),
                cx,
            );
        });
        self.host.update(cx, |host, cx| {
            host.design = pinned.is_some();
            host.theme = Some(theme);
            cx.notify();
        });
    }

    /// Design mode replaces the live trigger and dialog with a preview.
    fn set_enabled(&self, _enabled: bool, _cx: &mut App) {}

    fn template_states(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.dialog, move |side, _, event: &OverlayWindowEvent, cx| {
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state: None }, cx);
        })
    }

    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        _states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mode = self.host.read(cx).mode;
        dialog(id, theme, mode, window, cx)
    }

    fn options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.))
                .child(self.variant_picker.clone())
                .child(self.position.clone())
                .into_any_element(),
        )
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn live_dialog_remeasures_mirrors_and_returns_focus_in_both_modes() {
        let mut app = TestAppContext::single();
        app.update(xgpui_luma::focus::bind_default_focus_keys);
        let (page, cx) = open_surface(&mut app, "dialog");
        let (picker, position, trigger, dialog) = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<DialogSurface>().unwrap();
            (
                surface.variant_picker(),
                surface.position.clone(),
                surface.host.read(cx).trigger.clone(),
                surface.dialog.clone(),
            )
        });
        cx.update(|_, cx| position.select(1, cx));
        for mode in [MODELESS, MODAL] {
            if mode == MODAL {
                picker.update(cx, |_, cx| {
                    cx.emit(ControlGroupEvent::SelectionChanged {
                        item_id: MODAL.into(),
                        selected: true,
                        selected_ids: vec![MODAL.into()],
                    })
                });
            }
            cx.run_until_parked();
            let open = cx.debug_bounds("workshop-dialog-open-face").expect("trigger");
            cx.simulate_click(open.center(), Default::default());
            cx.run_until_parked();
            let english = cx.debug_bounds("workshop-dialog-shell").expect("live window");
            let viewport = cx.update(|window, _| window.viewport_size());
            assert!(english.center().x < viewport.width * 0.5, "{mode}: {english:?}");
            assert!((english.center().y - viewport.height * 0.5).abs() <= px(1.), "{english:?}");
            let switch = cx.debug_bounds("workshop-dialog-language-face").unwrap();
            assert!(switch.left() < cx.debug_bounds("workshop-dialog-close-face").unwrap().left());
            let close = cx.debug_bounds("workshop-dialog-close-face").unwrap();
            assert!(english.right() - close.right() < switch.left() - english.left());
            assert!(cx.update(|window, cx| dialog.focus_handle(cx).is_focused(window)), "{mode} takes focus");
            if mode == MODAL {
                cx.simulate_keystrokes("tab");
                cx.run_until_parked();
                let first = cx.update(|window, cx| window.focused(cx).unwrap());
                cx.simulate_keystrokes("shift-tab");
                cx.run_until_parked();
                let last = cx.update(|window, cx| window.focused(cx).unwrap());
                assert_ne!(first, last);
                cx.simulate_keystrokes("tab");
                cx.run_until_parked();
                assert!(cx.update(|window, _| first.is_focused(window)));
                cx.simulate_keystrokes("enter");
            } else {
                cx.simulate_click(switch.center(), Default::default());
            }
            cx.run_until_parked();
            let arabic = cx.debug_bounds("workshop-dialog-shell").expect("stays open");
            assert!((viewport.width - arabic.right() - english.left()).abs() <= px(1.), "{mode}: {arabic:?}");
            assert!((arabic.center().y - viewport.height * 0.5).abs() <= px(1.), "{arabic:?}");
            assert_ne!(english.size.height, arabic.size.height);
            let switch = cx.debug_bounds("workshop-dialog-language-face").unwrap();
            let close = cx.debug_bounds("workshop-dialog-close-face").unwrap();
            assert!(switch.left() > close.left());
            assert!(close.left() - arabic.left() < arabic.right() - switch.right());
            cx.simulate_click(switch.center(), Default::default());
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("workshop-dialog-shell"), Some(english));
            if mode == MODAL {
                cx.simulate_keystrokes("escape");
            } else {
                let close = cx.debug_bounds("workshop-dialog-close-face").unwrap();
                cx.simulate_click(close.center(), Default::default());
            }
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-dialog-shell").is_none());
            assert!(cx.update(|window, cx| trigger.focus_handle(cx).is_focused(window)), "{mode} opener");
        }
    }

    #[test]
    fn the_dialog_page_draws_the_open_window_and_switches_to_modal() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "dialog");
        let side = cx.update(|_, cx| page.read(cx).side());
        side.update(cx, |side, cx| side.choose_work_mode(crate::workshop::surface_page::WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-sdk-dialog").is_some(), "the window is drawn open");
        let picker = cx.update(|_, cx| side.read(cx).control_as::<DialogSurface>().expect("a dialog").variant_picker());
        let mode = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| side.read(cx).control_as::<DialogSurface>().expect("a dialog").mode(cx))
        };
        assert!(matches!(mode(cx), OverlayWindowMode::Modeless), "Modeless first");

        picker.update(cx, |_, cx| {
            cx.emit(ControlGroupEvent::SelectionChanged {
                item_id: MODAL.into(),
                selected: true,
                selected_ids: vec![MODAL.into()],
            })
        });
        cx.run_until_parked();
        assert!(matches!(mode(cx), OverlayWindowMode::Modal), "the option picks the modal variant");

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "the matrix draws the window");
    }
}

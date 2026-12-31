//! Localized label examples for the choice and selector design surfaces.

use std::cell::Cell;

use gpui::{AnyElement, App, Context, Entity, EventEmitter, SharedString, Subscription, Window, prelude::*};
use xgpui_luma::controls::button::{ButtonRenderModel, ButtonTemplate};
use xgpui_luma::controls::button_family::ButtonFamilyRole;
use xgpui_luma::prelude::Label;
use xgpui_luma_l10n::{self as l10n, L10nExt, Localizer};

use super::surface_control::{OnSurfaceEvent, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::lab_controls::{Choice, labels};
use crate::theme::Look;

pub(super) use crate::language::{install_messages, messages};

pub(super) const POSITIONS: [&str; 4] = ["{ ltr: right, rtl: left }", "{ ltr: left, rtl: right }", "left", "right"];

const CONTENT: [fn() -> l10n::Message<'static>; 3] = [
    messages::msg_wsc_content_none,
    messages::msg_wsc_content_label,
    messages::msg_wsc_content_description,
];
const DEFAULT_CONTENT: usize = 2;

pub(super) fn position_picker(
    id: impl Into<gpui::SharedString>,
    label: impl Into<xgpui_luma::prelude::UiText>,
    look: &Look,
    cx: &mut Context<ControlSide>,
    apply: impl Fn(&mut ControlSide, &str, &mut Context<ControlSide>) + 'static,
) -> Choice {
    Choice::new(id, label, look, labels(&POSITIONS), 0, cx, move |side, index, cx| {
        apply(side, POSITIONS[index], cx);
    })
}

/// A [`Choice`] whose label and options follow the locale.
pub(super) fn localized_choice<M: 'static>(
    id: impl Into<SharedString>,
    label: fn() -> l10n::Message<'static>,
    look: &Look,
    options: impl Into<Vec<fn() -> l10n::Message<'static>>>,
    selected: usize,
    cx: &mut Context<M>,
    on_change: impl Fn(&mut M, usize, &mut Context<M>) + 'static,
) -> Choice {
    install_messages(cx).expect("validated messages");
    let options = options.into();
    let names = move |cx: &App| options.iter().map(|option| cx.tr_message(option()).to_string()).collect::<Vec<_>>();
    let choice = Choice::new(id, crate::language::text(label), look, names(cx), selected, cx, on_change);
    let synced = choice.clone();
    cx.observe_global::<Localizer>(move |_, cx| {
        let selected = synced.selector.read(cx).selected_id().and_then(|id| id.parse().ok()).unwrap_or(selected);
        synced.sync(names(cx), selected, cx);
    })
    .detach();
    choice
}

pub(super) struct LabelText {
    pub title: fn() -> l10n::Message<'static>,
    pub description: fn() -> l10n::Message<'static>,
}

impl LabelText {
    fn label(&self, index: usize) -> Option<Label> {
        match index {
            0 => None,
            1 => Some(Label::new((self.title)())),
            _ => Some(Label::new((self.title)()).description((self.description)())),
        }
    }
}

/// Each content option exercises its actual builder configuration. Only the selected entity is mounted.
pub(super) struct ChoiceExamples<C: 'static> {
    controls: [Entity<C>; CONTENT.len()],
    active: Cell<usize>,
    text: LabelText,
    pub position: Choice,
    pub content: Choice,
}

impl<C: 'static> ChoiceExamples<C> {
    pub fn new(
        id: &str,
        look: &Look,
        text: LabelText,
        cx: &mut Context<ControlSide>,
        build: impl Fn(Option<Label>, &mut Context<ControlSide>) -> Entity<C>,
    ) -> Self {
        let controls = std::array::from_fn(|index| build(text.label(index), cx));
        let position = position_picker(
            format!("{id}-position"),
            crate::language::text(messages::msg_wsc_label_position),
            look,
            cx,
            |side, value, cx| {
                side.set_root_property("label_position", value, cx);
            },
        );
        let position_selector = position.selector.clone();
        let content = localized_choice(
            format!("{id}-content"),
            messages::msg_wsc_content,
            look,
            CONTENT,
            DEFAULT_CONTENT,
            cx,
            move |side, index, cx| {
                position_selector.update(cx, |selector, cx| selector.set_enabled(index != 0, cx));
                side.bind_control(cx);
                cx.notify();
            },
        );
        Self { controls, active: Cell::new(DEFAULT_CONTENT), text, position, content }
    }

    pub fn current(&self) -> &Entity<C> {
        &self.controls[self.active.get()]
    }

    /// Carry the live value across a content change, independently of Design's pinned state.
    pub fn select(&self, cx: &App) -> Option<&Entity<C>> {
        let index = match self.content.selector.read(cx).selected_id().map(|id| id.as_ref()) {
            Some("0") => 0,
            Some("1") => 1,
            _ => DEFAULT_CONTENT,
        };
        let previous = self.active.replace(index);
        (previous != index).then(|| &self.controls[previous])
    }

    pub fn design_options(&self) -> AnyElement {
        super::surface_control::options_column()
            .child(self.content.clone())
            .child(self.position.clone())
            .into_any_element()
    }

    pub fn subscribe<E: std::fmt::Debug + 'static>(
        &self,
        cx: &mut Context<ControlSide>,
        on_event: OnSurfaceEvent,
        state: fn(&E) -> Option<(&'static str, bool)>,
    ) -> Subscription
    where
        C: EventEmitter<E>,
    {
        let subscriptions = self.controls.each_ref().map(|control| {
            cx.subscribe(control, move |side, _, event: &E, cx| {
                on_event(side, SurfaceEvent { line: format!("{event:?}"), state: state(event) }, cx);
            })
        });
        subscriptions.into_iter().reduce(Subscription::join).expect("choice examples")
    }

    pub fn cell<D>(
        &self,
        template: impl ButtonTemplate<D>,
        mut model: ButtonRenderModel<D>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        match self.text.label(self.active.get()) {
            Some(label) => template.render_labeled(&mut model, &label.resolve(cx), window, cx),
            None => {
                model.role = ButtonFamilyRole::Icon;
                template.render(&model, window, cx)
            }
        }
        .into_any_element()
    }
}

//! `Field`: what is drawn around a control, whatever the control is.
//!
//! A label with its required marker, the control, and a message line (help, a warning, an error, or
//! a running check). The field owns the status and pushes it into the control through [`HasStatus`];
//! it reads whether focus is inside the control from the control's `FocusHandle`. The control never
//! knows it is in a field, and the field never paints inside the control.
use std::sync::Arc;

use gpui::{AnyView, App, Context, Entity, FocusHandle, Focusable, Render, SharedString, Window, div, prelude::*, px};
use xgpui_luma::infra::icon::{IconSource, render_icon_source};
use xgpui_luma_look_radix::Look;

use super::status::{HasStatus, Status, Validity};
use crate::screen::{TextRole, text};

type Push = Box<dyn Fn(Status, &mut App)>;

pub struct Field {
    look: Arc<Look>,
    label: SharedString,
    status: Status,
    message: Option<SharedString>,
    help: Option<SharedString>,
    child: AnyView,
    focus: FocusHandle,
    push: Push,
}

impl Field {
    pub fn new<C>(look: Arc<Look>, label: impl Into<SharedString>, child: Entity<C>, cx: &mut App) -> Self
    where
        C: HasStatus + Focusable + Render,
    {
        let focus = child.read(cx).focus_handle(cx);
        let view = AnyView::from(child.clone());
        let push: Push = Box::new(move |status, cx| child.update(cx, |child, cx| child.set_status(status, cx)));
        Self {
            look,
            label: label.into(),
            status: Status::default(),
            message: None,
            help: None,
            child: view,
            focus,
            push,
        }
    }

    pub fn required(mut self, cx: &mut App) -> Self {
        self.status.required = true;
        (self.push)(self.status, cx);
        self
    }

    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn validity(mut self, validity: Validity, message: impl Into<SharedString>, cx: &mut App) -> Self {
        self.status.validity = validity;
        self.message = Some(message.into());
        (self.push)(self.status, cx);
        self
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn current_validity(&self) -> Validity {
        self.status.validity
    }

    /// Set the validity and its message; `None` keeps the current message for `Pending` and clears
    /// it for `Valid`.
    pub fn set_validity(&mut self, validity: Validity, message: Option<SharedString>, cx: &mut Context<Self>) {
        if self.status.validity == validity && self.message == message {
            return;
        }
        self.status.validity = validity;
        self.message = message;
        (self.push)(self.status, cx);
        cx.notify();
    }

    /// The icon and color of the message row, and its text. Help has neither.
    fn message_row(&self) -> Option<(Option<(IconSource, gpui::Hsla)>, SharedString)> {
        use lucide_svg_static::Icon;
        use super::status::{AMBER, BLUE, RED};
        let message = self.message.clone();
        match self.status.validity {
            Validity::Valid => self.help.clone().map(|help| (None, help)),
            Validity::Pending => message.map(|m| (Some((Icon::LoaderCircle.into(), BLUE)), m)),
            Validity::Warning => message.map(|m| (Some((Icon::TriangleAlert.into(), AMBER)), m)),
            Validity::Invalid => message.map(|m| (Some((Icon::CircleX.into(), RED)), m)),
        }
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.contains_focused(window, cx);
        let label = div()
            .flex()
            .gap_1()
            .child(
                text(&self.look, TextRole::Field, self.label.clone())
                    .when(focused, |label| label.text_color(super::status::BLUE)),
            )
            .when(self.status.required, |row| row.child(div().text_color(super::status::RED).child("*")));
        // The message row always takes its height, so a message appearing never moves the page.
        let message = match self.message_row() {
            Some((icon, message)) => {
                let line = text(&self.look, TextRole::Caption, message);
                match icon {
                    Some((icon, color)) => div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(render_icon_source(&icon, color, 14.0))
                        .child(line.text_color(color)),
                    None => div().child(line),
                }
            }
            None => div(),
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label)
            .child(self.child.clone())
            .child(message.min_h(px(18.0)))
    }
}

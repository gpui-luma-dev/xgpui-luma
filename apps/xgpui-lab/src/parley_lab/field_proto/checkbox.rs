//! The SDK checkbox as a `Field` child. It is SDK-owned and takes no status, so this adapter turns
//! `Status` into template overrides. It is the throwaway part: the SDK version is `:invalid` etc. in
//! `checkbox.lss`. Overrides cannot see focus, so the checkbox always uses the ring look.
use std::sync::Arc;

use gpui::{App, Context, FocusHandle, Focusable, IntoElement, Render, Window, div, prelude::*};
use xgpui_luma::controls::button::ButtonTemplate;
use xgpui_luma::controls::checkbox::{self, Checkbox, CheckboxData, StyledCheckboxTemplate};
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma::style::lss::PartId;

use super::status::{FieldLook, HasStatus, Status};

pub struct StatusCheckbox {
    inner: Checkbox,
}

impl StatusCheckbox {
    pub fn new(id: &'static str, label: &'static str, cx: &mut Context<Self>) -> Self {
        Self { inner: checkbox::new(id).content(move |_, _| div().child(label)).spawn(cx) }
    }
}

impl HasStatus for StatusCheckbox {
    fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        let overrides = FieldLook::Ring.overrides(PartId::new("indicator"), status, false, true);
        let template: Arc<dyn ButtonTemplate<CheckboxData>> =
            Arc::new(StyledCheckboxTemplate::sdk().overrides(overrides));
        self.inner.update(cx, |checkbox, cx| checkbox.set_template(template, cx));
    }
}

impl Focusable for StatusCheckbox {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.inner.read(cx).focus_handle(cx)
    }
}

impl Render for StatusCheckbox {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.inner.clone())
    }
}

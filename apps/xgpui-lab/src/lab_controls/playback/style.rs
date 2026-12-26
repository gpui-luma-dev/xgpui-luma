//! Keep controls legible over changing artwork in either Lab theme.
use gpui::{Div, SharedString, Styled, div, px};
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_look_radix::{Button, ButtonSize, Look, Radius};

#[derive(Clone)]
pub(crate) struct PlayerStyle(Look);

impl PlayerStyle {
    pub fn new(look: &Look) -> Self {
        let dark = look.fork();
        dark.set_mode(ThemeMode::Dark);
        Self(dark)
    }

    pub fn look(&self) -> &Look {
        &self.0
    }

    pub fn button(&self, id: impl Into<SharedString>) -> Button {
        Button::new(id)
            .look(&self.0)
            .gray()
            .high_contrast(true)
            .ghost()
            .size(ButtonSize::Three)
            .radius(Radius::Full)
    }

    pub(super) fn surface(&self, row: Div) -> Div {
        let gray = self.0.scales().gray;
        row.gap_1()
            .p_1()
            .rounded_3xl()
            .bg(gray.step(3).opacity(0.95))
            .border_1()
            .border_color(gray.step(7))
            .text_color(gray.step(12))
            .text_sm()
            .shadow_md()
    }
    pub(super) fn divider(&self) -> Div {
        div().w(px(1.)).h(px(22.)).bg(self.0.scales().gray.step(9))
    }
}

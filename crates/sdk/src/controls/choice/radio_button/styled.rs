//! The radio button on the shared choice template (issue #285): a dot mark in the `dot` part.

use gpui::{AnyElement, App, Div, ElementId, Hsla, SharedString, Stateful, Window, div, prelude::*, px};

use crate::controls::button::{ButtonRenderModel, ButtonTemplate};
use crate::controls::choice::styled::{ChoiceData, IndicatorChoice, StyledChoiceTemplate, render_indicator};
use crate::controls::radio_button::RadioButtonData;

/// A radio button template whose values come from `.lss` files.
pub type StyledRadioButtonTemplate = StyledChoiceTemplate<RadioButtonData>;

impl ChoiceData for RadioButtonData {
    const CONTROL: &'static str = "radio";
    const ON_STATE: &'static str = "selected";

    fn is_on(&self) -> bool {
        self.selected
    }

    fn progress(&self) -> f32 {
        self.progress
    }

    fn toward(on: bool) -> Self {
        RadioButtonData::new(on)
    }

    fn root_id(id: &SharedString) -> ElementId {
        (id.clone(), 0usize).into()
    }

    fn render(
        template: &StyledChoiceTemplate<Self>,
        model: &ButtonRenderModel<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        render_indicator(template, model, window, cx)
    }
}

impl IndicatorChoice for RadioButtonData {
    const MARK_PART: &'static str = "dot";
    const MARK_SIZE: &'static str = "dot_size";
    const ICON_ROLE_KEEPS_ROW: bool = true;

    /// The dot scales with progress so selection feels continuous.
    fn render_mark(&self, progress: f32, size: f32, color: Hsla) -> AnyElement {
        if progress <= f32::EPSILON || size <= 0.0 {
            return div().size(px(size)).into_any_element();
        }
        let dot = (size * progress).max(1.0);
        div()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(dot)).bg(color).rounded(px(dot)).opacity(progress))
            .into_any_element()
    }
}

/// The SDK's default radio button template: the SDK's `.lss` files alone.
pub fn default_template() -> std::sync::Arc<dyn ButtonTemplate<RadioButtonData>> {
    static TEMPLATE: std::sync::OnceLock<std::sync::Arc<dyn ButtonTemplate<RadioButtonData>>> =
        std::sync::OnceLock::new();
    TEMPLATE.get_or_init(|| std::sync::Arc::new(StyledRadioButtonTemplate::sdk())).clone()
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use xgpui_luma_style::PartId;

    use super::*;
    use crate::style::PartRead;

    /// The dot is drawn in the selected colour all through the select animation, not blended from the
    /// unselected colour (the text colour), which drew it dark at the start of selecting.
    #[test]
    fn the_dot_keeps_the_selected_colour_while_the_selection_animates() {
        let template = StyledRadioButtonTemplate::sdk();
        let dot = |selected: bool| {
            let model = ButtonRenderModel { data: RadioButtonData::new(selected), ..Default::default() };
            let key = template.key(&model, selected, 1.0);
            template
                .theme()
                .resolve_with(&key, &Default::default())
                .part(PartId::new("dot"))
                .color("foreground")
        };
        let (off, on) = (dot(false), dot(true));
        assert_ne!(off, on, "the two states differ, or there is nothing to blend");
        for progress in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for selected in [true, false] {
                let model = ButtonRenderModel { data: RadioButtonData { selected, progress }, ..Default::default() };
                assert_eq!(template.mark_color(&model, 1.0), on, "selected={selected} progress={progress}");
            }
        }
    }
}

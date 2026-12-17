use crate::infra::template::{ModifiedTemplate, RenderModel};
use std::sync::Arc;

use gpui::{App, Div, Stateful, Window};

use super::ButtonRenderModel;

use crate::infra::template::Modifier;

pub type ButtonTemplateModifier<D> = Modifier<ButtonRenderModel<D>>;

pub trait ButtonTemplate<D = ()>: Send + Sync {
    fn render(&self, model: &ButtonRenderModel<D>, window: &mut Window, cx: &mut App) -> Stateful<Div>;

    /// Render a structured label. Existing templates get a title and description via `model.content`.
    fn render_labeled(
        &self,
        model: &ButtonRenderModel<D>,
        _label: &crate::infra::label::ResolvedLabel,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.render(model, window, cx)
    }

    /// The transition a control animates with when it moves to `data` (e.g. a checkbox becoming
    /// checked), from the template's style. `None` leaves the choice to the control.
    fn transition(&self, _data: &D) -> Option<crate::motion::Transition> {
        None
    }

    /// The `.lss` states this template sets in its style key from the control's interaction and
    /// data (e.g. `hover`, `focused`, `checked`), by name. Tools use it to offer states the template
    /// draws even when no rule mentions them, such as the focus ring. Empty for templates that do
    /// not render from `.lss`.
    fn style_states(&self) -> Vec<&'static str> {
        Vec::new()
    }
}

impl<D> RenderModel for dyn ButtonTemplate<D> {
    type Model<'a> = ButtonRenderModel<D>;
}

/// The SDK button drawn from the SDK's `.lss` files.
pub fn default_button_template<D: Clone + 'static>() -> Arc<dyn ButtonTemplate<D>> {
    Arc::new(super::StyledButtonTemplate::<D>::sdk())
}

pub(super) fn modified_button_template<D, F>(
    template: Arc<dyn ButtonTemplate<D>>,
    modifier: F,
) -> Arc<dyn ButtonTemplate<D>>
where
    D: 'static,
    F: Fn(Stateful<Div>, &ButtonRenderModel<D>) -> Stateful<Div> + Send + Sync + 'static,
{
    Arc::new(ModifiedTemplate::new(template, Box::new(modifier)))
}

impl<D: 'static> ButtonTemplate<D> for ModifiedTemplate<dyn ButtonTemplate<D>> {
    fn render(&self, model: &ButtonRenderModel<D>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let root = self.base.render(model, window, cx);
        self.apply(root, model)
    }

    fn render_labeled(
        &self,
        model: &ButtonRenderModel<D>,
        label: &crate::infra::label::ResolvedLabel,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.apply(self.base.render_labeled(model, label, window, cx), model)
    }

    fn transition(&self, data: &D) -> Option<crate::motion::Transition> {
        self.base.transition(data)
    }

    fn style_states(&self) -> Vec<&'static str> {
        self.base.style_states()
    }
}

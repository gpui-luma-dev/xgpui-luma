//! Retained display text. Only the resolved strings cross into a template or presenter.
use gpui::{App, Div, SharedString, div, prelude::*};
use super::popup_placement::{LayoutDirection, layout_direction};

/// Literal or localized display text, resolved against the app at render time.
pub struct UiText(Source);

enum Source {
    Literal(SharedString),
    // A retained message can own UI-thread-only data. It never enters a Send + Sync presenter.
    Localized(Box<dyn Fn(&App) -> SharedString>),
}

impl UiText {
    /// Adapter for localization providers. Keep the message and its arguments until render.
    pub fn localized(resolve: impl Fn(&App) -> SharedString + 'static) -> Self {
        Self(Source::Localized(Box::new(resolve)))
    }

    /// Resolve once for both visible text and accessibility in this render.
    pub fn resolve(&self, cx: &App) -> SharedString {
        match &self.0 {
            Source::Literal(text) => text.clone(),
            Source::Localized(resolve) => resolve(cx),
        }
    }
}

impl<T: Into<SharedString>> From<T> for UiText {
    fn from(text: T) -> Self {
        Self(Source::Literal(text.into()))
    }
}

/// A checkbox title with optional supporting text. Defaults to after the indicator in reading order.
pub struct Label {
    title: UiText,
    description: Option<UiText>,
    placement: Placement,
}

#[derive(Clone, Copy)]
enum Placement {
    Before,
    After,
    Left,
    Right,
}

impl<T: Into<UiText>> From<T> for Label {
    fn from(title: T) -> Self {
        Self::new(title)
    }
}

impl Label {
    /// Create a label from a literal or a localization provider's message.
    pub fn new(title: impl Into<UiText>) -> Self {
        Self { title: title.into(), description: None, placement: Placement::After }
    }

    /// Supporting text, also exposed as the accessible description.
    pub fn description(mut self, text: impl Into<UiText>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Put the label before the indicator in reading order.
    pub fn before(mut self) -> Self {
        self.placement = Placement::Before;
        self
    }

    /// Put the label after the indicator in reading order (default).
    pub fn after(mut self) -> Self {
        self.placement = Placement::After;
        self
    }

    /// Keep the label physically left of the indicator.
    pub fn left(mut self) -> Self {
        self.placement = Placement::Left;
        self
    }

    /// Keep the label physically right of the indicator.
    pub fn right(mut self) -> Self {
        self.placement = Placement::Right;
        self
    }

    pub(crate) fn resolve(&self, direction: Option<LayoutDirection>, cx: &App) -> ResolvedLabel {
        let direction = direction.unwrap_or_else(|| layout_direction(cx));
        let rtl = direction == LayoutDirection::RightToLeft;
        ResolvedLabel {
            title: self.title.resolve(cx),
            description: self.description.as_ref().map(|text| text.resolve(cx)),
            on_left: match self.placement {
                Placement::Before => !rtl,
                Placement::After => rtl,
                Placement::Left => true,
                Placement::Right => false,
            },
            direction,
        }
    }
}

/// One render's label, ready for a template. Layout direction is independent of text shaping.
#[derive(Clone)]
#[non_exhaustive]
pub struct ResolvedLabel {
    /// Visible title and default accessible name.
    pub title: SharedString,
    /// Optional supporting text.
    pub description: Option<SharedString>,
    /// Physical placement after resolving reading order.
    pub on_left: bool,
    /// Layout direction of the label block.
    pub direction: LayoutDirection,
}

impl ResolvedLabel {
    pub(crate) fn block(&self, description_style: Div, gap: f32) -> Div {
        let mut block = div().min_w(gpui::px(0.)).flex().flex_col().child(self.title.clone());
        if self.direction == LayoutDirection::RightToLeft {
            // Place the block at reading start. Parley already gives RTL paragraphs natural
            // alignment. Forcing TextAlign::Right here would map to paragraph end.
            block = block.items_end();
        }
        if let Some(description) = &self.description {
            block = block.gap(gpui::px(gap)).child(description_style.child(description.clone()));
        }
        block
    }
}

/// Retained by the interactive owner, independently of the animated choice payload.
#[derive(Default)]
pub(crate) struct ControlLabel {
    pub visible: Option<Label>,
    pub name: Option<UiText>,
    pub description: Option<UiText>,
    pub direction: Option<LayoutDirection>,
}

crate::motion_profile!(SplitViewMotion => split_view {
    extent: crate::motion::Transition,
});

use std::rc::Rc;
use std::time::Duration;
use std::sync::Arc;

use crate::infra::label::{ReadingDirection, UiText};
use crate::infra::popup_placement::LayoutDirection;
use gpui::{AnyElement, App, AppContext, FocusHandle, Entity, Hsla, IntoElement, Pixels, SharedString, div, px};

use super::{SplitView, SplitViewTemplate, SplitViewTheme, default_split_view_template, default_split_view_theme};
use super::template::modified_split_view_template;

pub type PaneRender = Rc<dyn Fn() -> AnyElement>;
type PaneWithContext = Rc<dyn Fn(&App) -> AnyElement>;

/// Which side of the content the sidebar occupies.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SplitViewPosition {
    /// Left in LTR, right in RTL.
    #[default]
    Start,
    /// Right in LTR, left in RTL.
    End,
    /// Always on the left.
    Left,
    /// Always on the right.
    Right,
}

impl SplitViewPosition {
    /// Resolve the sidebar side using the current reading direction.
    pub fn is_right(self, cx: &App) -> bool {
        match self {
            Self::Start => ReadingDirection::of(cx) == LayoutDirection::RightToLeft,
            Self::End => ReadingDirection::of(cx) == LayoutDirection::LeftToRight,
            Self::Left => false,
            Self::Right => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SplitViewSeparatorVisibility {
    #[default]
    Always,
    Hover,
}

/// How a temporary reveal affects the workspace. Pinning always reserves space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitViewPreviewMode {
    /// Slide over the workspace without changing its bounds.
    Overlay,
    /// Move the workspace edge with the sidebar.
    Resize,
}

/// Pointer interaction at the closed edge of a preview-enabled split.
/// Click pins the sidebar. Hover reveals it temporarily after the styled dwell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitViewEdgeTrigger {
    #[default]
    Off,
    Hover,
    Click,
    Both,
}

impl SplitViewEdgeTrigger {
    pub(super) fn hovers(self) -> bool {
        matches!(self, Self::Hover | Self::Both)
    }

    pub(super) fn clicks(self) -> bool {
        matches!(self, Self::Click | Self::Both)
    }
}

/// Extra layout information for templates supporting transient reveals.
#[derive(Clone, Copy, Debug)]
pub struct SplitViewPreviewLayout {
    /// Space reserved in the row, independent of the sidebar's visible extent.
    pub reserved_width: Pixels,
    /// Target content width before clipping by the reveal animation.
    pub expanded_width: Pixels,
    /// Width of the closed edge target, zero when disabled.
    pub edge_width: Pixels,
    /// Whether the closed edge can be clicked to pin.
    pub edge_click: bool,
    /// Whether the sidebar is temporarily visible.
    pub previewing: bool,
}

#[derive(Clone)]
pub struct SplitViewModel {
    pub(crate) motion: crate::motion::MotionConfig<SplitViewMotion>,
    pub(crate) id: SharedString,
    pub(crate) sidebar_width: Pixels,
    pub(crate) sidebar_min_width: Pixels,
    pub(crate) sidebar_max_width: Pixels,
    pub(crate) sidebar_collapsed_width: Pixels,
    pub(crate) collapsed: bool,
    pub(crate) preview_mode: Option<SplitViewPreviewMode>,
    pub(crate) edge: SplitViewEdgeTrigger,
    pub(crate) edge_width: Option<Pixels>,
    pub(crate) edge_delay: Option<Duration>,
    pub(crate) preview_delay: Option<Duration>,
    pub(crate) dismiss_delay: Option<Duration>,
    pub(crate) content_min_width: Pixels,
    pub(crate) double_click: bool,
    pub(crate) motion_enabled: bool,
    pub(crate) resizable: bool,
    pub(crate) enabled: bool,
    pub(crate) separator_visibility: SplitViewSeparatorVisibility,
    pub(crate) theme: Arc<dyn SplitViewTheme>,
    pub(crate) separator_color_override: Option<Hsla>,
    pub(crate) separator_hover_color_override: Option<Hsla>,
    pub(crate) sidebar_position: SplitViewPosition,
    pub(crate) separator_aria_label: Option<UiText>,
    pub(crate) sidebar: PaneWithContext,
    pub(crate) content: PaneWithContext,
    pub(crate) template: Arc<dyn SplitViewTemplate>,
}

pub struct SplitViewRenderModel<'a> {
    pub id: &'a SharedString,
    /// Physical placement resolved for this render.
    pub sidebar_on_right: bool,
    /// Limits accounting for the available space.
    pub sidebar_min_width: Pixels,
    pub sidebar_max_width: Pixels,
    /// Accessible name resolved in the current language.
    pub separator_aria_label: Option<SharedString>,
    /// The same focus target in both expanded and collapsed states.
    pub separator_focus: Option<&'a FocusHandle>,
    pub sidebar_width: Pixels,
    pub sidebar_collapsed_width: Pixels,
    pub effective_sidebar_width: Pixels,
    pub collapsed: bool,
    pub resizable: bool,
    pub enabled: bool,
    pub separator_hovered: bool,
    pub separator_visibility: SplitViewSeparatorVisibility,
    pub theme: &'a Arc<dyn SplitViewTheme>,
    pub separator_color_override: Option<Hsla>,
    pub separator_hover_color_override: Option<Hsla>,
}

pub struct SplitViewBuilder {
    callbacks: crate::infra::callbacks::EventCallbacks<crate::controls::split_view::SplitViewEvent>,

    pub(crate) model: SplitViewModel,
}

impl SplitViewBuilder {
    crate::motion_methods!(SplitViewMotion, model.motion);

    /// Append an owner-bound handler for every semantic event.
    /// Registrations append in order; released owners are skipped.
    pub fn on_event<M: 'static>(
        mut self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::split_view::SplitViewEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.callbacks = self.callbacks.on_event(cx, callback);
        self
    }

    /// Handle `SplitViewEvent::ResizeStarted` through the existing event stream.
    pub fn on_resize_started<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::ResizeStarted = event {
                callback(owner, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::SidebarWidthChanged` through the existing event stream.
    pub fn on_sidebar_width_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, gpui::Pixels, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::SidebarWidthChanged { width } = event {
                callback(owner, *width, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::ResizeEnded` through the existing event stream.
    pub fn on_resize_ended<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, gpui::Pixels, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::ResizeEnded { width } = event {
                callback(owner, *width, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::CollapsedChanged` through the existing event stream.
    pub fn on_collapsed_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::CollapsedChanged { collapsed } = event {
                callback(owner, *collapsed, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::PreviewChanged` through the existing event stream.
    pub fn on_preview_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::PreviewChanged { previewing } = event {
                callback(owner, *previewing, cx);
            }
        })
    }

    /// Handle `SplitViewEvent::SeparatorHoverChanged` through the existing event stream.
    pub fn on_separator_hover_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::split_view::SplitViewEvent::SeparatorHoverChanged { hovered } = event {
                callback(owner, *hovered, cx);
            }
        })
    }

    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            callbacks: Default::default(),

            model: SplitViewModel {
                motion: Default::default(),
                id: id.into(),
                sidebar_width: px(crate::theme::stylesheet::SharedGeometry::sdk().split_sidebar_width),
                sidebar_min_width: px(crate::theme::stylesheet::SharedGeometry::sdk().split_sidebar_min_width),
                sidebar_max_width: px(crate::theme::stylesheet::SharedGeometry::sdk().split_sidebar_max_width),
                sidebar_collapsed_width: px(0.0),
                collapsed: false,
                preview_mode: None,
                edge: SplitViewEdgeTrigger::Off,
                edge_width: None,
                edge_delay: None,
                preview_delay: None,
                dismiss_delay: None,
                content_min_width: px(0.),
                double_click: false,
                motion_enabled: true,
                resizable: true,
                enabled: true,
                separator_visibility: SplitViewSeparatorVisibility::Always,
                theme: default_split_view_theme(),
                separator_color_override: None,
                separator_hover_color_override: None,
                sidebar_position: SplitViewPosition::Start,
                separator_aria_label: None,
                sidebar: Rc::new(|_| div().into_any_element()),
                content: Rc::new(|_| div().into_any_element()),
                template: default_split_view_template(),
            },
        }
    }

    pub fn sidebar_width(mut self, width: Pixels) -> Self {
        self.model.sidebar_width =
            clamp_sidebar_width(width, self.model.sidebar_min_width, self.model.sidebar_max_width);
        self
    }

    pub fn sidebar_min_width(mut self, width: Pixels) -> Self {
        self.model.sidebar_min_width = width.max(px(0.0));
        self.model.sidebar_max_width = self.model.sidebar_max_width.max(self.model.sidebar_min_width);
        self.model.sidebar_width =
            clamp_sidebar_width(self.model.sidebar_width, self.model.sidebar_min_width, self.model.sidebar_max_width);
        self
    }

    pub fn sidebar_max_width(mut self, width: Pixels) -> Self {
        self.model.sidebar_max_width = width.max(self.model.sidebar_min_width);
        self.model.sidebar_width =
            clamp_sidebar_width(self.model.sidebar_width, self.model.sidebar_min_width, self.model.sidebar_max_width);
        self
    }

    pub fn sidebar_collapsed_width(mut self, width: Pixels) -> Self {
        self.model.sidebar_collapsed_width = width.max(px(0.0));
        self
    }

    /// Opt into temporary reveals and a divider over the seam that takes no layout space.
    pub fn preview_mode(mut self, mode: SplitViewPreviewMode) -> Self {
        self.model.preview_mode = Some(mode);
        self
    }

    /// Opt into edge activation. Width and hover delay inherit from the split view's style.
    pub fn edge_trigger(mut self, trigger: SplitViewEdgeTrigger) -> Self {
        self.model.edge = trigger;
        self
    }

    /// Override the closed edge target width. Zero disables the target.
    pub fn edge_width(mut self, width: Pixels) -> Self {
        self.model.edge_width = Some(width.max(px(0.)));
        self
    }

    /// Override the time spent hovering the closed edge before preview.
    pub fn edge_delay(mut self, delay: Duration) -> Self {
        self.model.edge_delay = Some(delay);
        self
    }

    /// Override the dwell for [external triggers](SplitView::set_preview_trigger_hovered).
    pub fn preview_delay(mut self, delay: Duration) -> Self {
        self.model.preview_delay = Some(delay);
        self
    }

    /// Override the grace period after leaving the preview with the pointer.
    pub fn dismiss_delay(mut self, delay: Duration) -> Self {
        self.model.dismiss_delay = Some(delay);
        self
    }

    /// Reserve at least this much of the available width for the workspace.
    pub fn content_min_width(mut self, width: Pixels) -> Self {
        self.model.content_min_width = width.max(px(0.));
        self
    }

    /// Require a mouse double-click to collapse a pinned pane. Keyboard activation is unchanged.
    pub fn double_click_collapse(mut self, enabled: bool) -> Self {
        self.model.double_click = enabled;
        self
    }

    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.model.collapsed = collapsed;
        self
    }

    /// Enables or disables the sidebar expand/collapse transition.
    pub fn motion_enabled(mut self, motion_enabled: bool) -> Self {
        self.model.motion_enabled = motion_enabled;
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.model.resizable = resizable;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.model.enabled = enabled;
        self
    }

    pub fn separator_visibility(mut self, visibility: SplitViewSeparatorVisibility) -> Self {
        self.model.separator_visibility = visibility;
        self
    }

    pub fn theme(mut self, theme: Arc<dyn SplitViewTheme>) -> Self {
        self.model.theme = theme;
        self
    }

    /// Overrides the themed separator color with a fixed value.
    pub fn separator_color(mut self, color: impl Into<Hsla>) -> Self {
        self.model.separator_color_override = Some(color.into());
        self
    }

    /// Overrides the themed hover separator color with a fixed value.
    pub fn separator_hover_color(mut self, color: impl Into<Hsla>) -> Self {
        self.model.separator_hover_color_override = Some(color.into());
        self
    }

    /// Follow reading start by default. Use Left or Right to pin a physical side.
    pub fn sidebar_position(mut self, position: SplitViewPosition) -> Self {
        self.model.sidebar_position = position;
        self
    }

    /// Name the separator for assistive technology with a literal or a localized message.
    pub fn separator_aria_label(mut self, label: impl Into<UiText>) -> Self {
        self.model.separator_aria_label = Some(label.into());
        self
    }

    /// Render sidebar content using the current application and language.
    pub fn sidebar_with<E: IntoElement>(mut self, render: impl Fn(&App) -> E + 'static) -> Self {
        self.model.sidebar = Rc::new(move |cx| render(cx).into_any_element());
        self
    }

    /// Render main content using the current application and language.
    pub fn content_with<E: IntoElement>(mut self, render: impl Fn(&App) -> E + 'static) -> Self {
        self.model.content = Rc::new(move |cx| render(cx).into_any_element());
        self
    }

    pub fn sidebar<E, F>(self, render: F) -> Self
    where
        E: IntoElement,
        F: Fn() -> E + 'static,
    {
        self.sidebar_with(move |_| render())
    }

    pub fn content<E, F>(self, render: F) -> Self
    where
        E: IntoElement,
        F: Fn() -> E + 'static,
    {
        self.content_with(move |_| render())
    }

    pub fn template(mut self, template: Arc<dyn SplitViewTemplate>) -> Self {
        self.model.template = template;
        self
    }

    pub fn with_template_modifier<F>(mut self, modifier: F) -> Self
    where
        F: Fn(gpui::Stateful<gpui::Div>, &SplitViewRenderModel<'_>) -> gpui::Stateful<gpui::Div>
            + Send
            + Sync
            + 'static,
    {
        self.model.template = modified_split_view_template(Arc::clone(&self.model.template), modifier);
        self
    }

    pub fn spawn(mut self, cx: &mut impl AppContext) -> Entity<SplitView> {
        let callbacks = std::mem::take(&mut self.callbacks);
        let control = { cx.new(|cx| SplitView::from_builder(self, cx)) };
        callbacks.bind(&control, cx);
        control
    }
}

pub fn render_pane<E, F>(render: F) -> PaneRender
where
    E: IntoElement,
    F: Fn() -> E + 'static,
{
    Rc::new(move || render().into_any_element())
}

pub(crate) fn clamp_sidebar_width(width: Pixels, min_width: Pixels, max_width: Pixels) -> Pixels {
    width.max(min_width.max(px(0.0))).min(max_width.max(min_width))
}

pub(crate) fn effective_sidebar_width(collapsed: bool, sidebar_width: Pixels, collapsed_width: Pixels) -> Pixels {
    if collapsed {
        collapsed_width.max(px(0.0))
    } else {
        sidebar_width.max(px(0.0))
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;
    use std::sync::Arc;

    use super::{SplitViewBuilder, clamp_sidebar_width, default_split_view_template, effective_sidebar_width};

    #[test]
    fn sidebar_width_clamps_to_configured_range() {
        assert_eq!(clamp_sidebar_width(px(120.0), px(220.0), px(420.0)), px(220.0));
        assert_eq!(clamp_sidebar_width(px(320.0), px(220.0), px(420.0)), px(320.0));
        assert_eq!(clamp_sidebar_width(px(520.0), px(220.0), px(420.0)), px(420.0));
    }

    #[test]
    fn effective_sidebar_width_uses_collapsed_width_without_destroying_expanded_width() {
        assert_eq!(effective_sidebar_width(false, px(320.0), px(0.0)), px(320.0));
        assert_eq!(effective_sidebar_width(true, px(320.0), px(0.0)), px(0.0));
        assert_eq!(effective_sidebar_width(true, px(320.0), px(64.0)), px(64.0));
    }

    #[test]
    fn with_template_modifier_wraps_template() {
        let template = default_split_view_template();
        let builder = SplitViewBuilder::new("split-test")
            .template(template.clone())
            .with_template_modifier(|element, _| element);

        assert!(!Arc::ptr_eq(&builder.model.template, &template));
    }

    #[test]
    fn animated_defaults_true() {
        assert!(SplitViewBuilder::new("split-animated").model.motion_enabled);
        assert!(!SplitViewBuilder::new("split-animated-off").motion_enabled(false).model.motion_enabled);
    }
}

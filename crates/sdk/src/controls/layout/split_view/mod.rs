//! A sidebar and a workspace. The sidebar can contain any view.
//!
//! With [`SplitViewBuilder::preview_mode`], hovering an external trigger can call
//! [`SplitView::preview`]. Activate the same trigger with [`SplitView::toggle_collapsed`]
//! to pin a preview or toggle the docked sidebar. [`SplitView::dismiss_preview`]
//! closes only temporary reveals, for example after navigation. Edge triggers
//! are optional. The host retains responsibility for the sidebar's content.

mod control;
mod model;
mod template;
pub(crate) mod theme;

pub use control::{SplitView, SplitViewEvent};
pub use model::{
    PaneRender, SplitViewEdgeTrigger, SplitViewPreviewMode, SplitViewPreviewLayout, SplitViewBuilder,
    SplitViewPosition, SplitViewModel, SplitViewRenderModel, SplitViewSeparatorVisibility, render_pane,
};
pub use template::{
    SplitViewTemplate, SplitViewTemplateModifier, SplitViewTemplateHandlers, ThemedSplitViewTemplate,
    default_split_view_template,
};
pub use theme::{SplitViewTheme, default_split_view_theme};

mod callback;
pub use callback::SplitViewEventExt;

pub use model::SplitViewMotion;
pub use super::styled::{StyledSplitViewTheme, resolve_split_view};

//! A sidebar and a workspace. The sidebar can contain any view.
//!
//! With [`SplitViewBuilder::preview_mode`], forward external hover changes to
//! [`SplitView::set_preview_trigger_hovered`]. Activate the trigger with [`SplitView::toggle_collapsed`]
//! to pin a preview or toggle the docked sidebar. [`SplitView::dismiss_preview`]
//! closes only temporary reveals, for example after navigation. Edge triggers
//! are optional. The host retains responsibility for the sidebar's content.
//!
//! For preview-enabled hosts the style defines `expand`, `collapse`, `preview_enter` and `preview_exit` motion,
//! plus the trigger and dismissal delays in milliseconds. A builder `.motion` edit of
//! `extent` overrides all four transitions. Disabling animation preserves hover delays.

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

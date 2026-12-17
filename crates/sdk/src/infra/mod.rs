//! Shared LMTP seams, menu helpers, and chrome that are not spawnable controls.

#[doc(hidden)]
pub mod callbacks;
pub mod arc_shape;
pub mod attachments;
pub mod element_ext;
pub mod drag_drop;
pub mod field_label;
pub mod focus_adorner;
pub mod icon;
pub mod label;
pub mod lock;
pub(crate) mod focus_report;
pub(crate) mod item_tracker;
#[cfg(test)]
mod item_event_tests;
#[cfg(test)]
mod key_press_tests;
pub(crate) mod interaction;
pub mod menu_item;
pub(crate) mod menu_navigation;
pub mod popup_dismiss;
pub mod popup_placement;
pub mod presenter;
pub mod rounded_shell;
pub mod shadow_layout;
pub mod state;
pub mod template;
pub mod trigger;
pub mod value;

pub use arc_shape::{Arc, ArcData};
pub use element_ext::{ElementExt, StyledExt};

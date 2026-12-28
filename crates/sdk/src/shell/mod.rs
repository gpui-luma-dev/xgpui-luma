//! Window layout constants and mouse state helpers. Enable the `shell` feature on
//! native targets for `LumaWindowExt` and its desktop window openers.

mod geometry;
mod mouse;

pub use geometry::{TITLE_BAR_HEIGHT, TITLE_BAR_LEFT_PADDING};
pub use mouse::is_left_mouse_down;

#[cfg(all(feature = "shell", not(target_family = "wasm")))]
mod window;
#[cfg(all(feature = "shell", not(target_family = "wasm")))]
pub use window::LumaWindowExt;

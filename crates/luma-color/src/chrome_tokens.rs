use gpui::{hsla, Hsla};

/// Checkerboard base/accent pair for translucent color swatches.
pub fn swatch_checkerboard_colors(is_dark: bool) -> (Hsla, Hsla) {
    if is_dark {
        (hsla(0., 0., 0.1, 1.), hsla(0., 0., 0.13, 1.))
    } else {
        (hsla(0., 0., 1.0, 1.), hsla(0., 0., 0.95, 1.))
    }
}

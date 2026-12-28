use gpui::{Pixels, px};

/// The SDK title bar's height (`title_bar.lss` `height`).
pub const TITLE_BAR_HEIGHT: Pixels = px(34.0);
/// The SDK title bar's leading padding beside the traffic lights (`title_bar.lss` `macos_left_padding`).
#[cfg(target_os = "macos")]
pub const TITLE_BAR_LEFT_PADDING: Pixels = px(80.0);
/// The SDK title bar's leading padding (`title_bar.lss` `left_padding`).
#[cfg(not(target_os = "macos"))]
pub const TITLE_BAR_LEFT_PADDING: Pixels = px(12.0);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::stylesheet::ShellGeometry;

    #[test]
    fn title_bar_constants_match_the_lss_geometry() {
        let geometry = ShellGeometry::sdk();
        assert_eq!(TITLE_BAR_HEIGHT, px(geometry.height));
        let padding = if cfg!(target_os = "macos") {
            geometry.macos_left_padding
        } else {
            geometry.left_padding
        };
        assert_eq!(TITLE_BAR_LEFT_PADDING, px(padding));
    }
}

//! Interaction-state icons (issue #301), from the Lucide crate: the same states Radix Studio's style
//! guide marks (default, hover, focused, pressed, disabled), plus invalid and each control's own word for
//! being on: checked (checkbox), on (switch), selected (radio, toggle).

use gpui::{AnyElement, App, Hsla, IntoElement, RenderOnce, Styled, Window, px, svg};
use lucide_svg_static::Icon;

/// Drawn at the pane's body text size.
const STATE_ICON_SIZE: f32 = 14.;

/// The icon for a state as the page shows it (its `.lss` name, or the control's word for it, see
/// `SurfaceControl::state_label`), or for `None`: no state (Radix Studio's "Default").
pub(super) fn state_icon_for(state: Option<&str>) -> Option<Icon> {
    Some(match state {
        None => Icon::House,
        Some("hover") => Icon::MousePointer,
        Some("focused") => Icon::SquareDashed,
        Some("pressed") => Icon::ArrowDown,
        Some("disabled") => Icon::Ban,
        Some("checked") => Icon::Check,
        Some("on") => Icon::ToggleRight,
        Some("selected") => Icon::CircleDot,
        Some("invalid") => Icon::TriangleAlert,
        Some(_) => return None,
    })
}

/// The state's icon in `color`, or nothing for a state with no icon.
pub(super) fn state_icon(state: Option<&str>, color: Hsla) -> Option<AnyElement> {
    state_icon_svg(state).map(|icon| icon.text_color(color).into_any_element())
}

/// The state's icon in the text color around it (a toggle face's, in each of its states), or nothing for a state
/// with no icon. An `svg` paints only in its own text color, never an inherited one, so this reads the surrounding
/// color and sets it.
pub(super) fn state_icon_in_text_color(state: Option<&str>) -> Option<AnyElement> {
    state_icon_for(state).map(icon_in_text_color)
}

/// `icon` at the state icons' size, in the text color around it.
pub(super) fn icon_in_text_color(icon: Icon) -> AnyElement {
    TextColorIcon(icon_svg(icon)).into_any_element()
}

#[derive(IntoElement)]
struct TextColorIcon(gpui::Svg);

impl RenderOnce for TextColorIcon {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        self.0.text_color(window.text_style().color)
    }
}

fn state_icon_svg(state: Option<&str>) -> Option<gpui::Svg> {
    state_icon_for(state).map(icon_svg)
}

fn icon_svg(icon: Icon) -> gpui::Svg {
    svg().flex_none().size(px(STATE_ICON_SIZE)).path(icon.asset_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_states_have_icons_and_others_do_not() {
        let states = [
            None,
            Some("hover"),
            Some("focused"),
            Some("pressed"),
            Some("disabled"),
            Some("checked"),
            Some("on"),
            Some("selected"),
            Some("invalid"),
        ];
        for state in states {
            assert!(state_icon_for(state).is_some(), "{state:?} has an icon");
        }
        assert_eq!(state_icon_for(Some("high_contrast")), None, "states without an icon draw none");
    }
}

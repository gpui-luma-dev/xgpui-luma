//! The lab's UI direction, a prototype for luma#220. One UI language sets both directions the app needs:
//! the SDK's layout direction (popup placement today, mirroring later) and Parley's base direction for
//! plain text. A right-to-left UI gives plain text a fixed right-to-left base, so a label that starts with a
//! number, a Latin name or nothing still starts at the right; a left-to-right UI infers each label's direction,
//! so Hebrew inside it still reads right to left.
use gpui::App;
use xgpui_luma::infra::popup_placement::{LayoutDirection as UiDirection, set_layout_direction};
use xgpui_luma_l10n::{LayoutDirection as LocaleDirection, Locale};
use xgpui_parley::{BaseDir, TextLayoutDirection, set_text_layout_direction};

/// The UI's layout direction for a locale, from ICU's script data.
pub(crate) fn ui_direction(locale: &Locale) -> UiDirection {
    match locale.direction() {
        LocaleDirection::Rtl => UiDirection::RightToLeft,
        _ => UiDirection::LeftToRight,
    }
}

/// The base direction plain text is laid out with in a UI of this direction.
pub(crate) fn text_direction(direction: UiDirection) -> TextLayoutDirection {
    match direction {
        UiDirection::RightToLeft => TextLayoutDirection::Fixed(BaseDir::Rtl),
        UiDirection::LeftToRight => TextLayoutDirection::Auto,
    }
}

/// Make `direction` the UI's direction: the SDK's layout direction and Parley's plain-text base direction, then
/// refresh every window.
pub(crate) fn apply_direction(direction: UiDirection, cx: &mut App) {
    set_layout_direction(direction, cx);
    set_text_layout_direction(text_direction(direction), cx);
    cx.refresh_windows();
}

/// [`apply_direction`] for a locale's direction.
pub(crate) fn apply_locale(locale: &Locale, cx: &mut App) {
    apply_direction(ui_direction(locale), cx);
}

/// [`apply_locale`] for a BCP 47 tag; a tag that does not parse leaves the direction unchanged.
pub(crate) fn apply_tag(tag: &str, cx: &mut App) {
    match tag.parse::<Locale>() {
        Ok(locale) => apply_locale(&locale, cx),
        Err(error) => eprintln!("UI language {tag:?} ignored: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use xgpui_luma::infra::popup_placement::layout_direction;

    use super::*;

    #[test]
    fn locales_map_to_ui_and_text_directions() {
        for (tag, ui, text) in [
            ("en", UiDirection::LeftToRight, TextLayoutDirection::Auto),
            ("de", UiDirection::LeftToRight, TextLayoutDirection::Auto),
            ("th", UiDirection::LeftToRight, TextLayoutDirection::Auto),
            ("ar", UiDirection::RightToLeft, TextLayoutDirection::Fixed(BaseDir::Rtl)),
            ("he", UiDirection::RightToLeft, TextLayoutDirection::Fixed(BaseDir::Rtl)),
            ("fa", UiDirection::RightToLeft, TextLayoutDirection::Fixed(BaseDir::Rtl)),
        ] {
            let locale: Locale = tag.parse().expect(tag);
            assert_eq!(ui_direction(&locale), ui, "{tag}");
            assert_eq!(text_direction(ui_direction(&locale)), text, "{tag}");
        }
    }

    #[gpui::test]
    fn applying_a_locale_sets_the_sdk_layout_direction(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            assert_eq!(layout_direction(cx), UiDirection::LeftToRight);
            apply_locale(&"ar".parse().unwrap(), cx);
            assert_eq!(layout_direction(cx), UiDirection::RightToLeft);
            apply_locale(&"en".parse().unwrap(), cx);
            assert_eq!(layout_direction(cx), UiDirection::LeftToRight);
        });
    }
}

//! "Display & output" readout shared by the color pages: what the window asked for,
//! what the OS says the display is doing, and why wide output may not reach the panel.
use crate::screen::{TextRole, readout, text};
use gpui::{DisplayColorEncoding, Div, ParentElement, Styled, WindowColorFallback, WindowColorMode, WindowColorStatus, div};
use xgpui_luma_look_radix::Look;

fn mode(mode: WindowColorMode) -> &'static str {
    match mode {
        WindowColorMode::WideGamutSdr => "wide-gamut SDR",
        _ => "default (sRGB)",
    }
}

fn encoding(encoding: DisplayColorEncoding) -> &'static str {
    match encoding {
        DisplayColorEncoding::Rgb => "RGB",
        DisplayColorEncoding::YCbCr444 => "YCbCr 4:4:4",
        DisplayColorEncoding::YCbCr422 => "YCbCr 4:2:2",
        DisplayColorEncoding::YCbCr420 => "YCbCr 4:2:0",
        DisplayColorEncoding::Intensity => "intensity",
        _ => "other",
    }
}

fn on_off(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "on",
        Some(false) => "off",
        None => "unknown",
    }
}

/// Label/value rows for the readout. Unknown values say so: `None` is never "no".
pub(crate) fn rows(status: &WindowColorStatus) -> Vec<(&'static str, String)> {
    let window = if status.is_pending() {
        format!("{} requested, applying next frame ({} now)", mode(status.requested()), mode(status.effective()))
    } else if status.requested() == status.effective() {
        mode(status.effective()).to_string()
    } else {
        format!("{} requested, {} effective", mode(status.requested()), mode(status.effective()))
    };
    let display = status.display();
    let depth = display.and_then(|d| d.bits_per_channel).map_or("unknown".to_string(), |bits| format!("{bits}-bit"));
    let link = display.and_then(|d| d.encoding).map_or("unknown", encoding);
    let managed = on_off(display.and_then(|d| d.os_color_management_enabled));
    let gamut = match status.display_wide_gamut() {
        Some(true) => "wide gamut",
        Some(false) => "sRGB",
        None => "unknown",
    };
    let fallback = match status.fallback() {
        None => "none".to_string(),
        Some(WindowColorFallback::SdrDisplay) => "SDR display".to_string(),
        Some(WindowColorFallback::PlatformPolicy) => "platform policy".to_string(),
        Some(WindowColorFallback::ColorManagementDisabled) => "OS color management off".to_string(),
        Some(_) => "other".to_string(),
    };
    vec![
        ("Window", window),
        ("Signal", format!("{depth} {link}")),
        ("OS color management", managed.to_string()),
        ("Display gamut", gamut.to_string()),
        ("Fallback", fallback),
    ]
}

/// Set when wide output was negotiated but the OS is expected to clamp it to sRGB.
pub(crate) fn clamp_warning(status: &WindowColorStatus) -> Option<String> {
    (status.fallback() == Some(WindowColorFallback::ColorManagementDisabled)).then(|| {
        "Wide-gamut output is expected to be clamped to sRGB: OS color management is off. In Windows display \
         settings, turn on \"Automatically manage color for apps\"."
            .to_string()
    })
}

/// Set when wide output is active over a link narrower than 10 bits per channel.
pub(crate) fn depth_warning(status: &WindowColorStatus) -> Option<String> {
    let bits = status.display()?.bits_per_channel?;
    (status.effective() == WindowColorMode::WideGamutSdr && bits < 10)
        .then(|| format!("The display link is {bits}-bit per channel; wide-gamut gradients may show banding."))
}

/// A titled readout for `LabScreen::section`.
pub(crate) fn panel(look: &Look, status: &WindowColorStatus) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(text(look, TextRole::Section, "Display & output"))
        .child(readout(look, rows(status)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::DisplayColorInfo;

    fn status(
        requested: WindowColorMode,
        effective: WindowColorMode,
        bits: Option<u8>,
        managed: Option<bool>,
        fallback: Option<WindowColorFallback>,
        pending: bool,
    ) -> WindowColorStatus {
        let mut info = DisplayColorInfo::default();
        info.bits_per_channel = bits;
        info.encoding = bits.map(|_| DisplayColorEncoding::Rgb);
        info.os_color_management_enabled = managed;
        WindowColorStatus::new(requested, effective, true, Some(true), fallback)
            .with_pending(pending)
            .with_display(Some(info))
    }

    #[test]
    fn readout_and_warnings_follow_the_reported_state() {
        use WindowColorFallback::ColorManagementDisabled as Off;
        use WindowColorMode::{Default as Srgb, WideGamutSdr as Wide};
        // (status, window row, signal row, color-management row, clamp warning, depth warning)
        let cases = [
            (
                status(Wide, Wide, Some(10), Some(true), None, false),
                "wide-gamut SDR",
                "10-bit RGB",
                "on",
                false,
                false,
            ),
            (
                status(Wide, Wide, Some(10), Some(false), Some(Off), false),
                "wide-gamut SDR",
                "10-bit RGB",
                "off",
                true,
                false,
            ),
            (
                status(Wide, Wide, Some(8), Some(true), None, false),
                "wide-gamut SDR",
                "8-bit RGB",
                "on",
                false,
                true,
            ),
            (
                status(Wide, Srgb, None, None, None, true),
                "wide-gamut SDR requested, applying next frame (default (sRGB) now)",
                "unknown unknown",
                "unknown",
                false,
                false,
            ),
        ];
        for (status, window, signal, managed, clamp, depth) in cases {
            let rows = rows(&status);
            assert_eq!(rows[0].1, window);
            assert_eq!(rows[1].1, signal);
            assert_eq!(rows[2].1, managed);
            assert_eq!(clamp_warning(&status).is_some(), clamp);
            assert_eq!(depth_warning(&status).is_some(), depth);
        }
    }
}

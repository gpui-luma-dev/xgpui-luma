//! Shared layout and readout helpers for color control expositions.

use xgpui_luma::color::gpui_bridge::from_hsla;
use gpui::{FontWeight, Hsla, div, prelude::*, px};
use xgpui_luma_color::ColorSwatch;
use xgpui_luma_color::color_field::ColorFieldEvent;
use xgpui_luma::controls::slider::SliderEvent;
use crate::theme::{Look, ColorVizLookExt, TypographyExt, TextSize};

/// Horizontal padding the demos reserve around their primary control.
pub(super) const COMPOSITION_DEMO_CARD_PADDING_X: f32 = 18.0;
pub(super) const COMPOSITION_PRIMARY_READOUT_GAP: f32 = 10.0;
pub(super) const COMPOSITION_READOUT_SWATCH_HEIGHT: f32 = 24.0;

pub(super) fn composition_demo_card_width(content_width: f32) -> f32 {
    content_width + COMPOSITION_DEMO_CARD_PADDING_X * 2.0
}

pub(super) fn composition_card_width(content_width: f32, horizontal_padding: f32) -> f32 {
    content_width + horizontal_padding * 2.0
}

pub(super) fn composition_inset_radius(look: &Look) -> f32 {
    look.radii().small
}

/// The selected color as a thin strip as wide as the primary control. Its values are the page caption.
pub(super) fn render_composition_swatch(look: &Look, color: Hsla, width: f32) -> gpui::AnyElement {
    div()
        .w_full()
        .flex()
        .justify_center()
        .child(
            div().w(px(width)).child(
                ColorSwatch::new(from_hsla(color))
                    .checkerboard(false)
                    .height(px(COMPOSITION_READOUT_SWATCH_HEIGHT))
                    .rounded(px(composition_inset_radius(look))),
            ),
        )
        .into_any_element()
}

pub(super) fn control_label_sized(look: &Look, label: &'static str, text_size: TextSize) -> gpui::AnyElement {
    div()
        .flex_shrink_0()
        .typography_style(look.typography_scale(text_size))
        .font_weight(FontWeight::MEDIUM)
        .text_color(look.chrome().muted_text)
        .whitespace_nowrap()
        .child(label)
        .into_any_element()
}

pub(super) fn format_hsl_label(color: Hsla) -> String {
    format!(
        "{} {}% {}%",
        rounded_channel(color.h * 360.0),
        rounded_channel(color.s * 100.0),
        rounded_channel(color.l * 100.0)
    )
}

pub(super) fn slider_labeled_row_compact_sized(
    look: &Look,
    label: &'static str,
    slider: gpui::Entity<xgpui_luma::controls::slider::SliderControl>,
    label_text_size: TextSize,
) -> gpui::AnyElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(div().flex_shrink_0().child(control_label_sized(look, label, label_text_size)))
        .child(div().flex_1().min_w(px(0.0)).child(slider))
        .into_any_element()
}

pub(super) fn format_color_field_event(event: &ColorFieldEvent) -> Option<String> {
    match event {
        ColorFieldEvent::ValueChanged(hsv) => Some(format!(
            "ColorFieldEvent::ValueChanged(Hsv {{ h: {:.1}, s: {:.3}, v: {:.3}, a: {:.3} }})",
            hsv.h, hsv.s, hsv.v, hsv.a
        )),
        ColorFieldEvent::Commit(hsv) => Some(format!(
            "ColorFieldEvent::Commit(Hsv {{ h: {:.1}, s: {:.3}, v: {:.3}, a: {:.3} }})",
            hsv.h, hsv.s, hsv.v, hsv.a
        )),
        ColorFieldEvent::DragStarted { hsv } => Some(format!(
            "ColorFieldEvent::DragStarted {{ hsv: Hsv {{ h: {:.1}, s: {:.3}, v: {:.3} }} }}",
            hsv.h, hsv.s, hsv.v
        )),
        ColorFieldEvent::DragEnded { hsv } => Some(format!(
            "ColorFieldEvent::DragEnded {{ hsv: Hsv {{ h: {:.1}, s: {:.3}, v: {:.3} }} }}",
            hsv.h, hsv.s, hsv.v
        )),
        ColorFieldEvent::HoverChanged { hovered } => {
            Some(format!("ColorFieldEvent::HoverChanged {{ hovered: {hovered} }}"))
        }
        ColorFieldEvent::EnabledChanged { enabled } => {
            Some(format!("ColorFieldEvent::EnabledChanged {{ enabled: {enabled} }}"))
        }
        _ => None,
    }
}

pub(super) fn format_slider_event(source: &str, event: &SliderEvent) -> Option<String> {
    match event {
        SliderEvent::ValueChanged { value, .. } => Some(format!("SliderEvent::ValueChanged - {source} ({value:.3})")),
        SliderEvent::Commit { value, .. } => Some(format!("SliderEvent::Commit - {source} ({value:.3})")),
        SliderEvent::DragStarted { .. } => Some(format!("SliderEvent::DragStarted - {source}")),
        SliderEvent::DragEnded { value, .. } => Some(format!("SliderEvent::DragEnded - {source} ({value:.3})")),
        SliderEvent::FocusChanged { focused } => Some(format!("SliderEvent::FocusChanged {{ focused: {focused} }}")),
        SliderEvent::HoverChanged { hovered } => Some(format!("SliderEvent::HoverChanged {{ hovered: {hovered} }}")),
        SliderEvent::EnabledChanged { enabled } => {
            Some(format!("SliderEvent::EnabledChanged {{ enabled: {enabled} }}"))
        }
        _ => None,
    }
}

pub(super) fn format_compact_hsla(color: Hsla) -> String {
    format!(
        "hsla({} {}% {}% / {})",
        rounded_channel(color.h * 360.0),
        rounded_channel(color.s * 100.0),
        rounded_channel(color.l * 100.0),
        compact_alpha(color.a)
    )
}

pub(super) fn format_hex_color(color: Hsla) -> String {
    let (r, g, b) = hsla_to_rgb8(color);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn rounded_channel(value: f32) -> i32 {
    value.round() as i32
}

fn compact_alpha(alpha: f32) -> String {
    let rounded = (alpha * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < f32::EPSILON {
        format!("{}", rounded.round() as i32)
    } else {
        format!("{rounded:.2}")
    }
}

fn hsla_to_rgb8(color: Hsla) -> (u8, u8, u8) {
    let h = color.h.fract() * 6.0;
    let s = color.s.clamp(0.0, 1.0);
    let l = color.l.clamp(0.0, 1.0);

    if s <= f32::EPSILON {
        let gray = (l * 255.0).round() as u8;
        return (gray, gray, gray);
    }

    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let r = hue_to_channel(p, q, h + 2.0);
    let g = hue_to_channel(p, q, h);
    let b = hue_to_channel(p, q, h - 2.0);
    ((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

fn hue_to_channel(p: f32, q: f32, t: f32) -> f32 {
    let mut t = t;
    if t < 0.0 {
        t += 6.0;
    }
    if t >= 6.0 {
        t -= 6.0;
    }
    if t < 1.0 {
        p + (q - p) * t
    } else if t < 3.0 {
        q
    } else if t < 4.0 {
        p + (q - p) * (4.0 - t)
    } else {
        p
    }
}

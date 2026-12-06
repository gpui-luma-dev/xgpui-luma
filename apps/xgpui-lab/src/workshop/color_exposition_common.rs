//! Shared layout and readout helpers for color control expositions.

use crate::theme::{ColorVizLookExt, Look, TextSize, TypographyExt};
use gpui::{FontWeight, Hsla, div, prelude::*, px};
use xgpui_luma_color::color_field::ColorFieldEvent;
use xgpui_luma::controls::slider::SliderEvent;
use xgpui_luma::{GridLayout, GridTrack};

/// Fixed label column for compact slider rows (gallery color-slider-revealed layout).
const SLIDER_LABEL_WIDTH: f32 = 74.0;
/// Wider label column for multi-mixer channel names like "Blue-Yellow (b*)".
const SLIDER_LABEL_WIDTH_WIDE: f32 = 118.0;
const SLIDER_GRID_GAP_X: f32 = 12.0;
const SLIDER_GRID_GAP_Y: f32 = 12.0;

pub(super) fn composition_card_radius(look: &Look) -> f32 {
    look.radii().xl
}

pub(super) fn composition_inset_radius(look: &Look) -> f32 {
    look.radii().large
}

pub(super) fn render_demo_section(
    look: &Look,
    title: &'static str,
    description: &'static str,
    content: gpui::AnyElement,
) -> gpui::AnyElement {
    let chrome = look.chrome();
    let title_style = look.typography_scale(TextSize::Base);
    let description_style = look.typography_scale(TextSize::Sm);

    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(2.0))
                .child(
                    div()
                        .typography_style(title_style)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(chrome.title_text)
                        .child(title),
                )
                .child(div().typography_style(description_style).text_color(chrome.muted_text).child(description)),
        )
        .child(content)
        .into_any_element()
}

pub(super) fn render_field_card(
    look: &Look,
    title: &'static str,
    description: &'static str,
    width_px: f32,
    content: impl IntoElement,
) -> gpui::AnyElement {
    render_field_card_with_padding(look, title, description, width_px, 18.0, 18.0, content)
}

pub(super) fn render_field_card_with_padding(
    look: &Look,
    title: &'static str,
    description: &'static str,
    width_px: f32,
    horizontal_padding: f32,
    vertical_padding: f32,
    content: impl IntoElement,
) -> gpui::AnyElement {
    let chrome = look.chrome();
    let title_style = look.typography_scale(TextSize::Sm);
    let description_style = look.typography_scale(TextSize::Xs);

    div()
        .w(px(width_px))
        .max_w_full()
        .min_h(px(180.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .rounded(px(composition_card_radius(look)))
        .border_1()
        .border_color(chrome.border)
        .bg(chrome.panel_background)
        .px(px(horizontal_padding))
        .py(px(vertical_padding))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .typography_style(title_style)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(chrome.title_text)
                        .child(title),
                )
                .child(div().typography_style(description_style).text_color(chrome.muted_text).child(description)),
        )
        .child(content)
        .into_any_element()
}

pub(super) fn detail_row(look: &Look, label: &'static str, value: String) -> gpui::AnyElement {
    detail_row_sized(look, label, value, TextSize::Xs)
}

pub(super) fn detail_row_sized(
    look: &Look,
    label: &'static str,
    value: String,
    text_size: TextSize,
) -> gpui::AnyElement {
    let chrome = look.chrome();
    let text_style = look.typography_scale(text_size);

    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .flex_shrink_0()
                .typography_style(text_style)
                .font_weight(FontWeight::MEDIUM)
                .text_color(chrome.muted_text)
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .typography_style(text_style)
                .text_color(chrome.body_text)
                .whitespace_nowrap()
                .child(value),
        )
        .into_any_element()
}

pub(super) fn control_label(look: &Look, label: &'static str) -> gpui::AnyElement {
    control_label_sized(look, label, TextSize::Xs)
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

pub(super) fn slider_labeled_row_wide(
    look: &Look,
    label: &'static str,
    slider: gpui::Entity<xgpui_luma::controls::slider::SliderControl>,
) -> gpui::AnyElement {
    slider_labeled_row_with_width(look, label, slider, SLIDER_LABEL_WIDTH_WIDE)
}

fn slider_labeled_row_with_width(
    look: &Look,
    label: &'static str,
    slider: gpui::Entity<xgpui_luma::controls::slider::SliderControl>,
    label_width: f32,
) -> gpui::AnyElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(div().flex_shrink_0().w(px(label_width)).child(control_label(look, label)))
        .child(div().flex_1().min_w(px(0.0)).child(slider))
        .into_any_element()
}

pub(super) fn slider_grid_stack<const N: usize>(
    look: &Look,
    rows: [(&'static str, gpui::Entity<xgpui_luma::controls::slider::SliderControl>); N],
) -> gpui::AnyElement {
    let mut grid = GridLayout::new()
        .rows(N)
        .columns([GridTrack::Px(SLIDER_LABEL_WIDTH), GridTrack::Star(1.0)])
        .gap_x(SLIDER_GRID_GAP_X)
        .gap_y(SLIDER_GRID_GAP_Y);

    for (row, (label, slider)) in rows.into_iter().enumerate() {
        grid = grid.child(control_label(look, label), row, 0);
        grid = grid.child(div().min_w(px(0.0)).w_full().child(slider), row, 1);
    }

    grid.into_any_element()
}

pub(super) fn format_color_field_event(event: &ColorFieldEvent) -> Option<String> {
    match event {
        ColorFieldEvent::Change(hsv) => Some(format!(
            "ColorFieldEvent::Change(Hsv {{ h: {:.1}, s: {:.3}, v: {:.3}, a: {:.3} }})",
            hsv.h, hsv.s, hsv.v, hsv.a
        )),
        ColorFieldEvent::Release(hsv) => Some(format!(
            "ColorFieldEvent::Release(Hsv {{ h: {:.1}, s: {:.3}, v: {:.3}, a: {:.3} }})",
            hsv.h, hsv.s, hsv.v, hsv.a
        )),
        ColorFieldEvent::DragStart { hsv } => Some(format!(
            "ColorFieldEvent::DragStart {{ hsv: Hsv {{ h: {:.1}, s: {:.3}, v: {:.3} }} }}",
            hsv.h, hsv.s, hsv.v
        )),
        ColorFieldEvent::DragEnd { hsv } => Some(format!(
            "ColorFieldEvent::DragEnd {{ hsv: Hsv {{ h: {:.1}, s: {:.3}, v: {:.3} }} }}",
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
        SliderEvent::Change { value, .. } => Some(format!("SliderEvent::Change - {source} ({value:.3})")),
        SliderEvent::Release { value, .. } => Some(format!("SliderEvent::Release - {source} ({value:.3})")),
        SliderEvent::DragStart { .. } => Some(format!("SliderEvent::DragStart - {source}")),
        SliderEvent::DragEnd { value, .. } => Some(format!("SliderEvent::DragEnd - {source} ({value:.3})")),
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

/// The readout swatch's width on a design surface page.
const READOUT_SWATCH_WIDTH: f32 = 48.;

/// A design surface page's color readout (#545): a swatch of `color` and its HSL.
pub(super) fn color_readout(color: Hsla) -> gpui::AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div().w(px(READOUT_SWATCH_WIDTH)).child(
                xgpui_luma_color::ColorSwatch::new(xgpui_luma::color::gpui_bridge::from_hsla(color))
                    .checkerboard(true)
                    .height(px(24.)),
            ),
        )
        .child(div().font_family(super::pane_type::MONO).child(hsl_text(color)))
        .into_any_element()
}

/// `color` as `hsl(210°, 100%, 50%)`, with its alpha when translucent (`hsl(210°, 100%, 50% / 40%)`).
pub(super) fn hsl_text(color: Hsla) -> String {
    let alpha = if color.a < 1. {
        format!(" / {:.0}%", color.a * 100.)
    } else {
        String::new()
    };
    format!("hsl({:.0}°, {:.0}%, {:.0}%{alpha})", color.h * 360., color.s * 100., color.l * 100.)
}

/// Redraw a color slider, its thumb previews following its new colors.
pub(super) fn refresh_color_slider(slider: &xgpui_luma::controls::slider::Slider, cx: &mut gpui::App) {
    slider.update(cx, |slider, cx| {
        slider.sync_domain_thumb_previews();
        cx.notify();
    });
}

/// The id a single-choice toggle group's change picks.
pub(super) fn picked_id(event: &xgpui_luma::controls::control_group::ControlGroupEvent) -> Option<&str> {
    match event {
        xgpui_luma::controls::control_group::ControlGroupEvent::Change { selected_ids, .. } => {
            selected_ids.first().map(|id| id.as_ref())
        }
        _ => None,
    }
}

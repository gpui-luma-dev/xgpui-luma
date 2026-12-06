//! Color-control chrome read from `.lss` (issue #285): `color_chrome.lss`, and the per-control files the color
//! controls (`xgpui-luma-color`) read themselves: `color_ring.lss` (#545).

use crate::style::StyleBinding;

/// The color chrome's `.lss` values for one binding (the `color_chrome` control).
#[derive(Clone)]
pub struct StyledColorChrome {
    binding: StyleBinding,
}

impl StyledColorChrome {
    pub fn new(binding: StyleBinding) -> Self {
        Self { binding }
    }

    /// The SDK alone.
    pub fn sdk() -> Self {
        Self::new(StyleBinding::sdk("color_chrome"))
    }

    /// The chrome's style (#433): read its root's `border` and `background`.
    pub fn resolve(&self) -> std::sync::Arc<crate::style::lss::Resolved> {
        self.binding.resolve(&[], 1.0)
    }
}

#[cfg(test)]
mod tests {
    use crate::style::fixture;
    use crate::style::lss::{PartId, Theme, Value};

    /// `control`'s geometry in each size (none, `xs`, `sm`, `lg`): a dial wider than two bands, and a thumb.
    fn assert_radial_geometry(theme: &Theme, control: &str, thickness: &str) {
        for size in [None, Some("xs"), Some("sm"), Some("lg")] {
            let attrs: Vec<(&str, &str)> = size.map(|s| ("size", s)).into_iter().collect();
            let resolved = theme.resolve(&theme.key_named(control, &attrs, &[]).expect("a size key"));
            let length = |name| resolved.root().value(name).and_then(Value::as_number).unwrap_or(0.0);
            let (dial, band, thumb) = (length("dial_size"), length(thickness), length("thumb_size"));
            assert!(dial > 2.0 * band && band > 0.0 && thumb > 0.0, "{control} {size:?}: {dial} {band} {thumb}");
        }
    }

    /// `control`'s thumb: its outer ring thickens under the pointer and while dragged (which, with `lifts`, also
    /// raises it with the thumb elevation) and takes the focus color when focused; the inner ring is a color.
    fn assert_thumb_states(theme: &Theme, control: &str, lifts: bool) {
        fixture::assert_reads(theme, control, &["focused"], "thumb", "border", "palette.focus.ring");
        if lifts {
            fixture::assert_reads(theme, control, &["pressed"], "thumb", "shadow", "elevation.thumb");
        }
        let width = |states: &[&str]| {
            let resolved = theme.resolve(&theme.key_named(control, &[], states).expect("key"));
            resolved.part(PartId::new("thumb")).value("border_width").and_then(Value::as_number).unwrap_or(0.0)
        };
        for states in [&["hover"][..], &["pressed"], &["focused"]] {
            assert!(width(states) > width(&[]), "{control} thumb {states:?} has a thicker ring");
        }
        for part in ["thumb", "thumb_inner"] {
            assert!(color(theme, control, &[], part, "border").is_some(), "{control} {part} has a ring color");
        }
    }

    /// The color of `control`'s `part.prop` in `states`, if it sets one.
    fn color(
        theme: &Theme,
        control: &str,
        states: &[&str],
        part: &'static str,
        prop: &str,
    ) -> Option<crate::style::lss::Color> {
        let resolved = theme.resolve(&theme.key_named(control, &[], states).expect("key"));
        resolved.part(PartId::new(part)).value(prop).and_then(Value::as_color)
    }

    /// `color_ring`: both edges read the border token at the border width; disabled washes the ring with a
    /// translucent panel and leaves the center unpainted; at rest neither paints. The thumb's two rings are
    /// colors that answer hover, press and focus, and each size gives the dial, ring and thumb lengths (#545).
    #[test]
    fn color_ring_reads_border_and_panel_tokens() {
        for theme in fixture::themes() {
            for edge in ["outer_edge", "inner_edge"] {
                fixture::assert_reads(&theme, "color_ring", &[], edge, "border", "palette.border.default");
                fixture::assert_reads(&theme, "color_ring", &[], edge, "border_width", "metrics.border_width");
            }
            let panel = fixture::token(&theme, "palette.surface.panel.background", "color");
            let panel = panel.as_color().expect("a color");
            let wash = color(&theme, "color_ring", &["disabled"], "track", "background").expect("a disabled wash");
            assert!(wash.alpha > 0.0 && wash.alpha < panel.alpha, "the wash is translucent: {wash:?}");
            let unpainted = |states: &[&str], part| {
                color(&theme, "color_ring", states, part, "background").is_none_or(|c| c.alpha == 0.0)
            };
            assert!(unpainted(&[], "track"), "the ring has no wash at rest");
            assert!(unpainted(&["disabled"], "center") && unpainted(&[], "center"), "the center is never painted");
            assert_thumb_states(&theme, "color_ring", true);
            assert_radial_geometry(&theme, "color_ring", "ring_thickness");
        }
    }

    /// `color_arc`: the edge reads the border token; disabled fades the arc's band and nothing else paints a
    /// fill; the thumb answers hover, press and focus; each size gives the dial, arc and thumb lengths, and round
    /// ends (#545).
    #[test]
    fn color_arc_reads_border_token_and_fades_the_band_when_disabled() {
        for theme in fixture::themes() {
            fixture::assert_reads(&theme, "color_arc", &[], "edge", "border", "palette.border.default");
            let opacity = |states: &[&str]| {
                let resolved = theme.resolve(&theme.key_named("color_arc", &[], states).expect("key"));
                resolved.part(PartId::new("track")).value("opacity").and_then(Value::as_number).unwrap_or(1.0)
            };
            assert_eq!(opacity(&[]), 1.0, "the arc is opaque at rest");
            assert!(opacity(&["disabled"]) > 0.0 && opacity(&["disabled"]) < 1.0, "disabled fades the arc");
            assert_eq!(color(&theme, "color_arc", &["disabled"], "track", "background"), None, "no wash fill");
            assert_thumb_states(&theme, "color_arc", true);
            assert_radial_geometry(&theme, "color_arc", "arc_thickness");
            for size in [None, Some("xs"), Some("sm"), Some("lg")] {
                let attrs: Vec<(&str, &str)> = size.map(|s| ("size", s)).into_iter().collect();
                let resolved = theme.resolve(&theme.key_named("color_arc", &attrs, &[]).expect("a size key"));
                let thickness = resolved.root().value("arc_thickness").and_then(Value::as_number);
                let radius = resolved.part(PartId::new("track")).value("radius").and_then(Value::as_number);
                assert_eq!(radius, thickness.map(|t| t / 2.0), "color_arc {size:?}: round ends");
            }
        }
    }

    /// `color_field`: the field's edge reads the border token and disabled fades it; the thumb answers hover, press
    /// and focus; only the rectangle `shape` has corners (#545).
    #[test]
    fn color_field_reads_border_token_and_gives_only_the_rectangle_corners() {
        for theme in fixture::themes() {
            fixture::assert_reads(&theme, "color_field", &[], "field", "border", "palette.border.default");
            let field = |attrs: &[(&str, &str)], states: &[&str]| {
                let resolved = theme.resolve(&theme.key_named("color_field", attrs, states).expect("key"));
                let part = resolved.part(PartId::new("field"));
                (part.value("radius").and_then(Value::as_number), part.value("opacity").and_then(Value::as_number))
            };
            let (_, opacity) = field(&[], &["disabled"]);
            assert!(opacity.is_some_and(|o| o > 0.0 && o < 1.0), "disabled fades the field: {opacity:?}");
            assert!(field(&[("shape", "rect")], &[]).0.is_some_and(|r| r > 0.0), "the rectangle has corners");
            for shape in ["triangle", "wheel"] {
                assert_eq!(field(&[("shape", shape)], &[]).0, None, "the {shape} has none");
            }
            assert_thumb_states(&theme, "color_field", true);
        }
    }

    /// `color_slider`: the track's edge reads the border token, disabled washes the track with a translucent panel
    /// (nothing at rest), the blocked ranges read the disabled foreground, the thumb answers hover, press and focus
    /// (the slider's active thumb lifts itself), and each size gives a track with round ends and a thumb (#545).
    #[test]
    fn color_slider_reads_border_disabled_and_focus_tokens() {
        for theme in fixture::themes() {
            fixture::assert_reads(&theme, "color_slider", &[], "track", "border", "palette.border.default");
            fixture::assert_reads(
                &theme,
                "color_slider",
                &[],
                "blocked",
                "background",
                "palette.state.disabled.foreground",
            );
            let panel = fixture::token(&theme, "palette.surface.panel.background", "color");
            let panel = panel.as_color().expect("a color");
            let wash = color(&theme, "color_slider", &["disabled"], "track", "background").expect("a disabled wash");
            assert!(wash.alpha > 0.0 && wash.alpha < panel.alpha, "the wash is translucent: {wash:?}");
            assert_eq!(color(&theme, "color_slider", &[], "track", "background"), None, "no wash at rest");
            assert_thumb_states(&theme, "color_slider", false);
            for size in [None, Some("xs"), Some("sm"), Some("lg")] {
                let attrs: Vec<(&str, &str)> = size.map(|s| ("size", s)).into_iter().collect();
                let resolved = theme.resolve(&theme.key_named("color_slider", &attrs, &[]).expect("a size key"));
                let length = |name| resolved.root().value(name).and_then(Value::as_number).unwrap_or(0.0);
                assert!(length("track_thickness") > 0.0 && length("thumb_size") > 0.0, "color_slider {size:?}");
                let radius = resolved.part(PartId::new("track")).value("radius").and_then(Value::as_number);
                assert_eq!(radius, Some(length("track_thickness") / 2.0), "color_slider {size:?}: round ends");
            }
        }
    }
}

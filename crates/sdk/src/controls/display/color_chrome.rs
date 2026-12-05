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
    use crate::style::lss::{PartId, Value};

    /// `color_ring`: both edges read the border token at the border width; disabled washes the ring with a
    /// translucent panel and leaves the center unpainted; at rest neither paints. The thumb's two rings are
    /// colors, and each size gives the dial, ring and thumb lengths (#545).
    #[test]
    fn color_ring_reads_border_and_panel_tokens() {
        for theme in fixture::themes() {
            for edge in ["outer_edge", "inner_edge"] {
                fixture::assert_reads(&theme, "color_ring", &[], edge, "border", "palette.border.default");
                fixture::assert_reads(&theme, "color_ring", &[], edge, "border_width", "metrics.border_width");
            }

            let resolve = |states: &[&str]| theme.resolve(&theme.key_named("color_ring", &[], states).expect("key"));
            let color = |states: &[&str], part: &'static str, prop: &str| {
                resolve(states).part(PartId::new(part)).value(prop).and_then(Value::as_color)
            };
            let panel = fixture::token(&theme, "palette.surface.panel.background", "color");
            let panel = panel.as_color().expect("a color");
            let wash = color(&["disabled"], "track", "background").expect("a disabled wash");
            assert!(wash.alpha > 0.0 && wash.alpha < panel.alpha, "the wash is translucent: {wash:?}");
            let unpainted = |states: &[&str], part| color(states, part, "background").is_none_or(|c| c.alpha == 0.0);
            assert!(unpainted(&[], "track"), "the ring has no wash at rest");
            assert!(unpainted(&["disabled"], "center") && unpainted(&[], "center"), "the center is never painted");
            for part in ["thumb", "thumb_inner"] {
                assert!(color(&[], part, "border").is_some(), "{part} has a ring color");
            }
            for size in [None, Some("xs"), Some("sm"), Some("lg")] {
                let attrs: Vec<(&str, &str)> = size.map(|s| ("size", s)).into_iter().collect();
                let key = theme.key_named("color_ring", &attrs, &[]).expect("a size key");
                let resolved = theme.resolve(&key);
                let length = |name| resolved.root().value(name).and_then(Value::as_number).unwrap_or(0.0);
                let (dial, ring, thumb) = (length("dial_size"), length("ring_thickness"), length("thumb_size"));
                assert!(dial > 2.0 * ring && ring > 0.0 && thumb > 0.0, "{size:?}: {dial} {ring} {thumb}");
            }
        }
    }
}

use super::*;
use super::gpui_bridge::{SrgbRenderCache, from_hsla, to_hsla, to_rgba};
use xgpui_color::{GamutMapping, RgbSpace};

/// Bounded encoded RGB plus alpha in `space`, as f32.
fn mapped(source: ColorValue, space: RgbSpace, policy: GamutMapping) -> [f32; 4] {
    let linear = source.map_gamut(space, policy).unwrap();
    let [r, g, b] = linear.rgb().encode().unwrap().components().map(|v| v as f32);
    [r, g, b, linear.alpha() as f32]
}

fn encoded(source: ColorValue, space: RgbSpace) -> [f64; 3] {
    source.to_encoded(space).unwrap().0.components()
}

fn chroma(source: ColorValue) -> f64 {
    source.to_oklch().unwrap().0.components()[1]
}

#[test]
fn persistence_preserves_source_space_and_extended_components() {
    let colors = [
        ColorValue::display_p3(1.0, 0.0, 0.0, 0.37),
        ColorValue::oklch(0.72, 0.4, 725.0, 0.6),
        ColorValue::linear_srgb(-0.25, 2.0, 0.5, 1.0),
        ColorValue::srgb(1.2, -0.1, 0.4, 0.0),
    ];
    for source in colors {
        let text = toml::to_string(&source).unwrap();
        let restored: ColorValue = toml::from_str(&text).unwrap();
        assert_eq!(restored.components(), source.components());
        let before = source.components();
        let _preview = mapped(source, RgbSpace::Srgb, GamutMapping::CssLocalMinde);
        assert_eq!(source.components(), before);
    }
    let encoded = toml::to_string(&colors[0]).unwrap();
    assert!(encoded.contains("space = \"display-p3\""));
}

#[test]
fn p3_red_is_retained_beyond_srgb() {
    let source = ColorValue::display_p3(1.0, 0.0, 0.0, 0.4);
    assert!(source.is_in_gamut(RgbSpace::DisplayP3).unwrap());
    assert!(!source.is_in_gamut(RgbSpace::Srgb).unwrap());
    let [red, green, _] = encoded(source, RgbSpace::Srgb);
    assert!(red > 1.0);
    assert!(green < 0.0);
    let clipped = mapped(source, RgbSpace::Srgb, GamutMapping::Clip);
    let minde = mapped(source, RgbSpace::Srgb, GamutMapping::CssLocalMinde);
    assert_eq!(minde[3], 0.4);
    assert!(minde[1] > clipped[1]);
    for v in &minde[..3] {
        assert!((0.0..=1.0).contains(v));
    }
    assert_eq!(source, ColorValue::display_p3(1.0, 0.0, 0.0, 0.4));
}

#[test]
fn in_gamut_srgb_is_unchanged_by_either_policy() {
    let source = ColorValue::srgb(0.2, 0.4, 0.7, 0.3);
    for policy in [GamutMapping::Clip, GamutMapping::ReduceChroma, GamutMapping::CssLocalMinde] {
        assert!(source.is_in_gamut(RgbSpace::Srgb).unwrap());
        let gpui = to_rgba(source, policy).unwrap();
        assert_eq!([gpui.r, gpui.g, gpui.b, gpui.a], [0.2, 0.4, 0.7, 0.3]);
    }
}

#[test]
fn linear_rgb_is_encoded_only_at_the_bridge() {
    let source = ColorValue::linear_srgb(0.5, 0.5, 0.5, 1.0);
    let preview = to_rgba(source, GamutMapping::Clip).unwrap();
    assert!((preview.r - 0.735357).abs() < 0.00001);
    assert_eq!(source.components().1, [0.5, 0.5, 0.5, 1.0]);
}

#[test]
fn hue_units_and_achromatic_source_hue_survive() {
    let source = ColorValue::oklch(0.6, 0.1, 30.0, 1.0);
    let wrapped = ColorValue::oklch(0.6, 0.1, 390.0, 1.0);
    let a = encoded(source, RgbSpace::Srgb);
    let b = encoded(wrapped, RgbSpace::Srgb);
    assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.00001));
    let gray = ColorValue::oklch(0.6, 0.0, 275.0, 1.0);
    let text = toml::to_string(&gray).unwrap();
    let restored: ColorValue = toml::from_str(&text).unwrap();
    assert_eq!(restored.components().1[2], 275.0);
    let blue = from_hsla(gpui::hsla(2.0 / 3.0, 1.0, 0.5, 0.5));
    let backend = to_hsla(blue, GamutMapping::Clip).unwrap();
    assert!((backend.h - 2.0 / 3.0).abs() < 0.00001);
    assert_eq!(backend.a, 0.5);
}

#[test]
fn mapping_lightness_extremes_preserves_alpha() {
    for (lightness, expected) in [(-0.1, 0.0), (1.1, 1.0)] {
        let source = ColorValue::oklch(lightness, 0.3, 90.0, 0.2);
        let result = mapped(source, RgbSpace::Srgb, GamutMapping::CssLocalMinde);
        assert_eq!(result, [expected, expected, expected, 0.2]);
    }
}

#[test]
fn css_local_minde_matches_independent_f64_reference_samples() {
    // Evaluated independently using the published Oklab matrices and CSS §14.2.2
    // pseudocode in f64. Run against xgpui-color's implementation.
    let samples = [
        ([0.7, 0.3, 30.0], [1.0, 0.34513507, 0.2645751]),
        ([0.6, 0.3, 145.0], [0.0, 0.6236596, 0.0]),
        ([0.8, 0.25, 280.0], [0.6822987, 0.7073379, 1.0]),
    ];
    for ([l, c, h], expected) in samples {
        let result = mapped(ColorValue::oklch(l, c, h, 0.7), RgbSpace::Srgb, GamutMapping::CssLocalMinde);
        for (actual, expected) in result[..3].iter().zip(expected) {
            assert!((actual - expected).abs() < 0.001, "{l}/{c}/{h}: {actual} != {expected}");
        }
        assert_eq!(result[3], 0.7);
    }
}

#[test]
fn invalid_values_are_rejected_instead_of_clipped_or_cached() {
    for source in [
        ColorValue::srgb(f32::NAN, 0.0, 0.0, 1.0),
        ColorValue::display_p3(f32::INFINITY, 0.0, 0.0, 1.0),
        ColorValue::srgb(0.0, 0.0, 0.0, 1.1),
        ColorValue::oklch(0.5, -0.1, 90.0, 1.0),
    ] {
        let mut cache = SrgbRenderCache::default();
        assert!(source.validate().is_err());
        assert!(toml::to_string(&source).is_err());
        assert!(cache.resolve(source, GamutMapping::CssLocalMinde).is_err());
        assert_eq!(cache.len(), 0);
    }
    assert!(toml::from_str::<ColorValue>("space = 'srgb'\ncomponents = [0.0, 0.0, 0.0, 2.0]").is_err());
}

#[test]
fn cache_reuses_source_and_separates_space_alpha_and_policy() {
    let mut cache = SrgbRenderCache::default();
    let source = ColorValue::display_p3(1.0, 0.0, 0.0, 1.0);
    let first = cache.resolve(source, GamutMapping::CssLocalMinde).unwrap();
    assert_eq!(cache.resolve(source, GamutMapping::CssLocalMinde).unwrap(), first);
    assert_eq!(cache.len(), 1);
    let clipped = cache.resolve(source, GamutMapping::Clip).unwrap();
    assert_ne!(clipped, first);
    cache.resolve(source.with_alpha(0.5).unwrap(), GamutMapping::Clip).unwrap();
    cache.resolve(ColorValue::srgb(1.0, 0.0, 0.0, 1.0), GamutMapping::Clip).unwrap();
    assert_eq!(cache.len(), 4);
    cache.clear();
    assert_eq!(cache.len(), 0);
    for i in 0..300 {
        cache.resolve(ColorValue::srgb(i as f32 / 300.0, 0.0, 0.0, 1.0), GamutMapping::Clip).unwrap();
    }
    assert!(cache.len() <= 256);
}

#[test]
fn display_p3_mapping_keeps_p3_sources_exact_and_maps_wider_sources() {
    // In-gamut P3, including P3-only red, keeps its exact encoded components.
    let p3_red = ColorValue::display_p3(1.0, 0.0, 0.0, 0.4);
    assert_eq!(encoded(p3_red, RgbSpace::DisplayP3), [1.0, 0.0, 0.0]);
    for policy in [GamutMapping::Clip, GamutMapping::CssLocalMinde] {
        let [r, g, b, a] = mapped(p3_red, RgbSpace::DisplayP3, policy);
        assert!((r - 1.0).abs() < 1e-6 && g.abs() < 1e-6 && b.abs() < 1e-6 && a == 0.4, "{policy:?}");
    }
    // sRGB red lies inside P3: no mapping, just a primaries conversion.
    let srgb_red = encoded(ColorValue::srgb(1.0, 0.0, 0.0, 1.0), RgbSpace::DisplayP3);
    assert!(srgb_red[0] < 1.0 && srgb_red[1] > 0.0, "{srgb_red:?}");
    let [r, g, b] = srgb_red.map(|v| v as f32);
    let back = encoded(ColorValue::display_p3(r, g, b, 1.0), RgbSpace::Srgb);
    assert!((back[0] - 1.0).abs() < 1e-4 && back[1].abs() < 1e-4 && back[2].abs() < 1e-4);
    // Rec. 2020-like chroma beyond P3 is bounded into the P3 cube by either policy.
    let wide = ColorValue::oklch(0.65, 0.4, 145.0, 1.0);
    assert!(!wide.is_in_gamut(RgbSpace::DisplayP3).unwrap());
    for policy in [GamutMapping::Clip, GamutMapping::CssLocalMinde] {
        let result = mapped(wide, RgbSpace::DisplayP3, policy);
        assert!(result[..3].iter().all(|v| (0.0..=1.0).contains(v)), "{policy:?}: {result:?}");
    }
    // Unclamped conversion retains channels outside P3; the source is untouched.
    assert!(encoded(wide, RgbSpace::DisplayP3).iter().any(|v| !(0.0..=1.0).contains(v)));
    assert_eq!(wide, ColorValue::oklch(0.65, 0.4, 145.0, 1.0));
}

#[test]
fn display_p3_mapping_retains_more_chroma_than_srgb_mapping() {
    let source = ColorValue::display_p3(0.0, 1.0, 0.0, 1.0);
    let from = |space: RgbSpace| {
        ColorValue::from_linear_rgba(source.map_gamut(space, GamutMapping::CssLocalMinde).unwrap()).unwrap()
    };
    let (srgb, p3) = (chroma(from(RgbSpace::Srgb)), chroma(from(RgbSpace::DisplayP3)));
    assert!(p3 > srgb + 0.02, "{p3} vs {srgb}");
}

#[test]
fn encoded_import_keeps_srgb_and_p3_and_linearizes_other_spaces() {
    let cases = [
        (RgbSpace::Srgb, SourceSpace::Srgb),
        (RgbSpace::DisplayP3, SourceSpace::DisplayP3),
        (RgbSpace::Rec2020, SourceSpace::LinearSrgb),
    ];
    for (space, stored) in cases {
        let source = ColorValue::oklch(0.7, 0.15, 40.0, 0.5);
        let (rgb, alpha) = source.to_encoded(space).unwrap();
        let restored = ColorValue::from_encoded(rgb, alpha).unwrap();
        assert_eq!(restored.components().0, stored, "{space:?}");
        assert_eq!(restored.alpha(), 0.5);
        let expected = adapter_linear_srgb(source);
        assert_close(adapter_linear_srgb(restored), expected, 1e-5, &format!("{space:?}"));
    }
}

/// Sources covering every variant, with extended RGB and out-of-range hue.
fn adapter_sources() -> [ColorValue; 5] {
    [
        ColorValue::srgb(1.2, 0.1, 0.4, 0.5),
        ColorValue::linear_srgb(-0.25, 2.0, 0.5, 1.0),
        ColorValue::display_p3(1.0, 0.0, 0.0, 0.37),
        ColorValue::oklch(0.65, 0.4, 145.0, 1.0),
        ColorValue::oklch(0.72, 0.2, 725.0, 0.6),
    ]
}

fn assert_close(actual: [f64; 3], expected: [f64; 3], tolerance: f64, context: &str) {
    let close = actual.iter().zip(&expected).all(|(a, e)| (a - e).abs() <= tolerance);
    assert!(close, "{context}: {actual:?} vs {expected:?}");
}

fn adapter_linear_srgb(source: ColorValue) -> [f64; 3] {
    source.to_linear_rgba(RgbSpace::Srgb).unwrap().rgb().components()
}

#[test]
fn conversions_carry_alpha_and_keep_p3_exact() {
    for source in adapter_sources() {
        let linear = source.to_linear_rgba(RgbSpace::Srgb).unwrap();
        assert_eq!(linear.alpha() as f32, source.alpha());
        let (_, alpha) = source.to_oklch().unwrap();
        assert_eq!(alpha, source.alpha());
    }
    // A P3 source encoded back into P3 keeps its exact components.
    let p3 = ColorValue::display_p3(1.0, 0.0, 0.0, 0.37).to_linear_rgba(RgbSpace::DisplayP3).unwrap();
    assert_close(p3.rgb().encode().unwrap().components(), [1.0, 0.0, 0.0], 1e-6, "P3 red in P3");
}

#[test]
fn xgpui_adapter_decodes_negative_channels_like_css() {
    // CSS Color 4 extended transfer is sign-preserving.
    let [_, green, _] = adapter_linear_srgb(ColorValue::srgb(1.2, -0.1, 0.4, 1.0));
    let css = -((0.1_f64 + 0.055) / 1.055).powf(2.4);
    assert!((green - css).abs() < 1e-6, "{green} vs {css}");
}

#[test]
fn xgpui_adapter_round_trips_and_picks_source_space() {
    let cases = [
        (RgbSpace::Srgb, SourceSpace::LinearSrgb),
        (RgbSpace::DisplayP3, SourceSpace::DisplayP3),
        (RgbSpace::Rec2020, SourceSpace::LinearSrgb),
        (RgbSpace::AdobeRgb1998, SourceSpace::LinearSrgb),
    ];
    let mut sources = adapter_sources().to_vec();
    sources.push(ColorValue::srgb(1.2, -0.1, 0.4, 0.5));
    for source in sources {
        let expected = adapter_linear_srgb(source);
        for (space, stored) in cases {
            let restored = ColorValue::from_linear_rgba(source.to_linear_rgba(space).unwrap()).unwrap();
            let context = format!("{source:?} via {space:?}");
            assert_eq!(restored.components().0, stored, "{context}");
            assert_eq!(restored.alpha(), source.alpha());
            assert_close(adapter_linear_srgb(restored), expected, 1e-5, &context);
        }
        let (oklch, alpha) = source.to_oklch().unwrap();
        let restored = ColorValue::from_oklch(oklch, alpha).unwrap();
        assert_eq!(restored.components().0, SourceSpace::Oklch);
        assert_close(adapter_linear_srgb(restored), expected, 1e-5, &format!("{source:?} via Oklch"));
    }
    // xgpui normalizes hue; the authored 725° comes back as 5°.
    let (oklch, alpha) = ColorValue::oklch(0.72, 0.2, 725.0, 0.6).to_oklch().unwrap();
    assert_eq!(ColorValue::from_oklch(oklch, alpha).unwrap().components().1[2], 5.0);
}

#[test]
fn xgpui_adapter_rejects_unrepresentable_values() {
    use xgpui_color::{LinearRgb, LinearRgba, Oklch};
    let huge = LinearRgba::new(LinearRgb::new(RgbSpace::Srgb, [1e300, 0.0, 0.0]).unwrap(), 1.0).unwrap();
    assert!(ColorValue::from_linear_rgba(huge).is_err());
    let oklch = Oklch::new(0.5, 0.1, 30.0).unwrap();
    assert!(ColorValue::from_oklch(oklch, 1.5).is_err());
    assert!(ColorValue::from_oklch(oklch, f32::NAN).is_err());
    assert!(ColorValue::srgb(0.5, 0.5, 0.5, 2.0).to_linear_rgba(RgbSpace::Srgb).is_err());
    assert!(ColorValue::oklch(0.5, -0.1, 30.0, 1.0).to_oklch().is_err());
}

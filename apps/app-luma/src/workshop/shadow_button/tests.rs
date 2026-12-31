use super::*;
use gpui::{Focusable, TestAppContext};
use crate::workshop::{Sample, Workshop};
#[test]
fn keyboard_editing_navigation_and_reset() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        xgpui_luma::key_handling::bind_default_control_keys(cx);
    });
    let (workshop, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        Workshop::new(crate::theme::default_look(), cx)
    });
    workshop.update(cx, |v, cx| v.select("shadow-button", cx));
    cx.run_until_parked();
    let sample = cx.update(|window, cx| {
        let Sample::ShadowButton(sample) = &workshop.read(cx).samples["shadow-button"] else {
            panic!("missing prototype")
        };
        let sample = sample.clone();
        let focus = sample.read(cx).demo.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        sample
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(sample.read(cx).clicks, 1);
        let focus = sample.read(cx).sliders[&X].read(cx).focus_handle(cx);
        focus.focus(window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(sample.read(cx).design.base.layers[0].x, 20.);
        let focus = sample.read(cx).color_field.read(cx).focus_handle(cx);
        focus.focus(window, cx);
    });
    cx.run_until_parked();
    cx.simulate_input("#f00");
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(sample.read(cx).color_valid);
        assert_eq!(format_rgb_triplet(sample.read(cx).design.base.layers[0].color.unwrap()), "255, 0, 0");
    });
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("彩色");
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(!sample.read(cx).color_valid);
        assert_eq!(format_rgb_triplet(sample.read(cx).design.base.layers[0].color.unwrap()), "255, 0, 0");
    });
    workshop.update(cx, |v, cx| {
        v.select("button", cx);
        v.sync_theme(xgpui_luma::theme::ThemeMode::Light, cx);
        v.select("shadow-button", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let Sample::ShadowButton(retained) = &workshop.read(cx).samples["shadow-button"] else {
            unreachable!()
        };
        assert_eq!(retained, &sample);
        assert_eq!(sample.read(cx).design.base.layers[0].x, 20.);
        assert_eq!(sample.read(cx).clicks, 1);
        let focus = sample.read(cx).actions[&Action::Reset].read(cx).focus_handle(cx);
        focus.focus(window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let sample = sample.read(cx);
        assert_eq!(sample.design.base.layers[0].x, 0.);
        assert_eq!(sample.design.base.layers[0].y, 5.);
        assert!(sample.color_valid);
        assert!(sample.design.base.layers[0].color.is_none());
        assert_eq!(sample.color_field.read(cx).value(), "");
        assert_eq!(sample.sliders[&X].read(cx).value(), 0.);
    });
}
#[test]
fn copied_color_input_accepts_supported_formats_and_rejects_unicode_safely() {
    for input in ["#f00", "#ff0000", "255, 0, 0", "rgb(255,0,0)"] {
        let color = parse_shadow_color_input(input).unwrap();
        assert_eq!(format_rgb_triplet(color), "255, 0, 0");
    }
    for input in ["彩色", "🎨red", "rgb(彩色)", "256, 0, 0", "#zzzzzz"] {
        assert!(parse_shadow_color_input(input).is_none());
    }
}

#[test]
fn overrides_inherit_signed_offsets_without_changing_geometry() {
    let look = crate::theme::default_look();
    let mut design = Design::new(0);
    design.base.layers[0].y = -8.;
    design.base.layers[0].spread = -3.;
    assert_eq!(design.resolve(&look, State::Hover).layers[0].y, -9.);
    let pressed = design.resolve(&look, State::Press);
    assert_eq!(pressed.layers[0].y, -4.4);
    assert!(pressed.css(State::Press).contains("0px -4.4px 5px -3px"));
    design.pin = Some(State::Hover);
    design.set_override(true);
    design.edit().layers[0].y = 16.;
    design.base.height = 56.;
    let hover = design.resolve(&look, State::Hover);
    assert_eq!(hover.height, 56.);
    assert_eq!(hover.layers[0].y, 16.);
    design.set_override(false);
    assert_eq!(design.resolve(&look, State::Hover).layers[0].y, -9.);
    assert!(design.resolve(&look, State::Disabled).css(State::Disabled).contains("box-shadow: none"));
}

#[test]
fn layer_order_projection_and_css_match_painted_values() {
    let mut s = Style::preset(0);
    s.layers[0].x = -4.;
    s.layers[0].spread = -2.;
    let extent = s.projection();
    assert!(extent[0] > extent[2]);
    s.layers.push(Layer { inset: true, y: -20., blur: 32., ..Layer::original() });
    assert_eq!(extent, s.projection());
    let css = s.css(State::Default);
    assert!(css.contains("box-shadow: inset 0px -20px 32px 0px"));
    assert!(css.contains("-4px 5px 5px -2px rgba(0, 0, 0, 0.35)"));
    s.layers[0].enabled = false;
    assert_eq!(s.projection(), [0.; 4]);
    assert!(!s.css(State::Default).contains("-4px"));
}

#[test]
fn presets_gradient_stops_and_theme_inheritance() {
    let look = crate::theme::default_look();
    for preset in 0..PRESETS.len() {
        let design = Design::new(preset);
        let style = design.resolve(&look, State::Default);
        assert!(style.foreground.is_some());
        for ink in [&style.face, &style.edge, &style.ring] {
            assert!(ink.stops.iter().all(|s| s.color.is_some()));
        }
    }
    let mut design = Design::new(8);
    let index = design.base.face.insert();
    design.base.face.stops[index].at = 1.;
    design.base.face.stops[index].alpha = 25.;
    let style = design.resolve(&look, State::Default);
    assert_eq!(style.face.sorted()[1].at, 1.);
    let css = style.css(State::Default);
    for term in ["0.25) 1%", "border-image:", "inset", "outline:", "shader highlight omitted"] {
        assert!(css.contains(term), "{css}");
    }
    let original = Design::new(0);
    look.set_mode(xgpui_luma::theme::ThemeMode::Light);
    let light = original.resolve(&look, State::Default);
    look.set_mode(xgpui_luma::theme::ThemeMode::Dark);
    assert_ne!(light.layers[0].color, original.resolve(&look, State::Default).layers[0].color);
}

#[test]
fn decoration_preserves_bounds_and_external_clicks_do_not_activate() {
    use gpui::{point, size, MouseButton};
    let mut app = TestAppContext::single();
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        language::install_messages(cx).unwrap();
    });
    let (page, cx) = app.add_window_view(|window, cx| {
        window.activate_window();
        ShadowButtonSample::new(crate::theme::default_look(), cx)
    });
    cx.simulate_resize(size(px(1100.), px(900.)));
    cx.run_until_parked();
    let bounds = |cx: &mut gpui::VisualTestContext| {
        ["workshop-shadow-demo-face", "workshop-shadow-demo-hit"].map(|id| cx.debug_bounds(id).unwrap())
    };
    let initial = bounds(cx);
    page.update(cx, |page, cx| {
        page.act(Action::Duplicate, cx);
        page.design.base.layers[1].y = 24.;
        page.design.base.layers[1].blur = 32.;
        page.design.base.layers[1].spread = 20.;
        page.design.base.show_ring = true;
        page.guides = Guides { face: true, hit: true, extent: true };
        page.act(Action::Backward, cx);
        assert_eq!(page.layer, 0);
        assert_eq!(page.design.base.layers[0].blur, 32.);
    });
    cx.run_until_parked();
    assert_eq!(initial, bounds(cx));
    for shader in [true, false] {
        page.update(cx, |p, cx| {
            p.toggle(Flag::Shader, shader, cx);
            p.design.base.smoothing = 80.;
            p.design.base.border = Border::Gradient;
            p.design.base.width = 8.;
            p.design.base.lettering.kind = Fill::Linear;
        });
        cx.run_until_parked();
        assert_eq!(initial, bounds(cx));
    }
    let center = initial[0].center();
    cx.simulate_click(point(center.x, initial[1].bottom() + px(12.)), Default::default());
    cx.run_until_parked();
    assert_eq!(page.read_with(cx, |p, _| p.clicks), 0);
    cx.simulate_mouse_move(center, None, Default::default());
    cx.run_until_parked();
    let state = |cx: &mut gpui::VisualTestContext| page.read_with(cx, |p, cx| p.demo.read(cx).data().state);
    assert_eq!(state(cx), State::Hover);
    cx.simulate_mouse_down(center, MouseButton::Left, Default::default());
    cx.run_until_parked();
    assert_eq!(state(cx), State::Press);
    assert_eq!(initial, bounds(cx));
    cx.simulate_mouse_up(center, MouseButton::Left, Default::default());
    cx.run_until_parked();
    assert_eq!(page.read_with(cx, |p, _| p.clicks), 1);
    page.update(cx, |p, cx| p.pick(Pick::State, 5, cx));
    cx.run_until_parked();
    assert_eq!(initial, bounds(cx));
    assert_eq!(state(cx), State::Disabled);
    cx.simulate_click(center, Default::default());
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    assert_eq!(page.read_with(cx, |p, _| p.clicks), 1);
}

#[test]
fn editor_sections_and_presets_reuse_button_at_both_scales() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        language::install_messages(cx).unwrap();
        cx.set_reduce_motion(true);
    });
    let (page, cx) = app.add_window_view(|_, cx| ShadowButtonSample::new(crate::theme::default_look(), cx));
    let original = page.read_with(cx, |p, _| p.demo.entity_id());
    for (width, scale) in [(380., 1.), (1020., 2.)] {
        cx.simulate_scale_factor_change(scale);
        cx.simulate_resize(gpui::size(px(width), px(780.)));
        for preset in 0..PRESETS.len() {
            page.update(cx, |p, cx| p.load(preset, cx));
            cx.run_until_parked();
            assert_eq!(original, page.read_with(cx, |p, _| p.demo.entity_id()));
        }
        for radius in [0., 36.] {
            page.update(cx, |p, cx| {
                p.design.base.radius = radius;
                p.design.base.height = 72.;
                cx.notify();
            });
            cx.run_until_parked();
            let face = cx.debug_bounds("workshop-shadow-demo-face").unwrap();
            assert_eq!(face.size.height, px(72.));
            assert_eq!(page.read_with(cx, |p, cx| p.demo.read(cx).data().style.radius), radius);
        }
        for (i, _) in SECTIONS.iter().enumerate() {
            page.update(cx, |p, cx| p.pick(Pick::Section, i, cx));
            cx.run_until_parked();
            let b = cx.debug_bounds("workshop-shadow-demo-face").unwrap();
            assert!(b.left() >= px(0.) && b.right() <= px(width));
        }
        page.update(cx, |p, cx| {
            p.toggle(Flag::Pause, true, cx);
            assert!(p.design.base.paused);
            p.toggle(Flag::Pause, false, cx);
            p.pick(Pick::Section, 1, cx);
            for i in 0..FILLS.len() {
                p.pick(Pick::Fill, i, cx);
                let _ = p.design.resolve(&p.look, State::Default).css(State::Default);
            }
            p.act(Action::Add, cx);
            p.act(Action::Remove, cx);
            p.act(Action::Reset, cx);
            assert_eq!(p.design.base, Style::preset(0));
        });
    }
}

#[test]
fn every_recipe_has_a_unique_design_and_an_inexpensive_thumbnail() {
    let look = crate::theme::default_look();
    let mut seen = Vec::new();
    for index in 1..PRESETS.len() {
        let style = Style::preset(index);
        assert!(!seen.contains(&style), "duplicate preset {index}");
        seen.push(style);
        let thumb = ShadowButtonSample::mini(&look, index);
        assert_eq!(thumb.frost, 0.);
        assert!(!thumb.animated);
        let design = Design::new(index);
        for state in STATES {
            let spec = design.resolve(&look, state);
            assert!(!spec.diagnostics().is_empty());
            if state == State::Disabled {
                assert!(spec.layers.is_empty() && spec.paused);
            }
            if spec.frost > 0. {
                assert!(spec.css(state).contains("backdrop-filter"));
            }
            if spec.lettering.kind != Fill::Solid {
                assert!(spec.css(state).contains("background-clip: text"));
            }
            if spec.smooth() > 0. {
                assert!(spec.css(state).contains("continuous corners"));
            }
        }
    }
}

#[test]
fn shader_edits_and_comparison_keep_both_faces_in_sync() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        language::install_messages(cx).unwrap();
        cx.set_reduce_motion(true);
    });
    let (page, cx) = app.add_window_view(|_, cx| ShadowButtonSample::new(crate::theme::default_look(), cx));
    cx.simulate_resize(gpui::size(px(1080.), px(840.)));
    page.update(cx, |p, cx| {
        p.load(9, cx);
        p.pick(Pick::Compare, 2, cx);
        p.pick(Pick::State, 2, cx);
        p.act(Action::AddStop, cx);
        assert_eq!(p.design.base.layers[0].gradient.stops.len(), 4);
        p.act(Action::RemoveStop, cx);
        p.act(Action::AddStop, cx);
        *p.target(Falloff).unwrap() = 3.25;
        *p.target(Angle).unwrap() = 35.;
        *p.target(Alpha).unwrap() = 42.;
        p.act(Action::Duplicate, cx);
        p.toggle(Flag::Inset, true, cx);
    });
    cx.run_until_parked();
    page.read_with(cx, |p, cx| {
        let a = p.demo.read(cx).data();
        let b = p.baseline.read(cx).data();
        assert_eq!(a.state, State::Hover);
        assert_eq!(a.state, b.state);
        assert!(a.style.shader && !b.style.shader);
        assert!(a.style.layers[1].inset);
        assert_eq!(a.style.layers[1].gradient.angle, 35.);
        assert_eq!(a.style.layers[1].falloff, 3.25);
        assert!(a.style.diagnostics().contains("ShadowPainter"));
        assert!(b.style.diagnostics().contains("BoxShadow"));
        assert!(a.style.css(a.state).contains("SDF falloff"));
    });
    assert_eq!(
        cx.debug_bounds("workshop-shadow-demo-face").unwrap().size,
        cx.debug_bounds("appearance-baseline-face").unwrap().size
    );
    page.update(cx, |p, cx| {
        p.pick(Pick::State, 5, cx);
    });
    cx.run_until_parked();
    page.read_with(cx, |p, cx| assert!(!p.baseline.read(cx).is_enabled() && !p.demo.read(cx).is_enabled()));
}

#[test]
fn rust_samples_use_public_apis_for_each_resolved_effect() {
    let look = crate::theme::default_look();
    for i in 0..PRESETS.len() {
        let style = Design::new(i).resolve(&look, State::Default);
        let code = style.rust(State::Default, "Sample \"button\"");
        assert!(code.contains(r#"let label = "Sample \"button\"";"#));
        assert!(code.contains("Button::new(id)"));
        assert_eq!(code.contains(".shadow_paint("), style.shader && !style.layers.is_empty());
        assert_eq!(code.contains(".shadow(vec!["), !style.shader && !style.layers.is_empty());
        assert_eq!(code.contains(".text_brush("), style.lettering.kind != Fill::Solid);
        assert_eq!(code.contains("BackdropBlur::new"), style.frost > 0.);
        assert_eq!(code.contains("BorderLoop::new"), style.illuminated && style.animated);
        assert_eq!(code.contains("struct Stroke"), style.show_ring || style.border == Border::Dashed);
    }
}

#[test]
fn rust_panel_copies_current_edits_and_pinned_state() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        language::install_messages(cx).unwrap();
        cx.set_reduce_motion(true);
    });
    let (page, cx) = app.add_window_view(|_, cx| ShadowButtonSample::new(crate::theme::default_look(), cx));
    page.update(cx, |p, cx| {
        p.load(28, cx);
        p.toggle(Flag::Rust, true, cx);
        p.design.base.period = 4.5;
        p.pick(Pick::State, 5, cx);
    });
    for width in [1020., 380.] {
        cx.simulate_resize(gpui::size(px(width), px(780.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-shadow-rust").is_some());
        page.update(cx, |p, cx| {
            let source = p.rust_source(cx);
            assert!(source.contains(".enabled(false)"));
            assert!(source.contains("from_secs_f32(4.5)"));
            assert!(!source.contains("ShadowPainter::new"));
            p.act(Action::CopyRust, cx);
            assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some(source));
        });
    }
    page.update(cx, |p, cx| p.toggle(Flag::Rust, false, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("workshop-shadow-rust").is_none());
}

#[test]
fn stage_zoom_scales_both_previews_and_preserves_exports() {
    use gpui::{PinchEvent, ScrollEvent, ScrollDelta, point};
    let mut app = TestAppContext::single();
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        language::install_messages(cx).unwrap();
        cx.set_reduce_motion(true);
    });
    let (page, cx) = app.add_window_view(|_, cx| ShadowButtonSample::new(crate::theme::default_look(), cx));
    cx.simulate_resize(gpui::size(px(1300.), px(880.)));
    page.update(cx, |p, cx| {
        p.load(9, cx);
        p.pick(Pick::Compare, 2, cx);
        p.pick(Pick::State, 1, cx);
    });
    cx.run_until_parked();
    let sizes = |cx: &mut gpui::VisualTestContext| {
        ["workshop-shadow-demo-face", "appearance-baseline-face"].map(|id| cx.debug_bounds(id).unwrap())
    };
    let original = sizes(cx);
    let source = page.read_with(cx, |p, cx| p.rust_source(cx));
    let center = original[0].center();
    cx.simulate_event(PinchEvent { position: center, delta: 1., ..Default::default() });
    cx.run_until_parked();
    for (before, after) in original.into_iter().zip(sizes(cx)) {
        assert_eq!(after.size.height, before.size.height * 2.);
        assert!((f32::from(after.size.width - before.size.width * 2.)).abs() < 4.);
        assert!((f32::from(after.center().x - before.center().x)).abs() < 1.);
    }
    cx.simulate_click(center, Default::default());
    cx.run_until_parked();
    page.read_with(cx, |p, cx| {
        assert_eq!(p.clicks, 1);
        assert_eq!(p.zoom.slider.read(cx).value(), 2.);
        assert_eq!(p.gallery[0].read(cx).data().zoom, 1.);
        assert_eq!(p.rust_source(cx), source);
    });
    let modifiers = cx.update(|_, cx| gpui::Modifiers::secondary_key(cx));
    cx.simulate_event(ScrollEvent {
        position: center,
        modifiers,
        delta: ScrollDelta::Pixels(point(px(0.), px(100.))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(page.read_with(cx, |p, _| p.zoom.scale) > 3.);
    page.update(cx, |p, cx| p.zoom_by(10., cx));
    cx.run_until_parked();
    assert_eq!(sizes(cx)[0].size.height, original[0].size.height * 10.);
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Pixels(point(px(-50.), px(0.))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(page.read_with(cx, |p, _| p.zoom.offset().0) < 0.);
    page.update(cx, |p, cx| p.reset_view(cx));
    cx.run_until_parked();
    assert_eq!(sizes(cx), original);
    assert_eq!(page.read_with(cx, |p, cx| p.rust_source(cx)), source);
}

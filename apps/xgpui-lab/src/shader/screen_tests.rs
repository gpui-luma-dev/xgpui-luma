//! Headless regressions for the first shader LabScreen conversions.
use super::{Action, Parameter, ShaderLab, ShaderPage};
use crate::mini_app::MiniApp as _;
use gpui::{TestAppContext, px, size};
use xgpui_luma::{
    controls::{button::ButtonEvent, switch::SwitchEvent, textfield::TextFieldEvent},
    theme::ThemeMode,
};

#[test]
fn core_shader_screens_keep_slot_order_and_fit_both_themes() {
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let look = crate::theme::default_look();
        look.set_mode(mode);
        let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(look, cx));
        for (tab, slots) in [
            (
                "Gradients",
                [
                    "shader-gradients-crumb",
                    "shader-gradients-header",
                    "shader-gradients-hero",
                    "shader-gradients-caption",
                    "shader-gradients-controls",
                    "shader-gradients-panels",
                ],
            ),
            (
                "Gradient Paints",
                [
                    "shader-gradient-paints-crumb",
                    "shader-gradient-paints-header",
                    "shader-gradient-paints-hero",
                    "shader-gradient-paints-caption",
                    "shader-gradient-paints-controls",
                    "shader-gradient-paints-panels",
                ],
            ),
            (
                "WGSL Paints",
                [
                    "shader-wgsl-crumb",
                    "shader-wgsl-header",
                    "shader-wgsl-hero",
                    "shader-wgsl-caption",
                    "shader-wgsl-controls",
                    "shader-wgsl-panels",
                ],
            ),
            (
                "Instancing",
                [
                    "shader-instancing-crumb",
                    "shader-instancing-header",
                    "shader-instancing-hero",
                    "shader-instancing-caption",
                    "shader-instancing-controls",
                    "shader-instancing-panels",
                ],
            ),
        ] {
            page.update(cx, |page, cx| page.activate(tab.into(), cx));
            for width in [1280., 720.] {
                cx.simulate_resize(size(px(width), px(2200.)));
                cx.run_until_parked();
                let bounds = slots.map(|slot| cx.debug_bounds(slot).unwrap_or_else(|| panic!("{tab}: {slot}")));
                assert!(bounds.windows(2).all(|pair| pair[0].top() < pair[1].top()), "{tab}: fixed slot order");
                assert!(bounds[2].right() <= px(width), "{tab}: hero fits window");
                assert!(bounds[4].right() <= px(width), "{tab}: controls fit window");
                assert!(bounds[5].right() <= px(width), "{tab}: panels fit window");
                if tab == "WGSL Paints" {
                    let bar = cx.debug_bounds("wgsl-player").unwrap();
                    for id in ["wgsl-wash", "wgsl-typed"] {
                        let pane = cx.debug_bounds(id).unwrap();
                        assert!(pane.size.width > px(200.) && pane.bottom() <= bar.top());
                    }
                    assert!(bounds[2].contains(&bar.center()) && bar.right() <= bounds[2].right());
                }
            }
        }
    }
}

#[test]
fn shader_fields_keep_sorted_stop_selection_and_switches_follow_edits() {
    let mut app = TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).unwrap());
    let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(crate::theme::default_look(), cx));
    let (offset, animate) = cx.update(|_, cx| {
        let page = page.read(cx);
        (
            page.fields.iter().find(|(id, _)| *id == Parameter::Offset).unwrap().1.clone(),
            page.transport.toggle(),
        )
    });
    animate.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    cx.run_until_parked();
    offset.update(cx, |field, cx| {
        field.set_value("0.82", cx);
        cx.emit(TextFieldEvent::ValueChanged { value: "0.82".into() });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        let page = page.read(cx);
        let settings = &page.settings[page.effect_index];
        assert_eq!(settings.selected, 3, "the moved stop remains selected after reordering");
        assert_eq!(settings.stops[3].offset, 0.82);
        assert!(!page.animated);
        assert_eq!(animate.read(cx).data().label, "Animate");
        assert_eq!(offset.read(cx).value(), "0.82", "typing is not reformatted before submit");
    });
    for invalid in ["NaN", "-1", "2"] {
        offset.update(cx, |field, cx| {
            field.set_value(invalid, cx);
            cx.emit(TextFieldEvent::ValueChanged { value: invalid.into() });
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(page.read(cx).value(Parameter::Offset), 0.82));
    }
    offset.update(cx, |_, cx| cx.emit(TextFieldEvent::Submit { value: "2".into() }));
    cx.update(|_, cx| assert_eq!(offset.read(cx).value(), "0.820"));
    let radius =
        cx.update(|_, cx| page.read(cx).sliders.iter().find(|(id, _)| *id == Parameter::RadiusX).unwrap().1.clone());
    radius.update(cx, |slider, cx| crate::lab_controls::move_thumb(slider, 0.5, cx));
    cx.run_until_parked();
    cx.update(|_, cx| {
        let page = page.read(cx);
        let field = &page.fields.iter().find(|(id, _)| *id == Parameter::RadiusX).unwrap().1;
        assert_eq!(field.read(cx).value(), format!("{:.3}", page.value(Parameter::RadiusX)));
    });
    let reset = cx.update(|_, cx| page.read(cx).buttons.iter().find(|(id, _)| *id == Action::Reset).unwrap().1.clone());
    reset.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(offset.read(cx).value(), "0.000"));
}

#[test]
fn instancing_choices_and_wgsl_fields_keep_their_source_workloads() {
    let mut app = TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).unwrap());
    let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(crate::theme::default_look(), cx));
    page.update(cx, |page, cx| page.activate("Instancing".into(), cx));
    for (mode, label, expected) in [(0, "Glow", 100), (1, "Particles", 10000), (2, "Composition", 3)] {
        let (example, count) = cx.update(|_, cx| {
            let page = page.read(cx);
            (
                page.choices.iter().find(|(id, _)| *id == Action::Mode).unwrap().1.clone(),
                page.choices.iter().find(|(id, _)| *id == Action::Count).unwrap().1.clone(),
            )
        });
        cx.update(|_, cx| {
            example.select(mode, cx);
            count.select(3, cx);
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            let (_, labels, selected) = page.choice_options(Action::Mode);
            assert_eq!(labels[selected], label);
            assert_eq!(page.instance_count(), expected);
        });
    }
    page.update(cx, |page, cx| page.activate("WGSL Paints".into(), cx));
    let alpha =
        cx.update(|_, cx| page.read(cx).fields.iter().find(|(id, _)| *id == Parameter::ShaderAlpha).unwrap().1.clone());
    alpha.update(cx, |field, cx| {
        field.set_value("0.25", cx);
        cx.emit(TextFieldEvent::ValueChanged { value: "0.25".into() });
    });
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        assert_eq!(page.shader_alpha, 0.25);
        assert!(page.wgsl(cx).is_ok());
    });
    page.update(cx, |page, cx| {
        page.activate("Gradients".into(), cx);
        page.activate("WGSL Paints".into(), cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(alpha.read(cx).value(), "0.250"));
}

#[test]
fn remaining_shader_screens_render_in_both_themes_and_fit_narrow_windows() {
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let look = crate::theme::default_look();
        look.set_mode(mode);
        let (page, cx) = app.add_window_view(|_, _| ShaderLab::new(crate::mini_app::Services { look, p3_error: None }));
        for (tab, slots) in [
            (
                "Mesh Brush Editor",
                [
                    "shader-mesh-crumb",
                    "shader-mesh-header",
                    "shader-mesh-hero",
                    "shader-mesh-caption",
                    "shader-mesh-controls",
                ],
            ),
            (
                "Shader Depot: Grid",
                [
                    "shader-grid-crumb",
                    "shader-grid-header",
                    "shader-grid-hero",
                    "shader-grid-caption",
                    "shader-grid-controls",
                ],
            ),
            (
                "Shadertoy: Seascape",
                [
                    "shader-seascape-crumb",
                    "shader-seascape-header",
                    "shader-seascape-hero",
                    "shader-seascape-caption",
                    "shader-seascape-controls",
                ],
            ),
            (
                "Brushes",
                [
                    "shader-brushes-crumb",
                    "shader-brushes-header",
                    "shader-brushes-hero",
                    "shader-brushes-caption",
                    "shader-brushes-controls",
                ],
            ),
            (
                "Layer Effects",
                [
                    "shader-layers-crumb",
                    "shader-layers-header",
                    "shader-layers-hero",
                    "shader-layers-caption",
                    "shader-layers-controls",
                ],
            ),
            (
                "Shadows",
                [
                    "shader-shadows-crumb",
                    "shader-shadows-header",
                    "shader-shadows-hero",
                    "shader-shadows-caption",
                    "shader-shadows-controls",
                ],
            ),
            (
                "Borders",
                [
                    "shader-borders-crumb",
                    "shader-borders-header",
                    "shader-borders-hero",
                    "shader-borders-caption",
                    "shader-borders-panels",
                ],
            ),
        ] {
            page.update(cx, |lab, cx| {
                lab.leave(cx);
                lab.enter(tab, cx);
            });
            if matches!(tab, "Shader Depot: Grid" | "Shadertoy: Seascape") {
                let heights = [700., 2400., 700.].map(|height| {
                    cx.simulate_resize(size(px(1280.), px(height)));
                    cx.run_until_parked();
                    cx.debug_bounds(slots[2]).unwrap().size.height
                });
                assert!(heights[1] > heights[0], "{tab}: {heights:?}");
                assert_eq!(heights[0], heights[2]);
            }
            for width in [1280., 720.] {
                cx.simulate_resize(size(px(width), px(2200.)));
                cx.run_until_parked();
                let bounds = slots.map(|slot| cx.debug_bounds(slot).unwrap_or_else(|| panic!("{tab}: {slot}")));
                assert!(bounds.windows(2).all(|pair| pair[0].top() < pair[1].top()), "{tab}: slot order");
                if tab == "Borders" {
                    let gallery = cx.debug_bounds("border-gallery").unwrap();
                    let play = cx.debug_bounds("borders-animate").unwrap();
                    assert!(gallery.bottom() <= play.top(), "playback must clear the timing labels");
                    for id in [
                        "borders-animate",
                        "shadow-2-face",
                        "border-reference",
                        "border-hold-face",
                        "border-reveal-face",
                        "border-march",
                        "border-chase",
                    ] {
                        assert!(
                            cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} missing")).right() <= px(width),
                            "{id} fits in both themes"
                        );
                    }
                }
                for bounds in bounds {
                    assert!(bounds.right() <= px(width), "{tab}: slot fits {width} px");
                }
            }
        }
    }
}

#[test]
fn gallery_controls_preserve_all_source_routes_and_layer_settings() {
    let mut app = TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).unwrap());
    let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(crate::theme::default_look(), cx));
    page.update(cx, |page, cx| page.activate("Brushes".into(), cx));
    let freeform = cx.update(|_, cx| {
        page.read(cx).gallery_choices.iter().find(|(id, _)| *id == "freeform-points").unwrap().1.clone()
    });
    cx.update(|_, cx| freeform.select(2, cx));
    let route =
        cx.update(|_, cx| page.read(cx).gallery_switches.iter().find(|(id, _)| *id == "path-route").unwrap().1.clone());
    route.update(cx, |switch, cx| {
        switch.set_data(false, cx);
        cx.emit(SwitchEvent::ValueChanged { on: false });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(page.read(cx).freeform_step, 2);
        assert!(!page.read(cx).direct_paths);
    });
    page.update(cx, |page, cx| page.activate("Layer Effects".into(), cx));
    for (id, selected) in [("layer-filter-cycle", 2), ("layer-blend-cycle", 6), ("layer-blur-cycle", 3)] {
        let choice =
            cx.update(|_, cx| page.read(cx).gallery_choices.iter().find(|(key, _)| *key == id).unwrap().1.clone());
        cx.update(|_, cx| choice.select(selected, cx));
    }
    for (id, on) in [("backdrop-toggle", false), ("layer-blur-quality", true)] {
        let switch =
            cx.update(|_, cx| page.read(cx).gallery_switches.iter().find(|(key, _)| *key == id).unwrap().1.clone());
        switch.update(cx, |switch, cx| {
            switch.set_data(on, cx);
            cx.emit(SwitchEvent::ValueChanged { on });
        });
    }
    for id in ["backdrop-source", "backdrop-foreground"] {
        let button =
            cx.update(|_, cx| page.read(cx).gallery_buttons.iter().find(|(key, _)| *key == id).unwrap().1.clone());
        button.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    }
    cx.run_until_parked();
    cx.update(|_, cx| {
        let page = page.read(cx);
        assert_eq!((page.layer_filter_step, page.layer_blend_step, page.layer_blur_step), (2, 6, 3));
        assert!(
            page.backdrop_disabled && page.layer_blur_full_resolution && page.backdrop_changed && page.backdrop_moved
        );
        assert!(!page.direct_paths);
    });
}

#[test]
fn gradient_paints_preserve_one_mesh_across_coverage_changes_and_analytic_edits() {
    use std::sync::Arc;
    let mut app = TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).unwrap());
    let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(crate::theme::default_look(), cx));
    cx.simulate_resize(size(px(1300.), px(1400.)));
    page.update(cx, |page, cx| page.activate("Gradient Paints".into(), cx));
    cx.run_until_parked();
    let (selector, source) = cx.update(|_, cx| {
        let model = page.read(cx);
        let selector = model.choices.iter().find(|(id, _)| *id == Action::Effect).unwrap().1.clone();
        (selector, model.producer().unwrap())
    });
    for action in [Action::Clip, Action::Opacity, Action::Native] {
        let switch =
            page.read_with(cx, |model, _| model.core_switches.iter().find(|(id, _)| *id == action).unwrap().1.clone());
        switch.update(cx, |switch, cx| {
            switch.set_data(true, cx);
            cx.emit(SwitchEvent::ValueChanged { on: true });
        });
        cx.run_until_parked();
        for id in ["shader-coverage-0", "shader-coverage-1", "shader-coverage-2", "shader-coverage-3"] {
            assert_eq!(cx.debug_bounds(id).unwrap().size, size(px(200.), px(210.)));
        }
        assert!(Arc::ptr_eq(&page.read_with(cx, |model, _| model.producer().unwrap()), &source));
    }
    page.update(cx, |model, cx| {
        assert!(model.half_opacity && model.clipped && model.native);
        model.animated = true;
        model.mesh.advance(0.4);
        let center = model.mesh.source.grid().points()[4].position;
        assert_ne!(center, [0.5, 0.5]);
        model.edit(Parameter::MeshRed, 0.125, cx);
        assert!(!model.animated && !model.native);
        assert_eq!(model.mesh.source.grid().points()[4].position, center);
        model.edit(Parameter::ULength, 0., cx);
        model.edit(Parameter::UAngle, 90., cx);
        model.edit(Parameter::ULength, 1.5, cx);
        model.edit(Parameter::VAngle, 180., cx);
        model.edit(Parameter::VLength, 1., cx);
        let p = model.mesh.source.grid().points()[4];
        assert_eq!(p.u_tangent, [0., 1.5]);
        assert_eq!(p.v_tangent, [-1., 0.]);
        model.action(Action::ResetTangents, cx);
        let reset = model.mesh.source.grid().points()[4];
        assert_eq!(reset.u_tangent, [0.5, 0.]);
        assert_eq!(reset.v_tangent, [0., 0.5]);
        assert_eq!(reset.position, center);
        assert_eq!(reset.color[0], 0.125);
    });
    let edited = page.read_with(cx, |model, _| model.producer().unwrap());
    assert!(!Arc::ptr_eq(&source, &edited));
    cx.update(|_, cx| selector.select(0, cx));
    cx.run_until_parked();
    page.update(cx, |model, cx| {
        assert!(!model.mesh_active());
        model.action(Action::Add, cx);
    });
    cx.update(|_, cx| selector.select(4, cx));
    cx.run_until_parked();
    page.update(cx, |model, cx| {
        assert!(Arc::ptr_eq(&model.producer().unwrap(), &edited));
        model.action(Action::Reset, cx);
        assert_eq!(model.mesh.source.grid(), super::mesh_paint::fixture().unwrap().grid());
        assert_eq!(model.settings[0].stops.len(), 6);
    });
}

#[test]
fn wgsl_player_holds_both_effects_and_keeps_playback_separate_from_parameters() {
    let mut app = TestAppContext::single();
    app.update(|cx| xgpui_luma::init(cx).unwrap());
    let (page, cx) = app.add_window_view(|_, cx| ShaderPage::new(crate::theme::default_look(), cx));
    let (toggle, restart, speed, expand, reset) = page.update(cx, |page, cx| {
        page.activate("WGSL Paints".into(), cx);
        let player = &page.player;
        (
            player.control.toggle(),
            player.restart.clone(),
            player.speed.clone(),
            player.control.expand(),
            player.reset.clone(),
        )
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(toggle.read(cx).data().label, "Animate both"));
    let play_at = cx.debug_bounds("wgsl-toggle").unwrap().center();
    toggle.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    cx.update(|_, cx| speed.select(4, cx));
    assert!(cx.debug_bounds("wgsl-toggle").unwrap().contains(&play_at));
    let dock = cx.debug_bounds("wgsl-player").unwrap();
    cx.simulate_mouse_move(gpui::point(px(1.), px(1.)), None, Default::default());
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("wgsl-player"), Some(dock), "the shared dock stays visible during playback");
    page.update(cx, |page, cx| {
        assert!(page.animated);
        page.player.time = std::f32::consts::FRAC_PI_2;
        page.edit(Parameter::Progress, 0.1, cx);
        page.edit(Parameter::ShaderAlpha, 0.4, cx);
        assert!(page.animated);
    });
    // A render between updates can advance the clock. Sample the displayed frame at the pause event.
    let (time, wash) = cx.update(|_, cx| {
        let frame = (page.read(cx).player.time, page.read(cx).wash_progress());
        toggle.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        frame
    });
    cx.run_until_parked();
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    assert!(cx.debug_bounds("wgsl-player").is_some(), "paused controls stay visible");
    cx.update(|_, cx| {
        let page = page.read(cx);
        assert!(!page.animated);
        assert_eq!(page.wash_progress(), wash);
        assert_eq!(page.player.time, time);
        assert_eq!(toggle.read(cx).data().label, "Resume");
    });
    expand.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    cx.run_until_parked();
    for id in ["wgsl-wash", "wgsl-typed"] {
        assert!(cx.debug_bounds(id).unwrap().size.height > px(240.));
    }
    expand.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    cx.run_until_parked();
    restart.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    page.update(cx, |page, cx| {
        assert!(page.animated && !page.player.control.expanded(cx));
        assert!(page.player.time < 0.25, "restart rewinds both previews");
        assert_eq!(page.player.rate, 2.);
        assert_eq!((page.progress, page.shader_alpha), (0.1, 0.4));
        page.player.time = 1.;
    });
    reset.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
    page.update(cx, |page, cx| {
        assert_eq!((page.progress, page.shader_alpha), (0., 1.));
        assert!(page.animated);
        assert!(page.player.time >= 1., "reset must not rewind playback");
        page.activate("Gradients".into(), cx);
        assert!(!page.animated);
        assert_eq!(page.time, 0.);
    });
}

#[test]
fn escape_collapses_wgsl_inside_the_labs_focus_scope() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        xgpui_luma::init(cx).unwrap();
        xgpui_luma::focus::bind_default_focus_keys(cx);
    });
    let args = ["xgpui-lab", "--open", "WGSL Paints"].map(str::to_owned);
    let launch = crate::launch::LaunchOptions::parse(&args).unwrap();
    let (_shell, cx) = app.add_window_view(|window, cx| crate::app::XgpuiLabApp::with_launch(&launch, window, cx));
    cx.simulate_resize(size(px(1240.), px(860.)));
    cx.run_until_parked();
    let play = cx.debug_bounds("wgsl-toggle").unwrap().center();
    cx.simulate_click(play, Default::default());
    cx.run_until_parked();
    let expand = cx.debug_bounds("wgsl-toggle-expand").unwrap().center();
    cx.simulate_click(expand, Default::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("shader-wgsl-header").is_none());
    assert!(cx.debug_bounds("wgsl-player").is_some());
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    assert!(cx.debug_bounds("wgsl-player").is_some(), "expanded previews still reserve a dock");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.debug_bounds("shader-wgsl-header").is_some());
}

#[test]
fn box_border_visibility_controls_clipping_and_applies_opacity_once() {
    use gpui::{App, Bounds, Context, IntoElement, Render, Window, div, point, prelude::*, rgb, transparent_black};
    use xgpui_shader::BoxStyles;
    struct Probe(bool);
    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let border = if self.0 { gpui::white() } else { transparent_black() };
            div()
                .w(px(120.))
                .h(px(80.))
                .rounded(px(16.))
                .overflow_hidden()
                .border_8()
                .border_color(gpui::white())
                .border_paint(border)
                .opacity(0.5)
                .background_paint(rgb(0xff0000))
                .child(div().absolute().size_full().bg(rgb(0x00ff00)))
        }
    }
    let mut app = TestAppContext::single();
    let (probe, cx) = app.add_window_view(|_, _| Probe(false));
    for visible in [false, true] {
        probe.update(cx, |view, cx| {
            view.0 = visible;
            cx.notify();
        });
        cx.update(|window, cx: &mut App| {
            window.draw(cx).clear(cx);
            let quads = window.painted_quads();
            let scale = window.scale_factor();
            let bounds = Bounds::new(point(px(0.), px(0.)), size(px(120.), px(80.)));
            let child = quads
                .iter()
                .find(|q| q.background.as_solid().is_some_and(|c| (c.h - 1. / 3.).abs() < 0.01))
                .unwrap();
            assert_eq!(child.content_mask.bounds, bounds.inset(px(if visible { 8. } else { 0. })).scale(scale));
            assert_eq!(child.background.as_solid().unwrap().a, 0.5);
            let fill = quads.iter().find(|q| q.background.as_solid().is_some_and(|c| c.s > 0.9 && c.h == 0.)).unwrap();
            assert_eq!(fill.corner_radii.top_left, px(16.).scale(scale));
            assert_eq!(fill.background.as_solid().unwrap().a, 0.5);
        });
    }
}

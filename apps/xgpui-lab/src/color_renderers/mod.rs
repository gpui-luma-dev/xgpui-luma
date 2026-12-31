//! Compare the SDK's color controls with the Lab's sRGB and Display P3 shaders.
mod benchmark;
mod model;
mod p3;
mod shader;
mod radial;
mod visual;
use visual::Visual;
use std::rc::Rc;
use radial::Radial;

use model::Model;
use shader::FieldShader;
use std::sync::Arc;

use gpui::{Context, Entity, IntoElement, Render, Window, div, prelude::*, px};
use xgpui_luma::controls::{button::Button, slider};
use xgpui_luma_color::{
    color_field::{ColorFieldBackgroundPainter, ColorFieldEvent, ColorFieldState},
    color_slider::color_spec::Hsv,
};
use xgpui_luma_look_radix::{self as radix, Look};

use crate::{
    lab_controls::{Choice, labels},
    language::LabLabel as _,
    mini_app::{Definition, Group, MiniApp, Presentation, Workspace},
    screen::{ComparePane, Hero, LabScreen, labeled_control},
};

pub(crate) const APP: Definition = Definition {
    id: Workspace::new("color-renderers"),
    label: "Color Renderers",
    group: Group::Lab,
    pages: &[("Field", "Color Fields"), ("Radial", "Rings & Arcs")],
    warm: None,
    mount: |services, cx| Box::new(cx.new(|cx| FieldDemo::new(services.look.clone(), cx))),
};

const RIM_LABEL: &str = "Rim lightness";

// OklchWheelModel maps normalized V to rim lightness L = 0.35 + 0.5V.
fn rim_percent(hsv: Hsv) -> f32 {
    35. + 50. * hsv.v
}

const RENDERERS: [&str; 4] = ["Vector", "Raster", "Shader", "Shader + Thumb"];
const COUNT: usize = RENDERERS.len();
const COMBINED: usize = 3;

/// Values match the color spaces in xgpui-color's WGSL helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Space {
    Srgb = 0,
    P3 = 1,
}

impl Space {
    fn headings(self) -> [&'static str; COUNT] {
        match self {
            Self::Srgb => RENDERERS,
            Self::P3 => {
                ["Vector · Display P3", "Raster · Display P3", "Shader · Display P3", "Shader + Thumb · Display P3"]
            }
        }
    }
}

struct Field {
    state: Entity<ColorFieldState>,
    visual: Visual,
}

impl Field {
    fn mount(state: ColorFieldState, paint: Option<ColorFieldBackgroundPainter>, cx: &mut gpui::App) -> Self {
        let state = cx.new(|_| state);
        let view = state.clone().into();
        let visual = if let Some(paint) = paint {
            let field = state.clone();
            Visual::Combined(
                view,
                Rc::new(move |bounds, window, cx| {
                    // The wrapped painter reports failures to the demo or benchmark.
                    let _ = paint(bounds, field.read(cx).hsv, window, cx);
                }),
            )
        } else {
            Visual::Sdk(view)
        };
        Self { state, visual }
    }
}

struct FieldDemo {
    radial: Option<Radial>,
    show_radial: bool,
    space: Space,
    space_picker: Choice,
    look: Arc<Look>,
    fields: [Field; COUNT],
    model: Model,
    model_picker: Choice,
    benchmarks: benchmark::Benchmarks,
    shader: Result<FieldShader, String>,
    colors: [Hsv; Model::ALL.len()],
    solo: Option<usize>,
    renderer: Choice,
    parameter: Option<Choice>,
    rim_lightness: slider::Slider,
    reset: Entity<Button>,
    errors: [Option<String>; COUNT],
}

impl FieldDemo {
    fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let model = Model::HueValue;
        let model_picker = Choice::new(
            "color-renderers-model",
            "Model",
            &look,
            labels(&Model::ALL.map(Model::label)),
            0,
            cx,
            |this: &mut Self, index, cx| this.set_model(Model::ALL[index], cx),
        );
        let space_picker = Choice::new(
            "color-renderers-space",
            "Color space",
            &look,
            labels(&["sRGB", "Display P3"]),
            0,
            cx,
            |this: &mut Self, index, cx| {
                this.set_space(if index == 0 { Space::Srgb } else { Space::P3 }, cx);
            },
        );
        let shader = FieldShader::new().map_err(|error| error.to_string());
        let errors = [None, None, shader.as_ref().err().cloned(), shader.as_ref().err().cloned()];
        let fields = Self::fields(model, model.initial(), Space::Srgb, shader.as_ref().ok(), cx);
        let parameter = Self::parameter(model, model.initial(), &look, cx);
        let rim_lightness = slider::new("color-renderers-rim-lightness")
            .template(radix::slider_template(&look, radix::SliderVariant::Surface))
            .aria_label(crate::language::ui(RIM_LABEL))
            .range(35.0..85.0)
            .step(0.5)
            .value(rim_percent(Model::Oklch.initial()))
            .value_text(|percent| format!("{percent:.1}%"))
            .on_value_changed(cx, |this: &mut Self, _, percent, cx| {
                if this.model == Model::Oklch {
                    this.select_color(Hsv { v: (percent - 35.) / 50., ..this.hsv() }, cx);
                }
            })
            .spawn(cx);
        let renderer = Choice::new(
            "color-renderers-mode",
            "Renderer",
            &look,
            std::iter::once("All").chain(RENDERERS).map(str::to_owned).collect(),
            0,
            cx,
            |this: &mut Self, index, cx| {
                let before = this.solo;
                this.solo = index.checked_sub(1);
                if this.show_radial {
                    if before.is_some() != this.solo.is_some() {
                        this.refresh_radial(cx);
                    }
                    cx.notify();
                    return;
                }
                this.sync_visible(cx);
            },
        );
        let reset = radix::Button::new("color-renderers-reset")
            .look(&look)
            .outline()
            .lab_label("Reset")
            .on_activate(cx, |this: &mut Self, cx| {
                if this.show_radial
                    && let Some(radial) = &mut this.radial
                {
                    radial.reset(cx);
                    return;
                }
                let hsv = this.model.initial();
                if this.model == Model::Oklch {
                    this.rim_lightness.update(cx, |slider, cx| slider.set_value(rim_percent(hsv), cx));
                } else if let (Some(choice), Some((_, values))) = (&this.parameter, this.model.presets()) {
                    choice.sync(labels(values), this.model.fixed_index(hsv), cx);
                }
                this.select_color(hsv, cx);
            })
            .spawn(cx);
        Self {
            radial: None,
            show_radial: false,
            fields,
            space: Space::Srgb,
            space_picker,
            model,
            model_picker,
            benchmarks: benchmark::Benchmarks::new(&look, cx),
            shader,
            colors: Model::ALL.map(Model::initial),
            solo: None,
            renderer,
            parameter,
            rim_lightness,
            reset,
            errors,
            look,
        }
    }

    fn active_radial(&self) -> Option<&Radial> {
        self.radial.as_ref().filter(|_| self.show_radial)
    }

    fn case(&self) -> benchmark::Case {
        self.active_radial().map_or(benchmark::Case::Field(self.model), |r| benchmark::Case::Radial(r.kind))
    }

    fn refresh_radial(&mut self, cx: &mut Context<Self>) {
        match &mut self.radial {
            Some(radial) => radial.refresh(self.space, self.solo, cx),
            None => self.radial = Some(Radial::new(&self.look, self.space, self.solo, cx)),
        }
    }

    fn hsv(&self) -> Hsv {
        self.colors[self.model as usize]
    }

    fn set_space(&mut self, space: Space, cx: &mut Context<Self>) {
        if self.space != space {
            self.benchmarks.change_space(cx);
            self.space = space;
            if self.show_radial {
                self.refresh_radial(cx);
            } else {
                self.refresh_fields(cx);
            }
            cx.notify();
        }
    }

    fn set_model(&mut self, model: Model, cx: &mut Context<Self>) {
        if self.model == model {
            return;
        }
        self.model = model;
        self.refresh_fields(cx);
        self.parameter = Self::parameter(model, self.hsv(), &self.look, cx);
        cx.notify();
    }

    fn parameter(model: Model, hsv: Hsv, look: &Look, cx: &mut Context<Self>) -> Option<Choice> {
        let (label, values) = model.presets()?;
        Some(Choice::new(
            "color-renderers-parameter",
            label,
            look,
            labels(values),
            model.fixed_index(hsv),
            cx,
            |this: &mut Self, index, cx| this.select_color(this.model.with_fixed(this.hsv(), index), cx),
        ))
    }

    fn field(model: Model, hsv: Hsv, name: &str) -> ColorFieldState {
        let [first, second] = model.axes().map(crate::language::ui);
        ColorFieldState::new(format!("color-renderers-{name}"), hsv, model.domain(), model.sdk())
            .aria_label(crate::language::ui(name))
            .axis_labels(first, second)
            .rounded(px(0.))
            .inside_field()
            .vector()
    }

    fn refresh_fields(&mut self, cx: &mut Context<Self>) {
        self.errors = [None, None, self.shader.as_ref().err().cloned(), self.shader.as_ref().err().cloned()];
        self.fields = Self::fields(self.model, self.hsv(), self.space, self.shader.as_ref().ok(), cx);
    }

    fn fields(
        model: Model,
        hsv: Hsv,
        space: Space,
        shader: Option<&FieldShader>,
        cx: &mut Context<Self>,
    ) -> [Field; COUNT] {
        std::array::from_fn(|index| {
            let page = cx.weak_entity();
            let field = Self::configured(
                model,
                hsv,
                index,
                space,
                shader,
                |paint| Self::report_errors(paint, model, space, index, page.clone()),
                cx,
            );
            Self::subscribe_field(field, cx)
        })
    }

    // The benchmark and the visible controls must use identical painter stacks.
    fn configured(
        model: Model,
        hsv: Hsv,
        index: usize,
        space: Space,
        shader: Option<&FieldShader>,
        watch: impl Fn(ColorFieldBackgroundPainter) -> ColorFieldBackgroundPainter,
        cx: &mut gpui::App,
    ) -> Field {
        let state = Self::field(model, hsv, RENDERERS[index]);
        if index >= 2 {
            let Some(shader) = shader else {
                return Field::mount(state, None, cx);
            };
            if index == COMBINED {
                let paint = watch(shader.combined(&state, model, space, cx));
                let state = state.background_painter(Arc::new(|_, _, _, _| Ok(())));
                return Field::mount(state, Some(paint), cx);
            }
            return Field::mount(shader.attach(state, model, space, watch), None, cx);
        }
        let state = if index == 1 { state.raster_image() } else { state };
        if space == Space::Srgb {
            return Field::mount(state, None, cx);
        }
        let paint = if index == 1 {
            p3::raster(model)
        } else {
            p3::vector(model, state.samples_per_axis)
        };
        Field::mount(state.background_painter(watch(paint)).thumb_painter(watch(p3::thumb(model))), None, cx)
    }

    fn subscribe_field(field: Field, cx: &mut Context<Self>) -> Field {
        cx.subscribe(&field.state, |this, _, event, cx| {
            if let ColorFieldEvent::ValueChanged(hsv) | ColorFieldEvent::Commit(hsv) = event {
                this.select_color(*hsv, cx);
            }
        })
        .detach();
        field
    }

    fn report_errors(
        painter: ColorFieldBackgroundPainter,
        model: Model,
        space: Space,
        index: usize,
        page: gpui::WeakEntity<Self>,
    ) -> ColorFieldBackgroundPainter {
        Arc::new(move |bounds, hsv, window, cx| {
            painter(bounds, hsv, window, cx).inspect_err(|error| {
                // The field draws vector on this frame. Remove the failed painter after paint.
                let page = page.clone();
                let message = error.to_string();
                cx.defer(move |cx| {
                    let _ = page.update(cx, |this, cx| {
                        if this.model != model || this.space != space || this.errors[index].is_some() {
                            return;
                        }
                        this.errors[index] = Some(message);
                        let fallback = Field::mount(Self::field(model, this.hsv(), RENDERERS[index]), None, cx);
                        this.fields[index] = Self::subscribe_field(fallback, cx);
                        cx.notify();
                    });
                });
            })
        })
    }

    fn select_color(&mut self, hsv: Hsv, cx: &mut Context<Self>) {
        if self.hsv() != hsv {
            self.colors[self.model as usize] = hsv;
            self.sync_visible(cx);
        }
    }

    fn sync_visible(&self, cx: &mut Context<Self>) {
        // Updating a hidden raster field can synchronously rebuild its image.
        for (index, field) in self.fields.iter().enumerate() {
            if self.solo.is_none_or(|i| i == index) && field.state.read(cx).hsv != self.hsv() {
                field.state.update(cx, |field, cx| field.set_hsv(self.hsv(), cx));
            }
        }
        cx.notify();
    }

    fn pane(&self, index: usize, preview: bool) -> ComparePane {
        let title = if !self.show_radial && self.errors[index].is_some() {
            "Vector fallback · sRGB"
        } else if preview {
            [
                "Vector · sRGB preview",
                "Raster · sRGB preview",
                "Shader · sRGB preview",
                "Shader + Thumb · sRGB preview",
            ][index]
        } else {
            self.space.headings()[index]
        };
        if let Some(radial) = self.active_radial() {
            let dial = &radial.dials[index];
            let visual = div().size(px(Radial::side(self.solo))).mx_auto().child(dial.visual.clone());
            return ComparePane::new(title, visual).without_surface();
        }
        let mut visual = div().w_full().h(px(240.));
        if self.model.is_wheel() {
            // The SDK's wheel raster and pointer mapping both require square bounds.
            let side = if self.solo.is_some() { px(360.) } else { px(240.) };
            visual = div().size(side).mx_auto();
        }
        let visual = visual.child(self.fields[index].visual.clone());
        ComparePane::new(title, visual).without_surface()
    }
}

impl Render for FieldDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(screen) = self.sweep_screen(window, cx) {
            return screen;
        }
        let status = window.color_status();
        let preview = self.space == Space::P3 && status.effective() != gpui::WindowColorMode::WideGamutSdr;
        let hero = match self.solo {
            Some(index) => Hero::stage(self.pane(index, preview)),
            None => Hero::compare_pairs((0..self.fields.len()).map(|index| self.pane(index, preview))),
        };
        let radial = self.active_radial();
        let (label, lede, caption, picker) = if let Some(r) = radial {
            (
                "Rings & Arcs",
                "Drag any ring or arc to compare all four renderers in the same color space.",
                r.caption(self.space),
                &r.picker,
            )
        } else {
            let sdk = self.fields[0].state.read(cx).model.as_ref();
            (
                "Color Fields",
                "Drag in any field to compare all four renderers in the same color space.",
                self.model.caption(sdk, self.hsv(), self.space),
                &self.model_picker,
            )
        };
        let errors: Vec<_> = self
            .errors
            .iter()
            .zip(RENDERERS)
            .filter_map(|(err, name)| err.as_ref().map(|message| format!("{name} · {message}")))
            .collect();
        let notice = if let Some(error) = radial.and_then(|r| r.dials.iter().find_map(|d| d.error())) {
            Some(error.clone())
        } else if radial.is_none() && !errors.is_empty() {
            Some(format!("Using sRGB vector fallback. {}", errors.join(" · ")))
        } else if preview {
            Some(
                if radial.is_some() {
                    "Display P3 unavailable. Tracks show clipped sRGB previews."
                } else {
                    "Display P3 unavailable. All four fields show clipped sRGB previews."
                }
                .into(),
            )
        } else if self.space == Space::P3 {
            crate::display_output::clamp_warning(&status).or_else(|| crate::display_output::depth_warning(&status))
        } else {
            None
        };
        let screen = LabScreen::new("color-renderers", self.look.clone())
            .crumb(APP.label, label)
            .title(APP.label)
            .lede(lede)
            .hero(hero)
            .player(self.benchmarks.sweep_player().above())
            .caption(caption)
            .control(labeled_control(&self.look, picker.clone().into_element()))
            .control(labeled_control(&self.look, self.renderer.clone().into_element()))
            .control(labeled_control(&self.look, self.space_picker.clone().into_element()))
            .action(self.reset.clone())
            .section(self.benchmarks.panel(self.case(), self.space, self.hsv(), &self.look))
            .section(crate::display_output::panel(&self.look, &status))
            .notice(notice)
            .note("Each model remembers its selection. Reset restores the current model’s starting color.");
        if radial.is_some() {
            return screen;
        }
        match &self.parameter {
            Some(choice) => screen.control(labeled_control(&self.look, choice.clone().into_element())),
            None if self.model == Model::Oklch => screen.control(labeled_control(
                &self.look,
                div()
                    .w(px(184.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(crate::language::display(RIM_LABEL))
                            .child(format!("{:.1}%", rim_percent(self.hsv()))),
                    )
                    .child(div().debug_selector(|| "rim-lightness-track".into()).child(self.rim_lightness.clone())),
            )),
            None => screen,
        }
    }
}

impl MiniApp for FieldDemo {
    fn presentation(&self, _: &gpui::App) -> Presentation {
        match self.space {
            Space::Srgb => Presentation::SDR,
            Space::P3 => Presentation::WIDE_GAMUT,
        }
    }

    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        let radial = page == "Radial";
        if radial != self.show_radial {
            self.benchmarks.change_space(cx);
            self.show_radial = radial;
            if radial {
                self.refresh_radial(cx);
            } else {
                self.refresh_fields(cx);
            }
            cx.notify();
        }
    }
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.benchmarks.player.leave(cx);
        self.benchmarks.cancel(cx);
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, TestAppContext, point};
    use xgpui_luma_color::color_field::ColorFieldRenderer;

    #[test]
    fn switching_models_keeps_each_selection_and_uses_matching_domains() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| FieldDemo::new(crate::theme::default_look(), cx));
        let (picker, mode, space) = cx.update(|_, cx| {
            let demo = page.read(cx);
            (demo.model_picker.clone(), demo.renderer.clone(), demo.space_picker.clone())
        });
        cx.update(|_, cx| mode.select(COMBINED + 1, cx));
        cx.run_until_parked();
        let mut colors = Vec::new();
        for (index, model) in Model::ALL.into_iter().enumerate() {
            cx.update(|_, cx| picker.select(index, cx));
            cx.run_until_parked();
            let bounds = cx.update(|_, cx| {
                let demo = page.read(cx);
                assert_eq!(demo.model, model);
                assert_eq!(demo.errors, [const { None }; COUNT]);
                assert_eq!(demo.parameter.is_some(), model.presets().is_some());
                for field in &demo.fields {
                    let field = field.state.read(cx);
                    assert_eq!(field.hsv, model.initial());
                    assert_eq!(field.model.kind(), model.sdk().kind());
                    assert_eq!(field.model.cache_key_part(), model.sdk().cache_key_part());
                    assert_eq!(field.domain.is_circle(), model.is_wheel());
                    assert_eq!(field.domain.is_rect(), model.domain().is_rect());
                }
                demo.fields[COMBINED].state.read(cx).bounds
            });
            if model.is_wheel() {
                assert_eq!(bounds.size.width, bounds.size.height);
            }
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
            let color = cx.update(|_, cx| page.read(cx).hsv());
            assert_ne!(color, model.initial(), "{model:?} accepts pointer input");
            colors.push(color);
        }
        cx.update(|_, cx| space.select(1, cx));
        cx.run_until_parked();
        for (index, color) in colors.into_iter().enumerate() {
            cx.update(|_, cx| picker.select(index, cx));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let demo = page.read(cx);
                assert_eq!(demo.presentation(cx), Presentation::WIDE_GAMUT);
                assert_eq!(demo.errors, [const { None }; COUNT]);
                assert_eq!(demo.hsv(), color);
                assert_eq!(demo.fields[COMBINED].state.read(cx).hsv, color);
            });
        }
        cx.update(|_, cx| mode.select(0, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let demo = page.read(cx);
            assert_eq!(demo.errors, [const { None }; COUNT]);
            assert_eq!(
                demo.space.headings(),
                ["Vector · Display P3", "Raster · Display P3", "Shader · Display P3", "Shader + Thumb · Display P3"]
            );
            for field in &demo.fields {
                assert_eq!(field.state.read(cx).hsv, demo.hsv());
            }
        });
        cx.update(|_, cx| space.select(0, cx));
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(page.read(cx).presentation(cx), Presentation::SDR));
    }

    #[test]
    fn rim_slider_updates_all_wheels_and_survives_gamut_and_model_changes_until_reset() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            FieldDemo::new(crate::theme::default_look(), cx)
        });
        let (picker, space) = cx.update(|_, cx| {
            let demo = page.read(cx);
            (demo.model_picker.clone(), demo.space_picker.clone())
        });
        cx.update(|_, cx| picker.select(Model::Oklch as usize, cx));
        cx.run_until_parked();
        let (rim, reset, before) = cx.update(|_, cx| {
            let demo = page.read(cx);
            assert_eq!(demo.model, Model::Oklch);
            assert!(demo.parameter.is_none());
            assert_eq!(demo.rim_lightness.read(cx).value(), 60.);
            (demo.rim_lightness.clone(), demo.reset.clone(), demo.hsv())
        });
        let track = cx.debug_bounds("rim-lightness-track").expect("visible rim slider");
        let end = point(track.left() + track.size.width * 0.8, track.center().y);
        cx.simulate_mouse_down(track.center(), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(point(track.center().x + px(10.), end.y), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| assert!(page.read(cx).hsv().v > 0.7, "slider updates while dragging"));
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        for (position, percent) in [(0., 35.), (1., 85.), (0.63, 66.5)] {
            rim.update(cx, |slider, cx| crate::lab_controls::move_thumb(slider, position, cx));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let demo = page.read(cx);
                assert_eq!(rim_percent(demo.hsv()), percent);
                assert_eq!(demo.hsv(), Hsv { v: position, ..before });
                for field in &demo.fields {
                    assert_eq!(field.state.read(cx).hsv, demo.hsv());
                }
            });
        }
        cx.update(|_, cx| space.select(1, cx));
        cx.run_until_parked();
        for model in [Model::HueValue, Model::Oklch] {
            cx.update(|_, cx| picker.select(model as usize, cx));
            cx.run_until_parked();
        }
        cx.update(|_, cx| {
            let demo = page.read(cx);
            assert_eq!(demo.presentation(cx), Presentation::WIDE_GAMUT);
            assert_eq!(rim_percent(demo.hsv()), 66.5);
            assert_eq!(rim.read(cx).value(), 66.5);
        });
        reset.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(page.read(cx).hsv(), Model::Oklch.initial());
            assert_eq!(rim.read(cx).value(), 60.);
        });
    }

    #[test]
    fn fields_share_selection_across_renderer_changes_and_fallback() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            FieldDemo::new(crate::theme::default_look(), cx)
        });
        cx.run_until_parked();
        let (mode, saturation) = cx.update(|_, cx| {
            let demo = page.read(cx);
            assert_eq!(demo.fields[0].state.read(cx).renderer, ColorFieldRenderer::Vector);
            assert_eq!(demo.fields[1].state.read(cx).renderer, ColorFieldRenderer::RasterImage);
            assert_eq!(demo.errors, [const { None }; COUNT]);
            (demo.renderer.clone(), demo.parameter.clone().unwrap())
        });
        let bounds = cx.update(|_, cx| page.read(cx).fields[0].state.read(cx).bounds);
        let end = point(bounds.left() + bounds.size.width * 0.4, bounds.center().y);
        cx.simulate_mouse_down(bounds.center(), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let demo = page.read(cx);
            assert!((demo.hsv().h - 144.).abs() < 8.);
            for field in &demo.fields {
                assert_eq!(field.state.read(cx).hsv, demo.hsv(), "all thumbs follow the drag before release");
            }
        });
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        for index in 0..RENDERERS.len() {
            let before = cx.update(|_, cx| page.read(cx).hsv());
            cx.update(|_, cx| mode.select(index + 1, cx));
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(page.read(cx).fields[index].state.read(cx).hsv, before));
            let bounds = cx.update(|_, cx| page.read(cx).fields[index].state.read(cx).bounds);
            let u = 0.2 * (index + 1) as f32;
            cx.simulate_click(point(bounds.left() + bounds.size.width * u, bounds.center().y), Default::default());
            cx.run_until_parked();
            let hue = cx.update(|_, cx| page.read(cx).hsv().h);
            assert!((hue - 360. * u).abs() < 8.);
            let keystroke = Keystroke::parse("right").unwrap();
            cx.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(KeyUpEvent { keystroke });
            cx.run_until_parked();
            cx.update(|_, cx| assert!((page.read(cx).hsv().h - hue - 3.6).abs() < 0.01));
        }
        cx.update(|_, cx| saturation.select(2, cx));
        cx.run_until_parked();
        page.update(cx, |demo, cx| {
            assert_eq!(demo.hsv().s, 0.5);
            assert_eq!(demo.fields[1].state.read(cx).hsv.s, 1., "hidden raster stays idle");
            let failing = FieldDemo::report_errors(
                Arc::new(|_, _, _, _| anyhow::bail!("test failure")),
                demo.model,
                demo.space,
                2,
                cx.weak_entity(),
            );
            demo.fields[2].state.update(cx, |field, cx| field.set_background_painter(Some(failing), cx));
        });
        cx.run_until_parked();
        cx.update(|_, cx| mode.select(0, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let demo = page.read(cx);
            assert_eq!(demo.errors[2].as_deref(), Some("test failure"));
            for field in &demo.fields {
                assert_eq!(field.state.read(cx).hsv, demo.hsv());
            }
        });
    }
}

/// Install a wide fill on the box that resolves layout, opacity and corners.
pub(crate) fn wide_background(mut view: gpui::Div, paint: gpui::Painter) -> gpui::Div {
    view.style().box_paint.edit().background = Some(paint);
    view
}

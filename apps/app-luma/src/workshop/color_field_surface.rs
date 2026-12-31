//! The color fields on the design surface page (issue #545): the rectangle (Color Field), the triangle and the
//! wheel, one page each, built the same way. Their chrome comes from `color_field.lss`, with the field's domain as
//! its `shape`: the edge and its width, the rectangle's corner radius, the thumb's size and rings, and the disabled
//! fade, so the stage zoom scales all of it. The field reads `hover`, `pressed`, `focused` and `disabled`. The
//! options pick how the field is drawn (raster or vector), its color model, where the thumb may go, and how far the
//! picture is turned; the model and the rotation are the field's data, set on `ColorFieldState`, so the page marks
//! them custom.

use crate::language::MessageFn;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, AppContext as _, Context, Entity, SharedString, Subscription, Window, div};
use gpui::{prelude::*, px};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::slider::{self, Slider};
use xgpui_luma::infra::label::UiText;
use xgpui_luma_l10n::{L10nExt, Message};
use super::choice_labels::{messages::*};
use crate::language;
use xgpui_luma::style::lss::{PartId, Theme};
use xgpui_luma::style::{PartRead, StyleBinding, ThemeSource};
use xgpui_luma_color::color_field::{
    COLOR_FIELD_STYLE, CircleDomain, ColorFieldEvent, ColorFieldModel2D, ColorFieldRenderer, ColorFieldState,
    FieldDomain2D, FieldThumbPosition, GammaCorrectedHsvWheelModel, HsAtValueModel, HslWheelModel,
    HueSaturationLightnessModel, HueSaturationWheelModel, HvAtSaturationModel, OklchWheelModel, RectDomain,
    SvAtHueModel, TriangleDomain, WhiteMixHueWheelModel,
};
use xgpui_luma_color::color_slider::color_spec::Hsv;

use super::color_exposition_common::{color_readout, picked_id};
use super::length_overrides::{LengthOption, LengthOverrides, LengthValues};
use super::pane_type::MONO;
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The `.lss` states the field reads: the thumb answers hover, press and focus; disabled fades the field.
const STATES: [&str; 4] = ["hover", "pressed", "focused", "disabled"];

/// The rotation slider's range in degrees, and its step.
const ROTATION_RANGE: std::ops::Range<f32> = 0.0..360.0;

/// The color the fields start at.
const BASE: Hsv = Hsv { h: 210., s: 0.7, v: 0.85, a: 1. };

/// A color model the page offers: its id, label, and the model.
type ModelOption = (&'static str, fn() -> UiText, fn() -> Arc<dyn ColorFieldModel2D>);

/// How the field is drawn.
const DRAWS: [(ColorFieldRenderer, &str, MessageFn); 2] = [
    (ColorFieldRenderer::RasterImage, "raster", msg_wsc_raster),
    (ColorFieldRenderer::Vector, "vector", msg_wsc_vector),
];

/// Where the thumb may go.
const THUMB_POSITIONS: [(FieldThumbPosition, &str, MessageFn); 3] = [
    (FieldThumbPosition::EdgeToEdge, "edge", msg_wsc_edge_to_edge),
    (FieldThumbPosition::EdgeToEdgeClipped, "clipped", msg_wsc_clipped),
    (FieldThumbPosition::InsideField, "inside", msg_wsc_inside),
];

/// What differs between the color fields' pages.
pub(super) trait FieldShape: 'static {
    /// The page title.
    const TITLE: &'static str;
    /// The word in the page's element ids, e.g. `wheel`.
    const ID: &'static str;
    /// The field's domain, drawn as its `.lss` `shape`.
    fn domain() -> Arc<dyn FieldDomain2D>;
    /// The color models the field can show, the first picked at start.
    const MODELS: &'static [ModelOption];
    /// The size the stage gives the field at actual size: a width and a height, or one side for a square.
    const STAGE: (f32, f32);
    /// Whether the field keeps square (the triangle, the wheel).
    const SQUARE: bool;
    /// The State matrix cells' size.
    const CELL: (f32, f32);
}

/// The rectangle: the page keeps the Color Field name.
pub(super) struct RectField;

impl FieldShape for RectField {
    const TITLE: &'static str = "Color Field";
    const ID: &'static str = "field";
    fn domain() -> Arc<dyn FieldDomain2D> {
        Arc::new(RectDomain)
    }
    const MODELS: &'static [ModelOption] = &[
        ("sv", || msg_field_sv().into(), || Arc::new(SvAtHueModel)),
        ("hv", || msg_field_hv().into(), || Arc::new(HvAtSaturationModel)),
        ("hs", || msg_field_hs().into(), || Arc::new(HsAtValueModel)),
        ("hsl", || "HSL".into(), || Arc::new(HueSaturationLightnessModel)),
    ];
    const STAGE: (f32, f32) = (240., 180.);
    const SQUARE: bool = false;
    const CELL: (f32, f32) = (120., 90.);
}

/// The triangle, point up.
pub(super) struct TriangleField;

impl FieldShape for TriangleField {
    const TITLE: &'static str = "Color Triangle";
    const ID: &'static str = "triangle";
    fn domain() -> Arc<dyn FieldDomain2D> {
        Arc::new(TriangleDomain::up())
    }
    const MODELS: &'static [ModelOption] = &[("sv", || msg_field_sv().into(), || Arc::new(SvAtHueModel))];
    const STAGE: (f32, f32) = (220., 220.);
    const SQUARE: bool = true;
    const CELL: (f32, f32) = (100., 100.);
}

/// The wheel: hue around, the other channel out from the center.
pub(super) struct WheelField;

impl FieldShape for WheelField {
    const TITLE: &'static str = "Color Wheel";
    const ID: &'static str = "wheel";
    fn domain() -> Arc<dyn FieldDomain2D> {
        Arc::new(CircleDomain)
    }
    const MODELS: &'static [ModelOption] = &[
        ("hsv", || "HSV".into(), || Arc::new(HueSaturationWheelModel)),
        ("white", || msg_field_white().into(), || Arc::new(WhiteMixHueWheelModel)),
        ("hsl", || "HSL".into(), || Arc::new(HslWheelModel)),
        ("gamma", || msg_field_gamma().into(), || Arc::new(GammaCorrectedHsvWheelModel)),
        ("oklch", || "OKLCH".into(), || Arc::new(OklchWheelModel)),
    ];
    const STAGE: (f32, f32) = (220., 220.);
    const SQUARE: bool = true;
    const CELL: (f32, f32) = (100., 100.);
}

/// The lengths Design overrides, in pixels at actual size: the thumb from small to 50px, the edge from none to
/// 8px, and (for the rectangle) the corner radius from square to 60px, at most half the field's short side.
fn length_options<K: FieldShape>() -> Vec<LengthOption> {
    let sdk = StyleBinding::sdk(COLOR_FIELD_STYLE);
    let sdk = match K::domain().lss_shape() {
        Some(shape) => sdk.attr("shape", shape),
        None => sdk,
    }
    .resolve(&[], 1.0);
    let field = sdk.part(PartId::new("field"));
    let mut options = vec![
        LengthOption {
            label: msg_wsc_thumb,
            id: "thumb-size",
            part: "root",
            property: "thumb_size",
            range: 4.0..50.0,
            start: sdk.root().number("thumb_size"),
            bound: None,
        },
        LengthOption {
            label: msg_wsc_edge,
            id: "edge",
            part: "field",
            property: "border_width",
            range: 0.0..8.0,
            start: field.number("border_width"),
            bound: None,
        },
    ];
    if let Some(radius) = field.number_opt("radius") {
        // The field draws a radius past half its short side as half; the range keeps to the stage's start.
        let half_short = K::STAGE.0.min(K::STAGE.1) / 2.;
        options.push(LengthOption {
            label: msg_wsc_radius,
            id: "radius",
            part: "field",
            property: "radius",
            range: 0.0..half_short,
            start: radius,
            bound: None,
        });
    }
    options
}

/// The options picked, shared with the pickers' handlers.
struct Picked {
    model: Cell<usize>,
    draw: Cell<usize>,
    thumb: Cell<usize>,
    /// The rotation in degrees clockwise.
    rotation: Cell<f32>,
}

impl Picked {
    fn axes<K: FieldShape>(&self) -> [MessageFn; 2] {
        match (K::ID, K::MODELS[self.model.get()].0) {
            (_, "sv") => [msg_color_saturation, msg_color_value],
            (_, "hv") => [msg_color_hue, msg_color_value],
            ("field", "hsl") => [msg_color_hue, msg_color_lightness],
            ("wheel", "white" | "gamma" | "oklch") => [msg_color_hue, msg_field_radius],
            _ => [msg_color_hue, msg_color_saturation],
        }
    }

    fn description<K: FieldShape>(&self, hsv: Hsv) -> Message<'static> {
        let percent = |value: f32| (value * 100.).round();
        let hue = hsv.h.round();
        match (K::ID, K::MODELS[self.model.get()].0) {
            (_, "sv") => msg_field_sv_value(percent(hsv.s), percent(hsv.v)),
            (_, "hv") => msg_field_hv_value(hue, percent(hsv.v)),
            ("field", "hsl") => msg_field_hl_value(hue, percent(1. - HueSaturationLightnessModel.uv_from_hsv(&hsv).1)),
            ("wheel", "white" | "gamma" | "oklch") => msg_field_hr_value(hue, percent(hsv.s)),
            _ => msg_field_hs_value(hue, percent(hsv.s)),
        }
    }

    /// Give `field` the picked model, renderer and thumb position.
    fn apply<K: FieldShape>(&self, field: &mut ColorFieldState, cx: &mut Context<ColorFieldState>) {
        field.set_model((K::MODELS[self.model.get()].2)(), cx);
        field.set_renderer(DRAWS[self.draw.get()].0, cx);
        field.set_thumb_position(THUMB_POSITIONS[self.thumb.get()].0, cx);
        field.set_rotation(self.rotation.get(), cx);
    }
}

/// Design's length overrides and what the page last bound, so a new length can redraw.
struct Design {
    lengths: Rc<LengthValues>,
    last: RefCell<Option<(Theme, Option<StateSet>)>>,
}

impl Design {
    /// The field's `.lss` in the theme last bound, with Design's length overrides.
    fn binding(&self) -> Option<StyleBinding> {
        let (theme, _) = self.last.borrow().clone()?;
        Some(StyleBinding::new(COLOR_FIELD_STYLE, ThemeSource::Fixed(theme)).overrides(self.lengths.overrides()))
    }
}

pub(super) struct ColorFieldSurface<K: FieldShape> {
    field: Entity<ColorFieldState>,
    picked: Rc<Picked>,
    /// The State matrix cells' fields, by cell id.
    cells: RefCell<HashMap<SharedString, Entity<ColorFieldState>>>,
    /// Toggle groups: Raster · Vector, the shape's models, and the thumb's positions.
    draw_picker: ControlGroup<ControlGroupItem>,
    model_picker: ControlGroup<ControlGroupItem>,
    thumb_picker: ControlGroup<ControlGroupItem>,
    /// The rotation slider, 0–360°.
    rotation_slider: Slider,
    design: Rc<Design>,
    /// The length override sliders (Design mode).
    lengths: LengthOverrides,
    kind: PhantomData<K>,
}

/// Bind the live field to the theme and pinned states last bound, with Design's length overrides.
fn bind_field(field: &Entity<ColorFieldState>, design: &Design, cx: &mut App) {
    let Some((_, pinned)) = design.last.borrow().clone() else {
        return;
    };
    let binding = design.binding();
    field.update(cx, |field, cx| {
        field.set_style_binding(binding, cx);
        field.set_pinned_states(pinned.map(|states| states.interaction()), cx);
    });
}

impl<K: FieldShape> ColorFieldSurface<K> {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let picked =
            Rc::new(Picked { model: Cell::new(0), draw: Cell::new(0), thumb: Cell::new(0), rotation: Cell::new(0.) });
        let field = cx.new(|cx| {
            let name = match K::ID {
                "triangle" => msg_color_triangle(),
                "wheel" => msg_color_wheel(),
                _ => msg_color_field(),
            };
            let axis = |index: usize| {
                let picked = picked.clone();
                UiText::localized(move |cx| cx.tr_message(picked.axes::<K>()[index]()))
            };
            let selection = picked.clone();
            let mut field =
                ColorFieldState::new(format!("workshop-color-{}", K::ID), BASE, K::domain(), (K::MODELS[0].2)())
                    .aria_label(name)
                    .axis_labels(axis(0), axis(1))
                    .value_text(move |hsv| selection.description::<K>(hsv));
            picked.apply::<K>(&mut field, cx);
            field
        });
        let mut toggle_group = |option: &str, name: UiText, items: Vec<ControlGroupItem>, selected: &'static str| {
            crate::lab_controls::toggle_group(look.as_ref(), format!("workshop-surface-color-{}-{option}", K::ID))
                .vertical()
                .single_required()
                .aria_label(name)
                .items(items)
                .selected_ids([selected])
                .spawn(cx)
        };
        let draw_picker = toggle_group(
            "renderer",
            language::text(msg_wsc_renderer),
            DRAWS.iter().map(|&(_, id, label)| ControlGroupItem::new(id).label(language::text(label))).collect(),
            DRAWS[0].1,
        );
        let model_picker = toggle_group(
            "model",
            language::text(msg_wsc_color_model),
            K::MODELS.iter().map(|&(id, label, _)| ControlGroupItem::new(id).label(label())).collect(),
            K::MODELS[0].0,
        );
        let thumb_picker = toggle_group(
            "thumb-position",
            language::text(msg_wsc_thumb_position),
            THUMB_POSITIONS
                .iter()
                .map(|&(_, id, label)| ControlGroupItem::new(id).label(language::text(label)))
                .collect(),
            THUMB_POSITIONS[0].1,
        );
        for (picker, pick) in [
            (
                &draw_picker,
                (|picked: &Picked, id: &str| set(&picked.draw, DRAWS.iter().position(|d| d.1 == id)))
                    as fn(&Picked, &str) -> bool,
            ),
            (&model_picker, |picked, id| set(&picked.model, K::MODELS.iter().position(|m| m.0 == id))),
            (&thumb_picker, |picked, id| set(&picked.thumb, THUMB_POSITIONS.iter().position(|t| t.1 == id))),
        ] {
            let (field, picked) = (field.clone(), picked.clone());
            cx.subscribe(picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
                if picked_id(event).is_some_and(|id| pick(&picked, id)) {
                    field.update(cx, |field, cx| picked.apply::<K>(field, cx));
                    cx.notify();
                }
            })
            .detach();
        }

        let rotation_slider = {
            let (field, picked) = (field.clone(), picked.clone());
            let look = look.clone();
            slider::new(format!("workshop-surface-color-{}-rotation", K::ID))
                .template(look.slider_template())
                .motion_defaults(look.motion_defaults().slider)
                .aria_label(msg_field_rotation())
                .value_text(msg_color_degrees)
                .range(ROTATION_RANGE)
                .step(1.)
                .value(0.)
                .on_value_changed(cx, move |_: &mut ControlSide, _, value, cx| {
                    picked.rotation.set(value);
                    field.update(cx, |field, cx| picked.apply::<K>(field, cx));
                    cx.notify();
                })
                .spawn(cx)
        };

        let options = length_options::<K>();
        let values = LengthValues::new(&options);
        let design = Rc::new(Design { lengths: values.clone(), last: RefCell::default() });
        let (shared_field, shared_design) = (field.clone(), design.clone());
        let lengths = LengthOverrides::new(
            look.as_ref(),
            &format!("workshop-surface-color-{}", K::ID),
            options,
            values,
            Rc::new(move |cx: &mut App| bind_field(&shared_field, &shared_design, cx)),
            cx,
        );
        Box::new(Self {
            field,
            picked,
            cells: RefCell::default(),
            draw_picker,
            model_picker,
            thumb_picker,
            rotation_slider,
            design,
            lengths,
            kind: PhantomData,
        })
    }

    /// The live field, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn field(&self) -> Entity<ColorFieldState> {
        self.field.clone()
    }

    /// The rotation slider, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn rotation_slider(&self) -> Slider {
        self.rotation_slider.clone()
    }

    /// The renderer, model and thumb position options, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn pickers(&self) -> [ControlGroup<ControlGroupItem>; 3] {
        [self.draw_picker.clone(), self.model_picker.clone(), self.thumb_picker.clone()]
    }

    /// The length sliders, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn length_sliders(&self) -> Vec<xgpui_luma::controls::slider::Slider> {
        self.lengths.sliders()
    }
}

/// Set `cell` to `index` when there is one; whether it was.
fn set(cell: &Cell<usize>, index: Option<usize>) -> bool {
    index.map(|index| cell.set(index)).is_some()
}

#[derive(gpui::IntoElement)]
struct FieldText(Message<'static>);

impl gpui::RenderOnce for FieldText {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        cx.tr_message(self.0)
    }
}

impl<K: FieldShape> SurfaceControl for ColorFieldSurface<K> {
    fn title(&self) -> &'static str {
        K::TITLE
    }

    fn view(&self) -> AnyView {
        self.field.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        *self.design.last.borrow_mut() = Some((theme, pinned.cloned()));
        bind_field(&self.field, &self.design, cx);
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.field.update(cx, |field, cx| field.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.field, move |side: &mut ControlSide, _, event: &ColorFieldEvent, cx| {
            let state = match event {
                ColorFieldEvent::FocusChanged { focused } => Some(("focused", *focused)),
                ColorFieldEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                ColorFieldEvent::DragStarted { .. } => Some(("pressed", true)),
                ColorFieldEvent::DragEnded => Some(("pressed", false)),
                _ => None,
            };
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
        })
    }

    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        _window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let existing = self.cells.borrow().get(&id).cloned();
        let cell = existing.unwrap_or_else(|| {
            let cell = cx.new(|_| {
                ColorFieldState::new(id.clone(), BASE, K::domain(), (K::MODELS[0].2)())
                    .enabled(false)
                    .tab_stop(false)
            });
            self.cells.borrow_mut().insert(id.clone(), cell.clone());
            cell
        });
        let binding =
            StyleBinding::new(COLOR_FIELD_STYLE, ThemeSource::Fixed(theme.clone())).overrides(self.lengths_overrides());
        let picked = self.picked.clone();
        let hsv = self.field.read(cx).hsv;
        cell.update(cx, |cell, cx| {
            picked.apply::<K>(cell, cx);
            cell.set_hsv(hsv, cx);
            cell.set_style_binding(Some(binding), cx);
            cell.set_pinned_states(Some(states.interaction()), cx);
        });
        div().w(px(K::CELL.0)).h(px(K::CELL.1)).child(cell).into_any_element()
    }

    fn stage_width(&self) -> Option<f32> {
        (!K::SQUARE).then_some(K::STAGE.0)
    }

    fn stage_height(&self) -> Option<f32> {
        (!K::SQUARE).then_some(K::STAGE.1)
    }

    fn stage_square(&self) -> Option<f32> {
        K::SQUARE.then_some(K::STAGE.0)
    }

    /// The field's color: a swatch and its HSL.
    fn readout(&self, cx: &App) -> Option<AnyElement> {
        let field = self.field.read(cx);
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(cx.tr_message(self.picked.description::<K>(field.hsv)))
                .child(color_readout(field.model.thumb_color(&field.hsv)))
                .into_any_element(),
        )
    }

    /// Raster · Vector, the models with a `*` to their right (see [`Self::footnote`]), the thumb's positions, and
    /// the rotation (also custom).
    fn options(&self) -> Option<AnyElement> {
        let degrees = self.picked.rotation.get();
        Some(
            super::surface_control::options_column()
                .child(self.draw_picker.clone())
                .child(div().flex().items_start().gap(px(2.)).child(self.model_picker.clone()).child("*"))
                .child(self.thumb_picker.clone())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(FieldText(msg_field_rotation()))
                        .child(div().font_family(MONO).child(FieldText(msg_color_degrees(degrees.round()))))
                        .child("*"),
                )
                .child(div().w(px(160.)).px(px(8.)).child(self.rotation_slider.clone()))
                .into_any_element(),
        )
    }

    /// The thumb's size, the edge's width and (for the rectangle) the corner radius, over the `.lss` values.
    fn design_options(&self) -> Option<AnyElement> {
        Some(self.lengths.view())
    }

    fn footnote(&self) -> Option<UiText> {
        Some(language::text(msg_wsc_field_footnote))
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl<K: FieldShape> ColorFieldSurface<K> {
    fn lengths_overrides(&self) -> xgpui_luma::style::lss::Overrides {
        self.design.lengths.overrides()
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Focusable, TestAppContext, point};
    use xgpui_luma::controls::slider::{SliderEvent, ThumbId};
    use xgpui_luma::theme::InteractionState;

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    fn check_language_switch<K: FieldShape>(route: &'static str) {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, route);
        let (field, picked, rotation) = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<ColorFieldSurface<K>>().unwrap();
            (surface.field(), surface.picked.clone(), surface.rotation_slider())
        });
        for (draw, angle) in [(0, 0.), (1, 90.)] {
            picked.draw.set(draw);
            rotation.update(cx, |_, cx| cx.emit(SliderEvent::ValueChanged { thumb_id: ThumbId::next(), value: angle }));
            cx.run_until_parked();
            let bounds = cx.debug_bounds("workshop-surface-control").unwrap();
            let target =
                point(bounds.center().x + bounds.size.width * 0.08, bounds.center().y + bounds.size.height * 0.05);
            let mut expected = None;
            for locale in [0, 1, 0] {
                let before = cx.update(|window, cx| {
                    let state = field.read(cx);
                    let before = state.hsv;
                    state.focus_handle(cx).focus(window, cx);
                    crate::language::set_language(locale, cx);
                    before
                });
                cx.run_until_parked();
                assert_eq!(cx.debug_bounds("workshop-surface-control").unwrap(), bounds);
                cx.update(|window, cx| {
                    let state = field.read(cx);
                    assert_eq!(state.hsv, before);
                    assert!(state.focus_handle(cx).is_focused(window));
                    assert_eq!(state.field_rotation().degrees(), angle);
                    assert_eq!(state.renderer, DRAWS[draw].0);
                    let text = cx.tr_message(picked.description::<K>(before));
                    assert!(text.contains(if locale == 1 { '٪' } else { '%' }), "{text}");
                });
                cx.simulate_click(target, Default::default());
                cx.run_until_parked();
                let at_click = cx.update(|_, cx| field.read(cx).hsv);
                cx.simulate_keystrokes("right");
                cx.run_until_parked();
                let after_arrow = cx.update(|_, cx| field.read(cx).hsv);
                assert_ne!(at_click, after_arrow);
                assert_eq!(
                    *expected.get_or_insert((at_click, after_arrow)),
                    (at_click, after_arrow),
                    "{route}, {angle} degrees"
                );
            }
        }
    }

    #[test]
    fn language_preserves_geometry_and_physical_input_on_all_fields() {
        check_language_switch::<RectField>("color-field");
        check_language_switch::<TriangleField>("color-triangle");
        check_language_switch::<WheelField>("color-wheel");
    }

    /// The page draws the live field at its stage size and the zoom, with a readout and the custom model noted;
    /// its options switch the renderer, the model and the thumb's position; Design's overrides size the thumb, the
    /// edge and the rectangle's corners; and the State matrix draws a field per cell.
    fn assert_field_page<K: FieldShape>(id: &'static str) {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, id);
        let side = cx.update(|_, cx| page.read(cx).side());
        let surface = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<ColorFieldSurface<K>>().expect("a color field");
                (surface.field(), surface.pickers(), surface.length_sliders(), surface.rotation_slider())
            })
        };
        let (field, [draws, models, thumbs], lengths, rotation) = surface(cx);

        let drawn = cx.debug_bounds("workshop-surface-control").expect("the field").size;
        assert_eq!((drawn.width, drawn.height), (px(K::STAGE.0), px(K::STAGE.1)), "{id} at its stage size");
        assert_eq!(cx.debug_bounds("workshop-surface-resize-width").is_some(), !K::SQUARE, "{id}: width handle");
        assert!(cx.debug_bounds("workshop-surface-resize-both").is_some(), "{id} has a corner handle");
        assert!(cx.debug_bounds("workshop-surface-readout").is_some(), "Test mode shows the readout");
        assert!(cx.debug_bounds("workshop-surface-footnote").is_some(), "the custom model is noted");
        let thumb = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| field.read(cx).drawn_thumb_size());
        assert_eq!(thumb(cx), 16., "{id} takes its thumb size from color_field.lss");
        side.update(cx, |side, cx| side.zoom_to(2., cx));
        cx.run_until_parked();
        let zoomed = cx.debug_bounds("workshop-surface-control").expect("the zoomed field").size;
        assert_eq!(zoomed.width, drawn.width * 2., "{id}: 2× zoom doubles the field");
        assert_eq!(thumb(cx), 32., "{id}: and its thumb");
        side.update(cx, |side, cx| side.zoom_to(1., cx));
        cx.run_until_parked();

        let choose = |picker: &ControlGroup<ControlGroupItem>, id: &'static str, cx: &mut gpui::VisualTestContext| {
            picker.update(cx, |_, cx| {
                cx.emit(ControlGroupEvent::SelectionChanged {
                    item_id: id.into(),
                    selected: true,
                    selected_ids: vec![id.into()],
                })
            });
            cx.run_until_parked();
        };
        choose(&draws, "vector", cx);
        choose(&thumbs, "inside", cx);
        let last = K::MODELS[K::MODELS.len() - 1];
        choose(&models, last.0, cx);
        cx.update(|_, cx| {
            let field = field.read(cx);
            assert_eq!(field.renderer, ColorFieldRenderer::Vector, "{id} draws vector");
            assert_eq!(field.thumb_position, FieldThumbPosition::InsideField, "{id}: thumb inside");
            let expected = (last.2)().thumb_color(&field.hsv);
            assert_eq!(field.model.thumb_color(&field.hsv), expected, "{id} shows the {} model", last.0);
        });

        // The rotation turns the live field and the State matrix's cells; an angle past a turn wraps.
        rotation.update(cx, |_, cx| cx.emit(SliderEvent::ValueChanged { thumb_id: ThumbId::next(), value: 90. }));
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(field.read(cx).field_rotation().degrees(), 90., "{id} is turned"));

        // Design's overrides redraw the live field, scaled by the zoom like the `.lss` values.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        let set = |slider: &xgpui_luma::controls::slider::Slider, value: f32, cx: &mut gpui::VisualTestContext| {
            slider.update(cx, |_, cx| cx.emit(SliderEvent::ValueChanged { thumb_id: ThumbId::next(), value }));
            cx.run_until_parked();
        };
        set(&lengths[0], 30., cx);
        set(&lengths[1], 3., cx);
        assert_eq!(thumb(cx), 30., "{id} draws the overridden thumb size");
        let field_part = |cx: &mut gpui::VisualTestContext, property: &'static str| {
            cx.update(|_, cx| {
                let style = field.read(cx).resolve_style(InteractionState::default());
                style.part(PartId::new("field")).number_opt(property)
            })
        };
        assert_eq!(field_part(cx, "border_width"), Some(3.), "{id} draws the overridden edge");
        if K::SQUARE {
            assert_eq!(lengths.len(), 2, "{id} has no corners");
        } else {
            set(&lengths[2], 12., cx);
            assert_eq!(field_part(cx, "radius"), Some(12.), "{id} draws the overridden radius");
        }

        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        for state in [":hover", ":pressed", ":disabled"] {
            assert!(columns.iter().any(|c| c == state), "{id}: the matrix shows {state}: {columns:?}");
        }
        assert!(rows.iter().any(|r| r.contains("focused")), "{id}: the matrix shows :focused: {rows:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw {id}");
    }

    #[test]
    fn the_color_field_triangle_and_wheel_pages_draw_from_color_field_lss() {
        assert_field_page::<RectField>("color-field");
        assert_field_page::<TriangleField>("color-triangle");
        assert_field_page::<WheelField>("color-wheel");
    }
}

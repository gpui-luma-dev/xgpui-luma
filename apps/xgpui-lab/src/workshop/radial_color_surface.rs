//! The radial color controls on the design surface page (issue #545): the color ring and the color arc, one page
//! each, built the same way. Everything but their colors' content comes from their `.lss` (`color_ring`,
//! `color_arc`): the size, band thickness and edges, the thumb's size and two rings, and the disabled wash or fade
//! of the band, so the stage zoom scales all of it. The templates read `focused` (nothing styles it by default) and
//! `disabled`. The options pick how the band is drawn (raster or vector) and its channel (hue, saturation or
//! lightness); the channel is the control's data, set on its builder, so the page marks it custom.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use gpui::{AnyElement, AnyView, App, Context, Hsla, SharedString, Subscription, Window, div, hsla, prelude::*, px};
use xgpui_luma::color::gpui_bridge::from_hsla;
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::slider::{
    DomainTrackRenderer, Slider, SliderEvent, SliderInputStrategy, SliderRenderModel, SliderTemplate,
    SliderThumbPolicy, SliderThumbRole, SliderThumbValue, ThumbId, TrackPresentation, build_track_segments,
};
use xgpui_luma::infra::value::ControlRange;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::lss::{Overrides, PartId, Prop};
use xgpui_luma::style::{PartRead, StyleBinding, ThemeSource};
use xgpui_luma_color::ColorSwatch;
use xgpui_luma_color::color_arc::{
    COLOR_ARC_STYLE, ColorArcBuilder, ColorArcDelegate, ColorArcDomainRenderer, ColorArcTemplateConfig,
    ColorArcTrackContext, HueArcDelegate, LightnessArcDelegate, RasterArcDelegate, SaturationArcDelegate,
    arc_angle_range, color_arc_template, update_arc_delegate,
};
use xgpui_luma_color::color_ring::{
    COLOR_RING_STYLE, ColorRingBuilder, ColorRingDomainRenderer, ColorRingTemplateConfig, ColorRingTrackContext,
    ColorRingTrackDelegate, HueRingDelegate, LightnessRingDelegate, RasterRingDelegate, SaturationRingDelegate,
    color_ring_template, update_ring_delegate,
};
use xgpui_luma_color::style::Size;

use super::pane_type::MONO;
use super::slider_surface::{PinnedSliderTemplate, inert_handlers, pinned_state};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The `.lss` states the templates read: the thumb answers hover, press and focus; disabled washes or fades the band.
const STATES: [&str; 4] = ["hover", "pressed", "focused", "disabled"];

/// The color the controls pick around: the hue the saturation and lightness bands sweep, and the other channels'
/// values on each band.
const HUE: f32 = 210.;
const SATURATION: f32 = 1.;
const LIGHTNESS: f32 = 0.5;
/// The saturation band's HSV value.
const HSV_VALUE: f32 = 1.;
/// Where each State matrix cell's thumb sits (0–1).
const CELL_POSITION: f32 = 0.58;
/// The lengths Design overrides, with each slider's label and range in pixels at actual size: the band from a
/// hairline to a third of the small dial's diameter, the thumb from the builder's smallest to 50px.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Length {
    Thickness,
    ThumbSize,
}

impl Length {
    const ALL: [Length; 2] = [Length::Thickness, Length::ThumbSize];

    fn label(self) -> &'static str {
        match self {
            Length::Thickness => "Thickness",
            Length::ThumbSize => "Thumb",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Length::Thickness => "thickness",
            Length::ThumbSize => "thumb-size",
        }
    }

    fn range(self) -> std::ops::Range<f32> {
        match self {
            Length::Thickness => 2.0..60.0,
            Length::ThumbSize => 4.0..50.0,
        }
    }

    /// The `.lss` property the length is in.
    fn property<K: RadialColor>(self) -> &'static str {
        match self {
            Length::Thickness => K::THICKNESS,
            Length::ThumbSize => "thumb_size",
        }
    }

    /// The SDK's value at the pages' (small) size: where the slider starts.
    fn sdk<K: RadialColor>(self) -> f32 {
        sdk_length::<K>(self.property::<K>())
    }
}

/// `property` in the SDK's `.lss` at the pages' (small) size.
fn sdk_length<K: RadialColor>(property: &str) -> f32 {
    StyleBinding::sdk(K::STYLE).attr("size", "sm").resolve(&[], 1.0).root().number(property)
}

/// The `.lss` property the stage's resize handle overrides.
const DIAL_SIZE: &str = "dial_size";

/// The length sliders' step and width.
const LENGTH_STEP: f32 = 1.;
const LENGTH_SLIDER_WIDTH: f32 = 160.;
/// The readout swatch's width.
const READOUT_SWATCH_WIDTH: f32 = 48.;

/// How the band is drawn, chosen with the page's renderer option.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Draw {
    Raster,
    Vector,
}

const DRAWS: [(Draw, &str, &str); 2] = [(Draw::Raster, "raster", "Raster"), (Draw::Vector, "vector", "Vector")];

/// The channel a control picks, chosen with the page's channel option.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Channel {
    Hue,
    /// HSV saturation at [`HUE`].
    Saturation,
    /// HSL lightness at [`HUE`].
    Lightness,
}

impl Channel {
    const ALL: [Channel; 3] = [Channel::Hue, Channel::Saturation, Channel::Lightness];

    fn id(self) -> &'static str {
        match self {
            Channel::Hue => "hue",
            Channel::Saturation => "saturation",
            Channel::Lightness => "lightness",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Channel::Hue => "Hue",
            Channel::Saturation => "Saturation",
            Channel::Lightness => "Lightness",
        }
    }

    /// The channel's starting value.
    fn value(self) -> f32 {
        match self {
            Channel::Hue => HUE,
            Channel::Saturation => SATURATION,
            Channel::Lightness => LIGHTNESS,
        }
    }

    fn range(self) -> ControlRange {
        match self {
            Channel::Hue => (0.0..360.0).into(),
            Channel::Saturation | Channel::Lightness => (0.0..1.0).into(),
        }
    }

    /// The color the channel's `value` picks.
    fn color(self, value: f32) -> Hsla {
        match self {
            Channel::Hue => hsla(value / 360., SATURATION, LIGHTNESS, 1.),
            Channel::Saturation => hsv_to_hsl(HUE, value, HSV_VALUE),
            Channel::Lightness => hsla(HUE / 360., SATURATION, value, 1.),
        }
    }
}

/// HSV (hue in degrees) as HSL.
fn hsv_to_hsl(hue: f32, saturation: f32, value: f32) -> Hsla {
    let lightness = value * (1. - saturation / 2.);
    let min = lightness.min(1. - lightness);
    let saturation = if min <= 0. { 0. } else { (value - lightness) / min };
    hsla(hue / 360., saturation, lightness, 1.)
}

/// `color` as `hsl(210°, 100%, 50%)`.
fn hsl_text(color: Hsla) -> String {
    format!("hsl({:.0}°, {:.0}%, {:.0}%)", color.h * 360., color.s * 100., color.l * 100.)
}

/// What differs between the radial color controls' pages.
pub(super) trait RadialColor: 'static {
    /// The page title.
    const TITLE: &'static str;
    /// The word in the page's element ids, e.g. `ring`.
    const ID: &'static str;
    /// The builder the footnote names.
    const BUILDER: &'static str;
    /// The `.lss` control.
    const STYLE: &'static str;
    /// The `.lss` property the band's thickness is in.
    const THICKNESS: &'static str;
    /// Whether the band is a full circle, so values wrap.
    const WRAPS: bool;
    type Renderer: DomainTrackRenderer + 'static;
    type Context: Clone + 'static;

    /// The live control for `channel`: its slider, renderer and track context.
    fn spawn(channel: Channel, cx: &mut Context<ControlSide>) -> (Slider, Arc<Self::Renderer>, Self::Context);
    /// `context` at the State matrix cells' (smaller) size.
    fn cell_context(context: &Self::Context) -> Self::Context;
    /// A renderer drawing `channel` with `draw`.
    fn renderer(channel: Channel, draw: Draw, context: Self::Context) -> Arc<Self::Renderer>;
    /// Draw `channel` with `draw` from now on.
    fn set_delegate(renderer: &Self::Renderer, channel: Channel, draw: Draw, context: &Self::Context);
    /// The template drawing `context` from `style`.
    fn template(style: StyleBinding, context: Self::Context, renderer: &Arc<Self::Renderer>)
    -> Arc<dyn SliderTemplate>;
    /// The angular input for `context`.
    fn strategy(context: &Self::Context) -> SliderInputStrategy;
    /// The band thickness, thumb size and diameter `renderer` last drew with, for tests.
    #[cfg(all(test, feature = "test-support"))]
    fn drawn_lengths(renderer: &Self::Renderer) -> [f32; 3];
}

/// The color ring: a full circle.
pub(super) struct RingColor;

impl RadialColor for RingColor {
    const TITLE: &'static str = "Color Ring";
    const ID: &'static str = "ring";
    const BUILDER: &'static str = "ColorRingBuilder";
    const STYLE: &'static str = COLOR_RING_STYLE;
    const THICKNESS: &'static str = "ring_thickness";
    const WRAPS: bool = true;
    type Renderer = ColorRingDomainRenderer;
    type Context = ColorRingTrackContext;

    fn spawn(channel: Channel, cx: &mut Context<ControlSide>) -> (Slider, Arc<Self::Renderer>, Self::Context) {
        let id = format!("workshop-color-ring-{}", channel.id());
        let builder = match channel {
            Channel::Hue => ColorRingBuilder::hue(id, channel.value(), SATURATION, LIGHTNESS),
            Channel::Saturation => ColorRingBuilder::saturation(id, channel.value(), HUE, HSV_VALUE),
            Channel::Lightness => ColorRingBuilder::lightness(id, channel.value(), HUE, SATURATION),
        }
        .size(Size::Small);
        let (renderer, context) = (builder.domain_renderer(), builder.track_context());
        (builder.spawn(cx), renderer, context)
    }

    fn cell_context(context: &Self::Context) -> Self::Context {
        ColorRingTrackContext { size: Size::XSmall, ..context.clone() }
    }

    fn renderer(channel: Channel, draw: Draw, context: Self::Context) -> Arc<Self::Renderer> {
        Arc::new(ColorRingDomainRenderer::new(ring_delegate(channel, draw), context))
    }

    fn set_delegate(renderer: &Self::Renderer, channel: Channel, draw: Draw, context: &Self::Context) {
        update_ring_delegate(renderer, ring_delegate(channel, draw), context.clone());
    }

    fn template(
        style: StyleBinding,
        context: Self::Context,
        renderer: &Arc<Self::Renderer>,
    ) -> Arc<dyn SliderTemplate> {
        color_ring_template(Arc::new(RwLock::new(ColorRingTemplateConfig {
            context,
            style: Some(style),
            renderer: Some(renderer.clone()),
        })))
    }

    fn strategy(context: &Self::Context) -> SliderInputStrategy {
        let (min_angle, max_angle) = context.angle_range();
        SliderInputStrategy::Angular { min_angle, max_angle }
    }

    #[cfg(all(test, feature = "test-support"))]
    fn drawn_lengths(renderer: &Self::Renderer) -> [f32; 3] {
        let context = renderer.context();
        [context.ring_thickness_px(), context.thumb_size_px(), context.size_px()]
    }
}

fn ring_delegate(channel: Channel, draw: Draw) -> Arc<dyn ColorRingTrackDelegate> {
    match (channel, draw) {
        (Channel::Hue, Draw::Raster) => Arc::new(RasterRingDelegate::hue(SATURATION, LIGHTNESS)),
        (Channel::Hue, Draw::Vector) => Arc::new(HueRingDelegate { saturation: SATURATION, lightness: LIGHTNESS }),
        (Channel::Saturation, Draw::Raster) => Arc::new(RasterRingDelegate::saturation(HUE, HSV_VALUE)),
        (Channel::Saturation, Draw::Vector) => Arc::new(SaturationRingDelegate { hue: HUE, hsv_value: HSV_VALUE }),
        (Channel::Lightness, Draw::Raster) => Arc::new(RasterRingDelegate::lightness(HUE, SATURATION)),
        (Channel::Lightness, Draw::Vector) => Arc::new(LightnessRingDelegate { hue: HUE, saturation: SATURATION }),
    }
}

/// The color arc: three quarters of a circle, open at the bottom.
pub(super) struct ArcColor;

/// The arc's start and sweep.
const ARC_START_DEGREES: f32 = -45.;
const ARC_SWEEP_DEGREES: f32 = 270.;

impl RadialColor for ArcColor {
    const TITLE: &'static str = "Color Arc";
    const ID: &'static str = "arc";
    const BUILDER: &'static str = "ColorArcBuilder";
    const STYLE: &'static str = COLOR_ARC_STYLE;
    const THICKNESS: &'static str = "arc_thickness";
    const WRAPS: bool = false;
    type Renderer = ColorArcDomainRenderer;
    type Context = ColorArcTrackContext;

    fn spawn(channel: Channel, cx: &mut Context<ControlSide>) -> (Slider, Arc<Self::Renderer>, Self::Context) {
        let id = format!("workshop-color-arc-{}", channel.id());
        let builder = match channel {
            Channel::Hue => ColorArcBuilder::hue(id, channel.value(), SATURATION, LIGHTNESS),
            Channel::Saturation => ColorArcBuilder::saturation(id, channel.value(), HUE, HSV_VALUE),
            Channel::Lightness => ColorArcBuilder::lightness(id, channel.value(), HUE, SATURATION),
        }
        .size(Size::Small)
        .start_degrees(ARC_START_DEGREES)
        .sweep_degrees(ARC_SWEEP_DEGREES);
        let (renderer, context) = (builder.domain_renderer(), builder.track_context());
        (builder.spawn(cx), renderer, context)
    }

    fn cell_context(context: &Self::Context) -> Self::Context {
        ColorArcTrackContext { size: Size::XSmall, ..context.clone() }
    }

    fn renderer(channel: Channel, draw: Draw, context: Self::Context) -> Arc<Self::Renderer> {
        Arc::new(ColorArcDomainRenderer::new(arc_delegate(channel, draw), context))
    }

    fn set_delegate(renderer: &Self::Renderer, channel: Channel, draw: Draw, context: &Self::Context) {
        update_arc_delegate(renderer, arc_delegate(channel, draw), context.clone());
    }

    fn template(
        style: StyleBinding,
        context: Self::Context,
        renderer: &Arc<Self::Renderer>,
    ) -> Arc<dyn SliderTemplate> {
        color_arc_template(Arc::new(RwLock::new(ColorArcTemplateConfig {
            context,
            style: Some(style),
            renderer: Some(renderer.clone()),
        })))
    }

    fn strategy(context: &Self::Context) -> SliderInputStrategy {
        let (min_angle, max_angle) = arc_angle_range(context.start_degrees, context.sweep_degrees);
        SliderInputStrategy::Angular { min_angle, max_angle }
    }

    #[cfg(all(test, feature = "test-support"))]
    fn drawn_lengths(renderer: &Self::Renderer) -> [f32; 3] {
        let context = renderer.context();
        [context.arc_thickness_px(), context.thumb_size_px(), context.dial_size_px()]
    }
}

fn arc_delegate(channel: Channel, draw: Draw) -> Arc<dyn ColorArcDelegate> {
    match (channel, draw) {
        (Channel::Hue, Draw::Raster) => Arc::new(RasterArcDelegate::hue(SATURATION, LIGHTNESS)),
        (Channel::Hue, Draw::Vector) => Arc::new(HueArcDelegate { saturation: SATURATION, lightness: LIGHTNESS }),
        (Channel::Saturation, Draw::Raster) => Arc::new(RasterArcDelegate::saturation(HUE, HSV_VALUE)),
        (Channel::Saturation, Draw::Vector) => Arc::new(SaturationArcDelegate { hue: HUE, hsv_value: HSV_VALUE }),
        (Channel::Lightness, Draw::Raster) => Arc::new(RasterArcDelegate::lightness(HUE, SATURATION)),
        (Channel::Lightness, Draw::Vector) => Arc::new(LightnessArcDelegate { hue: HUE, saturation: SATURATION }),
    }
}

/// One live control: a channel's slider, its renderer and its track context.
struct Live<K: RadialColor> {
    slider: Slider,
    renderer: Arc<K::Renderer>,
    context: K::Context,
}

/// The options picked, shared with the pickers' handlers.
struct Picked {
    channel: Cell<Channel>,
    draw: Cell<Draw>,
}

/// Design's length overrides (in [`Length::ALL`] order), and what the page last bound, so a new length can redraw.
#[derive(Default)]
struct Design {
    /// `None` until its slider moves: the `.lss` value.
    lengths: [Cell<Option<f32>>; 2],
    /// The live control's diameter, from the stage's resize handle; `None` until it is dragged.
    dial: Cell<Option<f32>>,
    last: RefCell<Option<(Theme, Option<StateSet>)>>,
}

impl Design {
    /// The overrides of the lengths set, for `K`'s `.lss`; with the dragged diameter for the live control (`live`),
    /// not for the State matrix's smaller cells.
    fn overrides<K: RadialColor>(&self, live: bool) -> Overrides {
        let lengths =
            Length::ALL.into_iter().map(|length| length.property::<K>()).zip(self.lengths.iter().map(Cell::get));
        let dial = live.then(|| (DIAL_SIZE, self.dial.get()));
        lengths.chain(dial).fold(Overrides::new(), |overrides, (property, value)| match value {
            Some(value) => overrides.set(PartId::ROOT, Prop::new(property), value),
            None => overrides,
        })
    }
}

pub(super) struct RadialColorSurface<K: RadialColor> {
    /// One live control per channel, in [`Channel::ALL`] order; the stage shows the picked one.
    live: Rc<[Live<K>; 3]>,
    picked: Rc<Picked>,
    /// The State matrix cells' renderer (the cells are smaller than the live control).
    cell_renderer: Arc<K::Renderer>,
    /// Radix toggle groups: Raster · Vector, and Hue · Saturation · Lightness.
    draw_picker: ControlGroup<ControlGroupItem>,
    channel_picker: ControlGroup<ControlGroupItem>,
    design: Rc<Design>,
    /// Radix sliders: the length overrides (Design mode), in [`Length::ALL`] order.
    length_sliders: [Slider; 2],
    kind: PhantomData<K>,
}

impl<K: RadialColor> RadialColorSurface<K> {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let live = Rc::new(Channel::ALL.map(|channel| {
            let (slider, renderer, context) = K::spawn(channel, cx);
            Live::<K> { slider, renderer, context }
        }));
        let picked = Rc::new(Picked { channel: Cell::new(Channel::Hue), draw: Cell::new(Draw::Raster) });
        let cell_renderer = K::renderer(Channel::Hue, Draw::Raster, K::cell_context(&live[0].context));
        let mut toggle_group = |option: &str, items: Vec<ControlGroupItem>, selected: &'static str| {
            xgpui_luma_look_radix::control_group_builder(
                look.as_ref(),
                format!("workshop-surface-color-{}-{option}", K::ID),
                xgpui_luma_look_radix::RadixSize::One,
            )
            .horizontal()
            .single_required()
            .items(items)
            .selected_ids([selected])
            .spawn(cx)
        };
        let draw_picker = toggle_group(
            "renderer",
            DRAWS.iter().map(|&(_, id, label)| ControlGroupItem::new(id).label(label)).collect(),
            DRAWS[0].1,
        );
        let channel_picker = toggle_group(
            "channel",
            Channel::ALL.iter().map(|c| ControlGroupItem::new(c.id()).label(c.label())).collect(),
            Channel::Hue.id(),
        );

        let (shared_live, shared_picked, cells) = (live.clone(), picked.clone(), cell_renderer.clone());
        cx.subscribe(&draw_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let Some(&(draw, ..)) = picked_id(event).and_then(|id| DRAWS.iter().find(|(_, did, _)| *did == id)) {
                shared_picked.draw.set(draw);
                for (channel, live) in Channel::ALL.into_iter().zip(shared_live.iter()) {
                    K::set_delegate(&live.renderer, channel, draw, &live.context);
                    refresh(&live.slider, cx);
                }
                let channel = shared_picked.channel.get();
                K::set_delegate(&cells, channel, draw, &K::cell_context(&shared_live[0].context));
                cx.notify();
            }
        })
        .detach();
        let (shared_live, shared_picked, cells) = (live.clone(), picked.clone(), cell_renderer.clone());
        cx.subscribe(&channel_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let Some(channel) = picked_id(event).and_then(|id| Channel::ALL.into_iter().find(|c| c.id() == id)) {
                shared_picked.channel.set(channel);
                let draw = shared_picked.draw.get();
                K::set_delegate(&cells, channel, draw, &K::cell_context(&shared_live[0].context));
                // The stage shows the channel's control.
                cx.notify();
            }
        })
        .detach();
        let design = Rc::new(Design::default());
        let length_sliders = Length::ALL.map(|length| {
            let (shared_live, shared_design) = (live.clone(), design.clone());
            let index = Length::ALL.iter().position(|l| *l == length).unwrap_or(0);
            xgpui_luma_look_radix::Slider::new(format!("workshop-surface-color-{}-{}", K::ID, length.id()))
                .look(look.as_ref())
                .size(xgpui_luma_look_radix::SliderSize::One)
                .range(length.range())
                .step(LENGTH_STEP)
                .value(length.sdk::<K>())
                .on_value_changed(cx, move |_: &mut ControlSide, _, value, cx| {
                    shared_design.lengths[index].set(Some(value));
                    bind_all(&shared_live, &shared_design, cx);
                    cx.notify();
                })
                .spawn(cx)
        });
        Box::new(Self {
            live,
            picked,
            cell_renderer,
            draw_picker,
            channel_picker,
            design,
            length_sliders,
            kind: PhantomData,
        })
    }

    /// The control the stage shows.
    fn shown(&self) -> &Live<K> {
        let channel = self.picked.channel.get();
        &self.live[Channel::ALL.iter().position(|c| *c == channel).unwrap_or(0)]
    }

    /// The length sliders (thickness, thumb size), for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn length_sliders(&self) -> [Slider; 2] {
        self.length_sliders.clone()
    }

    /// The live control the stage shows, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn slider(&self) -> Slider {
        self.shown().slider.clone()
    }

    /// The band thickness, thumb size and diameter the live control the stage shows last drew with, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn drawn_lengths(&self) -> [f32; 3] {
        K::drawn_lengths(&self.shown().renderer)
    }

    /// The renderer and channel options, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn pickers(&self) -> [ControlGroup<ControlGroupItem>; 2] {
        [self.draw_picker.clone(), self.channel_picker.clone()]
    }
}

/// The template for `context` in `theme`, with `overrides` of its `.lss` values.
fn template<K: RadialColor>(
    theme: Theme,
    context: K::Context,
    renderer: &Arc<K::Renderer>,
    overrides: Overrides,
) -> Arc<dyn SliderTemplate> {
    K::template(StyleBinding::new(K::STYLE, ThemeSource::Fixed(theme)).overrides(overrides), context, renderer)
}

/// Give every channel's control the theme and pinned states last bound, with Design's length overrides, so
/// switching channel keeps the page's look.
fn bind_all<K: RadialColor>(live: &[Live<K>; 3], design: &Design, cx: &mut App) {
    let Some((theme, pinned)) = design.last.borrow().clone() else {
        return;
    };
    let overrides = design.overrides::<K>(true);
    for live in live.iter() {
        let template = PinnedSliderTemplate {
            base: template::<K>(theme.clone(), live.context.clone(), &live.renderer, overrides.clone()),
            pinned: pinned.clone(),
        };
        live.slider.update(cx, |slider, cx| slider.set_template(Arc::new(template), cx));
        refresh(&live.slider, cx);
    }
}

/// Redraw a color slider, its thumb previews following its new colors.
fn refresh(slider: &Slider, cx: &mut App) {
    slider.update(cx, |slider, cx| {
        slider.sync_domain_thumb_previews();
        cx.notify();
    });
}

/// The id a single-choice toggle group's change picks.
fn picked_id(event: &ControlGroupEvent) -> Option<&str> {
    match event {
        ControlGroupEvent::Change { selected_ids, .. } => selected_ids.first().map(|id| id.as_ref()),
        _ => None,
    }
}

impl<K: RadialColor> SurfaceControl for RadialColorSurface<K> {
    fn title(&self) -> &'static str {
        K::TITLE
    }

    fn view(&self) -> AnyView {
        self.shown().slider.clone().into()
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        *self.design.last.borrow_mut() = Some((theme, pinned.cloned()));
        bind_all(&self.live, &self.design, cx);
    }

    /// The live control's diameter at the pages' size; the stage's corner handle resizes it, square.
    fn stage_square(&self) -> Option<f32> {
        Some(sdk_length::<K>(DIAL_SIZE))
    }

    fn set_stage_size(&self, width: f32, _height: f32, cx: &mut App) {
        self.design.dial.set(Some(width));
        bind_all(&self.live, &self.design, cx);
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        for live in self.live.iter() {
            live.slider.update(cx, |slider, cx| slider.set_enabled(enabled, cx));
        }
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let mut subscriptions = self.live.iter().map(|live| {
            cx.subscribe(&live.slider, move |side: &mut ControlSide, _, event: &SliderEvent, cx| {
                // Enabling is the page's own doing (Design disables input), not something the person did.
                if matches!(event, SliderEvent::EnabledChanged { .. }) {
                    return;
                }
                let state = match event {
                    SliderEvent::FocusChanged { focused } => Some(("focused", *focused)),
                    SliderEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                    SliderEvent::DragStart { .. } => Some(("pressed", true)),
                    SliderEvent::DragEnd { .. } | SliderEvent::Release { .. } => Some(("pressed", false)),
                    _ => None,
                };
                on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
            })
        });
        let first = subscriptions.next().expect("three controls");
        subscriptions.fold(first, Subscription::join)
    }

    fn cell(
        &self,
        theme: &Theme,
        id: SharedString,
        states: &StateSet,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let context = K::cell_context(&self.shown().context);
        let thumb = ThumbId::next();
        let preview = self.cell_renderer.get_color_at_position(CELL_POSITION);
        let thumbs = [SliderThumbValue { id: thumb, position: CELL_POSITION, preview, role: SliderThumbRole::Value }];
        let range = self.picked.channel.get().range();
        let strategy = K::strategy(&context);
        let model = SliderRenderModel {
            id: &id,
            strategy,
            orientation: strategy.orientation(),
            presentation: TrackPresentation::Fill,
            range,
            step: 1.,
            thumbs: &thumbs,
            track_segments: build_track_segments(TrackPresentation::Fill, CELL_POSITION, &[], range),
            reversed: false,
            wrapping: K::WRAPS,
            enabled: !states.has("disabled"),
            corner_radius: None,
            thumb_radius: None,
            thumb_policy: SliderThumbPolicy::default(),
            active_thumb_id: None,
            state: pinned_state(states),
            domain_track: Some(self.cell_renderer.clone()),
        };
        div()
            .child(
                template::<K>(theme.clone(), context, &self.cell_renderer, self.design.overrides::<K>(false)).render(
                    &model,
                    inert_handlers(),
                    thumb,
                    window,
                    cx,
                ),
            )
            .into_any_element()
    }

    /// The control's color: a swatch and its HSL.
    fn readout(&self, cx: &App) -> Option<AnyElement> {
        let color = self.picked.channel.get().color(self.shown().slider.read(cx).value());
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().w(px(READOUT_SWATCH_WIDTH)).child(ColorSwatch::new(from_hsla(color)).height(px(24.))))
                .child(div().font_family(MONO).child(hsl_text(color)))
                .into_any_element(),
        )
    }

    /// Raster · Vector, then Hue · Saturation · Lightness with a `*` to its right (see [`Self::footnote`]).
    fn options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(self.draw_picker.clone())
                .child(div().flex().items_start().gap(px(2.)).child(self.channel_picker.clone()).child("*"))
                .into_any_element(),
        )
    }

    /// The band's thickness and the thumb's size, over the `.lss` values.
    fn design_options(&self) -> Option<AnyElement> {
        let slider = |(length, (slider, value)): (Length, (&Slider, &Cell<Option<f32>>))| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(length.label())
                .child(div().w(px(LENGTH_SLIDER_WIDTH)).child(slider.clone()))
                .child(div().font_family(MONO).child(format!("{:.0}px", value.get().unwrap_or(length.sdk::<K>()))))
        };
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(18.))
                .children(Length::ALL.into_iter().zip(self.length_sliders.iter().zip(&self.design.lengths)).map(slider))
                .into_any_element(),
        )
    }

    fn footnote(&self) -> Option<SharedString> {
        Some(
            format!(
                "* Custom: the channel is the control's data, picked on its builder ({0}::hue, ::saturation, \
                 ::lightness), not in {1}.lss.",
                K::BUILDER,
                K::STYLE
            )
            .into(),
        )
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn readouts_show_each_channels_color_as_hsl() {
        for (channel, value, text) in [
            (Channel::Hue, HUE, "hsl(210°, 100%, 50%)"),
            (Channel::Saturation, 0., "hsl(210°, 0%, 100%)"),
            (Channel::Saturation, 1., "hsl(210°, 100%, 50%)"),
            (Channel::Lightness, 0.25, "hsl(210°, 100%, 25%)"),
        ] {
            assert_eq!(hsl_text(channel.color(value)), text, "{channel:?} at {value}");
        }
    }

    /// The page draws the live control at the stage zoom with a readout, lets it take focus, pins `disabled` in a
    /// State matrix, and its options switch the renderer and the channel (marked custom).
    fn assert_radial_page<K: RadialColor>(id: &'static str) {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, id);
        let side = cx.update(|_, cx| page.read(cx).side());
        let surface = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<RadialColorSurface<K>>().expect("a radial color control");
                (surface.slider(), surface.pickers())
            })
        };
        let drawn = cx.debug_bounds("workshop-surface-control").expect("the control").size;
        assert!(drawn.width > px(0.) && drawn.width == drawn.height, "{id} is square: {drawn:?}");
        assert!(cx.debug_bounds("workshop-surface-readout").is_some(), "Test mode shows the readout");
        assert!(cx.debug_bounds("workshop-surface-footnote").is_some(), "the custom channel is noted");
        // The zoom scales the whole control (its size comes from the `.lss`), not only its edges.
        side.update(cx, |side, cx| side.zoom_to(2., cx));
        cx.run_until_parked();
        let zoomed = cx.debug_bounds("workshop-surface-control").expect("the zoomed control").size;
        assert!((zoomed.width / drawn.width - 2.).abs() < 0.05, "{id}: 2× zoom doubles it: {drawn:?} → {zoomed:?}");
        side.update(cx, |side, cx| side.zoom_to(1., cx));
        cx.run_until_parked();

        let choose = |picker: &ControlGroup<ControlGroupItem>, id: &'static str, cx: &mut gpui::VisualTestContext| {
            picker.update(cx, |_, cx| {
                cx.emit(ControlGroupEvent::Change {
                    changed_id: id.into(),
                    selected: true,
                    selected_ids: vec![id.into()],
                })
            });
            cx.run_until_parked();
        };
        let (hue, [draws, channels]) = surface(cx);
        choose(&draws, "vector", cx);
        cx.update(|_, cx| assert_eq!(hue.read(cx).value(), HUE, "{id} keeps its hue"));
        choose(&channels, "lightness", cx);
        let (lightness, _) = surface(cx);
        assert_ne!(lightness.entity_id(), hue.entity_id(), "the stage shows the lightness control");
        cx.update(|_, cx| assert_eq!(lightness.read(cx).value(), Channel::Lightness.value()));
        assert!(cx.debug_bounds("workshop-surface-control").is_some(), "the lightness control draws");

        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        for state in [":hover", ":pressed", ":disabled"] {
            assert!(columns.iter().any(|c| c == state), "{id}: the matrix shows {state}: {columns:?}");
        }
        assert!(rows.iter().any(|r| r.contains("focused")), "{id}: the matrix shows :focused: {rows:?}");
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();

        // Design's length overrides redraw the live control's band and thumb, scaled by the zoom like the `.lss`
        // values.
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some(), "Design shows the length overrides");
        let sliders = cx.update(|_, cx| {
            side.read(cx)
                .control_as::<RadialColorSurface<K>>()
                .expect("a radial color control")
                .length_sliders()
        });
        for (slider, value) in sliders.iter().zip([40., 24.]) {
            slider.update(cx, |_, cx| cx.emit(SliderEvent::Change { thumb_id: ThumbId::next(), value }));
        }
        cx.run_until_parked();
        let drawn = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| side.read(cx).control_as::<RadialColorSurface<K>>().expect("a control").drawn_lengths())
        };
        let dial = sdk_length::<K>(DIAL_SIZE);
        assert_eq!(drawn(cx), [40., 24., dial], "{id} draws the overridden thickness and thumb size");
        side.update(cx, |side, cx| side.zoom_to(2., cx));
        cx.run_until_parked();
        assert_eq!(drawn(cx), [80., 48., dial * 2.], "{id}: the overrides scale with the zoom");
        side.update(cx, |side, cx| side.zoom_to(1., cx));
        cx.run_until_parked();

        // Only the corner handle shows, and dragging it resizes the control square, to the dragged diameter.
        assert!(cx.debug_bounds("workshop-surface-resize-both").is_some(), "{id} has a corner handle");
        for edge in ["workshop-surface-resize-width", "workshop-surface-resize-height"] {
            assert!(cx.debug_bounds(edge).is_none(), "{id} has no {edge} handle: it stays square");
        }
        side.update(cx, |side, cx| side.drag_corner(gpui::point(px(30.), px(10.)), cx));
        cx.run_until_parked();
        let box_size = cx.debug_bounds("workshop-surface-control").expect("the resized control").size;
        assert_eq!((box_size.width, box_size.height), (px(dial + 20.), px(dial + 20.)), "{id} stays square");
        assert_eq!(drawn(cx)[2], dial + 20., "{id} draws at the dragged diameter");

        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("disabled"), "{pinned:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw {id}");
    }

    #[test]
    fn the_color_ring_and_arc_pages_zoom_pin_and_switch_renderer_and_channel() {
        assert_radial_page::<RingColor>("color-ring");
        assert_radial_page::<ArcColor>("color-arc");
    }
}

//! The color slider on the design surface page (issue #545). Its sizes and chrome come from `color_slider.lss`: the
//! track's thickness and edge, the blocked-range overlay, the disabled wash, and the thumb's size and rings (which
//! answer hover, press and focus), so the stage zoom scales all of it. The options pick what the slider picks (a
//! color space's channel, alpha included, or a two-color gradient), how its track blends (RGB, HSL or Lab), and
//! the builder's layout choices: orientation, thumb shape and whether the thumb reaches the track's ends. The color
//! source is the slider's data, set on its builder, so the page marks it custom.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use gpui::{AnyElement, AnyView, App, Context, Hsla, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::color::gpui_bridge::from_hsla;
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::slider::{
    DomainTrackRenderer, Slider, SliderEvent, SliderInputStrategy, SliderRenderModel, SliderTemplate,
    SliderThumbPolicy, SliderThumbRole, SliderThumbValue, ThumbId, TrackPresentation, build_track_segments,
};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{PartRead, StyleBinding, ThemeSource};
use xgpui_luma_color::color_slider::color_spec::{Hsl, Hsv, Lab, RgbaSpec};
use xgpui_luma_color::color_slider::types::{ThumbConfig, ThumbPosition};
use xgpui_luma_color::color_slider::{
    COLOR_SLIDER_STYLE, ColorInterpolation, ColorSliderBuilder, ColorSliderDomainRenderer, ColorSliderTemplateConfig,
    ColorSpecification, Oklch, ThumbShape, color_slider_template,
};

use super::color_exposition_common::{color_readout, picked_id, refresh_color_slider};
use super::length_overrides::{Bound, LengthOption, LengthOverrides, LengthValues};
use super::slider_surface::{PinnedSliderTemplate, inert_handlers, pinned_state};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The `.lss` states the template reads: the thumb answers hover, press and focus; disabled washes the track.
const STATES: [&str; 4] = ["hover", "pressed", "focused", "disabled"];

/// The color the channel sliders start at, in every space: inside the sRGB gamut, so every channel has room on both
/// sides of it.
const BASE: Hsla = Hsla { h: 210. / 360., s: 0.7, l: 0.55, a: 1. };
/// The gradient slider's two colors.
const GRADIENT: [Hsla; 2] = [Hsla { h: 0., s: 1., l: 0.5, a: 1. }, Hsla { h: 240. / 360., s: 1., l: 0.5, a: 1. }];
/// A slider has no length of its own: the stage gives it one (scaled with the zoom), and so does each matrix cell.
const STAGE_LENGTH: f32 = 240.;
const CELL_LENGTH: f32 = 200.;
/// Where each State matrix cell's thumb sits (0–1).
const CELL_POSITION: f32 = 0.6;

/// Where the slider's colors come from, chosen with the page's space option.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Space {
    Hsl,
    Hsv,
    Rgb,
    Lab,
    Oklch,
    /// Two colors blended by the interpolation option.
    Gradient,
}

impl Space {
    const ALL: [Space; 6] = [Space::Hsl, Space::Hsv, Space::Rgb, Space::Lab, Space::Oklch, Space::Gradient];

    fn id(self) -> &'static str {
        match self {
            Space::Hsl => "hsl",
            Space::Hsv => "hsv",
            Space::Rgb => "rgb",
            Space::Lab => "lab",
            Space::Oklch => "oklch",
            Space::Gradient => "gradient",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Space::Hsl => "HSL",
            Space::Hsv => "HSV",
            Space::Rgb => "RGB",
            Space::Lab => "Lab",
            Space::Oklch => "OKLCH",
            Space::Gradient => "Gradient",
        }
    }
}

/// How the track blends, chosen with the page's interpolation option.
const INTERPOLATIONS: [(ColorInterpolation, &str, &str); 3] = [
    (ColorInterpolation::Rgb, "rgb", "RGB"),
    (ColorInterpolation::Hsl, "hsl", "HSL"),
    (ColorInterpolation::Lab, "lab", "Lab"),
];
const ORIENTATIONS: [(SliderInputStrategy, &str, &str); 2] = [
    (SliderInputStrategy::Horizontal, "horizontal", "Horizontal"),
    (SliderInputStrategy::Vertical, "vertical", "Vertical"),
];
const SHAPES: [(ThumbShape, &str, &str); 3] = [
    (ThumbShape::Circle, "circle", "Circle"),
    (ThumbShape::Square, "square", "Square"),
    (ThumbShape::Bar, "bar", "Bar"),
];
const POSITIONS: [(ThumbPosition, &str, &str); 2] = [
    (ThumbPosition::InsideSlider, "inside", "Inside"),
    (ThumbPosition::EdgeToEdge, "edge", "Edge to edge"),
];

/// What the footnote says about the `*` beside the color source.
const CUSTOM_NOTE: &str = "* Custom: the color source is the slider's data, picked on its builder \
    (ColorSliderBuilder::channel, ::alpha, ::gradient), not in color_slider.lss.";

/// One live slider: its space and channel, the slider, its renderer, its value range and the color a value picks.
struct Source {
    space: Space,
    channel: &'static str,
    slider: Slider,
    renderer: Arc<ColorSliderDomainRenderer>,
    range: Range<f32>,
    color_at: Rc<dyn Fn(f32) -> Hsla>,
}

/// A live slider per channel of `spec` (alpha with the alpha slider), starting at `spec`'s values.
fn spec_sources<S: ColorSpecification>(space: Space, spec: S, cx: &mut Context<ControlSide>) -> Vec<Source> {
    spec.channels()
        .iter()
        .map(|channel| {
            let (name, value) = (channel.name, spec.get_value(channel.name));
            let id = format!("workshop-color-slider-{}-{name}", space.id());
            let builder = if name == "alpha" {
                ColorSliderBuilder::alpha(id, value, spec)
            } else {
                ColorSliderBuilder::channel(id, value, spec, name).expect("a channel of its own space")
            };
            let renderer = builder.domain_renderer();
            let slider = builder.spawn(cx);
            let intervals = spec.channel_allowed_intervals(name);
            if !intervals.is_empty() {
                slider.update(cx, |slider, cx| slider.set_allowed_intervals(intervals, cx));
            }
            let color_at = Rc::new(move |value| {
                let mut color = spec;
                color.set_value(name, value);
                color.to_hsla()
            });
            Source { space, channel: name, slider, renderer, range: channel.min..channel.max, color_at }
        })
        .collect()
}

/// The two-color gradient slider.
fn gradient_source(cx: &mut Context<ControlSide>) -> Source {
    let builder = ColorSliderBuilder::gradient(
        "workshop-color-slider-gradient",
        0.5,
        GRADIENT.into_iter().map(from_hsla).collect(),
    )
    .expect("two valid gradient colors");
    let renderer = builder.domain_renderer();
    let slider = builder.spawn(cx);
    let at = renderer.clone();
    let color_at = Rc::new(move |value| at.get_color_at_position(value).unwrap_or(GRADIENT[0]));
    Source { space: Space::Gradient, channel: "gradient", slider, renderer, range: 0.0..1.0, color_at }
}

/// The options picked, shared with the pickers' handlers.
struct Picked {
    space: Cell<Space>,
    /// The channel picked in each space, in [`Space::ALL`] order.
    channels: Vec<Cell<&'static str>>,
    strategy: Cell<SliderInputStrategy>,
    thumb: Cell<ThumbConfig>,
}

impl Picked {
    fn space_index(&self) -> usize {
        Space::ALL.iter().position(|s| *s == self.space.get()).unwrap_or(0)
    }
}

/// Design's length overrides, and what the page last bound, so a new length or layout can redraw.
struct Design {
    lengths: Rc<LengthValues>,
    last: RefCell<Option<(Theme, Option<StateSet>)>>,
}

/// The lengths Design overrides, in pixels at actual size: the track from a hairline to twice the large size, the
/// thumb from the builder's smallest to 50px, and the track's end radius from square to round at the largest track.
fn length_options() -> Vec<LengthOption> {
    let sdk = StyleBinding::sdk(COLOR_SLIDER_STYLE).resolve(&[], 1.0);
    let root = |property| sdk.root().number(property);
    let radius = sdk.part(xgpui_luma::style::lss::PartId::new("track")).number("radius");
    let option =
        |label, id, part, property, range, start| LengthOption { label, id, part, property, range, start, bound: None };
    vec![
        option("Thickness", "thickness", "root", "track_thickness", 2.0..68.0, root("track_thickness")),
        option("Thumb", "thumb-size", "root", "thumb_size", 4.0..50.0, root("thumb_size")),
        // Square to round: at most half the track's thickness, whatever Thickness is set to.
        LengthOption {
            bound: Some(Bound { of: "thickness", factor: 0.5 }),
            ..option("Radius", "radius", "track", "radius", 0.0..34.0, radius)
        },
    ]
}

/// The slider template for `source` in `theme`, laid out as picked, with Design's length overrides.
fn template(theme: Theme, source: &Source, picked: &Picked, design: &Design) -> Arc<dyn SliderTemplate> {
    let renderer = source.renderer.clone();
    color_slider_template(Arc::new(RwLock::new(ColorSliderTemplateConfig {
        thumb: picked.thumb.get(),
        renderer: Some(Arc::downgrade(&source.renderer)),
        thumb_painter: Some(Arc::new(move |position| renderer.thumb_painter(position))),
        style: Some(
            StyleBinding::new(COLOR_SLIDER_STYLE, ThemeSource::Fixed(theme)).overrides(design.lengths.overrides()),
        ),
        ..ColorSliderTemplateConfig::default()
    })))
}

/// Give every slider the theme and pinned states last bound, laid out as picked, so switching source keeps the
/// page's look.
fn bind_all(sources: &[Source], picked: &Picked, design: &Design, cx: &mut App) {
    let Some((theme, pinned)) = design.last.borrow().clone() else {
        return;
    };
    for source in sources {
        let template =
            PinnedSliderTemplate { base: template(theme.clone(), source, picked, design), pinned: pinned.clone() };
        source.slider.update(cx, |slider, cx| slider.set_template(Arc::new(template), cx));
        refresh_color_slider(&source.slider, cx);
    }
}

pub(super) struct ColorSliderSurface {
    /// Every live slider; the stage shows the picked space's picked channel.
    sources: Rc<Vec<Source>>,
    picked: Rc<Picked>,
    design: Rc<Design>,
    /// Radix toggle groups: the space, each space's channels (none for the gradient), the gradient's interpolation,
    /// and the layout: orientation, thumb shape and thumb position.
    space_picker: ControlGroup<ControlGroupItem>,
    channel_pickers: Vec<Option<ControlGroup<ControlGroupItem>>>,
    interpolation_picker: ControlGroup<ControlGroupItem>,
    layout_pickers: Vec<ControlGroup<ControlGroupItem>>,
    /// The length override sliders (Design mode).
    lengths: LengthOverrides,
}

impl ColorSliderSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let mut sources = spec_sources(Space::Hsl, Hsl::from_hsla(BASE), cx);
        sources.extend(spec_sources(Space::Hsv, Hsv::from_hsla(BASE), cx));
        sources.extend(spec_sources(Space::Rgb, RgbaSpec::from_hsla(BASE), cx));
        sources.extend(spec_sources(Space::Lab, Lab::from_hsla(BASE), cx));
        sources.extend(spec_sources(Space::Oklch, Oklch::from_hsla(BASE), cx));
        sources.push(gradient_source(cx));
        let sources = Rc::new(sources);
        let channels_of = |space: Space| sources.iter().filter(move |s| s.space == space);
        let picked = Rc::new(Picked {
            space: Cell::new(Space::Hsl),
            channels: Space::ALL
                .iter()
                .map(|&space| Cell::new(channels_of(space).next().map_or("", |s| s.channel)))
                .collect(),
            strategy: Cell::new(SliderInputStrategy::Horizontal),
            thumb: Cell::new(ThumbConfig::default()),
        });
        let options = length_options();
        let values = LengthValues::new(&options);
        let design = Rc::new(Design { lengths: values.clone(), last: RefCell::default() });

        let toggle_group = |id: String, items: Vec<ControlGroupItem>, selected: &str, cx: &mut Context<ControlSide>| {
            xgpui_luma_look_radix::control_group_builder(look.as_ref(), id, xgpui_luma_look_radix::RadixSize::One)
                .horizontal()
                .single_required()
                .items(items)
                .selected_ids([selected.to_string()])
                .spawn(cx)
        };
        let items = |options: &[(&'static str, &'static str)]| {
            options.iter().map(|&(id, label)| ControlGroupItem::new(id).label(label)).collect::<Vec<_>>()
        };
        let space_picker = toggle_group(
            "workshop-surface-color-slider-space".into(),
            items(&Space::ALL.map(|s| (s.id(), s.label()))),
            Space::Hsl.id(),
            cx,
        );
        let shared = picked.clone();
        cx.subscribe(&space_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let Some(space) = picked_id(event).and_then(|id| Space::ALL.into_iter().find(|s| s.id() == id)) {
                shared.space.set(space);
                // The stage shows the space's slider.
                cx.notify();
            }
        })
        .detach();

        let channel_pickers = Space::ALL
            .iter()
            .enumerate()
            .map(|(index, &space)| {
                let channels: Vec<(&'static str, &'static str)> =
                    channels_of(space).map(|s| (s.channel, channel_label(s.channel))).collect();
                if space == Space::Gradient {
                    return None;
                }
                let picker = toggle_group(
                    format!("workshop-surface-color-slider-{}-channel", space.id()),
                    items(&channels),
                    channels[0].0,
                    cx,
                );
                let shared = picked.clone();
                cx.subscribe(&picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
                    if let Some(channel) = picked_id(event).and_then(|id| channels.iter().find(|(c, _)| *c == id)) {
                        shared.channels[index].set(channel.0);
                        cx.notify();
                    }
                })
                .detach();
                Some(picker)
            })
            .collect();

        let mut layout_pickers = Vec::new();
        // Interpolation: how a gradient slider blends its stops. A channel slider samples its channel through its own
        // space, so the option shows only for the gradient.
        let interpolation_picker = toggle_group(
            "workshop-surface-color-slider-interpolation".into(),
            items(&INTERPOLATIONS.map(|(_, id, label)| (id, label))),
            INTERPOLATIONS[0].1,
            cx,
        );
        let shared_sources = sources.clone();
        cx.subscribe(&interpolation_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let Some(&(blend, ..)) = picked_id(event).and_then(|id| INTERPOLATIONS.iter().find(|(_, i, _)| *i == id))
            {
                for source in shared_sources.iter() {
                    source.renderer.set_context(xgpui_luma_color::color_slider::ColorSliderTrackContext {
                        interpolation: blend,
                        ..source.renderer.context()
                    });
                    refresh_color_slider(&source.slider, cx);
                }
                cx.notify();
            }
        })
        .detach();
        // Orientation: every slider takes the new input and lays out along it.
        let orientation = toggle_group(
            "workshop-surface-color-slider-orientation".into(),
            items(&ORIENTATIONS.map(|(_, id, label)| (id, label))),
            ORIENTATIONS[0].1,
            cx,
        );
        let (shared_sources, shared) = (sources.clone(), picked.clone());
        cx.subscribe(&orientation, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let Some(&(strategy, ..)) =
                picked_id(event).and_then(|id| ORIENTATIONS.iter().find(|(_, o, _)| *o == id))
            {
                shared.strategy.set(strategy);
                for source in shared_sources.iter() {
                    source.slider.update(cx, |slider, cx| slider.set_strategy(strategy, cx));
                }
                // The stage gives the slider its length on the new axis.
                cx.notify();
            }
        })
        .detach();
        layout_pickers.push(orientation);
        // Thumb shape and position: the templates lay the thumb out again.
        type SetThumb = fn(&mut ThumbConfig, &str) -> bool;
        type ThumbOption = (&'static str, Vec<(&'static str, &'static str)>, SetThumb);
        let thumb_options: [ThumbOption; 2] = [
            ("shape", SHAPES.map(|(_, id, label)| (id, label)).to_vec(), |thumb, id| {
                SHAPES.iter().find(|(_, s, _)| *s == id).map(|&(shape, ..)| thumb.shape = shape).is_some()
            }),
            ("position", POSITIONS.map(|(_, id, label)| (id, label)).to_vec(), |thumb, id| {
                POSITIONS
                    .iter()
                    .find(|(_, p, _)| *p == id)
                    .map(|&(position, ..)| thumb.position = position)
                    .is_some()
            }),
        ];
        for (option, choices, set) in thumb_options {
            let picker = toggle_group(
                format!("workshop-surface-color-slider-thumb-{option}"),
                items(&choices),
                choices[0].0,
                cx,
            );
            let (shared_sources, shared, shared_design) = (sources.clone(), picked.clone(), design.clone());
            cx.subscribe(&picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
                let mut thumb = shared.thumb.get();
                if let Some(id) = picked_id(event)
                    && set(&mut thumb, id)
                {
                    shared.thumb.set(thumb);
                    bind_all(&shared_sources, &shared, &shared_design, cx);
                    cx.notify();
                }
            })
            .detach();
            layout_pickers.push(picker);
        }

        let (shared_sources, shared, shared_design) = (sources.clone(), picked.clone(), design.clone());
        let lengths = LengthOverrides::new(
            look.as_ref(),
            "workshop-surface-color-slider",
            options,
            values,
            Rc::new(move |cx: &mut App| bind_all(&shared_sources, &shared, &shared_design, cx)),
            cx,
        );
        Box::new(Self {
            sources,
            picked,
            design,
            space_picker,
            channel_pickers,
            interpolation_picker,
            layout_pickers,
            lengths,
        })
    }

    /// The slider the stage shows: the picked space's picked channel.
    fn shown(&self) -> &Source {
        let (space, channel) = (self.picked.space.get(), self.picked.channels[self.picked.space_index()].get());
        self.sources.iter().find(|s| s.space == space && s.channel == channel).unwrap_or(&self.sources[0])
    }

    fn horizontal(&self) -> bool {
        self.picked.strategy.get() == SliderInputStrategy::Horizontal
    }

    /// The live slider the stage shows, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn slider(&self) -> Slider {
        self.shown().slider.clone()
    }

    /// The space picker, the picked space's channel picker, and the orientation, thumb shape and thumb position
    /// pickers, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn pickers(&self) -> Vec<ControlGroup<ControlGroupItem>> {
        let channel = self.channel_pickers[self.picked.space_index()].clone();
        std::iter::once(self.space_picker.clone())
            .chain(channel)
            .chain(self.layout_pickers.iter().cloned())
            .collect()
    }

    /// The gradient's interpolation picker, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn interpolation_picker(&self) -> ControlGroup<ControlGroupItem> {
        self.interpolation_picker.clone()
    }

    /// The length override sliders, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn length_sliders(&self) -> Vec<Slider> {
        self.lengths.sliders()
    }
}

/// A channel's label: its name, capitalized (`chroma` → `Chroma`, `a` → `A`).
fn channel_label(name: &'static str) -> &'static str {
    match name {
        "hue" => "Hue",
        "saturation" => "Saturation",
        "lightness" => "Lightness",
        "value" => "Value",
        "red" => "Red",
        "green" => "Green",
        "blue" => "Blue",
        "chroma" => "Chroma",
        "alpha" => "Alpha",
        "a" => "a*",
        "b" => "b*",
        other => other,
    }
}

impl SurfaceControl for ColorSliderSurface {
    fn title(&self) -> &'static str {
        "Color Slider"
    }

    fn view(&self) -> AnyView {
        self.shown().slider.clone().into()
    }

    /// A slider fills the length it is given: the stage gives one along its axis, and the edge handle resizes it.
    fn stage_width(&self) -> Option<f32> {
        self.horizontal().then_some(STAGE_LENGTH)
    }

    fn stage_height(&self) -> Option<f32> {
        (!self.horizontal()).then_some(STAGE_LENGTH)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        *self.design.last.borrow_mut() = Some((theme, pinned.cloned()));
        bind_all(&self.sources, &self.picked, &self.design, cx);
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        for source in self.sources.iter() {
            source.slider.update(cx, |slider, cx| slider.set_enabled(enabled, cx));
        }
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let mut subscriptions = self.sources.iter().map(|source| {
            cx.subscribe(&source.slider, move |side: &mut ControlSide, _, event: &SliderEvent, cx| {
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
        let first = subscriptions.next().expect("live sliders");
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
        let source = self.shown();
        let thumb = ThumbId::next();
        let preview = source.renderer.get_color_at_position(CELL_POSITION);
        let thumbs = [SliderThumbValue { id: thumb, position: CELL_POSITION, preview, role: SliderThumbRole::Value }];
        let range = source.range.clone().into();
        let strategy = self.picked.strategy.get();
        let model = SliderRenderModel {
            id: &id,
            strategy,
            orientation: strategy.orientation(),
            presentation: TrackPresentation::Fill,
            range,
            step: 0.01,
            thumbs: &thumbs,
            track_segments: build_track_segments(TrackPresentation::Fill, CELL_POSITION, &[], range),
            reversed: false,
            wrapping: false,
            enabled: !states.has("disabled"),
            corner_radius: None,
            thumb_radius: None,
            thumb_policy: SliderThumbPolicy::default(),
            active_thumb_id: None,
            state: pinned_state(states),
            domain_track: Some(source.renderer.clone()),
        };
        let horizontal = self.horizontal();
        div()
            .when(horizontal, |cell| cell.w(px(CELL_LENGTH)))
            .when(!horizontal, |cell| cell.h(px(CELL_LENGTH)))
            .child(template(theme.clone(), source, &self.picked, &self.design).render(
                &model,
                inert_handlers(),
                thumb,
                window,
                cx,
            ))
            .into_any_element()
    }

    /// The slider's color: a swatch and its HSL (with alpha when translucent).
    fn readout(&self, cx: &App) -> Option<AnyElement> {
        let source = self.shown();
        Some(color_readout((source.color_at)(source.slider.read(cx).value())))
    }

    /// The color source (space, then its channel or, for the gradient, its interpolation, with a `*` to their right;
    /// see [`Self::footnote`]), then the orientation, thumb shape and thumb position.
    fn options(&self) -> Option<AnyElement> {
        let channel = self.channel_pickers[self.picked.space_index()].clone();
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(6.))
                        .child(self.space_picker.clone())
                        .children(channel)
                        .when(self.picked.space.get() == Space::Gradient, |source| {
                            source.child(self.interpolation_picker.clone())
                        })
                        .child("*"),
                )
                .children(self.layout_pickers.iter().cloned())
                .into_any_element(),
        )
    }

    /// The track's thickness and end radius, and the thumb's size, over the `.lss` values.
    fn design_options(&self) -> Option<AnyElement> {
        Some(self.lengths.view())
    }

    fn footnote(&self) -> Option<SharedString> {
        Some(CUSTOM_NOTE.into())
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{TestAppContext, hsla};

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    /// The page draws a slider per space and channel (alpha included) and the gradient, with a readout; the options
    /// switch the source, interpolation, orientation and thumb layout; Design's overrides size the track and thumb,
    /// scaled by the zoom; the State matrix shows the thumb's and track's states.
    #[test]
    fn the_color_slider_page_switches_sources_layouts_and_sizes() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "color-slider");
        let side = cx.update(|_, cx| page.read(cx).side());
        let surface = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider");
                (surface.slider(), surface.pickers())
            })
        };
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
        let control =
            |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-surface-control").expect("the slider");
        assert_eq!(control(cx).size.width, px(STAGE_LENGTH), "the stage gives the slider its length");
        assert!(cx.debug_bounds("workshop-surface-readout").is_some(), "Test mode shows the readout");
        assert!(cx.debug_bounds("workshop-surface-footnote").is_some(), "the custom source is noted");

        // Every space's channels, alpha included, and the gradient.
        let mut names = |space| {
            cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider");
                surface.sources.iter().filter(|s| s.space == space).map(|s| s.channel).collect::<Vec<_>>()
            })
        };
        assert_eq!(names(Space::Oklch), ["lightness", "chroma", "hue", "alpha"]);
        assert_eq!(names(Space::Gradient), ["gradient"]);
        let (hue, pickers) = surface(cx);
        choose(&pickers[0], "oklch", cx);
        let (_, pickers) = surface(cx);
        choose(&pickers[1], "chroma", cx);
        let (chroma, pickers) = surface(cx);
        assert_ne!(chroma.entity_id(), hue.entity_id(), "the stage shows OKLCH chroma");
        // A press on the track sets the value where it lands (the control measures the track on both axes).
        let press = |fraction: (f32, f32), cx: &mut gpui::VisualTestContext| {
            let track = cx.debug_bounds("workshop-color-slider-oklch-chroma-track").expect("the track");
            let at = gpui::point(
                track.origin.x + track.size.width * fraction.0,
                track.origin.y + track.size.height * fraction.1,
            );
            cx.simulate_event(gpui::MouseDownEvent {
                position: at,
                button: gpui::MouseButton::Left,
                click_count: 1,
                ..Default::default()
            });
            cx.simulate_event(gpui::MouseUpEvent {
                position: at,
                button: gpui::MouseButton::Left,
                click_count: 1,
                ..Default::default()
            });
            cx.run_until_parked();
            cx.update(|_, cx| {
                let slider = chroma.read(cx);
                let range = slider.range();
                (slider.value() - range.start) / (range.end - range.start)
            })
        };
        for fraction in [0.1, 0.5, 0.9] {
            let value = press((fraction, 0.5), cx);
            assert!((value - fraction).abs() < 0.05, "a horizontal press at {fraction} sets {value}");
        }
        // Orientation: the stage gives a vertical slider its height, and the track fills it.
        choose(&pickers[2], "vertical", cx);
        assert_eq!(control(cx).size.height, px(STAGE_LENGTH), "a vertical slider gets the stage's height");
        let track = cx.debug_bounds("workshop-color-slider-oklch-chroma-track").expect("the vertical track");
        assert_eq!(track.size.height, px(STAGE_LENGTH), "the vertical track fills the stage's height: {track:?}");
        cx.update(|_, cx| assert_eq!(chroma.read(cx).strategy(), SliderInputStrategy::Vertical));
        // Vertical: the top is the largest value, and the thumb is drawn where the pointer pressed.
        for fraction in [0.1, 0.5, 0.9] {
            let value = press((0.5, fraction), cx);
            assert!((value - (1. - fraction)).abs() < 0.05, "a vertical press at {fraction} from the top sets {value}");
            let (track, thumb) = (
                cx.debug_bounds("workshop-color-slider-oklch-chroma-track").expect("the track"),
                cx.debug_bounds("workshop-color-slider-oklch-chroma-thumb").expect("the thumb"),
            );
            let drawn = (thumb.center().y - track.origin.y) / track.size.height;
            assert!(
                (drawn - fraction).abs() < 0.08,
                "pressed at {fraction} from the top, the thumb is drawn at {drawn}"
            );
        }
        choose(&pickers[3], "bar", cx);
        choose(&pickers[4], "edge", cx);
        choose(&pickers[2], "horizontal", cx);

        // The gradient blends its stops the picked way.
        choose(&pickers[0], "gradient", cx);
        let interpolation = cx.update(|_, cx| {
            side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider").interpolation_picker()
        });
        choose(&interpolation, "lab", cx);
        cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider");
            assert_eq!(surface.shown().renderer.context().interpolation, ColorInterpolation::Lab);
        });
        choose(&pickers[0], "hsl", cx);

        // Every slider's readout is the color its thumb shows on the track (a hue track is not red end to end). The
        // track blends 32 samples of the channel in RGB, so a channel that bends or clips at the sRGB gamut's edge
        // differs a little between samples.
        cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider");
            for source in surface.sources.iter() {
                let value = source.slider.read(cx).value();
                let position = (value - source.range.start) / (source.range.end - source.range.start);
                let (thumb, readout) = (
                    source.renderer.get_color_at_position(position).expect("a thumb color").to_rgb(),
                    (source.color_at)(value).to_rgb(),
                );
                let apart =
                    (thumb.r - readout.r).abs().max((thumb.g - readout.g).abs()).max((thumb.b - readout.b).abs());
                assert!(apart < 0.05, "{:?} {}: thumb {thumb:?} vs readout {readout:?}", source.space, source.channel);
            }
        });

        // Design's overrides size the track and thumb; the slider is as tall as the larger, scaled by the zoom.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        let sliders = cx
            .update(|_, cx| side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider").length_sliders());
        for (slider, value) in sliders.iter().zip([40., 24.]) {
            slider.update(cx, |_, cx| cx.emit(SliderEvent::Change { thumb_id: ThumbId::next(), value }));
        }
        cx.run_until_parked();
        assert_eq!(control(cx).size.height, px(40.), "the track's 40px sets the slider's height");
        // Radius runs from square to round: at most half the thickness, and still round until it moves.
        let radius = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let slider = sliders[2].read(cx);
                (slider.range().end, slider.value())
            })
        };
        assert_eq!(radius(cx), (20., 20.), "Radius follows the 40px track");
        // The radius override squares the track's ends, and the colors inside are painted with it too.
        sliders[2].update(cx, |_, cx| cx.emit(SliderEvent::Change { thumb_id: ThumbId::next(), value: 4. }));
        cx.run_until_parked();
        let painted = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider");
                surface.shown().renderer.track_radius()
            })
        };
        assert_eq!(painted(cx), Some(px(4.)), "the colors are painted with the overridden radius");
        side.update(cx, |side, cx| side.zoom_to(2., cx));
        cx.run_until_parked();
        assert_eq!(control(cx).size.height, px(80.), "the override scales with the zoom");
        assert_eq!(painted(cx), Some(px(8.)), "so does the radius");
        side.update(cx, |side, cx| side.zoom_to(1., cx));
        cx.run_until_parked();
        // A thinner track caps the radius: it comes down to half the new thickness.
        sliders[0].update(cx, |_, cx| cx.emit(SliderEvent::Change { thumb_id: ThumbId::next(), value: 6. }));
        cx.run_until_parked();
        assert_eq!(radius(cx), (3., 3.), "Radius is capped by the 6px track");
        assert_eq!(painted(cx), Some(px(3.)), "and the colors are painted with the capped radius");

        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        for state in [":hover", ":pressed", ":disabled"] {
            assert!(columns.iter().any(|c| c == state), "the matrix shows {state}: {columns:?}");
        }
        assert!(rows.iter().any(|r| r.contains("focused")), "the matrix shows :focused: {rows:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw sliders");
    }

    #[test]
    fn readouts_include_alpha_when_translucent() {
        use super::super::color_exposition_common::hsl_text;
        assert_eq!(hsl_text(hsla(210. / 360., 1., 0.5, 1.)), "hsl(210°, 100%, 50%)");
        assert_eq!(hsl_text(hsla(210. / 360., 1., 0.5, 0.4)), "hsl(210°, 100%, 50% / 40%)");
    }
}

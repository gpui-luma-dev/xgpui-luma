//! The color slider on the design surface page (issue #545). Its sizes and chrome come from `color_slider.lss`: the
//! track's thickness and edge, the blocked-range overlay, the disabled wash, and the thumb's size and rings (which
//! answer hover, press and focus), so the stage zoom scales all of it. The options pick what the slider picks (a
//! color space's channel, alpha included, or a two-color gradient), how its track blends (RGB, HSL or Lab), and
//! the builder's layout choices: orientation, thumb shape and whether the thumb reaches the track's ends. The color
//! source is the slider's data, set on its builder, so the page marks it custom.

use crate::language::MessageFn;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use gpui::{Entity, AnyElement, AnyView, App, Context, Hsla, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::color::gpui_bridge::from_hsla;
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::selector::{Selector, SelectorEvent, SelectorItem};
use xgpui_luma::controls::slider::{
    DomainTrackRenderer, Slider, SliderEvent, SliderInputStrategy, SliderRenderModel, SliderTemplate,
    SliderThumbPolicy, SliderThumbRole, SliderThumbValue, ThumbId, TrackPresentation, build_track_segments,
};
use xgpui_luma::style::lss::{InlinePosition, Theme};
use xgpui_luma_l10n::L10nExt;
use xgpui_luma::style::{PartRead, StyleBinding, ThemeSource};
use xgpui_luma_color::color_slider::color_spec::{Hsl, Hsv, Lab, RgbaSpec};
use xgpui_luma_color::color_slider::types::{ThumbConfig, ThumbPosition};
use xgpui_luma_color::color_slider::{
    COLOR_SLIDER_STYLE, ColorInterpolation, ColorSliderBuilder, ColorSliderDomainRenderer, ColorSliderTemplateConfig,
    ColorSpecification, Oklch, ThumbShape, color_slider_template,
};

use crate::lab_controls::{Choice, labels};
use super::choice_labels::{POSITIONS as MINIMUM_POSITIONS, localized_choice, messages::*};
use crate::language;
use xgpui_luma::infra::label::UiText;
use super::color_exposition_common::{channel_label, channel_value, color_readout, picked_id, refresh_color_slider};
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
}

/// The backgrounds the selector offers: each color space's channel sliders, and the gradient blended through each
/// interpolation. The interpolation is `Some` only for a gradient.
const BACKGROUNDS: [(Space, Option<ColorInterpolation>, &str, &str); 8] = [
    (Space::Hsl, None, "hsl", "HSL"),
    (Space::Hsv, None, "hsv", "HSV"),
    (Space::Rgb, None, "rgb", "RGB"),
    (Space::Lab, None, "lab", "Lab"),
    (Space::Oklch, None, "oklch", "OKLCH"),
    (Space::Gradient, Some(ColorInterpolation::Rgb), "gradient-rgb", "RGB"),
    (Space::Gradient, Some(ColorInterpolation::Hsl), "gradient-hsl", "HSL"),
    (Space::Gradient, Some(ColorInterpolation::Lab), "gradient-lab", "Lab"),
];
const ORIENTATIONS: [(SliderInputStrategy, &str, MessageFn); 2] = [
    (SliderInputStrategy::Horizontal, "horizontal", msg_wsc_horizontal),
    (SliderInputStrategy::Vertical, "vertical", msg_wsc_vertical),
];
const SHAPES: [(ThumbShape, &str, MessageFn); 3] = [
    (ThumbShape::Circle, "circle", msg_wsc_circle),
    (ThumbShape::Square, "square", msg_wsc_square),
    (ThumbShape::Bar, "bar", msg_wsc_bar),
];
const POSITIONS: [(ThumbPosition, &str, MessageFn); 2] = [
    (ThumbPosition::InsideSlider, "inside", msg_wsc_inside),
    (ThumbPosition::EdgeToEdge, "edge", msg_wsc_edge_to_edge),
];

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
            let max = channel.max;
            let slider = builder
                .aria_label(channel_label(name))
                .value_text(move |value| channel_value(name, max, value))
                .spawn(cx);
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
fn gradient_source(multi: bool, cx: &mut Context<ControlSide>) -> Source {
    let builder = ColorSliderBuilder::gradient(
        if multi {
            "workshop-color-slider-stops"
        } else {
            "workshop-color-slider-gradient"
        },
        0.5,
        GRADIENT.into_iter().map(from_hsla).collect(),
    )
    .expect("two valid gradient colors")
    .value_text(|value| msg_slider_percent((value * 100.).round()));
    let (channel, builder) = if multi {
        (
            "stops",
            builder
                .multi_stop()
                .aria_label(msg_color_stops())
                .thumb_label(|index| msg_color_stop(index + 1))
                .thumb_values([(0.2, None), (0.8, None)]),
        )
    } else {
        ("gradient", builder.aria_label(msg_color_gradient()))
    };
    let renderer = builder.domain_renderer();
    let slider = builder.spawn(cx);
    let at = renderer.clone();
    let color_at = Rc::new(move |value| at.get_color_at_position(value).unwrap_or(GRADIENT[0]));
    Source { space: Space::Gradient, channel, slider, renderer, range: 0.0..1.0, color_at }
}

/// The options picked, shared with the pickers' handlers.
struct Picked {
    space: Cell<Space>,
    /// The channel picked in each space, in [`Space::ALL`] order.
    channels: Vec<Cell<&'static str>>,
    strategy: Cell<SliderInputStrategy>,
    reversed: Cell<bool>,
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
        option(msg_wsc_thickness, "thickness", "root", "track_thickness", 2.0..68.0, root("track_thickness")),
        option(msg_wsc_thumb, "thumb-size", "root", "thumb_size", 4.0..50.0, root("thumb_size")),
        // Square to round: at most half the track's thickness, whatever Thickness is set to.
        LengthOption {
            bound: Some(Bound { of: "thickness", factor: 0.5 }),
            ..option(msg_wsc_radius, "radius", "track", "radius", 0.0..34.0, radius)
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
    /// The background selector: a color space, or the gradient blended in one of the interpolation spaces.
    background: Entity<Selector>,
    reversal: Choice,
    minimum: Choice,
    /// Each space's channels or gradient modes, followed by orientation, thumb shape
    /// and thumb position.
    channel_pickers: Vec<ControlGroup<ControlGroupItem>>,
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
        sources.extend([gradient_source(false, cx), gradient_source(true, cx)]);
        let sources = Rc::new(sources);
        let channels_of = |space: Space| sources.iter().filter(move |s| s.space == space);
        let picked = Rc::new(Picked {
            space: Cell::new(Space::Hsl),
            channels: Space::ALL
                .iter()
                .map(|&space| Cell::new(channels_of(space).next().map_or("", |s| s.channel)))
                .collect(),
            strategy: Cell::new(SliderInputStrategy::Horizontal),
            reversed: Cell::new(false),
            thumb: Cell::new(ThumbConfig::default()),
        });
        let (shared, shared_sources) = (picked.clone(), sources.clone());
        let reversal = localized_choice(
            "color-slider-reversal",
            msg_wsc_reversed,
            look,
            [msg_wsc_no, msg_wsc_yes],
            0,
            cx,
            move |_, index, cx| {
                shared.reversed.set(index == 1);
                for source in shared_sources.iter() {
                    source.slider.update(cx, |slider, cx| slider.set_reversed(index == 1, cx));
                }
                cx.notify();
            },
        );
        let minimum = Choice::new(
            "color-slider-minimum",
            language::text(msg_wsc_minimum_position),
            look,
            labels(&MINIMUM_POSITIONS),
            1,
            cx,
            |side, index, cx| {
                side.set_root_property("minimum_position", MINIMUM_POSITIONS[index], cx);
            },
        );
        let options = length_options();
        let values = LengthValues::new(&options);
        let design = Rc::new(Design { lengths: values.clone(), last: RefCell::default() });

        let toggle_group =
            |id: String, name: UiText, items: Vec<ControlGroupItem>, selected: &str, cx: &mut Context<ControlSide>| {
                crate::lab_controls::toggle_group(look.as_ref(), id)
                    .vertical()
                    .single_required()
                    .aria_label(name)
                    .items(items)
                    .selected_ids([selected.to_string()])
                    .spawn(cx)
            };
        let items = |options: &[(&'static str, MessageFn)]| {
            options
                .iter()
                .map(|&(id, label)| ControlGroupItem::new(id).label(language::text(label)))
                .collect::<Vec<_>>()
        };
        let background =
            xgpui_luma::controls::selector::SelectorBuilder::new("workshop-surface-color-slider-background")
                .template(look.selector_template())
                .aria_label(language::text(msg_wsc_background))
                .placeholder(language::text(msg_wsc_background))
                .items(BACKGROUNDS.iter().map(|&(space, _, id, label)| {
                    let item = SelectorItem::new(id);
                    if space == Space::Gradient {
                        item.label(msg_color_blend(label))
                    } else {
                        item.label(label)
                    }
                }))
                .selected_id(BACKGROUNDS[0].2)
                .spawn(cx);
        let (shared, shared_sources) = (picked.clone(), sources.clone());
        cx.subscribe(&background, move |_: &mut ControlSide, _, event: &SelectorEvent, cx| {
            let SelectorEvent::SelectionChanged { item_id, .. } = event else {
                return;
            };
            let Some(&(space, blend, ..)) = BACKGROUNDS.iter().find(|(.., id, _)| *id == item_id.as_ref()) else {
                return;
            };
            shared.space.set(space);
            // A gradient blends its stops the picked way; a channel slider samples through its own space.
            if let Some(blend) = blend {
                for source in shared_sources.iter() {
                    source.renderer.set_context(xgpui_luma_color::color_slider::ColorSliderTrackContext {
                        interpolation: blend,
                        ..source.renderer.context()
                    });
                    refresh_color_slider(&source.slider, cx);
                }
            }
            // The stage shows the picked background's slider.
            cx.notify();
        })
        .detach();

        let channel_pickers = Space::ALL
            .iter()
            .enumerate()
            .map(|(index, &space)| {
                let channels: Vec<_> = channels_of(space).map(|s| s.channel).collect();
                let picker = toggle_group(
                    format!("workshop-surface-color-slider-{}-channel", space.id()),
                    language::text(msg_wsc_channel),
                    channels.iter().map(|&name| ControlGroupItem::new(name).label(channel_label(name))).collect(),
                    channels[0],
                    cx,
                );
                let shared = picked.clone();
                cx.subscribe(&picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
                    if let Some(channel) = picked_id(event).and_then(|id| channels.iter().copied().find(|c| *c == id)) {
                        shared.channels[index].set(channel);
                        cx.notify();
                    }
                })
                .detach();
                picker
            })
            .collect();

        let mut layout_pickers = Vec::new();
        // Orientation: every slider takes the new input and lays out along it.
        let orientation = toggle_group(
            "workshop-surface-color-slider-orientation".into(),
            language::text(msg_wsc_orientation),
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
        type ThumbOption = (&'static str, UiText, Vec<(&'static str, MessageFn)>, SetThumb);
        let thumb_options: [ThumbOption; 2] = [
            (
                "shape",
                language::text(msg_wsc_thumb_shape),
                SHAPES.map(|(_, id, label)| (id, label)).to_vec(),
                |thumb, id| SHAPES.iter().find(|(_, s, _)| *s == id).map(|&(shape, ..)| thumb.shape = shape).is_some(),
            ),
            (
                "position",
                language::text(msg_wsc_thumb_position),
                POSITIONS.map(|(_, id, label)| (id, label)).to_vec(),
                |thumb, id| {
                    POSITIONS
                        .iter()
                        .find(|(_, p, _)| *p == id)
                        .map(|&(position, ..)| thumb.position = position)
                        .is_some()
                },
            ),
        ];
        for (option, name, choices, set) in thumb_options {
            let picker = toggle_group(
                format!("workshop-surface-color-slider-thumb-{option}"),
                name,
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
            background,
            reversal,
            minimum,
            channel_pickers,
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

    /// The picked space's channel picker, and the orientation, thumb shape and thumb position pickers, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn pickers(&self) -> Vec<ControlGroup<ControlGroupItem>> {
        let channel = self.channel_pickers[self.picked.space_index()].clone();
        std::iter::once(channel).chain(self.layout_pickers.iter().cloned()).collect()
    }

    /// The background selector, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn background(&self) -> Entity<Selector> {
        self.background.clone()
    }

    /// The length override sliders, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn length_sliders(&self) -> Vec<Slider> {
        self.lengths.sliders()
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
                let state = match event {
                    SliderEvent::FocusChanged { focused } => Some(("focused", *focused)),
                    SliderEvent::HoverChanged { hovered } => Some(("hover", *hovered)),
                    SliderEvent::DragStarted { .. } => Some(("pressed", true)),
                    SliderEvent::DragEnded { .. } | SliderEvent::Commit { .. } => Some(("pressed", false)),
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
        let multi = source.channel == "stops";
        let positions: &[f32] = if multi { &[0.2, 0.8] } else { &[CELL_POSITION] };
        let thumbs: Vec<_> = positions
            .iter()
            .map(|&position| SliderThumbValue {
                id: ThumbId::next(),
                position,
                preview: source.renderer.get_color_at_position(position),
                role: SliderThumbRole::Value,
            })
            .collect();
        let range = source.range.clone().into();
        let strategy = self.picked.strategy.get();
        let template = template(theme.clone(), source, &self.picked, &self.design);
        let minimum_on_right =
            self.horizontal() && template.minimum_position(pinned_state(states), cx) == InlinePosition::Right;
        let model = SliderRenderModel {
            id: &id,
            strategy,
            orientation: strategy.orientation(),
            presentation: TrackPresentation::Fill,
            range,
            step: 0.01,
            thumbs: &thumbs,
            track_segments: build_track_segments(TrackPresentation::Fill, CELL_POSITION, &[], range),
            reversed: minimum_on_right ^ self.picked.reversed.get(),
            wrapping: false,
            enabled: !states.has("disabled"),
            corner_radius: None,
            thumb_radius: None,
            thumb_policy: if multi {
                SliderThumbPolicy::multi_stop()
            } else {
                SliderThumbPolicy::default()
            },
            active_thumb_id: None,
            state: pinned_state(states),
            domain_track: Some(source.renderer.clone()),
        };
        let horizontal = self.horizontal();
        div()
            .when(horizontal, |cell| cell.w(px(CELL_LENGTH)))
            .when(!horizontal, |cell| cell.h(px(CELL_LENGTH)))
            .child(template.render(&model, inert_handlers(), thumbs[0].id, window, cx))
            .into_any_element()
    }

    /// The slider's color: a swatch and its HSL (with alpha when translucent).
    fn readout(&self, cx: &App) -> Option<AnyElement> {
        let source = self.shown();
        let slider = source.slider.read(cx);
        let id = slider.active_thumb_id().unwrap_or_else(|| slider.primary_thumb_id());
        let value = slider.thumb_value(id)?;
        let name = if source.channel == "stops" {
            cx.tr_message(msg_color_stop(slider.thumbs().iter().position(|thumb| thumb.id == id)? + 1))
        } else {
            channel_label(source.channel).resolve(cx)
        };
        let text = cx.tr_message(channel_value(source.channel, source.range.end, value));
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(name)
                .child(text)
                .child(color_readout((source.color_at)(value)))
                .into_any_element(),
        )
    }

    /// The color source (the background selector, then its channel, with a `*` to their right; see
    /// [`Self::footnote`]), then the orientation, thumb shape and thumb position.
    fn options(&self) -> Option<AnyElement> {
        let channel = self.channel_pickers[self.picked.space_index()].clone();
        Some(
            super::surface_control::options_column()
                .child(div().w(px(150.)).child(self.background.clone()))
                .child(div().flex().items_start().gap(px(6.)).child(channel).child("*"))
                .child(self.reversal.clone())
                .children(self.layout_pickers.iter().cloned())
                .into_any_element(),
        )
    }

    /// The track's thickness and end radius, and the thumb's size, over the `.lss` values.
    fn design_options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .when(self.horizontal(), |row| row.child(self.minimum.clone()))
                .child(self.lengths.view())
                .into_any_element(),
        )
    }

    fn footnote(&self) -> Option<UiText> {
        Some(language::text(msg_wsc_slider_footnote))
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{Focusable, TestAppContext, hsla};

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    fn choose(picker: &ControlGroup<ControlGroupItem>, id: &'static str, cx: &mut gpui::VisualTestContext) {
        picker.update(cx, |picker, cx| {
            picker.set_selected_ids([id], cx);
            cx.emit(ControlGroupEvent::SelectionChanged {
                item_id: id.into(),
                selected: true,
                selected_ids: vec![id.into()],
            })
        });
        cx.run_until_parked();
    }

    #[test]
    fn language_and_reversal_move_the_thumb_without_changing_alpha() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "color-slider");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (pickers, reversal, minimum) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ColorSliderSurface>().unwrap();
            (surface.pickers(), surface.reversal.clone(), surface.minimum.clone())
        });
        choose(&pickers[0], "alpha", cx);
        let slider = cx.update(|_, cx| side.read(cx).control_as::<ColorSliderSurface>().unwrap().slider());
        slider.update(cx, |slider, cx| slider.set_motion_enabled(false, cx));
        for (locale, reverse, from_right) in [(0, 0, false), (1, 0, true), (1, 1, false), (0, 1, true)] {
            cx.update(|_, cx| {
                slider.update(cx, |slider, cx| slider.set_value(0.25, cx));
                crate::language::set_language(locale, cx);
                reversal.select(reverse, cx);
            });
            cx.run_until_parked();
            let track = cx.debug_bounds("workshop-color-slider-hsl-alpha-track").unwrap();
            let thumb = cx.debug_bounds("workshop-color-slider-hsl-alpha-thumb").unwrap();
            assert_eq!(
                thumb.center().x > track.center().x,
                from_right,
                "locale {locale}, reverse {reverse}, thumb {thumb:?}, track {track:?}"
            );
            cx.update(|_, cx| {
                let slider = slider.read(cx);
                assert_eq!(slider.value(), 0.25);
                assert_eq!(slider.thumbs()[0].preview.unwrap().a, 0.25);
                assert_eq!(channel_label("alpha").resolve(cx).as_ref(), if locale == 0 { "Alpha" } else { "العتامة" });
                assert!(cx.tr_message(channel_value("alpha", 1., 0.25)).contains(if locale == 0 { '%' } else { '٪' }));
            });
            let at = gpui::point(track.left() + track.size.width * 0.25, track.center().y);
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
            cx.update(|_, cx| {
                let slider = slider.read(cx);
                assert!((slider.value() - if from_right { 0.75 } else { 0.25 }).abs() < 0.02);
                assert!((slider.thumbs()[0].preview.unwrap().a - slider.value()).abs() < 0.001);
            });
            cx.simulate_keystrokes("home right");
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(slider.read(cx).value(), if from_right { 0. } else { 0.01 }));
        }
        cx.update(|_, cx| {
            crate::language::set_language(1, cx);
            reversal.select(0, cx);
        });
        choose(&pickers[1], "vertical", cx);
        for (reverse, key) in [(0, "up"), (1, "down")] {
            cx.update(|window, cx| {
                reversal.select(reverse, cx);
                slider.read(cx).focus_handle(cx).focus(window, cx);
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("home");
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(slider.read(cx).value(), 0.01));
        }
        choose(&pickers[1], "horizontal", cx);
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| {
            reversal.select(0, cx);
            minimum.select(2, cx);
        });
        cx.run_until_parked();
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        cx.run_until_parked();
        cx.update(|window, cx| slider.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("home right");
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(slider.read(cx).value(), 0.01, "fixed left in Arabic"));
    }

    #[test]
    fn gradient_stops_keep_their_identity_and_focus_across_languages() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "color-slider");
        let side = cx.update(|_, cx| page.read(cx).side());
        let background = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ColorSliderSurface>().unwrap();
            surface.background()
        });
        background.update(cx, |picker, cx| {
            picker.set_selected_id("gradient-rgb", cx);
            cx.emit(SelectorEvent::SelectionChanged { item_id: "gradient-rgb".into(), label: "Gradient".into() });
        });
        cx.run_until_parked();
        let modes = cx.update(|_, cx| side.read(cx).control_as::<ColorSliderSurface>().unwrap().pickers());
        choose(&modes[0], "stops", cx);
        let slider = cx.update(|_, cx| side.read(cx).control_as::<ColorSliderSurface>().unwrap().slider());
        let (first, second) = cx.update(|window, cx| {
            slider.read(cx).focus_handle(cx).focus(window, cx);
            let thumbs = slider.read(cx).thumbs();
            (thumbs[0].id, thumbs[1].id)
        });
        cx.dispatch_action(xgpui_luma::focus::NextFocus);
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        cx.update(|_, cx| {
            let slider = slider.read(cx);
            assert_eq!(slider.active_thumb_id(), Some(second));
            assert!((slider.thumb_value(first).unwrap() - 0.2).abs() < 0.001);
            assert!((slider.thumb_value(second).unwrap() - 0.79).abs() < 0.001);
        });
        let track = cx.debug_bounds("workshop-color-slider-stops-track").unwrap();
        cx.simulate_click(track.center(), Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(slider.read(cx).thumbs().len(), 3);
            crate::language::set_language(0, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("delete");
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(slider.read(cx).thumbs().iter().map(|t| t.id).collect::<Vec<_>>(), [first, second])
        });
    }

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
        let pick_background = |id: &'static str, cx: &mut gpui::VisualTestContext| {
            let background = cx
                .update(|_, cx| side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider").background());
            background
                .update(cx, |_, cx| cx.emit(SelectorEvent::SelectionChanged { item_id: id.into(), label: id.into() }));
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
        assert_eq!(
            names(Space::Rgb),
            ["red", "green", "blue", "alpha"],
            "the RGB background has the red, green and blue sliders"
        );
        assert_eq!(names(Space::Gradient), ["gradient", "stops"]);
        let (hue, _) = surface(cx);
        pick_background("oklch", cx);
        let (_, pickers) = surface(cx);
        choose(&pickers[0], "chroma", cx);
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
        choose(&pickers[1], "vertical", cx);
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
        choose(&pickers[2], "bar", cx);
        choose(&pickers[3], "edge", cx);
        choose(&pickers[1], "horizontal", cx);

        // The gradient blends its stops the picked way.
        pick_background("gradient-lab", cx);
        cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ColorSliderSurface>().expect("a color slider");
            assert_eq!(surface.shown().renderer.context().interpolation, ColorInterpolation::Lab);
        });
        pick_background("hsl", cx);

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
            slider.update(cx, |_, cx| cx.emit(SliderEvent::ValueChanged { thumb_id: ThumbId::next(), value }));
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
        sliders[2].update(cx, |_, cx| cx.emit(SliderEvent::ValueChanged { thumb_id: ThumbId::next(), value: 4. }));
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
        sliders[0].update(cx, |_, cx| cx.emit(SliderEvent::ValueChanged { thumb_id: ThumbId::next(), value: 6. }));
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

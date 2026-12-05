//! The color ring on the design surface page (issue #545). Everything but its colors' content comes from
//! `color_ring.lss`: the ring's size, thickness and two edges, the thumb's size and two rings, and the disabled
//! wash over the ring, so the stage zoom scales all of it. The template reads `focused` (nothing styles it by
//! default) and `disabled`. The options pick how the ring is drawn (raster or vector) and its channel (hue,
//! saturation or lightness); the channel is the ring's data, set on its builder, so the page marks it custom.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use gpui::{AnyElement, AnyView, App, Context, Hsla, SharedString, Subscription, Window, div, hsla, prelude::*, px};
use xgpui_luma::color::gpui_bridge::from_hsla;
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem};
use xgpui_luma::controls::slider::{
    DomainTrackRenderer, Slider, SliderEvent, SliderInputStrategy, SliderRenderModel, SliderThumbPolicy,
    SliderThumbRole, SliderThumbValue, ThumbId, TrackPresentation, build_track_segments,
};
use xgpui_luma::infra::value::ControlRange;
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma_color::ColorSwatch;
use xgpui_luma_color::color_ring::{
    COLOR_RING_STYLE, ColorRingBuilder, ColorRingDomainRenderer, ColorRingRenderer, ColorRingTemplateConfig,
    ColorRingTrackContext, ColorRingTrackDelegate, HueRingDelegate, LightnessRingDelegate, RasterRingDelegate,
    SaturationRingDelegate, color_ring_template, refresh_color_ring, update_ring_delegate,
};
use xgpui_luma_color::style::Size;

use super::pane_type::MONO;
use super::slider_surface::{PinnedSliderTemplate, inert_handlers, pinned_state};
use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The `.lss` states the ring's template reads: `focused` has no rule by default, but a look may style it.
const STATES: [&str; 2] = ["focused", "disabled"];

/// The color the rings pick around: the hue the saturation and lightness rings sweep, and the other channels'
/// values on each ring.
const HUE: f32 = 210.;
const SATURATION: f32 = 1.;
const LIGHTNESS: f32 = 0.5;
/// The saturation ring's HSV value.
const HSV_VALUE: f32 = 1.;
/// Where each State matrix cell's thumb sits (0–1).
const CELL_POSITION: f32 = 0.58;
/// The readout swatch's width.
const READOUT_SWATCH_WIDTH: f32 = 48.;

/// What the footnote says about the `*` beside the channel option.
const CUSTOM_NOTE: &str = "* Custom: the channel is the ring's data, picked on its builder \
    (ColorRingBuilder::hue, ::saturation, ::lightness), not in color_ring.lss.";

/// How the ring is drawn, chosen with the page's renderer option.
const RENDERERS: [(ColorRingRenderer, &str, &str); 2] =
    [(ColorRingRenderer::Raster, "raster", "Raster"), (ColorRingRenderer::Vector, "vector", "Vector")];

/// The channel a ring picks, chosen with the page's channel option.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Channel {
    Hue,
    /// HSV saturation at [`HUE`], mirrored around the ring.
    Saturation,
    /// HSL lightness at [`HUE`], mirrored around the ring.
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

    /// The live ring for this channel, starting at the shared color.
    fn builder(self) -> ColorRingBuilder {
        let id = format!("workshop-color-ring-{}", self.id());
        match self {
            Channel::Hue => ColorRingBuilder::hue(id, HUE, SATURATION, LIGHTNESS),
            Channel::Saturation => ColorRingBuilder::saturation(id, SATURATION, HUE, HSV_VALUE),
            Channel::Lightness => ColorRingBuilder::lightness(id, LIGHTNESS, HUE, SATURATION),
        }
        .size(Size::Small)
    }

    fn range(self) -> ControlRange {
        match self {
            Channel::Hue => (0.0..360.0).into(),
            Channel::Saturation | Channel::Lightness => (0.0..1.0).into(),
        }
    }

    /// The ring's colors, drawn with `renderer`.
    fn delegate(self, renderer: ColorRingRenderer) -> Arc<dyn ColorRingTrackDelegate> {
        match (self, renderer) {
            (Channel::Hue, ColorRingRenderer::Raster) => Arc::new(RasterRingDelegate::hue(SATURATION, LIGHTNESS)),
            (Channel::Hue, ColorRingRenderer::Vector) => {
                Arc::new(HueRingDelegate { saturation: SATURATION, lightness: LIGHTNESS })
            }
            (Channel::Saturation, ColorRingRenderer::Raster) => {
                Arc::new(RasterRingDelegate::saturation(HUE, HSV_VALUE))
            }
            (Channel::Saturation, ColorRingRenderer::Vector) => {
                Arc::new(SaturationRingDelegate { hue: HUE, hsv_value: HSV_VALUE })
            }
            (Channel::Lightness, ColorRingRenderer::Raster) => Arc::new(RasterRingDelegate::lightness(HUE, SATURATION)),
            (Channel::Lightness, ColorRingRenderer::Vector) => {
                Arc::new(LightnessRingDelegate { hue: HUE, saturation: SATURATION })
            }
        }
    }

    /// The color the ring's `value` picks.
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

/// The ring's template for the `color_ring` control in `theme`, drawing `context`.
fn template(
    theme: Theme,
    context: ColorRingTrackContext,
    renderer: &Arc<ColorRingDomainRenderer>,
) -> Arc<dyn xgpui_luma::controls::slider::SliderTemplate> {
    let style = StyleBinding::new(COLOR_RING_STYLE, ThemeSource::Fixed(theme));
    color_ring_template(Arc::new(RwLock::new(ColorRingTemplateConfig {
        context,
        style: Some(style),
        renderer: Some(renderer.clone()),
    })))
}

/// The angular input for `context`'s rotation.
fn strategy(context: &ColorRingTrackContext) -> SliderInputStrategy {
    let (min_angle, max_angle) = context.angle_range();
    SliderInputStrategy::Angular { min_angle, max_angle }
}

/// One live ring: a channel's slider, its renderer and its track context.
struct Ring {
    slider: Slider,
    renderer: Arc<ColorRingDomainRenderer>,
    context: ColorRingTrackContext,
}

/// The options picked, shared with the pickers' handlers.
struct Picked {
    channel: Cell<Channel>,
    renderer: Cell<ColorRingRenderer>,
}

pub(super) struct ColorRingSurface {
    /// One live ring per channel, in [`Channel::ALL`] order; the stage shows the picked one.
    rings: Rc<[Ring; 3]>,
    picked: Rc<Picked>,
    /// The State matrix cells' renderer (the cells are smaller than the live ring).
    cell_renderer: Arc<ColorRingDomainRenderer>,
    /// Radix toggle groups: Raster · Vector, and Hue · Saturation · Lightness.
    renderer_picker: ControlGroup<ControlGroupItem>,
    channel_picker: ControlGroup<ControlGroupItem>,
}

impl ColorRingSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let rings = Rc::new(Channel::ALL.map(|channel| {
            let builder = channel.builder();
            let (renderer, context) = (builder.domain_renderer(), builder.track_context());
            Ring { slider: builder.spawn(cx), renderer, context }
        }));
        let picked =
            Rc::new(Picked { channel: Cell::new(Channel::Hue), renderer: Cell::new(ColorRingRenderer::Raster) });
        let cell_context = ColorRingTrackContext { size: Size::XSmall, ..rings[0].context.clone() };
        let cell_renderer =
            Arc::new(ColorRingDomainRenderer::new(Channel::Hue.delegate(ColorRingRenderer::Raster), cell_context));
        let toggle_group = |id: &'static str, items: Vec<ControlGroupItem>, selected: &'static str, cx: &mut _| {
            xgpui_luma_look_radix::control_group_builder(look.as_ref(), id, xgpui_luma_look_radix::RadixSize::One)
                .horizontal()
                .single_required()
                .items(items)
                .selected_ids([selected])
                .spawn(cx)
        };
        let renderer_picker = toggle_group(
            "workshop-surface-color-ring-renderer",
            RENDERERS.iter().map(|&(_, id, label)| ControlGroupItem::new(id).label(label)).collect(),
            RENDERERS[0].1,
            cx,
        );
        let channel_picker = toggle_group(
            "workshop-surface-color-ring-channel",
            Channel::ALL.iter().map(|c| ControlGroupItem::new(c.id()).label(c.label())).collect(),
            Channel::Hue.id(),
            cx,
        );

        let (shared_rings, shared_picked, cells) = (rings.clone(), picked.clone(), cell_renderer.clone());
        cx.subscribe(&renderer_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let Some(&(renderer, ..)) =
                picked_id(event).and_then(|id| RENDERERS.iter().find(|(_, rid, _)| *rid == id))
            {
                shared_picked.renderer.set(renderer);
                for (channel, ring) in Channel::ALL.into_iter().zip(shared_rings.iter()) {
                    update_ring_delegate(&ring.renderer, channel.delegate(renderer), ring.context.clone());
                    refresh_color_ring(&ring.slider, cx);
                }
                cells.set_delegate(shared_picked.channel.get().delegate(renderer));
                cx.notify();
            }
        })
        .detach();
        let (shared_picked, cells) = (picked.clone(), cell_renderer.clone());
        cx.subscribe(&channel_picker, move |_: &mut ControlSide, _, event: &ControlGroupEvent, cx| {
            if let Some(channel) = picked_id(event).and_then(|id| Channel::ALL.into_iter().find(|c| c.id() == id)) {
                shared_picked.channel.set(channel);
                cells.set_delegate(channel.delegate(shared_picked.renderer.get()));
                // The stage shows the channel's ring.
                cx.notify();
            }
        })
        .detach();
        Box::new(Self { rings, picked, cell_renderer, renderer_picker, channel_picker })
    }

    /// The ring the stage shows.
    fn ring(&self) -> &Ring {
        let channel = self.picked.channel.get();
        &self.rings[Channel::ALL.iter().position(|c| *c == channel).unwrap_or(0)]
    }

    /// The live ring the stage shows, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn slider(&self) -> Slider {
        self.ring().slider.clone()
    }

    /// The renderer and channel options, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn pickers(&self) -> [ControlGroup<ControlGroupItem>; 2] {
        [self.renderer_picker.clone(), self.channel_picker.clone()]
    }
}

/// The id a single-choice toggle group's change picks.
fn picked_id(event: &ControlGroupEvent) -> Option<&str> {
    match event {
        ControlGroupEvent::Change { selected_ids, .. } => selected_ids.first().map(|id| id.as_ref()),
        _ => None,
    }
}

impl SurfaceControl for ColorRingSurface {
    fn title(&self) -> &'static str {
        "Color Ring"
    }

    fn view(&self) -> AnyView {
        self.ring().slider.clone().into()
    }

    /// Every channel's ring takes the theme, so switching channel keeps the page's look and pinned states.
    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        for ring in self.rings.iter() {
            let template = PinnedSliderTemplate {
                base: template(theme.clone(), ring.context.clone(), &ring.renderer),
                pinned: pinned.cloned(),
            };
            ring.slider.update(cx, |slider, cx| slider.set_template(Arc::new(template), cx));
            refresh_color_ring(&ring.slider, cx);
        }
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        for ring in self.rings.iter() {
            ring.slider.update(cx, |slider, cx| slider.set_enabled(enabled, cx));
        }
    }

    fn template_states(&self) -> Vec<&'static str> {
        STATES.to_vec()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let mut subscriptions = self.rings.iter().map(|ring| {
            cx.subscribe(&ring.slider, move |side: &mut ControlSide, _, event: &SliderEvent, cx| {
                // Enabling is the page's own doing (Design disables input), not something the person did.
                if matches!(event, SliderEvent::EnabledChanged { .. }) {
                    return;
                }
                let state = match event {
                    SliderEvent::FocusChanged { focused } => Some(("focused", *focused)),
                    _ => None,
                };
                on_event(side, SurfaceEvent { line: format!("{event:?}"), state }, cx);
            })
        });
        let first = subscriptions.next().expect("three rings");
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
        let context = ColorRingTrackContext { size: Size::XSmall, ..self.ring().context.clone() };
        let thumb = ThumbId::next();
        let preview = self.cell_renderer.get_color_at_position(CELL_POSITION);
        let thumbs = [SliderThumbValue { id: thumb, position: CELL_POSITION, preview, role: SliderThumbRole::Value }];
        let range = self.picked.channel.get().range();
        let strategy = strategy(&context);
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
            wrapping: true,
            enabled: !states.has("disabled"),
            corner_radius: None,
            thumb_radius: None,
            thumb_policy: SliderThumbPolicy::default(),
            active_thumb_id: None,
            state: pinned_state(states),
            domain_track: Some(self.cell_renderer.clone()),
        };
        div()
            .child(template(theme.clone(), context, &self.cell_renderer).render(
                &model,
                inert_handlers(),
                thumb,
                window,
                cx,
            ))
            .into_any_element()
    }

    /// The ring's color: a swatch and its HSL.
    fn readout(&self, cx: &App) -> Option<AnyElement> {
        let color = self.picked.channel.get().color(self.ring().slider.read(cx).value());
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
                .child(self.renderer_picker.clone())
                .child(div().flex().items_start().gap(px(2.)).child(self.channel_picker.clone()).child("*"))
                .into_any_element(),
        )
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

    /// The page draws the live ring at the stage zoom with a readout, lets the ring take focus, pins `disabled`
    /// in a State matrix of rings, and its options switch the renderer and the channel (marked custom).
    #[test]
    fn the_color_ring_page_zooms_pins_and_switches_renderer_and_channel() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "color-ring");
        let side = cx.update(|_, cx| page.read(cx).side());
        let surface = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<ColorRingSurface>().expect("a color ring");
                (surface.slider(), surface.pickers())
            })
        };
        let drawn = cx.debug_bounds("workshop-surface-control").expect("the ring").size;
        assert!(drawn.width > px(0.) && drawn.width == drawn.height, "the ring is square: {drawn:?}");
        assert!(cx.debug_bounds("workshop-surface-readout").is_some(), "Test mode shows the readout");
        assert!(cx.debug_bounds("workshop-surface-footnote").is_some(), "the custom channel is noted");
        // The zoom scales the whole ring (its size comes from the `.lss`), not only its edges.
        side.update(cx, |side, cx| side.zoom_to(2., cx));
        cx.run_until_parked();
        let zoomed = cx.debug_bounds("workshop-surface-control").expect("the zoomed ring").size;
        assert!((zoomed.width / drawn.width - 2.).abs() < 0.05, "2× zoom doubles the ring: {drawn:?} → {zoomed:?}");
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
        let (hue_ring, [renderers, channels]) = surface(cx);
        choose(&renderers, "vector", cx);
        cx.update(|_, cx| assert_eq!(hue_ring.read(cx).value(), HUE, "the ring keeps its hue"));
        choose(&channels, "lightness", cx);
        let (lightness_ring, _) = surface(cx);
        assert_ne!(lightness_ring.entity_id(), hue_ring.entity_id(), "the stage shows the lightness ring");
        cx.update(|_, cx| assert_eq!(lightness_ring.read(cx).value(), LIGHTNESS));
        assert!(cx.debug_bounds("workshop-surface-control").is_some(), "the lightness ring draws");

        let (columns, _) = cx.update(|_, cx| side.read(cx).matrix_labels());
        assert_eq!(columns, ["—", ":disabled"], "the matrix shows the styled states");
        let template_only = cx.update(|_, cx| side.read(cx).template_only_states());
        assert!(
            template_only.iter().any(|(state, reachable)| state == "focused" && *reachable),
            "focus is a reachable state nothing styles: {template_only:?}"
        );
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("disabled"), "{pinned:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw rings");
    }
}

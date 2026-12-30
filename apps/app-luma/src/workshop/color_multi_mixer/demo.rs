//! Multi mixer: one color, edited in any color space.
//!
//! One shared color. A segmented control picks the color space, and the picked space's channel sliders
//! edit the color. Switching space loads the shared color into that space's mixer, so every space shows
//! the same color. Lab and OKLCH add a second segmented control for how an edit is kept in gamut.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyView, AnyWindowHandle, App, Context, Entity, EventEmitter, FontWeight, Hsla, Render, SharedString, Subscription,
    Window, WindowColorMode, canvas, div, prelude::*, px,
};
use xgpui_color::{GamutMapping, RgbSpace};
use xgpui_gamut::WideColor;
use xgpui_gamut::instanced::WidePainter;
use xgpui_luma::color::{ColorValue, gpui_bridge};
use xgpui_luma::controls::badge::{Badge, StyledBadge};
use xgpui_luma::controls::button::ButtonTemplate;
use xgpui_luma::controls::switch::{StyledSwitchTemplate, Switch, SwitchData};
use xgpui_luma::controls::control_group::ControlGroupItem;
use xgpui_luma::controls::radio_group::{self, RadioGroup, RadioGroupEvent};
use xgpui_luma::controls::control_group::ControlGroupTemplate;
use xgpui_luma::controls::segmented::{StyledSegmented, segmented_template};
use xgpui_luma::controls::slider::SliderEventExt;
use xgpui_luma::controls::slider::{SliderControl, SliderEvent};
use xgpui_luma::infra::label::{Label, UiText};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource, default_theme};
use xgpui_luma::theme::ThemeMode;
use xgpui_luma_color::ColorSwatch;
use xgpui_luma_color::color_slider::color_spec::{
    ColorChannel, ColorSpecification, Hsl, Hsv, HueAlpha, Lab, Oklch, RgbaSpec, slider_step_for_channel,
};
use xgpui_luma_color::color_slider::{
    AlphaDelegate, ChannelDelegate, ColorSliderBuilder, ColorSliderDelegate, ColorSliderDomainRenderer, HueDelegate,
    primary_slider_value, refresh_color_slider, update_domain_delegate,
};
use xgpui_luma_l10n::{L10nExt, LayoutDirection, Message};

use super::super::color_exposition_common::{
    channel_label, channel_value, composition_inset_radius, control_label, detail_row, format_compact_hsla,
    format_hex_color,
};
use crate::language::{self, messages::*};
use crate::theme::{ColorVizLookExt, Look, TextSize, TypographyExt};

/// What a mixer tells the screen.
enum MixerEvent {
    /// A channel was edited: the screen's color follows the mixer's.
    Edited,
}

/// A color space, as the segmented control names it.
enum SpaceLabel {
    Literal(&'static str),
    Message(fn() -> Message<'static>),
}

impl SpaceLabel {
    fn text(&self) -> UiText {
        match self {
            Self::Literal(name) => (*name).into(),
            Self::Message(message) => message().into(),
        }
    }
}

/// One mixer of a space, and the name of how it keeps an edit in gamut (when that is worth showing).
struct Mode {
    label: Option<fn() -> Message<'static>>,
    mixer: Rc<dyn MixerHandle>,
}

struct Space {
    label: SpaceLabel,
    modes: Vec<Mode>,
}

/// What the screen needs from a mixer, whatever its color space.
trait MixerHandle {
    fn view(&self) -> AnyView;
    /// Replace the mixer's color with `color`, as this space reads it.
    fn load(&self, color: ColorValue, cx: &mut App);
    fn swatch(&self, cx: &App) -> ColorSwatch;
    /// `color`'s channels as this space reads them.
    fn summary_of(&self, color: ColorValue) -> String;
    fn watch(&self, cx: &mut Context<MultiMixerDemo>) -> Subscription;
    fn sync_look(&self, look: Arc<Look>, cx: &mut App);
    /// Set a channel as a slider edit would, and report it to the screen.
    #[cfg(all(test, feature = "test-support"))]
    fn set_channel(&self, channel: &'static str, value: f32, cx: &mut App);
    /// The color the mixer's spec stands for.
    #[cfg(all(test, feature = "test-support"))]
    fn shown(&self, cx: &App) -> Hsla;
}

impl<S: ColorSpecification> MixerHandle for Entity<ColorSpaceMixerState<S>> {
    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn load(&self, color: ColorValue, cx: &mut App) {
        self.update(cx, |mixer, cx| mixer.load(color, cx));
    }

    fn swatch(&self, cx: &App) -> ColorSwatch {
        ColorSwatch::new(self.read(cx).spec.to_color_value())
    }

    fn summary_of(&self, color: ColorValue) -> String {
        S::from_color_value(color).map(|spec| spec.summary()).unwrap_or_default()
    }

    fn watch(&self, cx: &mut Context<MultiMixerDemo>) -> Subscription {
        cx.subscribe(self, |this: &mut MultiMixerDemo, mixer, event: &MixerEvent, cx| match event {
            MixerEvent::Edited => {
                this.color = mixer.read(cx).spec.to_color_value();
                cx.notify();
            }
        })
    }

    fn sync_look(&self, look: Arc<Look>, cx: &mut App) {
        self.update(cx, |mixer, cx| mixer.sync_look(look, cx));
    }

    #[cfg(all(test, feature = "test-support"))]
    fn set_channel(&self, channel: &'static str, value: f32, cx: &mut App) {
        self.update(cx, |mixer, cx| mixer.handle_slider_event(channel, value, cx));
    }

    #[cfg(all(test, feature = "test-support"))]
    fn shown(&self, cx: &App) -> Hsla {
        self.read(cx).spec.to_hsla()
    }
}

pub struct MultiMixerDemo {
    look: Arc<Look>,
    /// The SDK's theme in the app's mode, for the SDK controls on this screen.
    sdk_theme: Theme,
    /// The one color every space edits. It can lie outside sRGB.
    color: ColorValue,
    /// Whether the user asked for wide-gamut output; the window may not grant it.
    p3: bool,
    /// Whether the window can negotiate wide gamut, as of the last render.
    p3_available: bool,
    p3_error: Option<String>,
    p3_switch: Switch,
    window: Option<AnyWindowHandle>,
    /// Paints the swatch as linear Display P3 on a wide-gamut window.
    painter: Option<WidePainter>,
    spaces: Vec<Space>,
    space: usize,
    mode: usize,
    space_group: RadioGroup<ControlGroupItem>,
    mode_group: RadioGroup<ControlGroupItem>,
    _subscriptions: Vec<Subscription>,
}

/// A row of children that starts at the reading direction's start: a reversed row in right-to-left.
fn row(rtl: bool) -> gpui::Div {
    let row = div().flex();
    if rtl { row.flex_row_reverse() } else { row }
}

/// The SDK's own theme in `look`'s mode.
fn sdk_theme(look: &Look) -> Theme {
    let mode = if look.mode() == ThemeMode::Dark {
        "dark"
    } else {
        "light"
    };
    default_theme().with_mode(mode).unwrap_or_else(|_| default_theme())
}

/// The segmented track drawn from `theme`'s `segmented.lss`.
fn track_template(theme: &Theme) -> ControlGroupTemplate<ControlGroupItem> {
    segmented_template(StyledSegmented::new(StyleBinding::new("segmented", ThemeSource::Fixed(theme.clone()))))
}

/// The switch drawn from `theme`'s `switch.lss`.
fn switch_template(theme: &Theme) -> Arc<dyn ButtonTemplate<SwitchData>> {
    Arc::new(StyledSwitchTemplate::new(theme.clone()))
}

fn space_id(index: usize) -> SharedString {
    format!("space-{index}").into()
}

fn mode_id(index: usize) -> SharedString {
    format!("mode-{index}").into()
}

fn index_of(id: &SharedString, prefix: &str) -> Option<usize> {
    id.strip_prefix(prefix)?.strip_prefix('-')?.parse().ok()
}

impl MultiMixerDemo {
    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        super::super::choice_labels::install_messages(cx).expect("validated workshop messages");
        let initial = gpui::hsla(0.55, 1.0, 0.5, 1.0);
        let mut subscriptions = Vec::new();
        let mut mode = |label: Option<fn() -> Message<'static>>, mixer: Rc<dyn MixerHandle>, cx: &mut Context<Self>| {
            subscriptions.push(mixer.watch(cx));
            Mode { label, mixer }
        };
        let hue_alpha = mode(None, mixer::<HueAlpha>("hue-alpha", false, |_| {}, &look, initial, cx), cx);
        let rgb = mode(None, mixer::<RgbaSpec>("rgb", false, |_| {}, &look, initial, cx), cx);
        let hsla = mode(None, mixer::<Hsl>("hsla", false, |_| {}, &look, initial, cx), cx);
        let hsva = mode(None, mixer::<Hsv>("hsva", false, |_| {}, &look, initial, cx), cx);
        let lab = mode(Some(msg_wsc_mixer_unclamped), mixer::<Lab>("lab", false, |_| {}, &look, initial, cx), cx);
        let lab_auto = mode(
            Some(msg_wsc_mixer_auto_clamped),
            mixer::<Lab>("lab-auto", false, |spec| spec.set_auto_clamp(true), &look, initial, cx),
            cx,
        );
        let lab_dynamic = mode(
            Some(msg_wsc_mixer_dynamic_range),
            mixer::<Lab>("lab-dynamic", false, |spec| spec.set_dynamic_range(true), &look, initial, cx),
            cx,
        );
        let oklch =
            mode(Some(msg_wsc_mixer_gamut_clamped), mixer::<Oklch>("oklch", true, |_| {}, &look, initial, cx), cx);
        let spaces = vec![
            Space { label: SpaceLabel::Message(msg_wsc_mixer_hue_alpha), modes: vec![hue_alpha] },
            Space { label: SpaceLabel::Literal("RGB"), modes: vec![rgb] },
            Space { label: SpaceLabel::Literal("HSLA"), modes: vec![hsla] },
            Space { label: SpaceLabel::Literal("HSVA"), modes: vec![hsva] },
            Space { label: SpaceLabel::Literal("Lab"), modes: vec![lab, lab_auto, lab_dynamic] },
            Space { label: SpaceLabel::Literal("OKLCH"), modes: vec![oklch] },
        ];

        let space_group = radio_group::horizontal("workshop-multi-mixer-space")
            .single_required()
            .aria_label(msg_wsc_mixer_space())
            .items(
                spaces
                    .iter()
                    .enumerate()
                    .map(|(index, space)| ControlGroupItem::new(space_id(index)).label(Label::new(space.label.text()))),
            )
            .selected(space_id(1))
            .template(track_template(&sdk_theme(&look)))
            .spawn(cx);
        let mode_group = radio_group::horizontal("workshop-multi-mixer-mode")
            .single_required()
            .aria_label(msg_wsc_mixer_range())
            .template(track_template(&sdk_theme(&look)))
            .spawn(cx);
        subscriptions.push(cx.subscribe(&space_group, |this: &mut Self, _, event: &RadioGroupEvent, cx| {
            if let RadioGroupEvent::SelectionChanged { item_id: Some(id), .. } = event
                && let Some(index) = index_of(id, "space")
                && index != this.space
            {
                this.select(index, 0, cx);
            }
        }));
        subscriptions.push(cx.subscribe(&mode_group, |this: &mut Self, _, event: &RadioGroupEvent, cx| {
            if let RadioGroupEvent::SelectionChanged { item_id: Some(id), .. } = event
                && let Some(index) = index_of(id, "mode")
                && index != this.mode
            {
                this.select(this.space, index, cx);
            }
        }));

        let p3_switch = xgpui_luma::controls::switch::new("workshop-multi-mixer-p3")
            .template(look.switch_template())
            .aria_label(msg_wsc_mixer_p3())
            .template(switch_template(&sdk_theme(&look)))
            .enabled(false)
            .on_value_changed(cx, |this: &mut Self, on, cx| this.set_p3(on, cx))
            .spawn(cx);
        let mut demo = Self {
            sdk_theme: sdk_theme(&look),
            look,
            color: RgbaSpec::from_hsla(initial).to_color_value(),
            p3: false,
            p3_available: false,
            p3_error: None,
            p3_switch,
            window: None,
            painter: WidePainter::new().ok(),
            spaces,
            space: 1,
            mode: 0,
            space_group,
            mode_group,
            _subscriptions: subscriptions,
        };
        demo.select(1, 0, cx);
        demo
    }

    fn active(&self) -> Rc<dyn MixerHandle> {
        self.spaces[self.space].modes[self.mode].mixer.clone()
    }

    /// Show `mode` of `space`, loaded with the shared color.
    fn select(&mut self, space: usize, mode: usize, cx: &mut Context<Self>) {
        self.space = space.min(self.spaces.len() - 1);
        self.mode = mode.min(self.spaces[self.space].modes.len() - 1);
        self.active().load(self.color, cx);
        let items: Vec<ControlGroupItem> = self.spaces[self.space]
            .modes
            .iter()
            .enumerate()
            .filter_map(|(index, mode)| {
                mode.label.map(|label| ControlGroupItem::new(mode_id(index)).label(Label::new(label())))
            })
            .collect();
        let inner = self.mode_group.read(cx).inner_group();
        inner.update(cx, |group, cx| group.set_items(items, cx));
        let (space_id, mode_id) = (space_id(self.space), mode_id(self.mode));
        self.space_group.update(cx, |group, cx| group.set_selected(space_id, cx));
        self.mode_group.update(cx, |group, cx| group.set_selected(mode_id, cx));
        cx.notify();
    }

    /// Ask the window for wide-gamut output (or sRGB again). Turning it off maps the color into sRGB.
    fn set_p3(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(handle) = self.window else {
            return;
        };
        let mode = if on {
            WindowColorMode::WideGamutSdr
        } else {
            WindowColorMode::Default
        };
        let result = handle.update(cx, |_, window, _| window.set_color_mode(mode)).and_then(|result| result);
        match result {
            Ok(_) => {
                self.p3 = on;
                self.p3_error = None;
                if !on {
                    self.color = into_srgb(self.color);
                    self.active().load(self.color, cx);
                }
            }
            Err(error) => {
                self.p3_error = Some(error.to_string());
                self.p3_switch.update(cx, |switch, cx| switch.set_data(!on, cx));
            }
        }
        cx.notify();
    }

    pub fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        self.look = look.clone();
        self.sdk_theme = sdk_theme(&look);
        let template = switch_template(&self.sdk_theme);
        self.p3_switch.update(cx, |switch, cx| switch.set_template(template, cx));
        for group in [&self.space_group, &self.mode_group] {
            let inner = group.read(cx).inner_group();
            let template = track_template(&self.sdk_theme);
            inner.update(cx, |group, cx| group.set_template(template, cx));
        }
        for space in &self.spaces {
            for mode in &space.modes {
                mode.mixer.sync_look(look.clone(), cx);
            }
        }
        cx.notify();
    }
}

/// `color` mapped into sRGB, keeping its look as far as sRGB allows.
fn into_srgb(color: ColorValue) -> ColorValue {
    color
        .map_gamut(RgbSpace::Srgb, GamutMapping::ReduceChroma)
        .and_then(ColorValue::from_linear_rgba)
        .unwrap_or(color)
}

/// Whether `color` lies inside the gamut of `space`.
fn in_gamut(color: ColorValue, space: RgbSpace) -> bool {
    color.is_in_gamut(space).unwrap_or(true)
}

/// `color` as a linear Display P3 fill, mapped into the P3 cube when it lies outside it.
fn wide_fill(color: ColorValue) -> anyhow::Result<WideColor> {
    let linear = color.map_gamut(RgbSpace::DisplayP3, GamutMapping::ReduceChroma)?;
    let [r, g, b] = linear.rgb().components();
    WideColor::linear_p3([r as f32, g as f32, b as f32, linear.alpha() as f32])
}

fn mixer<S: ColorSpecification>(
    id: &'static str,
    clamp: bool,
    setup: fn(&mut S),
    look: &Arc<Look>,
    initial: Hsla,
    cx: &mut Context<MultiMixerDemo>,
) -> Rc<dyn MixerHandle> {
    let entity = cx.new(|cx| ColorSpaceMixerState::new(id, clamp, setup, look.clone(), initial, cx));
    Rc::new(entity)
}

impl Render for MultiMixerDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        self.window = Some(window.window_handle());
        let rtl = cx.layout_direction() == LayoutDirection::Rtl;
        let status = window.color_status();
        let available = status.supports_wide_gamut_sdr() && status.display_wide_gamut() != Some(false);
        if available != self.p3_available {
            self.p3_available = available;
            self.p3_switch.update(cx, |switch, cx| switch.set_enabled(available, cx));
        }
        let wide = self.p3 && status.effective() == WindowColorMode::WideGamutSdr;
        let look = self.look.clone();
        let chrome = look.chrome();
        let active = self.active();
        let color = self.color;
        let preview =
            gpui_bridge::to_hsla(color, GamutMapping::CssLocalMinde).unwrap_or_else(|_| gpui::transparent_black());
        let has_modes = self.spaces[self.space].modes.iter().any(|mode| mode.label.is_some());
        let badge = StyledBadge::new(StyleBinding::new("badge", ThemeSource::Fixed(self.sdk_theme.clone())));
        let target = if wide { RgbSpace::DisplayP3 } else { RgbSpace::Srgb };
        let gamut = if !in_gamut(color, target) {
            Badge::new(msg_wsc_mixer_out_of_gamut())
        } else if wide {
            Badge::new(msg_wsc_mixer_in_gamut_p3())
        } else {
            Badge::new(msg_wsc_mixer_in_gamut())
        }
        .styled(badge);
        let small = look.typography_scale(TextSize::Xs);
        let radius = px(composition_inset_radius(&look));
        let swatch =
            match self.painter.clone().filter(|_| wide).and_then(|painter| Some((painter, wide_fill(color).ok()?))) {
                Some((painter, fill)) => div()
                    .w_full()
                    .h(px(132.))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                if let Err(error) = painter.paint_color(window, bounds, radius, &fill) {
                                    tracing::error!("Multi mixer P3 swatch: {error:#}");
                                }
                            },
                        )
                        .size_full(),
                    )
                    .into_any_element(),
                None => active.swatch(cx).checkerboard(true).height(px(132.)).rounded(radius).into_any_element(),
            };
        let p3_note = match (&self.p3_error, available, wide) {
            (Some(error), _, _) => SharedString::from(error.clone()),
            (None, false, _) => cx.tr_message(msg_wsc_mixer_p3_unavailable()),
            (None, true, true) => cx.tr_message(msg_wsc_mixer_p3_on()),
            (None, true, false) => cx.tr_message(msg_wsc_mixer_p3_off()),
        };

        let header = row(rtl)
            .w_full()
            .items_baseline()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .typography_style(look.typography_scale(TextSize::Base))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(chrome.title_text)
                    .child(language::label(msg_wsc_mixer_title)),
            )
            .child(
                div()
                    .typography_style(small)
                    .text_color(chrome.muted_text)
                    .child(language::label(msg_wsc_mixer_description)),
            );

        let readout = div()
            .debug_selector(|| "workshop-multi-mixer-readout".into())
            .w(px(200.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(swatch)
            .child(detail_row(&look, "Hex", format_hex_color(preview)))
            .child(detail_row(&look, "HSLA", format_compact_hsla(preview)))
            .child(
                row(rtl)
                    .w_full()
                    .items_center()
                    .gap(px(12.))
                    .child(control_label(&look, language::label(msg_wsc_mixer_gamut)))
                    .child(gamut),
            )
            .child(row(rtl).w_full().items_center().gap(px(8.)).child(self.p3_switch.clone()).child(
                div().typography_style(small).text_color(chrome.body_text).child(language::label(msg_wsc_mixer_p3)),
            ))
            .child(div().typography_style(small).text_color(chrome.muted_text).child(p3_note));

        let editor = div()
            .debug_selector(|| "workshop-multi-mixer-editor".into())
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(row(rtl).child(self.space_group.clone()))
            .when(has_modes, |editor| {
                editor.child(
                    row(rtl)
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .typography_style(small)
                                .text_color(chrome.muted_text)
                                .child(language::label(msg_wsc_mixer_range)),
                        )
                        .child(self.mode_group.clone()),
                )
            })
            .child(active.view());

        let everywhere = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .typography_style(small)
                    .text_color(chrome.muted_text)
                    .child(language::label(msg_wsc_mixer_same_color)),
            )
            .child(row(rtl).w_full().flex_wrap().gap(px(8.)).children(self.spaces.iter().map(|space| {
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .flex()
                    .flex_col()
                    .when(rtl, |cell| cell.items_end())
                    .gap(px(2.))
                    .rounded(px(composition_inset_radius(&look)))
                    .border_1()
                    .border_color(chrome.border)
                    .bg(chrome.panel_background)
                    .px(px(10.))
                    .py(px(8.))
                    .child(
                        div()
                            .typography_style(small)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(chrome.title_text)
                            .child(space.label.text().resolve(cx)),
                    )
                    .child(
                        div()
                            .typography_style(look.typography_scale(TextSize::Xs))
                            .text_color(chrome.muted_text)
                            .child(space.modes[0].mixer.summary_of(color)),
                    )
            })));

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(header)
            .child(row(rtl).w_full().items_start().gap(px(20.)).child(readout).child(editor))
            .child(everywhere)
    }
}

struct MixerSliderRow {
    channel: ColorChannel,
    slider: Entity<SliderControl>,
    domain_renderer: Arc<ColorSliderDomainRenderer>,
}

struct ColorSpaceMixerState<S: ColorSpecification> {
    /// Whether an edit is clamped to the gamut.
    clamp_to_gamut: bool,
    /// Set up a fresh spec of the space, such as how Lab keeps an edit in gamut.
    setup: fn(&mut S),
    look: Arc<Look>,
    spec: S,
    sliders: Vec<MixerSliderRow>,
}

impl<S: ColorSpecification> EventEmitter<MixerEvent> for ColorSpaceMixerState<S> {}

impl<S: ColorSpecification> ColorSpaceMixerState<S> {
    fn new(
        id_prefix: &'static str,
        clamp_to_gamut: bool,
        setup: fn(&mut S),
        look: Arc<Look>,
        initial: Hsla,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut spec = S::from_hsla(initial);
        setup(&mut spec);
        let channels = spec.channels().to_vec();
        let mut sliders = Vec::with_capacity(channels.len());

        for channel in &channels {
            let channel_meta = *channel;
            let initial_value = spec.get_value(channel_meta.name);
            let builder = if channel_meta.name == "alpha" {
                ColorSliderBuilder::alpha(
                    format!("controls-doc-multi-mixer-{id_prefix}-{}", channel_meta.name),
                    initial_value,
                    spec,
                )
            } else if channel_meta.name == "hue" && spec.uses_rainbow_hue_track() {
                ColorSliderBuilder::hue(
                    format!("controls-doc-multi-mixer-{id_prefix}-{}", channel_meta.name),
                    initial_value,
                )
            } else {
                ColorSliderBuilder::channel(
                    format!("controls-doc-multi-mixer-{id_prefix}-{}", channel_meta.name),
                    initial_value,
                    spec,
                    channel_meta.name,
                )
                .expect("color mixer channel delegate should be valid")
            };
            let domain_renderer = builder.domain_renderer();
            let slider = builder
                .aria_label(channel_label(channel_meta.name))
                .value_text(move |value| channel_value(channel_meta.name, channel_meta.max, value))
                .track_thickness(14.0)
                .thumb_small()
                .thumb_medium()
                .edge_to_edge()
                .range(channel_meta.min..channel_meta.max)
                .step(slider_step_for_channel(&channel_meta))
                .spawn(cx);
            sliders.push(MixerSliderRow { channel: channel_meta, slider, domain_renderer });
        }

        sliders.iter().for_each(|row| {
            let channel_name = row.channel.name;
            row.slider.clone().on_event(cx, move |this, event: &SliderEvent, cx| {
                if let Some(value) = primary_slider_value(event) {
                    this.handle_slider_event(channel_name, value, cx);
                }
            });
        });

        let state = Self { clamp_to_gamut, setup, look, spec, sliders };
        state.sync_sliders(cx);
        state
    }

    /// Replace the mixer's color, read in this space.
    fn load(&mut self, color: ColorValue, cx: &mut Context<Self>) {
        let Ok(mut spec) = S::from_color_value(color) else {
            return;
        };
        (self.setup)(&mut spec);
        self.spec = spec;
        self.sync_sliders(cx);
        cx.notify();
    }

    fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        self.look = look;
        for row in &self.sliders {
            row.slider.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    fn handle_slider_event(&mut self, channel_name: &'static str, proposed: f32, cx: &mut Context<Self>) {
        self.spec.apply_channel_slider_value(channel_name, proposed);
        if self.clamp_to_gamut {
            self.spec.clamp_spec_to_gamut();
        }
        self.sync_sliders(cx);
        cx.emit(MixerEvent::Edited);
        cx.notify();
    }

    fn sync_sliders(&self, cx: &mut Context<Self>) {
        let spec = self.spec;
        for row in &self.sliders {
            let channel = row.channel;
            let (min, max) = spec.channel_bounds(channel.name);
            let mut context = row.domain_renderer.context();
            context.range = min..max;
            update_domain_delegate(&row.domain_renderer, mixer_delegate(spec, channel.name), context);
            row.slider.update(cx, |slider, cx| {
                slider.set_range(min..max, cx);
                let track_intervals = spec.channel_track_intervals(channel.name);
                if track_intervals.is_empty() {
                    slider.clear_track_intervals(cx);
                } else {
                    slider.set_track_intervals(track_intervals, cx);
                }
                if spec.uses_continuous_channel_interaction(channel.name) {
                    slider.clear_allowed_intervals(cx);
                } else {
                    let intervals = spec.channel_allowed_intervals(channel.name);
                    if intervals.is_empty() {
                        slider.clear_allowed_intervals(cx);
                    } else {
                        slider.set_allowed_intervals(intervals, cx);
                    }
                }
                slider.set_value(spec.get_value(channel.name), cx);
            });
            refresh_color_slider(&row.slider, cx);
        }
    }
}

fn mixer_delegate<S: ColorSpecification>(spec: S, channel_name: &'static str) -> Arc<dyn ColorSliderDelegate> {
    if channel_name == "alpha" {
        Arc::new(AlphaDelegate { spec })
    } else if channel_name == "hue" && spec.uses_rainbow_hue_track() {
        Arc::new(HueDelegate)
    } else {
        Arc::new(ChannelDelegate::new(spec, channel_name.into()).expect("color mixer channel delegate should be valid"))
    }
}

impl<S: ColorSpecification> Render for ColorSpaceMixerState<S> {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let look = self.look.clone();
        let rtl = cx.layout_direction() == LayoutDirection::Rtl;
        let rows = self.sliders.iter().map(|slider_row| {
            let name = slider_row.channel.name;
            let (_, max) = self.spec.channel_bounds(name);
            let value = cx.tr_message(channel_value(name, max, self.spec.get_value(name)));
            row(rtl)
                .w_full()
                .items_center()
                .gap(px(12.))
                .child(div().flex_shrink_0().w(px(92.)).child(control_label(&look, channel_label(name).resolve(cx))))
                .child(div().flex_1().min_w(px(0.)).child(slider_row.slider.clone()))
                .child(
                    row(rtl)
                        .flex_shrink_0()
                        .w(px(64.))
                        .justify_end()
                        .typography_style(look.typography_scale(TextSize::Xs))
                        .text_color(look.chrome().body_text)
                        .child(value),
                )
        });
        div().w_full().flex().flex_col().gap(px(14.0)).children(rows)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    fn open(app: &mut TestAppContext) -> (Entity<MultiMixerDemo>, &mut gpui::VisualTestContext) {
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            crate::language::install_messages(cx).unwrap();
        });
        app.add_window_view(|_, cx| MultiMixerDemo::new(crate::theme::default_look(), cx))
    }

    /// What sRGB shows of `color`.
    fn srgb(color: ColorValue) -> Hsla {
        gpui_bridge::to_hsla(color, GamutMapping::CssLocalMinde).unwrap()
    }

    fn close(a: Hsla, b: Hsla) -> bool {
        (a.h - b.h).abs() < 0.02 && (a.s - b.s).abs() < 0.02 && (a.l - b.l).abs() < 0.02
    }

    /// An edit in one space is the color every other space shows when it is picked.
    #[test]
    fn every_space_shows_the_color_edited_in_another() {
        let mut app = TestAppContext::single();
        let (demo, cx) = open(&mut app);
        // RGB is picked first. Set its red channel as a drag would.
        let rgb = demo.read_with(cx, |demo, _| demo.active());
        let before = demo.read_with(cx, |demo, _| demo.color);
        cx.update(|_, cx| rgb.set_channel("red", 200., cx));
        cx.run_until_parked();
        let edited = demo.read_with(cx, |demo, _| demo.color);
        assert!(!close(srgb(before), srgb(edited)), "the edit changed the shared color");
        for space in 0..6 {
            demo.update(cx, |demo, cx| demo.select(space, 0, cx));
            cx.run_until_parked();
            let shown = demo.read_with(cx, |demo, cx| demo.active().shown(cx));
            if space == 0 {
                // Hue + Alpha has no saturation or lightness: it shows the color's hue, fully saturated.
                assert!((shown.h - srgb(edited).h).abs() < 0.02, "hue {shown:?}, not {edited:?}");
            } else {
                assert!(close(shown, srgb(edited)), "space {space} shows {shown:?}, not {edited:?}");
            }
        }
    }

    /// Lab keeps one mixer per range mode, and picking a mode loads the shared color into it.
    #[test]
    fn lab_modes_and_languages_render_and_keep_the_color() {
        let mut app = TestAppContext::single();
        let (demo, cx) = open(&mut app);
        let color = demo.read_with(cx, |demo, _| demo.color);
        for tag in ["en", "ar"] {
            cx.update(|window, cx| {
                xgpui_luma_l10n::set_locale(tag.parse().unwrap(), cx);
                window.refresh();
            });
            for mode in 0..3 {
                demo.update(cx, |demo, cx| demo.select(4, mode, cx));
                cx.run_until_parked();
                assert_eq!(demo.read_with(cx, |demo, _| (demo.space, demo.mode)), (4, mode));
                let shown = demo.read_with(cx, |demo, cx| demo.active().shown(cx));
                assert!(close(shown, srgb(color)), "{tag} mode {mode}: {shown:?} against {color:?}");
            }
        }
    }

    /// Clicking a segment picks that space, and then that range mode.
    #[test]
    fn clicking_the_segments_picks_the_space_and_the_range() {
        let mut app = TestAppContext::single();
        let (demo, cx) = open(&mut app);
        cx.simulate_resize(gpui::size(px(1200.), px(900.)));
        cx.run_until_parked();
        fn click(cx: &mut gpui::VisualTestContext, id: &'static str) {
            let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is drawn")).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
        }
        click(cx, "workshop-multi-mixer-space-space-4");
        assert_eq!(demo.read_with(cx, |demo, _| (demo.space, demo.mode)), (4, 0));
        click(cx, "workshop-multi-mixer-mode-mode-2");
        assert_eq!(demo.read_with(cx, |demo, _| (demo.space, demo.mode)), (4, 2));
        click(cx, "workshop-multi-mixer-space-space-1");
        assert_eq!(demo.read_with(cx, |demo, _| (demo.space, demo.mode)), (1, 0));
    }

    /// Display P3 red is outside sRGB but inside Display P3, and turning P3 off maps it into sRGB.
    #[test]
    fn gamut_checks_follow_the_target_and_p3_off_maps_into_srgb() {
        let red = ColorValue::display_p3(1., 0., 0., 1.);
        assert!(in_gamut(red, RgbSpace::DisplayP3));
        assert!(!in_gamut(red, RgbSpace::Srgb));
        let mapped = into_srgb(red);
        assert!(in_gamut(mapped, RgbSpace::Srgb), "{mapped:?}");
        assert!(wide_fill(red).is_ok());
    }

    /// A window that cannot negotiate wide gamut (the test platform) refuses it: the switch goes back off
    /// and the reason is kept.
    #[test]
    fn a_window_without_wide_gamut_keeps_p3_off() {
        let mut app = TestAppContext::single();
        let (demo, cx) = open(&mut app);
        cx.run_until_parked();
        demo.update(cx, |demo, cx| demo.set_p3(true, cx));
        cx.run_until_parked();
        let (p3, error, switch) =
            demo.read_with(cx, |demo, cx| (demo.p3, demo.p3_error.clone(), *demo.p3_switch.read(cx).data()));
        assert!(!p3 && error.is_some() && !switch, "p3 {p3}, error {error:?}, switch {switch}");
    }

    /// A channel value reads as a short number, not the digits of its f32 neighbour.
    #[test]
    fn channel_values_read_as_short_numbers() {
        let mut app = TestAppContext::single();
        let (_demo, cx) = open(&mut app);
        let text = |cx: &mut gpui::VisualTestContext, name, max, value| {
            cx.update(|_, cx| cx.tr_message(channel_value(name, max, value)).to_string())
        };
        assert_eq!(text(cx, "chroma", 0.4, 0.23), "0.23");
        assert_eq!(text(cx, "chroma", 0.4, 0.161_000_01), "0.16");
        assert_eq!(text(cx, "green", 255., 178.5), "178.5");
        assert_eq!(text(cx, "a", 127., -11.000_000_5), "-11");
    }

    /// Right to left mirrors the screen: the readout moves to the right of the editor.
    #[test]
    fn the_screen_mirrors_in_arabic() {
        let mut app = TestAppContext::single();
        let (_demo, cx) = open(&mut app);
        cx.simulate_resize(gpui::size(px(1200.), px(900.)));
        for (tag, rtl) in [("en", false), ("ar", true)] {
            cx.update(|window, cx| {
                xgpui_luma_l10n::set_locale(tag.parse().unwrap(), cx);
                window.refresh();
            });
            cx.run_until_parked();
            let readout = cx.debug_bounds("workshop-multi-mixer-readout").unwrap().center().x;
            let editor = cx.debug_bounds("workshop-multi-mixer-editor").unwrap().center().x;
            assert_eq!(readout > editor, rtl, "{tag}: readout {readout:?}, editor {editor:?}");
        }
    }
}

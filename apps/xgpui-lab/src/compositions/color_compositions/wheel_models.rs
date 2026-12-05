//! Wheel models composition — one hue/saturation wheel whose color model can be switched,
//! so the Oklch wheel's sRGB gamut mapping can be compared with the HSV/HSL wheels.

use std::sync::Arc;

use gpui::{Context, Entity, Hsla, Render, Subscription, Window, div, prelude::*, px};
use xgpui_luma_color::ColorControlSize;
use xgpui_luma_color::color_field::model::ColorFieldModel2D;
use xgpui_luma_color::color_field::{
    CircleDomain, ColorFieldEvent, ColorFieldState, GammaCorrectedHsvWheelModel, HslWheelModel, OklchWheelModel,
    WhiteMixHueWheelModel,
};
use xgpui_luma_color::color_slider::color_spec::Hsv;
use xgpui_luma_color::color_slider::{ChannelDelegate, ColorSliderBuilder, ColorSliderDomainRenderer, primary_slider_value};
use xgpui_luma_color::composition::ColorCompositionSync;
use xgpui_luma::controls::selector::{Selector, SelectorEvent, SelectorItem};
use xgpui_luma::controls::slider::SliderControl;
use xgpui_luma_look_radix as radix;
use crate::theme::{Look, TextSize};

use super::super::color_exposition_common::{
    composition_demo_card_width, render_composition_swatch, slider_labeled_row_compact_sized,
    COMPOSITION_PRIMARY_READOUT_GAP,
};

const WHEEL_SIZE: f32 = 228.0;
const WHEEL_THUMB_SIZE: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WheelModel {
    Oklch,
    Hsl,
    GammaHsv,
    WhiteMix,
}

impl WheelModel {
    const ALL: [Self; 4] = [Self::Oklch, Self::Hsl, Self::GammaHsv, Self::WhiteMix];

    fn id(self) -> &'static str {
        match self {
            Self::Oklch => "oklch",
            Self::Hsl => "hsl",
            Self::GammaHsv => "gamma-hsv",
            Self::WhiteMix => "white-mix",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Oklch => "Oklch",
            Self::Hsl => "HSL",
            Self::GammaHsv => "Gamma HSV",
            Self::WhiteMix => "White mix",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|model| model.id() == id)
    }

    fn model(self) -> Arc<dyn ColorFieldModel2D> {
        match self {
            Self::Oklch => Arc::new(OklchWheelModel),
            Self::Hsl => Arc::new(HslWheelModel),
            Self::GammaHsv => Arc::new(GammaCorrectedHsvWheelModel),
            Self::WhiteMix => Arc::new(WhiteMixHueWheelModel),
        }
    }
}

pub struct WheelModelsDemo {
    look: Arc<Look>,
    sync: ColorCompositionSync,
    hsv: Hsv,
    selected: WheelModel,
    wheel: Entity<ColorFieldState>,
    model_menu: Entity<Selector>,
    slider_v: Entity<SliderControl>,
    slider_v_domain: Arc<ColorSliderDomainRenderer>,
    _subscriptions: Vec<Subscription>,
}

impl WheelModelsDemo {
    /// The color the page caption reports, as drawn under the thumb.
    pub fn color(&self) -> Hsla {
        self.selected.model().thumb_color(&self.hsv)
    }

    pub fn card_width() -> f32 {
        composition_demo_card_width(WHEEL_SIZE)
    }

    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let hsv = Hsv { h: 30.0, s: 0.85, v: 0.7, a: 1.0 };
        let selected = WheelModel::Oklch;

        let wheel = cx.new(|_| {
            ColorFieldState::new("controls-doc-wheel-models-wheel", hsv, Arc::new(CircleDomain), selected.model())
                .thumb_size(WHEEL_THUMB_SIZE)
                .inside_field()
                .raster_image_prewarmed_square(WHEEL_SIZE)
        });
        let model_menu = radix::Selector::new("controls-doc-wheel-models-model")
            .look(look.as_ref())
            .label("Model")
            .size(radix::ButtonSize::Two)
            .items(WheelModel::ALL.map(|model| SelectorItem::new(model.id()).label(model.label())).to_vec())
            .selected_id(selected.id())
            .spawn(cx);
        let slider_v_builder = ColorSliderBuilder::channel("controls-doc-wheel-models-v", hsv.v, hsv, Hsv::VALUE)
            .expect("HSV value delegate should be valid")
            .horizontal()
            .rounded(px(0.0))
            .thumb_small()
            .thumb_square()
            .size(ColorControlSize::Small);
        let slider_v_domain = slider_v_builder.domain_renderer();
        let slider_v = slider_v_builder.spawn(cx);

        let subscriptions = vec![
            cx.subscribe(&wheel, |this, _, event: &ColorFieldEvent, cx| {
                let (ColorFieldEvent::Change(hsv) | ColorFieldEvent::Release(hsv)) = event else {
                    return;
                };
                let Some(_sync_guard) = this.sync.begin_guard() else {
                    return;
                };
                this.hsv.h = hsv.h;
                this.hsv.s = hsv.s;
                this.sync_controls(cx);
                cx.notify();
            }),
            cx.subscribe(&slider_v, |this, _, event, cx| {
                let Some(value) = primary_slider_value(event) else {
                    return;
                };
                let Some(_sync_guard) = this.sync.begin_guard() else {
                    return;
                };
                this.hsv.v = value;
                this.sync_controls(cx);
                cx.notify();
            }),
            cx.subscribe(&model_menu, |this, _, event: &SelectorEvent, cx| {
                let SelectorEvent::Change { item_id, .. } = event else {
                    return;
                };
                let Some(selected) = WheelModel::from_id(item_id.as_ref()) else {
                    return;
                };
                this.selected = selected;
                this.wheel.update(cx, |wheel, cx| wheel.set_model(selected.model(), cx));
                cx.notify();
            }),
        ];

        Self {
            look,
            sync: ColorCompositionSync::new(),
            hsv,
            selected,
            wheel,
            model_menu,
            slider_v,
            slider_v_domain,
            _subscriptions: subscriptions,
        }
    }

    pub fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        self.look = look;
        self.wheel.update(cx, |_, cx| cx.notify());
        self.model_menu.update(cx, |_, cx| cx.notify());
        self.slider_v.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    pub fn wheel(&self) -> Entity<ColorFieldState> {
        self.wheel.clone()
    }

    pub fn slider_v(&self) -> Entity<SliderControl> {
        self.slider_v.clone()
    }

    fn sync_controls(&self, cx: &mut Context<Self>) {
        let hsv = self.hsv;
        self.wheel.update(cx, |wheel, cx| wheel.set_hsv_components(hsv.h, hsv.s, hsv.v, cx));
        self.sync.sync_color_slider(
            &self.slider_v,
            &self.slider_v_domain,
            Arc::new(ChannelDelegate::new(hsv, Hsv::VALUE.into()).expect("HSV value delegate should be valid")),
            self.slider_v_domain.context(),
            hsv.v,
            cx,
        );
    }
}

impl Render for WheelModelsDemo {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let look = &self.look;
        let text_size = TextSize::Base;
        let color = self.color();

        div()
            .w(px(WHEEL_SIZE))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(COMPOSITION_PRIMARY_READOUT_GAP))
            .child(self.model_menu.clone())
            .child(div().size(px(WHEEL_SIZE)).child(self.wheel.clone()))
            .child(slider_labeled_row_compact_sized(look, "V", self.slider_v.clone(), text_size))
            .child(render_composition_swatch(look, color, WHEEL_SIZE))
    }
}

//! Design-mode length overrides (issue #545): sliders that set a control's `.lss` lengths (a band's thickness, a
//! thumb's size) on the live control and the State matrix, as instance overrides of the control's root
//! properties. The `.lss` the inspector shows is untouched. Lengths are at actual size and scale with the zoom.

use std::cell::{Cell, OnceCell};
use std::ops::Range;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, div, prelude::*, px};
use xgpui_luma::controls::slider::Slider;
use xgpui_luma::style::lss::{Overrides, PartId, Prop};

use super::pane_type::MONO;
use crate::language::{self, messages::msg_wsc_length_px};
use xgpui_luma_l10n::{L10nExt, Message};
use super::surface_page::ControlSide;
use crate::theme::Look;

/// The step of every length slider, and each slider's width.
const STEP: f32 = 1.;
const SLIDER_WIDTH: f32 = 160.;

/// One length a page overrides.
#[derive(Clone, Debug)]
pub(super) struct LengthOption {
    pub label: fn() -> Message<'static>,
    /// The word in the slider's element id.
    pub id: &'static str,
    /// The `.lss` part the length is in (`root` for the control's own properties) and its property.
    pub part: &'static str,
    pub property: &'static str,
    /// The slider's range in pixels at actual size.
    pub range: Range<f32>,
    /// Where the slider starts: the `.lss` value the page's control draws with.
    pub start: f32,
    /// A cap on the length from another of the page's lengths (a track's end radius at most half its thickness).
    pub bound: Option<Bound>,
}

/// At most `factor` times the length whose option has the id `of`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bound {
    pub of: &'static str,
    pub factor: f32,
}

/// The lengths set so far: `None` until a length's slider moves (the `.lss` value).
pub(super) struct LengthValues {
    options: Vec<LengthOption>,
    values: Vec<Cell<Option<f32>>>,
}

impl LengthValues {
    pub(super) fn new(options: &[LengthOption]) -> Rc<Self> {
        Rc::new(Self { options: options.to_vec(), values: options.iter().map(|_| Cell::new(None)).collect() })
    }

    /// The lengths set, as overrides of the control's `.lss` properties.
    pub(super) fn overrides(&self) -> Overrides {
        self.options
            .iter()
            .zip(&self.values)
            .fold(Overrides::new(), |overrides, (option, value)| match value.get() {
                Some(value) => overrides.set(PartId::new(option.part), Prop::new(option.property), value),
                None => overrides,
            })
    }

    /// The option `id` names, by index.
    fn index_of(&self, id: &str) -> Option<usize> {
        self.options.iter().position(|option| option.id == id)
    }

    /// The slider range of length `index`: its option's range, capped by its bound.
    fn range(&self, index: usize) -> Range<f32> {
        let option = &self.options[index];
        let cap = option
            .bound
            .and_then(|bound| Some(self.shown(self.index_of(bound.of)?) * bound.factor))
            .unwrap_or(option.range.end);
        option.range.start..cap.clamp(option.range.start, option.range.end)
    }

    /// Length `index` as the page draws it. Until its slider moves that is the `.lss` value, which a bounded
    /// length follows in proportion to the length it is bounded by (the `.lss` gives it as a share of that one).
    fn shown(&self, index: usize) -> f32 {
        let option = &self.options[index];
        if let Some(value) = self.values[index].get() {
            return value;
        }
        let Some((bound, of)) = option.bound.and_then(|bound| Some((bound, self.index_of(bound.of)?))) else {
            return option.start;
        };
        let start_of = self.options[of].start;
        let followed = if start_of > 0.0 {
            option.start * self.shown(of) / start_of
        } else {
            option.start
        };
        followed.min(self.shown(of) * bound.factor).max(option.range.start)
    }
}

/// After length `changed` moves, the lengths it bounds get its new cap: their sliders' ranges follow it, and a
/// length set past the cap comes down to it (without a change event of its own).
fn rebound(values: &LengthValues, changed: usize, sliders: &[Slider], cx: &mut App) {
    let id = values.options[changed].id;
    for (index, option) in values.options.iter().enumerate() {
        if option.bound.is_none_or(|bound| bound.of != id) {
            continue;
        }
        let range = values.range(index);
        if let Some(value) = values.values[index].get() {
            values.values[index].set(Some(value.min(range.end)));
        }
        let shown = values.shown(index);
        sliders[index].update(cx, |slider, cx| {
            slider.set_range(range, cx);
            slider.set_value(shown, cx);
        });
    }
}

/// A length in pixels, resolved when it renders.
#[derive(IntoElement)]
struct LengthText(f32);

impl gpui::RenderOnce for LengthText {
    fn render(self, _: &mut gpui::Window, cx: &mut App) -> impl IntoElement {
        cx.tr_message(msg_wsc_length_px(self.0.round()))
    }
}

/// The sliders, in the order of their options.
pub(super) struct LengthOverrides {
    options: Vec<LengthOption>,
    values: Rc<LengthValues>,
    sliders: Vec<Slider>,
}

impl LengthOverrides {
    /// Sliders for `options`, setting `values` and then calling `changed` (which redraws the control).
    pub(super) fn new(
        look: &Look,
        id_prefix: &str,
        options: Vec<LengthOption>,
        values: Rc<LengthValues>,
        changed: Rc<dyn Fn(&mut App)>,
        cx: &mut Context<ControlSide>,
    ) -> Self {
        // The sliders, for the ones a length bounds: filled once they are all spawned.
        let all: Rc<OnceCell<Vec<Slider>>> = Rc::new(OnceCell::new());
        let sliders: Vec<Slider> = options
            .iter()
            .enumerate()
            .map(|(index, option)| {
                let (values, changed, all) = (values.clone(), changed.clone(), all.clone());
                // The SDK builder, so the slider can carry a name.
                let look = look.clone();
                xgpui_luma::controls::slider::new(format!("{id_prefix}-{}", option.id))
                    .template(look.slider_template())
                    .motion_defaults(look.motion_defaults().slider)
                    .aria_label(language::text(option.label))
                    .value_text(|value| msg_wsc_length_px(value.round()))
                    .range(values.range(index))
                    .step(STEP)
                    .value(values.shown(index))
                    .on_value_changed(cx, move |_: &mut ControlSide, _, value, cx| {
                        values.values[index].set(Some(value));
                        if let Some(sliders) = all.get() {
                            rebound(&values, index, sliders, cx);
                        }
                        changed(cx);
                        cx.notify();
                    })
                    .spawn(cx)
            })
            .collect();
        let _ = all.set(sliders.clone());
        Self { options, values, sliders }
    }

    /// Each length's label, slider and value.
    pub(super) fn view(&self) -> AnyElement {
        let values = &self.values;
        super::surface_control::options_column()
            .children(self.options.iter().zip(&self.sliders).enumerate().map(|(index, (option, slider))| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(language::label(option.label))
                            .child(div().font_family(MONO).child(LengthText(values.shown(index)))),
                    )
                    .child(div().w(px(SLIDER_WIDTH)).child(slider.clone()))
            }))
            .into_any_element()
    }

    /// The sliders, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn sliders(&self) -> Vec<Slider> {
        self.sliders.clone()
    }
}

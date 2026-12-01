//! Custom Control Examples: how an app restyles an SDK control locally, without rewriting it.
//!
//! One page per control family; Slider Styles is the first (see issue #489 and
//! `docs/mockups/slider-styles-mockup.html`). Every design is a panel holding its live control.
//! A press on a panel *activates* it (and still reaches its control): the active panel gets an accent outline and its control takes
//! input, while the other panels sit back and ignore the pointer. A label under each panel names
//! the design and the lowest customization rung it needs.
//!
//! Spike status: all eight designs are built. The Radix look's `Slider` builder has no `.angular()`,
//! `.template()` or `.domain_track()`, so the designs that need those use the SDK's builder with the
//! look's own template or theme (finding for #489).
mod emoji;
mod hue;
mod pill;
mod range;
mod steps;

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use gpui::{prelude::*, *};
use lucide_svg_static::Icon;
use xgpui_luma::controls::slider::{SliderControl, SliderThumbPolicy, ThemedAngularDialTemplate};
use xgpui_luma::infra::icon::lucide_icon;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma_look_radix::{self as radix, Look, ScaleFamily};

use crate::screen::{Hero, LabScreen, TextRole, card_surface, text};
use crate::theme::ColorVizLookExt;

/// `m:ss` for a time in seconds.
fn clock(seconds: f32) -> String {
    let total = seconds.max(0.).round() as u32;
    format!("{}:{:02}", total / 60, total % 60)
}

/// How far a design goes beyond the SDK's default control. Lowest rung that works.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rung {
    Builder,
    Modifier,
    DomainTrack,
    Template,
}

impl Rung {
    fn label(self) -> &'static str {
        match self {
            Self::Builder => "Builder options",
            Self::Modifier => "Template modifier",
            Self::DomainTrack => "Domain track",
            Self::Template => "Full template",
        }
    }
}

struct Design {
    name: &'static str,
    rung: Rung,
    /// The small caps heading at the top of the design's panel.
    heading: &'static str,
}

const DESIGNS: [Design; 8] = [
    Design { name: "Range", rung: Rung::Template, heading: "FILTERS" },
    Design { name: "Steps", rung: Rung::Template, heading: "SIZE" },
    Design { name: "Value bubble", rung: Rung::Modifier, heading: "DISPLAY" },
    Design { name: "Vertical", rung: Rung::Template, heading: "CONTROLS" },
    Design { name: "Emoji", rung: Rung::Template, heading: "FEEDBACK" },
    Design { name: "Color", rung: Rung::DomainTrack, heading: "PICKER" },
    Design { name: "Knob", rung: Rung::Builder, heading: "CLIMATE" },
    Design { name: "Scrubber", rung: Rung::Modifier, heading: "NOW PLAYING" },
];

/// Panel size, in pixels.
const PANEL_WIDTH: f32 = 210.;
const PANEL_HEIGHT: f32 = 258.;
/// The active panel grows by this factor, like a focus gesture. Its cell keeps room for it, so the
/// grid never reflows.
const GROW: f32 = 1.07;
const GROW_TIME: Duration = Duration::from_millis(160);
/// The Range design's highest price, in dollars.
const PRICE_MAX: f32 = 500.;
/// The Knob design's room temperature, in degrees: above it the thermostat is heating.
const ROOM_TEMPERATURE: f32 = 21.;
/// The Scrubber design's length in seconds.
const DURATION: f32 = 240.;
/// The Steps design's stops.
const SIZES: [&str; 5] = ["XS", "S", "M", "L", "XL"];

/// This page's type scale for the phone-style card (Range), in pixels. The lab's text roles are
/// sized for the lab's own screens, so this card sets its own sizes and keeps each role's family
/// and color.
const HEADING: f32 = 9.;
const TITLE: f32 = 12.;
const SUBTITLE: f32 = 9.;
const FIELD_LABEL: f32 = 8.;
const FIELD_VALUE: f32 = 10.;

/// A text element in a role's family and color, at this page's size and weight, with a tight line.
fn phone_text(look: &Look, role: TextRole, size: f32, weight: FontWeight, content: impl Into<SharedString>) -> Div {
    text(look, role, content).text_size(px(size)).font_weight(weight).line_height(relative(1.2))
}

/// What a panel shows: built from the look so it follows the theme.
type Body = Box<dyn Fn(&Look, &App) -> AnyElement>;

/// One pill of the Vertical design: its name, its last value and its control.
type Pill = (&'static str, Rc<Cell<f32>>, Entity<SliderControl>);

pub(crate) struct Page {
    look: Arc<Look>,
    /// The built designs, by design index.
    bodies: Vec<(usize, Body)>,
    /// The panel that takes input.
    active: Option<usize>,
    /// The Range design's Radix button, the result count its body last computed, and the count
    /// its label shows.
    show: Entity<xgpui_luma::controls::button::Button<()>>,
    results: Rc<Cell<u32>>,
    shown: Cell<u32>,
}

impl Page {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let show = radix::Button::new("custom-controls-range-show")
            .look(&look)
            .content_only()
            .accent()
            .size(radix::ButtonSize::One)
            .label("Show results")
            .spawn(cx);
        let results = Rc::new(Cell::new(0));
        let bodies = vec![
            (0, Self::range(&look, &show, &results, cx)),
            (1, Self::steps(&look, cx)),
            (2, Self::bubble(&look, cx)),
            (3, Self::vertical(&look, cx)),
            (4, Self::emoji(&look, cx)),
            (5, Self::color(&look, cx)),
            (6, Self::knob(&look, cx)),
            (7, Self::scrubber(&look, cx)),
        ];
        Self { look, bodies, active: Some(3), show, results, shown: Cell::new(0) }
    }

    /// Range: a price filter, two handles over a histogram. A full template with a domain track
    /// (`range.rs`).
    fn range(
        look: &Arc<Look>,
        show: &Entity<xgpui_luma::controls::button::Button<()>>,
        results_cell: &Rc<Cell<u32>>,
        cx: &mut Context<Self>,
    ) -> Body {
        let (show, results_cell) = (show.clone(), results_cell.clone());
        let chrome = look.chrome();
        let accent = look.resolve_step(ScaleFamily::Color, 9).hsla();
        let selection = range::Selection::default();
        selection.set(0.2, 0.8);
        let slider = xgpui_luma::controls::slider::new("custom-controls-range")
            .thumb_policy(SliderThumbPolicy {
                min_count: 2,
                max_count: 2,
                min_distance: 0.04,
                allow_insert: false,
                allow_remove: false,
                allow_overlap: false,
            })
            .template(range::RangeTemplate::new(chrome.body_text, chrome.border, chrome.border))
            .domain_track(Arc::new(range::Histogram {
                selection: selection.clone(),
                inside: accent,
                outside: chrome.muted_text.opacity(0.3),
            }))
            .range(0.0..PRICE_MAX)
            .step(5.0)
            .thumb_values([(PRICE_MAX * 0.2, None), (PRICE_MAX * 0.8, None)])
            .on_value_changed(cx, |this: &mut Self, _, _, cx| this.activate_index(0, cx))
            .spawn(cx);
        Box::new(move |look, cx| {
            let chrome = look.chrome();
            let mut positions: Vec<f32> = slider.read(cx).thumbs().iter().map(|thumb| thumb.position).collect();
            positions.sort_by(f32::total_cmp);
            let (low, high) = (positions.first().copied().unwrap_or(0.2), positions.last().copied().unwrap_or(0.8));
            selection.set(low, high);
            let results: u32 = range::counts()
                .iter()
                .enumerate()
                .filter(|(i, _)| (low..=high).contains(&((*i as f32 + 0.5) / range::BARS as f32)))
                .map(|(_, count)| count)
                .sum();
            results_cell.set(results);
            let field = |name: &'static str, price: f32| {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .h(px(30.))
                    .justify_center()
                    .px(px(8.))
                    .rounded(px(6.))
                    .bg(chrome.app_background)
                    .border_1()
                    .border_color(chrome.border)
                    .child(phone_text(look, TextRole::Label, FIELD_LABEL, FontWeight::NORMAL, name))
                    .child(phone_text(look, TextRole::Name, FIELD_VALUE, FontWeight::SEMIBOLD, format!("${price:.0}")))
            };
            div()
                .flex()
                .flex_col()
                .justify_between()
                .size_full()
                .text_color(chrome.body_text)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(phone_text(look, TextRole::Section, TITLE, FontWeight::SEMIBOLD, "Price range"))
                        .child(phone_text(
                            look,
                            TextRole::Caption,
                            SUBTITLE,
                            FontWeight::NORMAL,
                            format!("{results} results"),
                        )),
                )
                // The slider is the star: it takes the space left over and sits in the middle of it.
                .child(
                    div()
                        .flex_1()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().w(px(162.)).child(slider.clone())),
                )
                .child(
                    div().flex().gap(px(8.)).child(field("Min", low * PRICE_MAX)).child(field("Max", high * PRICE_MAX)),
                )
                .child(div().w_full().mt(px(7.)).flex().flex_col().child(show.clone()))
                .into_any_element()
        })
    }

    /// Steps: five snapped stops on a square-ended track with a diamond thumb. Builder options
    /// (`.step`) do the snapping; the shapes need a full template (`steps.rs`).
    fn steps(look: &Arc<Look>, cx: &mut Context<Self>) -> Body {
        let chrome = look.chrome();
        let accent = look.resolve_step(ScaleFamily::Color, 9).hsla();
        let slider = xgpui_luma::controls::slider::new("custom-controls-steps")
            .template(steps::StepsTemplate::new(steps::StepsTemplate {
                track: chrome.border,
                fill: accent,
                thumb: hsla(0., 0., 0.97, 1.),
                rim: chrome.border,
                tick: chrome.muted_text,
                label: chrome.muted_text,
                label_active: chrome.body_text,
                labels: &SIZES,
                size: SUBTITLE,
            }))
            .range(0.0..100.0)
            .step(25.0)
            .value(50.0)
            .on_value_changed(cx, |this: &mut Self, _, _, cx| this.activate_index(1, cx))
            .spawn(cx);
        Box::new(move |look, cx| {
            let chrome = look.chrome();
            let selected = ((slider.read(cx).value() / 25.).round() as usize).min(SIZES.len() - 1);
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().text_size(px(34.)).text_color(chrome.body_text).child(SIZES[selected]))
                .child(div().w_full().child(slider.clone()))
                .into_any_element()
        })
    }

    /// Value bubble: a readout above the handle while it is pressed. A template modifier over the
    /// themed template, with a brightness preview that follows the value.
    fn bubble(look: &Arc<Look>, cx: &mut Context<Self>) -> Body {
        let chrome = look.chrome();
        let (bubble_bg, bubble_fg) = (chrome.body_text, chrome.content_background);
        let slider = radix::Slider::new("custom-controls-bubble")
            .look(look)
            .range(0.0..100.0)
            .step(1.0)
            .value(60.0)
            .on_value_changed(cx, |this: &mut Self, _, _, cx| this.activate_index(2, cx))
            .with_template_modifier(move |root, model| {
                let Some(thumb) = model.thumbs.first() else { return root };
                let position = thumb.position.clamp(0., 1.);
                let value = model.range.value_at(position);
                // The same half-thumb inset as the themed template, so the bubble sits over the handle.
                root.when(model.state.pressed, |root| {
                    root.child(
                        div().absolute().left(px(0.)).right(px(0.)).top(px(-30.)).child(
                            div()
                                .absolute()
                                .left(relative(position))
                                .ml(px(-18.))
                                .w(px(36.))
                                .h(px(22.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(bubble_bg)
                                .text_color(bubble_fg)
                                .text_size(px(12.))
                                .child(format!("{value:.0}")),
                        ),
                    )
                })
            })
            .spawn(cx);
        Box::new(move |look, cx| {
            let chrome = look.chrome();
            let value = slider.read(cx).value();
            let shade = 0.08 + 0.84 * (value / 100.);
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .w_full()
                        .h(px(56.))
                        .rounded_lg()
                        .bg(hsla(0., 0., shade, 1.))
                        .border_1()
                        .border_color(chrome.border),
                )
                .child(div().w_full().px_1().pt_4().child(slider.clone()))
                .child(phone_text(look, TextRole::Caption, SUBTITLE, FontWeight::NORMAL, "Brightness"))
                .into_any_element()
        })
    }

    /// Emoji: a rating whose handle is a face. A full template (`emoji.rs`).
    fn emoji(look: &Arc<Look>, cx: &mut Context<Self>) -> Body {
        let chrome = look.chrome();
        let slider = xgpui_luma::controls::slider::new("custom-controls-emoji")
            .template(emoji::EmojiTemplate::new(chrome.content_background, chrome.border))
            .range(0.0..100.0)
            .step(1.0)
            .value(80.0)
            .on_value_changed(cx, |this: &mut Self, _, _, cx| this.activate_index(4, cx))
            .spawn(cx);
        Box::new(move |look, cx| {
            let chrome = look.chrome();
            let position = slider.read(cx).value() / 100.;
            let (_, word) = emoji::FACES[emoji::face_index(position)];
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .w_full()
                .child(div().text_size(px(TITLE + 2.)).text_color(emoji::mood(position)).child(word))
                .child(div().w_full().child(slider.clone()))
                .child(phone_text(look, TextRole::Caption, SUBTITLE, FontWeight::NORMAL, "How was it?"))
                .text_color(chrome.body_text)
                .into_any_element()
        })
    }

    /// Color: a hue rainbow track with a swatch. A domain track (`hue.rs`) under the themed template.
    fn color(look: &Arc<Look>, cx: &mut Context<Self>) -> Body {
        let slider = xgpui_luma::controls::slider::new("custom-controls-color")
            .domain()
            .domain_track(Arc::new(hue::HueTrack))
            .template(radix::slider_template_for(look, radix::SliderVariant::Surface, radix::SliderSize::Three))
            .range(0.0..360.0)
            .step(1.0)
            .value(210.0)
            .on_value_changed(cx, |this: &mut Self, _, _, cx| this.activate_index(5, cx))
            .spawn(cx);
        Box::new(move |look, cx| {
            let chrome = look.chrome();
            let degrees = slider.read(cx).value();
            let color = hue::at(degrees);
            let shades = [0.25, 0.4, 0.55, 0.7, 0.85].map(|lightness| {
                let mut shade = color;
                shade.l = lightness;
                div().size(px(22.)).rounded_md().bg(shade).border_1().border_color(chrome.border)
            });
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().size(px(44.)).rounded_full().bg(color).border_1().border_color(chrome.border))
                .child(phone_text(
                    look,
                    TextRole::Value,
                    SUBTITLE,
                    FontWeight::NORMAL,
                    format!("{} · {degrees:.0}°", hue::hex(color)),
                ))
                .child(div().w_full().px_1().child(slider.clone()))
                .child(div().flex().gap_2().children(shades))
                .into_any_element()
        })
    }

    /// Knob: a 270 degree dial. Builder options only (`.angular`, `.template`); the dial template is
    /// the SDK's, themed by the Radix look.
    fn knob(look: &Arc<Look>, cx: &mut Context<Self>) -> Body {
        let theme = radix::slider_theme_for(look, radix::SliderVariant::Surface, radix::SliderSize::Three);
        let slider = xgpui_luma::controls::slider::new("custom-controls-knob")
            .angular(-1.25 * std::f32::consts::PI, 0.25 * std::f32::consts::PI)
            .template(Arc::new(ThemedAngularDialTemplate::new(theme)))
            .range(10.0..30.0)
            .step(0.5)
            .value(24.0)
            .on_value_changed(cx, |this: &mut Self, _, _, cx| this.activate_index(6, cx))
            .spawn(cx);
        Box::new(move |look, cx| {
            let chrome = look.chrome();
            let degrees = slider.read(cx).value();
            let mode = if degrees > ROOM_TEMPERATURE {
                "HEATING"
            } else if degrees < ROOM_TEMPERATURE {
                "COOLING"
            } else {
                "HOLDING"
            };
            // The readout sits inside the dial: the dial's box is the container, the text is centered over it.
            div()
                .relative()
                .child(slider.clone())
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .child(div().text_size(px(22.)).text_color(chrome.body_text).child(format!("{degrees:.1}°")))
                        .child(div().text_size(px(8.)).text_color(chrome.muted_text).child(mode)),
                )
                .into_any_element()
        })
    }

    /// Scrubber: a media timeline with a preview card while hovered or pressed. A template modifier
    /// over the themed template.
    fn scrubber(look: &Arc<Look>, cx: &mut Context<Self>) -> Body {
        let chrome = look.chrome();
        let (card_border, card_text) = (chrome.body_text, chrome.body_text);
        let slider = radix::Slider::new("custom-controls-scrubber")
            .look(look)
            .range(0.0..DURATION)
            .step(1.0)
            .value(118.0)
            .on_value_changed(cx, |this: &mut Self, _, _, cx| this.activate_index(7, cx))
            .with_template_modifier(move |root, model| {
                let Some(thumb) = model.thumbs.first() else { return root };
                let position = thumb.position.clamp(0., 1.);
                let time = clock(model.range.value_at(position));
                // A preview card above the handle while it is hovered or pressed: a frame from the
                // video with its time, like a video player's scrub preview.
                root.when(model.state.pressed || model.state.hovered, |root| {
                    root.child(
                        div().absolute().left(px(0.)).right(px(0.)).top(px(-58.)).child(
                            div()
                                .absolute()
                                .left(relative(position))
                                .ml(px(-31.))
                                .w(px(62.))
                                .h(px(46.))
                                .rounded_lg()
                                .overflow_hidden()
                                .border_1()
                                .border_color(card_border)
                                .bg(linear_gradient(
                                    150.,
                                    linear_color_stop(hsla(0.74, 0.55, 0.42, 1.), 0.),
                                    linear_color_stop(hsla(0.6, 0.55, 0.22, 1.), 1.),
                                ))
                                .flex()
                                .items_end()
                                .justify_center()
                                .child(div().pb_1().text_size(px(SUBTITLE)).text_color(card_text).child(time)),
                        ),
                    )
                })
            })
            .spawn(cx);
        Box::new(move |look, cx| {
            let chrome = look.chrome();
            let seconds = slider.read(cx).value();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .w_full()
                        .h(px(56.))
                        .rounded_lg()
                        .bg(linear_gradient(
                            160.,
                            linear_color_stop(chrome.border, 0.),
                            linear_color_stop(chrome.content_background, 1.),
                        ))
                        .border_1()
                        .border_color(chrome.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(lucide_icon(Icon::Play, chrome.muted_text, 18.)),
                )
                .child(div().text_size(px(TITLE - 1.)).text_color(chrome.body_text).child("Design talk #12"))
                .child(div().w_full().pt_2().child(slider.clone()))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .justify_between()
                        .text_size(px(SUBTITLE))
                        .text_color(chrome.muted_text)
                        .child(clock(seconds))
                        .child(clock(DURATION)),
                )
                .into_any_element()
        })
    }

    /// Vertical: two pill sliders, each filling from the bottom. A full template (`pill.rs`).
    fn vertical(look: &Arc<Look>, cx: &mut Context<Self>) -> Body {
        let pills: Vec<Pill> = [("Brightness", Icon::Sun, 60.), ("Volume", Icon::Volume2, 50.)]
            .into_iter()
            .map(|(name, icon, start)| {
                let value = Rc::new(Cell::new(start));
                let tracked = value.clone();
                let slider = xgpui_luma::controls::slider::new(format!("custom-controls-vertical-{name}"))
                    .vertical()
                    .fill()
                    .template(pill::PillTemplate::new(
                        radix::slider_template(look, radix::SliderVariant::Surface),
                        pill_style(look, icon),
                    ))
                    .range(0.0..100.0)
                    .step(1.0)
                    .value(f64::from(start))
                    .on_value_changed(cx, move |this: &mut Self, _, v, cx| {
                        this.active = Some(3);
                        tracked.set(v);
                        cx.notify();
                    })
                    .spawn(cx);
                (name, value, slider)
            })
            .collect();
        Box::new(move |look, _| vertical_pills(look, &pills))
    }

    /// Makes `design` the panel that takes input.
    pub(crate) fn activate(&mut self, design: &str, cx: &mut Context<Self>) {
        if let Some(index) = DESIGNS.iter().position(|d| d.name.eq_ignore_ascii_case(design)) {
            self.active = Some(index);
            cx.notify();
        }
    }

    /// A control in design `index` changed: that panel is the active one. Whatever moves a slider,
    /// pointer or keyboard, activates its panel first.
    fn activate_index(&mut self, index: usize, cx: &mut Context<Self>) {
        self.active = Some(index);
        cx.notify();
    }

    /// Nothing here runs while the destination is hidden; the page keeps its state.
    pub(crate) fn leave(&mut self, _cx: &mut Context<Self>) {}

    /// One design: its panel over its label.
    fn cell(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let look = &*self.look;
        let chrome = look.chrome();
        let accent = look.resolve_step(ScaleFamily::Color, 9).hsla();
        let design = &DESIGNS[index];
        let active = self.active == Some(index);
        let body = self.bodies.iter().find(|(built, _)| *built == index).map(|(_, body)| body);

        let mut panel = card_surface(div().relative().flex().flex_col().gap_3(), look)
            .w(px(PANEL_WIDTH))
            .h(px(PANEL_HEIGHT))
            .gap(px(4.))
            .py(px(12.))
            .px(px(15.))
            .rounded_2xl()
            .border_color(if active { accent } else { chrome.border })
            .when(active, |panel| {
                panel.border_2().shadow(vec![BoxShadow {
                    color: accent.opacity(0.25),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(14.),
                    spread_radius: px(0.),
                    inset: false,
                }])
            })
            .child(phone_text(look, TextRole::Label, HEADING, FontWeight::NORMAL, design.heading));
        panel = match body {
            Some(body) => {
                let content = div().flex_1().flex().items_center().justify_center().child(body(look, cx));
                if index == 0 && self.shown.get() != self.results.get() {
                    self.shown.set(self.results.get());
                    let label = format!("Show {} results", self.results.get());
                    self.show.update(cx, |button, cx| button.set_label(label, cx));
                }
                // A press anywhere on a panel activates it, in the capture phase, and is not eaten:
                // the same press then reaches the control, so activating and acting are one click.
                // A slider that changes for any other reason (the keyboard) activates its panel too.
                // An inactive panel sits back through its own surface and border only: dimming the
                // whole panel would make the slider knobs see-through.
                panel
                    .when(!active, |panel| {
                        panel.bg(chrome.panel_background.opacity(0.45)).border_color(chrome.border.opacity(0.5))
                    })
                    .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                        if this.active != Some(index) {
                            this.activate_index(index, cx);
                        }
                    }))
                    .child(content)
            }
            None => panel.opacity(0.4).child(div().flex_1().flex().items_center().justify_center().child(text(
                look,
                TextRole::Caption,
                "Not built yet",
            ))),
        };
        let label = div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_baseline()
                    .child(
                        div()
                            .text_color(if active { accent } else { chrome.muted_text })
                            .child((index + 1).to_string()),
                    )
                    .child(div().text_color(chrome.body_text).child(design.name)),
            )
            .child(text(look, TextRole::Caption, design.rung.label()));
        // The panel grows from its base size to the focused size when it becomes active.
        let panel = if active {
            panel
                .with_animation(
                    ("custom-controls-grow", index),
                    Animation::new(GROW_TIME).with_easing(ease_out_quint()),
                    move |panel, delta| {
                        let scale = 1. + (GROW - 1.) * delta;
                        panel.w(px(PANEL_WIDTH * scale)).h(px(PANEL_HEIGHT * scale))
                    },
                )
                .into_any_element()
        } else {
            panel.into_any_element()
        };
        let room = div()
            .w(px(PANEL_WIDTH * GROW))
            .h(px(PANEL_HEIGHT * GROW))
            .flex()
            .items_center()
            .justify_center()
            .child(panel);
        div().flex().flex_col().gap_2().items_center().child(room).child(label)
    }
}

/// The pill's colors from the look: a white-ish fill over a dark track in dark mode, the reverse in
/// light mode, with the icon in whichever of the two it sits on.
fn pill_style(look: &Look, icon: Icon) -> pill::PillStyle {
    let chrome = look.chrome();
    pill::PillStyle {
        track: chrome.content_background,
        fill: chrome.body_text,
        on_fill: chrome.content_background,
        on_track: chrome.muted_text,
        icon,
    }
}

/// The Vertical design's panel: each pill with its value below.
fn vertical_pills(look: &Look, pills: &[Pill]) -> AnyElement {
    div()
        .flex()
        .gap_4()
        .justify_center()
        .children(pills.iter().map(|(_, value, slider)| {
            div().flex().flex_col().items_center().gap_1().child(slider.clone()).child(phone_text(
                look,
                TextRole::Value,
                FIELD_VALUE,
                FontWeight::NORMAL,
                format!("{:.0}%", value.get()),
            ))
        }))
        .into_any_element()
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look.clone();
        let grid = div().flex().flex_wrap().gap_6().children((0..DESIGNS.len()).map(|index| self.cell(index, cx)));
        LabScreen::new("custom-controls-slider-styles", look.clone())
            .background(radix::PageBackground::default().paint(&look))
            .crumb("Custom Control Examples", "Slider Styles")
            .title("Slider Styles")
            .lede("Eight looks for one Slider, each made locally with the SDK's own hooks. Click a panel to activate it.")
            .hero(Hero::full(grid))
            .caption(format!("{} of {} designs built", self.bodies.len(), DESIGNS.len()))
            .note(
                "Spike for issue #489. Each label names the lowest customization rung its design needs: builder options, a template modifier over the default template, a custom domain track, or a full SliderTemplate. Designs on the upper rungs use the SDK's slider builder directly, because the Radix builder does not expose those hooks.",
            )
    }
}

/// The destination's sidebar: its heading and one row per page. Slider Styles is the only page so
/// far, so it is always the selected one.
pub(crate) fn sidebar(look: &Look) -> AnyElement {
    let chrome = look.chrome();
    div()
        .id("custom-controls-sidebar")
        .size_full()
        .overflow_y_scroll()
        .p(px(8.))
        .text_color(chrome.body_text)
        .child(
            div()
                .px_2()
                .py_3()
                .text_size(px(11.))
                .text_color(chrome.muted_text)
                .child("CUSTOM CONTROL EXAMPLES"),
        )
        .children(PAGES.iter().map(|page| div().px_2().py_1().rounded_md().bg(chrome.content_background).child(*page)))
        .into_any_element()
}

/// Whether `spec` names a page of this destination: `Slider Styles` or `Custom Control Examples/Slider Styles`.
pub(crate) fn is_page(spec: &str) -> bool {
    let page = spec.split_once('/').map_or(spec, |(section, page)| {
        if section.trim().eq_ignore_ascii_case("Custom Control Examples") {
            page
        } else {
            ""
        }
    });
    PAGES.iter().any(|name| name.eq_ignore_ascii_case(page.trim()))
}

/// The pages of this destination, in order.
const PAGES: [&str; 1] = ["Slider Styles"];

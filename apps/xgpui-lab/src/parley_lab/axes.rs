//! Variable Axes: Roboto Flex's weight, width, slant and optical size, edited live. Dragging a
//! slider previews through `xgpui_parley::VariationPreview`, which reuses a bounded set of
//! instances; releasing applies the exact coordinates. The page also lists the font's axes and
//! GSUB/GPOS features as the backend reports them. Ported from `xgpui-ext-lab`'s text lab
//! (`axes.rs`).
use std::sync::Arc;

use anyhow::{Context as _, Result, ensure};
use gpui::{
    Context, Entity, Font, FontQuery, FontTag, FontVariations, IntoElement, Render, TextRun, VariationAxisInfo, Window,
    div, prelude::*, px,
};
use lucide_svg_static::Icon;
use xgpui_luma::controls::{button::Button, slider::Slider, slider::SliderEvent};
use xgpui_luma::prelude::HasPresenter as _;
use xgpui_luma_look_radix::{self as radix, Look};
use xgpui_parley::VariationPreview;

use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, PanelShell, Param, ParametersPanel, TextRole, text};

/// The family the page edits.
const FAMILY: &str = "Roboto Flex";
pub(super) const FONT: &[u8] = include_bytes!("../../assets/samples/fonts/RobotoFlex.ttf");
/// How many distinct preview instances a drag may create before previews are held.
const LIMIT: usize = 512;
const SPECIMEN: &str = "Hamburgefonts 012345";
const WRAPPING: &str = "Hamburgefonts 012345 · Hamburgefonts 012345 · Hamburgefonts 012345";
const SPECIMEN_SIZE: f32 = 32.;
const WRAPPING_SIZE: f32 = 16.;
/// The axes the page edits: tag, label and slider step.
const CONTROLS: [(FontTag, &str, f32); 4] = [
    (FontTag::WEIGHT, "Weight", 10.),
    (FontTag::WIDTH, "Width", 1.),
    (FontTag::SLANT, "Slant", 0.25),
    (FontTag::OPTICAL_SIZE, "Optical size", 1.),
];
/// Presets: name and the weight, width, slant and optical size they set. The first resets to each
/// axis's default.
const PRESETS: [(&str, Option<[f32; 4]>); 4] = [
    ("Default", None),
    ("Condensed", Some([400., 50., 0., 14.])),
    ("Slanted", Some([400., 100., -10., 14.])),
    ("Wide + optical 72", Some([700., 150., -5., 72.])),
];

const NOTE: &str = "Dragging previews through a bounded set of font instances so the text keeps up with the pointer; releasing applies the exact value. Keyboard steps apply at once. If a drag reaches the preview limit, the last preview is held until release.";

struct Axis {
    info: VariationAxisInfo,
    label: &'static str,
    step: f32,
}

/// The axes, their values and the font they produce. Free of any window, so it can be tested.
struct Controls {
    axes: Vec<Axis>,
    values: Vec<f32>,
    preview: VariationPreview,
    font: Font,
    /// Why the last preview was held, if it was.
    error: Option<String>,
}

impl Controls {
    /// Controls for Roboto Flex on `text_system`, or `None` when the backend cannot apply explicit
    /// variations or report the font's axes.
    fn for_text_system(text_system: &gpui::TextSystem) -> Result<Option<Self>> {
        if !text_system.font_capabilities().static_variations {
            return Ok(None);
        }
        let id = flex_id(text_system)?;
        let FontQuery::Supported(available) = text_system.font_axes(id)? else {
            return Ok(None);
        };
        Self::new(available, LIMIT).map(Some)
    }

    fn new(available: Vec<VariationAxisInfo>, capacity: usize) -> Result<Self> {
        let axes = CONTROLS
            .iter()
            .map(|&(tag, label, step)| {
                let info = available
                    .iter()
                    .find(|axis| axis.tag == tag)
                    .with_context(|| format!("{FAMILY} is missing {tag}"))?
                    .clone();
                ensure!(info.min_value < info.max_value, "axis {tag} has no usable range");
                Ok(Axis { info, label, step })
            })
            .collect::<Result<Vec<_>>>()?;
        let values = axes.iter().map(|axis| axis.info.default_value).collect::<Vec<_>>();
        let mut preview = VariationPreview::new(
            gpui::font(FAMILY),
            axes.iter().map(|axis| (axis.info.clone(), axis.step)),
            capacity,
        )?;
        let settings = FontVariations::new(axes.iter().zip(&values).map(|(axis, value)| (axis.info.tag, *value)))?;
        // Start from the exact default instance; only drags show previews.
        let mut font = preview.font(&settings)?;
        font.variations = settings;
        Ok(Self { axes, values, preview, font, error: None })
    }

    fn settings(&self) -> FontVariations {
        FontVariations::new(self.axes.iter().zip(&self.values).map(|(axis, &value)| (axis.info.tag, value)))
            .expect("slider coordinates are finite and each axis has a unique tag")
    }

    /// Show the current values through the preview's bounded instances.
    fn preview(&mut self) {
        match self.preview.font(&self.settings()) {
            Ok(font) => {
                self.font = font;
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Preview held: {error}. Release to apply the exact value.")),
        }
    }

    /// Apply the exact current values.
    fn commit(&mut self) {
        self.font.variations = self.settings();
        self.error = None;
    }

    fn set(&mut self, axis: usize, value: f32) {
        self.values[axis] = value.clamp(self.axes[axis].info.min_value, self.axes[axis].info.max_value);
        self.commit();
    }

    fn preset(&mut self, preset: usize) {
        self.values = match PRESETS[preset].1 {
            Some(values) => values.to_vec(),
            None => self.axes.iter().map(|axis| axis.info.default_value).collect(),
        };
        self.commit();
    }
}

/// The page's widgets: one slider per axis and the preset buttons.
struct Widgets {
    sliders: Vec<Slider>,
    presets: Vec<Entity<Button>>,
}

pub(crate) struct AxesLab {
    look: Arc<Look>,
    /// `None` when the backend cannot edit axes, with the reason.
    controls: Result<Controls, String>,
    widgets: Option<Widgets>,
    /// The slider being dragged, so its changes preview rather than apply.
    dragging: Option<usize>,
    /// The font's axes and GSUB/GPOS features, as the backend reports them.
    inspection: (String, String),
}

impl AxesLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let _ = cx.text_system().add_fonts(vec![FONT.into()]);
        let inspection = inspect(cx.text_system());
        let controls = match Controls::for_text_system(cx.text_system()) {
            Ok(Some(controls)) => Ok(controls),
            Ok(None) => Err("This text system cannot apply explicit font variations.".to_owned()),
            Err(error) => Err(format!("{error:#}")),
        };
        let widgets = controls.as_ref().ok().map(|controls| Widgets::new(&look, controls, cx));
        Self { look, controls, widgets, dragging: None, inspection }
    }

    /// A slider event for axis `index`: drags preview, keyboard steps and releases apply.
    fn slider_event(&mut self, index: usize, event: &SliderEvent, cx: &mut Context<Self>) {
        let Ok(controls) = &mut self.controls else { return };
        match *event {
            SliderEvent::DragStarted { .. } => self.dragging = Some(index),
            SliderEvent::ValueChanged { value, .. } => {
                if self.dragging == Some(index) {
                    controls.values[index] = value;
                    controls.preview();
                } else {
                    controls.set(index, value);
                }
            }
            SliderEvent::DragEnded { value, .. } | SliderEvent::Commit { value, .. } => {
                self.dragging = None;
                controls.set(index, value);
            }
            _ => return,
        }
        cx.notify();
    }

    /// Keep the sliders on the values a preset set.
    fn sync_sliders(&self, cx: &mut Context<Self>) {
        let (Ok(controls), Some(widgets)) = (&self.controls, &self.widgets) else {
            return;
        };
        for (slider, &value) in widgets.sliders.iter().zip(&controls.values) {
            if (slider.read(cx).value() - value).abs() > 1e-4 {
                slider.update(cx, |slider, cx| slider.set_value(value, cx));
            }
        }
    }

    /// The font's axes and features as the text system reports them. They are long lists, so they
    /// wrap in a panel rather than sit on a card's single line.
    fn inspection_panel(&self) -> PanelShell {
        let look = &self.look;
        let row = |label: &str, value: &str| {
            div().flex().flex_col().gap_1().child(text(look, TextRole::Label, label.to_owned())).child(text(
                look,
                TextRole::Caption,
                value.to_owned(),
            ))
        };
        PanelShell::new(FAMILY)
            .subtitle("Axes (range and default) and GSUB/GPOS features, as the text system reports them.")
            .child(
                div()
                    .debug_selector(|| "axes-inspection".into())
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(row("Axes", &self.inspection.0))
                    .child(row("Features", &self.inspection.1)),
            )
    }

    fn hero(&self, controls: &Controls) -> impl IntoElement {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        let plate = || {
            div()
                .p_3()
                .border_1()
                .border_color(chrome.border)
                .bg(chrome.panel_background)
                .text_color(chrome.body_text)
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                plate()
                    .debug_selector(|| "axes-specimen".into())
                    .font(controls.font.clone())
                    .text_size(px(SPECIMEN_SIZE))
                    .child(SPECIMEN),
            )
            .child(
                plate()
                    .debug_selector(|| "axes-wrapping".into())
                    .max_w(px(420.))
                    .font(controls.font.clone())
                    .text_size(px(WRAPPING_SIZE))
                    .child(WRAPPING),
            )
    }
}

impl Widgets {
    fn new(look: &Look, controls: &Controls, cx: &mut Context<AxesLab>) -> Self {
        let sliders = controls
            .axes
            .iter()
            .enumerate()
            .map(|(index, axis)| {
                radix::Slider::new(format!("axes-{}", axis.info.tag))
                    .look(look)
                    .size(radix::SliderSize::One)
                    .range(axis.info.min_value..axis.info.max_value)
                    .step(axis.step)
                    .value(controls.values[index])
                    .on_event(cx, move |lab: &mut AxesLab, event, cx| lab.slider_event(index, event, cx))
                    .spawn(cx)
            })
            .collect();
        let presets = PRESETS
            .iter()
            .enumerate()
            .map(|(index, (label, _))| {
                radix::Button::new(format!("axes-preset-{index}"))
                    .look(look)
                    .outline()
                    .label(*label)
                    .on_activate(cx, move |lab: &mut AxesLab, cx| {
                        if let Ok(controls) = &mut lab.controls {
                            controls.preset(index);
                        }
                        cx.notify();
                    })
                    .spawn(cx)
            })
            .collect();
        Self { sliders, presets }
    }
}

/// Roboto Flex's face. `resolve_font` falls back to another family when a font is missing, so
/// check what it found.
fn flex_id(text_system: &gpui::TextSystem) -> Result<gpui::FontId> {
    let id = text_system.resolve_font(&gpui::font(FAMILY));
    let found = text_system.get_font_for_id(id).map(|font| font.family);
    ensure!(found.as_deref() == Some(FAMILY), "{FAMILY} is not registered (found {found:?})");
    Ok(id)
}

/// The font's axes and its GSUB/GPOS feature tags, or why they are unavailable.
fn inspect(text_system: &gpui::TextSystem) -> (String, String) {
    let capabilities = text_system.font_capabilities();
    if !capabilities.axis_introspection && !capabilities.feature_introspection {
        let unavailable = "unavailable on this text system".to_owned();
        return (unavailable.clone(), unavailable);
    }
    let id = match flex_id(text_system) {
        Ok(id) => id,
        Err(error) => {
            let missing = format!("{error:#}");
            return (missing.clone(), missing);
        }
    };
    let axes = match text_system.font_axes(id) {
        Ok(FontQuery::Supported(axes)) => axes
            .into_iter()
            .map(|axis| format!("{} {}–{} ({})", axis.tag, axis.min_value, axis.max_value, axis.default_value))
            .collect::<Vec<_>>()
            .join(" · "),
        Ok(FontQuery::Unsupported) => "unsupported".into(),
        Err(error) => format!("{error:#}"),
    };
    let features = match text_system.opentype_features(id) {
        Ok(FontQuery::Supported(features)) => {
            features.into_iter().map(|feature| feature.tag.to_string()).collect::<Vec<_>>().join(", ")
        }
        Ok(FontQuery::Unsupported) => "unsupported".into(),
        Err(error) => format!("{error:#}"),
    };
    (axes, features)
}

impl MiniApp for AxesLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        // A drag cut short by leaving applies what it reached.
        if self.dragging.take().is_some()
            && let Ok(controls) = &mut self.controls
        {
            controls.commit();
        }
    }
}

impl Render for AxesLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_sliders(cx);
        let look = &self.look;
        let screen = LabScreen::new("parley-axes", look.clone())
            .crumb("xgpui-parley", "Variable Axes")
            .title("Variable Axes")
            .lede("Edit Roboto Flex's weight, width, slant and optical size live. Dragging previews through a bounded set of instances; releasing applies the exact value.");
        let (Ok(controls), Some(widgets)) = (&self.controls, &self.widgets) else {
            let reason =
                self.controls.as_ref().err().cloned().unwrap_or_else(|| "the sliders were not built".to_owned());
            return screen
                .notice(Some(format!("Axis editing is unavailable: {reason}")))
                .section_panel(self.inspection_panel());
        };
        let runs = [TextRun { len: SPECIMEN.len(), font: controls.font.clone(), ..Default::default() }];
        let advance = window.text_system().layout_line(SPECIMEN, px(SPECIMEN_SIZE), &runs, None).width;
        let params = controls.axes.iter().zip(&controls.values).zip(&widgets.sliders).map(|((axis, value), slider)| {
            Param::new(
                format!("{} ({})", axis.label, axis.info.tag),
                text(look, TextRole::Value, format!("{value:.2}")),
                slider.clone(),
            )
            .range(format!("{}–{}", axis.info.min_value, axis.info.max_value))
        });
        let mut screen = screen
            .hero(Hero::full(self.hero(controls).into_any_element()))
            .caption(format!(
                "{} · {:.2} px advance at {SPECIMEN_SIZE:.0} px",
                controls
                    .axes
                    .iter()
                    .zip(&controls.values)
                    .map(|(axis, value)| format!("{} {value}", axis.info.tag))
                    .collect::<Vec<_>>()
                    .join(" · "),
                f32::from(advance),
            ))
            .notice(controls.error.clone())
            .section_panel(ParametersPanel::new("Axes").subtitle("Arrows step; Shift for larger steps.").params(params))
            .cards([LabCard::new("Preview").icon(Icon::Gauge).subtitle("VariationPreview instances").values([
                ("in use", controls.preview.admitted_instances().to_string()),
                ("limit", LIMIT.to_string()),
                (
                    "state",
                    if controls.font.variations.is_preview() {
                        "preview"
                    } else {
                        "exact"
                    }
                    .to_owned(),
                ),
            ])])
            .section_panel(self.inspection_panel())
            .note(NOTE);
        for preset in &widgets.presets {
            screen = screen.action(preset.clone());
        }
        screen
    }
}

#[cfg(test)]
mod tests;

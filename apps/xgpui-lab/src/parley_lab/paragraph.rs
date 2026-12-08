//! Source text-lab paragraph editor, isolated Parley cache and retained CPU raster preview.
#[path = "paragraph/input.rs"]
mod input;
#[path = "paragraph/labels.rs"]
mod labels;

use anyhow::{Result, ensure};
use crate::screen::{Hero, LabScreen, PanelShell, properties, labeled_control, text as label_text, TextRole};
use super::palette;
use gpui::{
    App, Bounds, Context, ElementInputHandler, FocusHandle, Focusable, Font, FontFallbacks, FontRun, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParagraphPosition, Pixels, PlatformParagraphLayout, Point, Render,
    ParagraphShapeOptions, TextAffinity, TextDirection, TextSystem, VisualDirection, Window, WindowTextSystem, canvas,
    div, fill, prelude::*, px, rgb,
};
#[cfg(not(target_family = "wasm"))]
use std::time::Instant;
use std::{hint::black_box, rc::Rc, sync::Arc};
#[cfg(target_family = "wasm")]
use web_time::Instant;

pub const FONTS: [&[u8]; 2] = [
    include_bytes!("../../assets/samples/fonts/NotoSansArabic.ttf"),
    include_bytes!("../../assets/samples/fonts/NotoSansHebrew.ttf"),
];
pub(super) const TEXTS: [(&str, &str); 4] = [
    (
        "LTR base / mixed scripts",
        "office café אבג 123 مرحبا e\u{301} — mixed text wraps across lines, with Latin, Hebrew and Arabic fallback. Select across script boundaries.",
    ),
    (
        "RTL base / Latin and numbers",
        "אבג שלום 123 office مرحبا — mixed text and numbers wrap together. café e\u{301} אבג 456 مرحبا",
    ),
    (
        "Explicit break / NBSP / ZWSP",
        "abc אבג مرحبا\u{2028}Keep A\u{a0}B together; allow zero\u{200b}width breaks. office affine e\u{301} אבג 123 مرحبا\u{2028}",
    ),
    (
        "Language-sensitive digits",
        "۴۵۶۷ اعداد ۱۲۳ — choose fa or ur to compare Persian and Urdu digit forms.",
    ),
];
/// Base directions for the paragraph, in choice order; the default comes first.
const DIRECTIONS: [(&str, TextDirection); 3] = [
    ("Auto", TextDirection::Auto),
    ("Right to left", TextDirection::RightToLeft),
    ("Left to right", TextDirection::LeftToRight),
];
/// Content languages in choice order; `None` leaves the language unspecified.
const LANGUAGES: [(&str, Option<&str>); 5] = [
    ("Unspecified", None),
    ("Arabic (ar)", Some("ar")),
    ("Persian (fa)", Some("fa")),
    ("Urdu (ur)", Some("ur")),
    ("Hebrew (he)", Some("he")),
];
/// IBM Plex weights and italics for the styled `typeset()` samples; synthetic bold and italic are
/// unsupported, so without them those runs would draw in the regular face.
const STYLE_FONTS: [&[u8]; 3] = [
    include_bytes!("../../assets/samples/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../../assets/samples/fonts/IBMPlexSans-Italic.ttf"),
    include_bytes!("../../assets/samples/fonts/IBMPlexSans-SemiBoldItalic.ttf"),
];

pub(super) fn font() -> Font {
    let mut font = gpui::font("IBM Plex Sans");
    font.fallbacks = Some(FontFallbacks::from_fonts(vec!["Noto Sans Hebrew".into(), "Noto Sans Arabic".into()]));
    font
}
fn runs(text: &str, system: &TextSystem) -> [FontRun; 1] {
    [FontRun { len: text.len(), font_id: system.resolve_font(&font()) }]
}
fn start() -> ParagraphPosition {
    ParagraphPosition { byte_index: 0, affinity: TextAffinity::Downstream }
}

#[derive(Clone, Default, serde::Serialize)]
pub struct Timing {
    first: f64,
    warm: f64,
    reflow: f64,
}
impl Timing {
    fn label(&self) -> String {
        format!("First {:.1} us | warm {:.2} us | reflow {:.1} us", self.first, self.warm, self.reflow)
    }
}
fn micros(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e6
}
fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

/// A separate window cache keeps diagnostics from prewarming the live UI cache.
pub fn measure(system: Arc<TextSystem>, iterations: usize) -> Result<Vec<Timing>> {
    ensure!((1..=1000).contains(&iterations), "expected 1..=1000 timing iterations");
    let window = WindowTextSystem::new(system.clone());
    let mut results = Vec::new();
    for (_, text) in TEXTS {
        let runs = runs(text, &system);
        let now = Instant::now();
        let first = window.layout_paragraph(text.into(), px(24.0), &runs, px(320.0))?;
        let first_time = micros(now);
        let mut warm = Vec::new();
        let mut reflow = Vec::new();
        for _ in 0..iterations {
            let now = Instant::now();
            let cached = window.layout_paragraph(text.into(), px(24.0), &runs, px(320.0))?;
            warm.push(micros(now));
            ensure!(Arc::ptr_eq(&first, &cached), "expected paragraph cache hit");
            black_box(cached);
        }
        // Every width is new; measure real reflow with retained shaping, not cache hits.
        for i in 0..iterations {
            let width = px(180.0 + i as f32 * 0.1);
            let now = Instant::now();
            black_box(window.layout_paragraph(text.into(), px(24.0), &runs, width)?);
            reflow.push(micros(now));
        }
        let timing = Timing { first: first_time, warm: median(warm), reflow: median(reflow) };

        results.push(timing);
    }

    Ok(results)
}

pub struct ParagraphLab {
    engine: Rc<super::Engine>,
    buttons: Vec<gpui::Entity<xgpui_luma::controls::button::Button>>,
    sample_choice: crate::lab_controls::Choice,
    direction_choice: crate::lab_controls::Choice,
    language_choice: crate::lab_controls::Choice,
    look: Arc<xgpui_luma_look_radix::Look>,
    /// The CPU preview and what it was drawn for: text, wrap width, scale and shaping options.
    raster: Option<(String, Pixels, f32, ParagraphShapeOptions, Arc<gpui::RenderImage>)>,
    raster_error: Option<String>,
    line_mode: bool,
    native_atlas: bool,
    sample: usize,
    /// Indices into `DIRECTIONS` and `LANGUAGES`: the paragraph's base direction and content language.
    direction: usize,
    language: usize,
    content: String,
    marked: Option<std::ops::Range<usize>>,
    preferred_x: Option<Pixels>,
    reveal_caret: bool,
    wide: bool,
    timings: Vec<Timing>,
    focus: FocusHandle,
    anchor: ParagraphPosition,
    caret: ParagraphPosition,
    dragging: bool,
    geometry: Option<(Bounds<Pixels>, Arc<dyn PlatformParagraphLayout>)>,
}
impl ParagraphLab {
    pub fn new(
        engine: Rc<super::Engine>,
        timings: Vec<Timing>,
        look: Arc<xgpui_luma_look_radix::Look>,
        cx: &mut Context<Self>,
    ) -> Self {
        use xgpui_luma::prelude::HasPresenter;
        let sample_choice = crate::lab_controls::Choice::new(
            "text-paragraph-sample",
            "Sample",
            &look,
            TEXTS.iter().map(|(label, _)| label.to_string()).collect(),
            0,
            cx,
            |this: &mut Self, index, cx| {
                this.sample = index;
                this.content = TEXTS[index].1.to_owned();
                this.marked = None;
                this.preferred_x = None;
                this.reveal_caret = false;
                this.anchor = start();
                this.caret = start();
                this.geometry = None;
                this.dragging = false;
                cx.notify();
            },
        );
        let mut choice = |id: &str, label: &str, options: Vec<String>, set: fn(&mut Self, usize)| {
            crate::lab_controls::Choice::new(
                id.to_owned(),
                label,
                &look,
                options,
                0,
                cx,
                move |this: &mut Self, index, cx| {
                    set(this, index);
                    // Shaping changes, so caret and selection geometry must be rebuilt.
                    this.geometry = None;
                    this.preferred_x = None;
                    this.dragging = false;
                    cx.notify();
                },
            )
        };
        let direction_choice = choice(
            "text-paragraph-direction",
            "Direction",
            DIRECTIONS.iter().map(|(label, _)| label.to_string()).collect(),
            |this, index| this.direction = index,
        );
        let language_choice = choice(
            "text-paragraph-language",
            "Language",
            LANGUAGES.iter().map(|(label, _)| label.to_string()).collect(),
            |this, index| this.language = index,
        );
        let _ = cx.text_system().add_fonts(STYLE_FONTS.iter().map(|data| (*data).into()).collect());
        let buttons = vec![
            xgpui_luma_look_radix::Button::new("paragraph-control-width")
                .look(look.as_ref())
                .outline()
                .label("Narrow / Wide")
                .on_activate(cx, |this: &mut Self, cx| {
                    this.wide = !this.wide;
                    this.geometry = None;
                    this.dragging = false;
                    cx.notify();
                })
                .spawn(cx),
        ];
        Self {
            engine,
            buttons,
            sample_choice,
            direction_choice,
            language_choice,
            look,
            raster: None,
            raster_error: None,
            line_mode: false,
            native_atlas: false,
            sample: 0,
            direction: 0,
            language: 0,
            content: TEXTS[0].1.to_owned(),
            marked: None,
            preferred_x: None,
            reveal_caret: false,
            wide: false,
            timings,
            focus: cx.focus_handle(),
            anchor: start(),
            caret: start(),
            dragging: false,
            geometry: None,
        }
    }
    pub(super) fn use_native_atlas(&mut self) {
        self.native_atlas = true;
    }
    pub(super) fn set_mode(&mut self, line: bool) {
        self.line_mode = line;
        self.dragging = false;
    }
    pub(super) fn set_timings(&mut self, timings: Vec<Timing>) {
        self.timings = timings;
    }
    fn width(&self, window: &Window) -> Pixels {
        px(if self.wide { 480.0 } else { 240.0 }).min((window.viewport_size().width - px(180.0)).max(px(80.0)))
    }
    /// The paragraph's base direction and content language.
    fn options(&self) -> ParagraphShapeOptions {
        let options = ParagraphShapeOptions::default().with_direction(DIRECTIONS[self.direction].1);
        match LANGUAGES[self.language].1 {
            Some(tag) => options.with_language(tag),
            None => options,
        }
    }
    fn layout(&self, window: &Window) -> Result<Arc<dyn PlatformParagraphLayout>> {
        let system = if self.native_atlas {
            window.text_system().as_ref()
        } else {
            &self.engine.cache
        };
        let runs = runs(&self.content, system);
        system.layout_paragraph_with_options(
            self.content.clone().into(),
            px(24.0),
            &runs,
            &self.options(),
            self.width(window),
        )
    }
    fn select_point(&mut self, point: Point<Pixels>) {
        if let Some((bounds, layout)) = &self.geometry
            && let Ok(hit) = layout.hit_test(point - bounds.origin)
        {
            self.caret = hit;
            self.preferred_x = None;
        }
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked.is_some() {
            return;
        } // Native IME owns composition keys.
        if self.edit_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if modifiers.platform || modifiers.control || modifiers.alt {
            return;
        }
        let direction = match event.keystroke.key.as_str() {
            "left" => VisualDirection::Left,
            "right" => VisualDirection::Right,
            _ => return,
        };
        if let Ok(layout) = self.layout(window) {
            let next = if self.anchor.byte_index != self.caret.byte_index && !modifiers.shift {
                let Ok(a) = layout.caret_bounds(self.anchor) else {
                    return;
                };
                let Ok(b) = layout.caret_bounds(self.caret) else {
                    return;
                };
                let anchor_first = a.top() < b.top() || (a.top() == b.top() && a.left() < b.left());
                if anchor_first == matches!(direction, VisualDirection::Left) {
                    self.anchor
                } else {
                    self.caret
                }
            } else {
                let Ok(next) = layout.move_visual(self.caret, direction) else {
                    return;
                };
                next
            };
            self.caret = next;
            self.preferred_x = None;
            self.reveal_caret = true;
            cx.stop_propagation();
            if !event.keystroke.modifiers.shift {
                self.anchor = next;
            }
            cx.notify();
        }
    }
}
impl Focusable for ParagraphLab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for ParagraphLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = TEXTS[self.sample].0;
        let text = self.content.clone();
        let width = self.width(window);
        let layout = self.layout(window);
        if !self.native_atlas
            && let Ok(layout) = &layout
        {
            let scale = window.scale_factor();
            let options = self.options();
            let fresh = self
                .raster
                .as_ref()
                .is_none_or(|(source, w, s, o, _)| source != &text || *w != width || *s != scale || *o != options);
            if fresh {
                let rendered = super::raster::render(
                    &*self.engine.backend,
                    layout.runs(),
                    layout.font_size(),
                    layout.size(),
                    scale,
                    0.,
                );
                match rendered {
                    Ok(image) => {
                        self.raster = Some((text.clone(), width, scale, options, image));
                        self.raster_error = None;
                    }
                    Err(error) => {
                        self.raster = None;
                        self.raster_error = Some(error.to_string());
                    }
                }
            }
        }
        let native_atlas = self.native_atlas;
        let raster = self.raster.as_ref().map(|(_, _, _, _, image)| image.clone());
        let mut root = LabScreen::new("parley-paragraph", self.look.clone())
            .crumb("xgpui-parley", "Paragraphs").title("Paragraphs")
            .lede("Explore editing, selection and mixed-direction text as a paragraph reflows.")
            .caption(format!("{label} · {:.0} px wrap · {} bytes · {}", f32::from(width), self.content.len(), if native_atlas {"native glyph atlas"} else {"CPU raster preview"}))
            .control(labeled_control(&self.look, self.sample_choice.clone().into_element()))
            .control(labeled_control(&self.look, self.direction_choice.clone().into_element()))
            .control(labeled_control(&self.look, self.language_choice.clone().into_element()))
            .panels(PanelShell::new("Selection / live").child(properties(&self.look, [
                ("Anchor",format!("{} {:?}",self.anchor.byte_index,self.anchor.affinity)),
                ("Caret",format!("{} {:?}",self.caret.byte_index,self.caret.affinity)),
                ("Composition",format!("{:?}", self.marked)),
            ])),PanelShell::new("CPU seed timings").child(label_text(&self.look,TextRole::Value,
                self.timings.get(self.sample).map_or_else(|| "Not measured yet".to_owned(), Timing::label))))
            .section_panel(self.labels_panel())
            .notice((!super::paragraph_api::typeset_installed(cx)).then_some(
                "typeset() needs the Parley text system, so the labels below fall back to plain text; relaunch without --text-system=native to see them as intended.",
            ))
            .note("Click or drag to select; Left/Right move visually and Shift extends selection. Type or use IME; Enter adds a line break. Clipboard shortcuts and grapheme deletion use the retained paragraph model.")
            .credits("Run CPU diagnostics on Text Shaping to refresh seed timings: first layout, warm cache hit and new-width reflow median. Backend state is shared; these are not frame or GPU measurements.");
        for button in &self.buttons {
            root = root.action(button.clone());
        }
        if let Some(error) = &self.raster_error {
            root = root.notice(Some(format!("Raster preview unavailable: {error}")));
        }
        match layout {
            Ok(layout) => {
                let height = layout.size().height;
                if self.line_mode {
                    let mut lines = std::collections::BTreeMap::new();
                    for byte_index in text.char_indices().map(|(index, _)| index).chain(std::iter::once(text.len())) {
                        if let Ok(rect) =
                            layout.caret_bounds(ParagraphPosition { byte_index, affinity: TextAffinity::Downstream })
                        {
                            lines.entry(f32::from(rect.top()).to_bits()).or_insert(Vec::new()).push(byte_index);
                        }
                    }
                    root = root.section(label_text(
                        &self.look,
                        TextRole::Value,
                        format!(
                            "{} visual lines · {:.1} × {:.1}px · {} resolved runs",
                            lines.len(),
                            f32::from(width),
                            f32::from(height),
                            layout.runs().len()
                        ),
                    ));
                    for (y, clusters) in lines {
                        root = root.section(label_text(
                            &self.look,
                            TextRole::Value,
                            format!(
                                "Baseline row at y={:.1}px · logical byte boundaries {:?}",
                                f32::from_bits(y),
                                clusters
                            ),
                        ));
                    }
                }
                let entity = cx.entity();
                let paint_entity = entity.clone();
                let marked = self.marked.clone();
                let focus = self.focus.clone();
                let reveal = self.reveal_caret;
                let anchor = self.anchor;
                let caret = self.caret;
                root = root.hero(Hero::full(
                    div()
                        .id("paragraph-surface")
                        .p_3()
                        .bg(rgb(palette::PAPER))
                        .flex_none()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                window.focus(&this.focus, cx);
                                this.select_point(event.position);
                                if !event.modifiers.shift {
                                    this.anchor = this.caret;
                                }
                                this.dragging = true;
                                cx.notify();
                            }),
                        )
                        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                            if this.dragging {
                                this.select_point(event.position);
                                cx.notify();
                            }
                        }))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, _| {
                                this.dragging = false;
                            }),
                        )
                        .on_mouse_up_out(
                            MouseButton::Left,
                            cx.listener(|this, _, _, _| {
                                this.dragging = false;
                            }),
                        )
                        .child(
                            canvas(
                                move |bounds, window, cx| {
                                    if reveal && let Ok(rect) = layout.caret_bounds(caret) {
                                        window.request_autoscroll(Bounds::new(bounds.origin + rect.origin, rect.size));
                                    }
                                    entity.update(cx, |this, _| {
                                        this.reveal_caret = false;
                                        this.geometry = Some((bounds, layout.clone()));
                                    });
                                    layout
                                },
                                move |bounds, layout, window, cx| {
                                    window.handle_input(&focus, ElementInputHandler::new(bounds, paint_entity), cx);
                                    if let Ok(rects) = layout.selection_bounds(anchor, caret) {
                                        for rect in rects {
                                            window.paint_quad(fill(
                                                Bounds::new(bounds.origin + rect.origin, rect.size),
                                                rgb(palette::SELECTION),
                                            ));
                                        }
                                    }
                                    if native_atlas {
                                        if let Err(error) = gpui::paint_paragraph(
                                            layout.as_ref(),
                                            bounds.origin,
                                            |_| rgb(palette::INK).into(),
                                            window,
                                        ) {
                                            eprintln!("Paragraph glyph atlas: {error:#}");
                                        }
                                    } else if let Some(image) = raster {
                                        let _ = window.paint_image(
                                            bounds,
                                            bounds,
                                            gpui::Corners::default(),
                                            image,
                                            0,
                                            false,
                                        );
                                    }
                                    if let Some(marked) = marked {
                                        let pos = |byte_index| ParagraphPosition {
                                            byte_index,
                                            affinity: TextAffinity::Downstream,
                                        };
                                        if let Ok(rects) = layout.selection_bounds(pos(marked.start), pos(marked.end)) {
                                            for rect in rects {
                                                window.paint_quad(fill(
                                                    Bounds::new(
                                                        bounds.origin
                                                            + gpui::point(rect.left(), rect.bottom() - px(1.0)),
                                                        gpui::size(rect.size.width, px(1.0)),
                                                    ),
                                                    rgb(palette::MARKED),
                                                ));
                                            }
                                        }
                                    }
                                    if let Ok(rect) = layout.caret_bounds(caret) {
                                        window.paint_quad(fill(
                                            Bounds::new(bounds.origin + rect.origin, rect.size),
                                            rgb(palette::CARET),
                                        ));
                                    }
                                },
                            )
                            .w(width)
                            .h(height),
                        ),
                ));
            }
            Err(error) => {
                self.geometry = None;
                root = root.notice(Some(format!("Paragraph unavailable: {error:#}")));
            }
        }
        div()
            .id("paragraph-lab")
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(root)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point, size};

    #[test]
    fn paragraph_lab_click_drag_visual_keys_and_width_controls() -> Result<()> {
        let mut cx = TestAppContext::single();
        cx.update(|cx| xgpui_luma::init(cx).unwrap());
        let window = cx.open_window(size(px(580.0), px(1000.0)), |_, cx| {
            ParagraphLab::new(
                crate::parley_lab::Engine::new().unwrap(),
                vec![Timing { first: 0.0, warm: 0.0, reflow: 0.0 }; TEXTS.len()],
                crate::theme::default_look(),
                cx,
            )
        });
        let lab = window.root(&mut cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        let draw = |visual: &mut VisualTestContext| {
            visual.draw(point(px(80.0), px(60.0)), size(px(580.0), px(1000.0)), |_, _| {
                div().size_full().child(lab.clone())
            });
        };
        draw(&mut visual);
        let (bounds, layout) = visual.update(|_, cx| lab.read(cx).geometry.clone().unwrap());
        assert_eq!(layout.source(), TEXTS[0].1);
        assert!(layout.runs().len() > 3);
        let click = bounds.origin + point(px(1.0), px(12.0));
        visual.simulate_click(click, Modifiers::default());
        visual.simulate_keystrokes("right shift-right");
        draw(&mut visual);
        visual.update(|_, cx| {
            let state = lab.read(cx);
            assert_ne!(state.anchor, state.caret);
            assert!(layout.source().is_char_boundary(state.caret.byte_index));
        });
        let end = layout.caret_bounds(ParagraphPosition {
            byte_index: "office café אבג".len(),
            affinity: TextAffinity::Upstream,
        })?;
        visual.simulate_mouse_down(click, MouseButton::Left, Modifiers::default());
        visual.simulate_mouse_move(
            bounds.origin + end.origin + point(px(0.0), end.size.height / 2.0),
            MouseButton::Left,
            Modifiers::default(),
        );
        visual.simulate_mouse_up(bounds.origin + end.origin, MouseButton::Left, Modifiers::default());
        visual.update(|_, cx| {
            let state = lab.read(cx);
            assert!(!state.dragging);
            assert!(!layout.selection_bounds(state.anchor, state.caret).unwrap().is_empty());
        });
        visual.update(|_, cx| {
            let button = lab.read(cx).buttons[0].clone();
            button.update(cx, |_, cx| cx.emit(xgpui_luma::controls::button::ButtonEvent::Activate));
        });
        visual.run_until_parked();
        draw(&mut visual);
        visual.update(|_, cx| {
            let state = lab.read(cx);
            assert!(state.wide);
            assert!(state.geometry.as_ref().unwrap().1.size().height < layout.size().height);
        });
        visual.update(|_, cx| {
            let choice = lab.read(cx).sample_choice.clone();
            choice.select(1, cx);
        });
        visual.run_until_parked();
        draw(&mut visual);
        visual.update(|_, cx| {
            let state = lab.read(cx);
            assert_eq!(state.sample, 1);
            assert_eq!(state.caret, start());
            assert_eq!(state.geometry.as_ref().unwrap().1.source(), TEXTS[1].1);
        });
        Ok(())
    }

    /// The page on its own window, drawn at `size`, with `typeset()` on the window's Parley backend.
    fn parley_page(cx: &mut TestAppContext) -> (gpui::Entity<ParagraphLab>, VisualTestContext) {
        cx.update(|cx| xgpui_luma::init(cx).unwrap());
        let window = cx.open_window(size(px(1100.0), px(1600.0)), |_, cx| {
            ParagraphLab::new(
                crate::parley_lab::Engine::new().unwrap(),
                vec![Timing { first: 0.0, warm: 0.0, reflow: 0.0 }; TEXTS.len()],
                crate::theme::default_look(),
                cx,
            )
        });
        let lab = window.root(cx).unwrap();
        let visual = VisualTestContext::from_window(window.into(), cx);
        (lab, visual)
    }

    fn draw(lab: &gpui::Entity<ParagraphLab>, visual: &mut VisualTestContext) {
        let lab = lab.clone();
        visual.draw(point(px(0.0), px(0.0)), size(px(1100.0), px(1600.0)), move |_, _| {
            div().size_full().child(lab.clone())
        });
    }

    #[test]
    fn direction_and_language_reshape_the_paragraph() {
        let mut cx = TestAppContext::single();
        let (lab, mut visual) = parley_page(&mut cx);
        draw(&lab, &mut visual);
        let start_x = |visual: &mut VisualTestContext| {
            let (_, layout) = visual.update(|_, cx| lab.read(cx).geometry.clone().unwrap());
            let caret = layout.caret_bounds(start()).unwrap();
            (f32::from(caret.left()), f32::from(layout.size().width))
        };
        let (auto, width) = start_x(&mut visual);
        assert!(auto < width / 2., "the Latin sample starts at the left under Auto");
        let direction = visual.update(|_, cx| lab.read(cx).direction_choice.clone());
        visual.update(|_, cx| direction.select(1, cx));
        draw(&lab, &mut visual);
        let (rtl, width) = start_x(&mut visual);
        assert!(rtl > width / 2., "a right-to-left base starts the paragraph at the right: {rtl} of {width}");

        // The digits sample shapes differently for Persian and Urdu.
        let (sample, language) =
            visual.update(|_, cx| (lab.read(cx).sample_choice.clone(), lab.read(cx).language_choice.clone()));
        visual.update(|_, cx| sample.select(3, cx));
        let shaped = |index: usize, visual: &mut VisualTestContext| {
            visual.update(|_, cx| language.select(index, cx));
            draw(&lab, visual);
            let (_, layout) = visual.update(|_, cx| lab.read(cx).geometry.clone().unwrap());
            format!("{:?}", layout.runs())
        };
        let persian = shaped(2, &mut visual);
        let urdu = shaped(3, &mut visual);
        assert_ne!(persian, urdu, "fa and ur pick different digit glyphs");
        visual.update(|_, cx| assert_eq!(lab.read(cx).options().language.as_deref(), Some("ur")));
    }

    #[test]
    fn the_labels_panel_keeps_fixed_cells_and_clamps_the_tooltip() {
        let backend = crate::parley_lab::application_text_system().unwrap();
        let mut cx = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, backend.clone());
        cx.update(|cx| crate::parley_lab::paragraph_api::install_typeset(backend, cx));
        let (lab, mut visual) = parley_page(&mut cx);
        draw(&lab, &mut visual);
        for row in 0..labels::CELLS.len() {
            for (_, cut) in labels::CUTS {
                let name: &'static str = Box::leak(format!("paragraph-cell-{row}-{cut}").into_boxed_str());
                let cell = visual.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
                assert!((f32::from(cell.size.width) - 150.).abs() < 1., "{name} keeps its width: {:?}", cell.size);
            }
        }
        let tooltip = visual.debug_bounds("paragraph-tooltip").unwrap();
        let clamp = visual.debug_bounds("paragraph-clamp").unwrap();
        assert!(tooltip.size.height > clamp.size.height, "the clamp stops at two lines");
        for slot in ["paragraph-styled", "paragraph-styled-cell"] {
            assert!(visual.debug_bounds(slot).is_some(), "{slot}");
        }
    }

    #[test]
    fn the_styled_samples_find_real_plex_weights() {
        let backend = crate::parley_lab::application_text_system().unwrap();
        let mut cx = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, backend);
        let (_lab, mut visual) = parley_page(&mut cx);
        visual.update(|window, _| {
            for (weight, style) in [
                (gpui::FontWeight::SEMIBOLD, gpui::FontStyle::Normal),
                (gpui::FontWeight::NORMAL, gpui::FontStyle::Italic),
                (gpui::FontWeight::SEMIBOLD, gpui::FontStyle::Italic),
            ] {
                let mut font = gpui::font("IBM Plex Sans");
                font.weight = weight;
                font.style = style;
                let id = window.text_system().resolve_font(&font);
                let resolved = window.text_system().get_font_for_id(id).unwrap();
                assert_eq!(
                    (resolved.family.as_ref(), resolved.weight, resolved.style),
                    ("IBM Plex Sans", weight, style)
                );
            }
        });
    }
}

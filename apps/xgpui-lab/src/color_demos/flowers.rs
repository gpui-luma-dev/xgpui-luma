//! Flowers Photo Comparison: WebKit's ProPhoto RGB photograph through xgpui's named ProPhoto
//! pipeline into bounded Display P3 or Rec.2020 storage, beside WebKit's own sRGB version. Drag the
//! wipe on the photo to compare them; pinch or scroll to zoom, drag to pan, click to inspect a
//! pixel. Adapted from
//! `xgpui-ext-lab`'s color lab (`chromaticity/flowers.rs`); its verification checks stay there.
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use gpui::{
    Bounds, ContentMask, Context, CustomGeometry, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PinchEvent, Pixels, Point, Render, ScrollDelta, ScrollEvent, Window, WindowColorMode, canvas, div,
    fill, outline, point, prelude::*, px, rgb, size,
};
use lucide_svg_static::Icon;
use xgpui_luma::{controls::button::Button, prelude::HasPresenter as _};
use xgpui_luma_look_radix::{self as radix, Look};
use xgpui_media::{LoadStatus, MediaImage};

use super::flowers_model::{
    self as model, DEFAULT_SELECTION, Decoded, HEIGHT, Inspect, MAPPING, OOG, OVERLAY, SLOTS, SRGB, STORAGE, WIDTH,
};
use crate::gamut_reveal::wake_for_upload;
use crate::lab_controls::{Choice, labels};
use crate::mini_app::MiniApp;
use crate::screen::{Hero, LabCard, LabScreen, TextRole, labeled_control, text};
use crate::theme::ColorVizLookExt as _;

/// The photo grows with the window up to this width, twice the laptop size, so the difference
/// between the sides is visible.
const PHOTO_MAX_WIDTH: f32 = 1200.;
/// A press that moves less than this is a click: it selects the pixel instead of panning.
const CLICK_SLOP: f32 = 3.;
/// Zoom per scrolled pixel, for a mouse wheel or a modified trackpad scroll.
const SCROLL_ZOOM: f32 = 0.005;
/// How close to the wipe divider a press grabs it, in pixels.
const WIPE_GRAB: f32 = 10.;
const MARKER: u32 = 0xfacc15;
const STORAGE_NAMES: [&str; 2] = ["Display P3", "Rec.2020"];
const MAPPING_NAMES: [&str; 2] = ["Clip", "ReduceChroma"];
const VIEW_NAMES: [&str; 3] = ["Wipe", "Overlay", "WebKit out-of-sRGB"];
const PRESENTATIONS: [&str; 2] = ["Extended", "sRGB preview"];

const NOTE: &str = "Wipe: WebKit's sRGB JPEG on the left, the ProPhoto JPEG through xgpui on the right; on a wide-gamut display the right side should look more saturated. Overlay: cyan leaves sRGB but fits storage; magenta leaves storage and is mapped. Out-of-storage pixels are mapped with the chosen method, so their ProPhoto values are not kept.";
const CREDITS: &str = "Flowers images courtesy of WebKit's Wide Gamut demo (webkit.org/blog-files/color-gamut/), retained unchanged. The JPEG channels are decoded raw and interpreted as ROMM RGB by xgpui; storage is bounded P3 or Rec.2020, so this is not full ProPhoto output. Visible differences depend on the display and OS; this is not a display measurement.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Wipe,
    Overlay,
    WebKit,
}

/// What the page shows. Every field is a control, or the wipe and selection on the photo.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Settings {
    storage: usize,
    mapping: usize,
    view: View,
    /// 1 fits the photo; up to `model::MAX_ZOOM`.
    zoom: f32,
    /// The image point in the middle of the view, as fractions of the image.
    center: (f32, f32),
    /// The wipe's position across the photo, 0 to 1.
    wipe: f32,
    selected: (u32, u32),
    /// Show the ProPhoto image as an sRGB preview rather than extended.
    preview: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            storage: 0,
            mapping: 1,
            view: View::Wipe,
            zoom: 1.,
            center: (0.5, 0.5),
            wipe: 0.5,
            selected: DEFAULT_SELECTION,
            preview: false,
        }
    }
}

struct Controls {
    presentation: Choice,
    storage: Choice,
    mapping: Choice,
    view: Choice,
}

impl Controls {
    fn new(look: &Look, settings: Settings, cx: &mut Context<FlowersLab>) -> Self {
        let mut choice =
            |id: &str, label: &str, options: Vec<String>, selected: usize, set: fn(&mut FlowersLab, usize)| {
                Choice::new(
                    format!("flowers-{id}"),
                    label,
                    look,
                    options,
                    selected,
                    cx,
                    move |lab: &mut FlowersLab, index, cx| {
                        set(lab, index);
                        cx.notify();
                    },
                )
            };
        Self {
            presentation: choice("presentation", "Presentation", labels(&PRESENTATIONS), 0, |lab, index| {
                lab.settings.preview = index == 1;
                if !lab.settings.preview {
                    lab.presentation_requested = false;
                }
            }),
            storage: choice("storage", "Storage", labels(&STORAGE_NAMES), settings.storage, |lab, index| {
                lab.settings.storage = index;
                lab.reinspect();
            }),
            mapping: choice("mapping", "Mapping", labels(&MAPPING_NAMES), settings.mapping, |lab, index| {
                lab.settings.mapping = index;
                lab.reinspect();
            }),
            view: choice("view", "View", labels(&VIEW_NAMES), 0, |lab, index| {
                lab.settings.view = [View::Wipe, View::Overlay, View::WebKit][index];
            }),
        }
    }
}

pub(crate) struct FlowersLab {
    look: Arc<Look>,
    controls: Controls,
    settings: Settings,
    receiver: Option<mpsc::Receiver<anyhow::Result<model::Prepared>>>,
    cancelled: Arc<AtomicBool>,
    source: Option<Arc<(Decoded, Decoded)>>,
    analysis: Option<model::Analysis>,
    jobs: Vec<Option<xgpui_media::ImageJob>>,
    images: Vec<Option<MediaImage>>,
    inspection: Option<anyhow::Result<Inspect>>,
    error: Option<String>,
    presentation_requested: bool,
    /// Why the window could not switch to extended output, if it couldn't.
    extended_unavailable: Option<String>,
    /// The photo's bounds, recorded while painting.
    photo: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    reset: gpui::Entity<Button>,
}

/// A press on the photo in progress.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    /// Moving the wipe divider.
    Wipe,
    /// Panning from where the press started; a press that never moves is a click.
    Pan { from: Point<Pixels>, center: (f32, f32), moved: bool },
}

impl Drop for FlowersLab {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl FlowersLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let _ = sender.send(model::prepare(&flag));
        });
        let settings = Settings::default();
        Self {
            controls: Controls::new(&look, settings, cx),
            reset: radix::Button::new("flowers-reset-view")
                .look(&look)
                .outline()
                .label("Reset view")
                .on_activate(cx, |lab: &mut Self, cx| {
                    lab.reset_view();
                    cx.notify();
                })
                .spawn(cx),
            look,
            settings,
            receiver: Some(receiver),
            cancelled,
            source: None,
            analysis: None,
            jobs: (0..SLOTS).map(|_| None).collect(),
            images: vec![None; SLOTS],
            inspection: None,
            error: None,
            presentation_requested: false,
            extended_unavailable: None,
            photo: Rc::new(Cell::new(Bounds::default())),
            drag: None,
        }
    }

    fn reinspect(&mut self) {
        if let Some(sources) = &self.source {
            let (source, reference) = &**sources;
            let settings = self.settings;
            self.inspection = Some(model::inspect(
                source,
                reference,
                settings.selected,
                STORAGE[settings.storage],
                MAPPING[settings.mapping],
            ));
        }
    }

    /// Take the prepared sources and any finished images; keep frames coming while loading.
    fn poll(&mut self, window: &mut Window) {
        if let Some(receiver) = &self.receiver {
            match receiver.try_recv() {
                Ok(Ok(prepared)) => {
                    self.source = Some(Arc::new((prepared.source, prepared.reference)));
                    self.analysis = Some(prepared.analysis);
                    self.jobs = prepared.jobs.into_iter().map(Some).collect();
                    self.receiver = None;
                    self.reinspect();
                }
                Ok(Err(error)) => {
                    self.error = Some(format!("Flowers preparation failed: {error:#}"));
                    self.receiver = None;
                }
                Err(mpsc::TryRecvError::Empty) => window.request_animation_frame(),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("Flowers preparation failed: the worker stopped".into());
                    self.receiver = None;
                }
            }
        }
        for (slot, image) in self.jobs.iter_mut().zip(&mut self.images) {
            let Some(job) = slot else { continue };
            if let Some(ready) = job.try_take() {
                *image = Some(ready);
                *slot = None;
                continue;
            }
            match job.status() {
                LoadStatus::Loading => window.request_animation_frame(),
                LoadStatus::Failed(error) => self.error = Some(error),
                _ => {}
            }
        }
        for image in self.images.iter().flatten() {
            if let xgpui_media::UploadStatus::Failed(error) = image.upload_status() {
                self.error = Some(format!("Image upload failed: {error}"));
            }
        }
    }

    /// The wipe divider's x position in the photo at `bounds`.
    fn divider(&self, bounds: Bounds<Pixels>) -> Pixels {
        bounds.origin.x + bounds.size.width * self.settings.wipe
    }

    fn reset_view(&mut self) {
        self.settings.zoom = 1.;
        self.settings.center = (0.5, 0.5);
    }

    /// A press on the photo: grab the wipe near its divider, otherwise start a pan that becomes a
    /// pixel selection if it never moves.
    fn press(&mut self, position: Point<Pixels>) {
        let bounds = self.photo.get();
        if !bounds.contains(&position) {
            return;
        }
        self.drag =
            Some(if self.settings.view == View::Wipe && (position.x - self.divider(bounds)).abs() <= px(WIPE_GRAB) {
                Drag::Wipe
            } else {
                Drag::Pan { from: position, center: self.settings.center, moved: false }
            });
    }

    fn drag(&mut self, position: Point<Pixels>) {
        let bounds = self.photo.get();
        if bounds.size.width <= px(0.) {
            return;
        }
        match &mut self.drag {
            Some(Drag::Wipe) => {
                self.settings.wipe =
                    (f32::from(position.x - bounds.origin.x) / f32::from(bounds.size.width)).clamp(0., 1.);
            }
            Some(Drag::Pan { from, center, moved }) => {
                let delta = position - *from;
                *moved |= f32::from(delta.x).hypot(f32::from(delta.y)) > CLICK_SLOP;
                if *moved {
                    let zoom = self.settings.zoom;
                    self.settings.center = model::clamp_center(
                        zoom,
                        (
                            center.0 - f32::from(delta.x) / (f32::from(bounds.size.width) * zoom),
                            center.1 - f32::from(delta.y) / (f32::from(bounds.size.height) * zoom),
                        ),
                    );
                }
            }
            None => {}
        }
    }

    /// The end of a press: a pan that never moved selects the pixel under it.
    fn release(&mut self, position: Point<Pixels>) {
        if let Some(Drag::Pan { moved: false, .. }) = self.drag.take() {
            let bounds = self.photo.get();
            let (fx, fy) = model::fraction_at(bounds, self.settings.zoom, self.settings.center, position);
            if (0. ..1.).contains(&fx) && (0. ..1.).contains(&fy) {
                self.settings.selected = ((fx * WIDTH as f32) as u32, (fy * HEIGHT as f32) as u32);
                self.reinspect();
            }
        }
    }

    /// Zoom by `factor` around `at`.
    fn zoom_by(&mut self, factor: f32, at: Point<Pixels>) {
        let bounds = self.photo.get();
        if bounds.size.width <= px(0.) {
            return;
        }
        let (zoom, center) =
            model::zoom_at(bounds, (self.settings.zoom, self.settings.center), self.settings.zoom * factor, at);
        self.settings.zoom = zoom;
        self.settings.center = center;
    }

    fn paint_image(image: &MediaImage, geometry: Bounds<Pixels>, wide: bool, window: &mut Window) {
        wake_for_upload(image, geometry, window);
        let geometry = CustomGeometry::RoundedRect { bounds: geometry, corner_radii: Default::default() };
        if wide && let Ok(image) = image.wide(None) {
            window.paint_custom(geometry, Arc::new(image));
            return;
        }
        window.paint_custom(geometry, Arc::new(image.clone()));
    }

    /// The photo: the chosen view at the current zoom and pan, the wipe divider and the selected pixel.
    fn photo(&self, native: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.look.chrome();
        let images = self.images.clone();
        let settings = self.settings;
        let prophoto = model::prophoto_slot(settings.storage, settings.mapping);
        let record = self.photo.clone();
        div()
            .id("flowers-photo")
            .debug_selector(|| "flowers-photo".into())
            .w_full()
            .aspect_ratio(WIDTH as f32 / HEIGHT as f32)
            .overflow_hidden()
            .border_1()
            .border_color(chrome.border)
            .bg(chrome.panel_background)
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|lab, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        lab.drag = None;
                        lab.reset_view();
                    } else {
                        lab.press(event.position);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|lab, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    lab.drag = None;
                } else if lab.drag.is_some() {
                    lab.drag(event.position);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|lab, event: &MouseUpEvent, _, cx| {
                    lab.release(event.position);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(|lab, _, _, _| lab.drag = None))
            // A mouse wheel, or a trackpad scroll with Command or Control, zooms around the cursor;
            // a plain trackpad scroll pans when zoomed in and otherwise scrolls the page.
            .on_scroll(cx.listener(|lab, event: &ScrollEvent, _, cx| {
                let modified = event.modifiers.platform || event.modifiers.control;
                match event.delta {
                    ScrollDelta::Pixels(delta) if !modified => {
                        if lab.settings.zoom <= 1. {
                            return;
                        }
                        let bounds = lab.photo.get();
                        let zoom = lab.settings.zoom;
                        let (x, y) = lab.settings.center;
                        lab.settings.center = model::clamp_center(
                            zoom,
                            (
                                x - f32::from(delta.x) / (f32::from(bounds.size.width) * zoom),
                                y - f32::from(delta.y) / (f32::from(bounds.size.height) * zoom),
                            ),
                        );
                    }
                    delta => {
                        let dy = f32::from(delta.pixel_delta(px(24.)).y);
                        lab.zoom_by((dy * SCROLL_ZOOM).clamp(-1., 1.).exp(), event.position);
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_pinch(cx.listener(|lab, event: &PinchEvent, _, cx| {
                lab.zoom_by((1. + event.delta).max(0.01), event.position);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, _, _| record.set(bounds),
                    move |bounds, _, window, _| {
                        let image_bounds = model::placement(bounds, settings.zoom, settings.center);
                        window.with_content_mask(Some(ContentMask { bounds }), |window| match settings.view {
                            View::Wipe => {
                                let split = bounds.origin.x + bounds.size.width * settings.wipe;
                                let left = Bounds::from_corners(bounds.origin, point(split, bounds.bottom_right().y));
                                let right = Bounds::from_corners(point(split, bounds.origin.y), bounds.bottom_right());
                                if let Some(image) = &images[SRGB] {
                                    window.with_content_mask(Some(ContentMask { bounds: left }), |w| {
                                        Self::paint_image(image, image_bounds, false, w)
                                    });
                                }
                                if let Some(image) = &images[prophoto] {
                                    window.with_content_mask(Some(ContentMask { bounds: right }), |w| {
                                        Self::paint_image(image, image_bounds, native, w)
                                    });
                                }
                                // The divider, with a grip to show it can be dragged.
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(split - px(1.), bounds.origin.y),
                                        size(px(2.), bounds.size.height),
                                    ),
                                    rgb(MARKER),
                                ));
                                let grip = size(px(10.), px(36.));
                                window.paint_quad(
                                    fill(
                                        Bounds::new(
                                            point(split - grip.width / 2., bounds.center().y - grip.height / 2.),
                                            grip,
                                        ),
                                        rgb(MARKER),
                                    )
                                    .corner_radii(px(3.)),
                                );
                            }
                            View::Overlay => {
                                if let Some(image) = &images[OVERLAY + settings.storage] {
                                    Self::paint_image(image, image_bounds, false, window);
                                }
                            }
                            View::WebKit => {
                                if let Some(image) = &images[OOG] {
                                    Self::paint_image(image, image_bounds, false, window);
                                }
                            }
                        });
                        let (x, y) = settings.selected;
                        let center = point(
                            image_bounds.origin.x + image_bounds.size.width * ((x as f32 + 0.5) / WIDTH as f32),
                            image_bounds.origin.y + image_bounds.size.height * ((y as f32 + 0.5) / HEIGHT as f32),
                        );
                        if bounds.contains(&center) {
                            let r = px(6.);
                            window.paint_quad(outline(
                                Bounds::new(center - point(r, r), size(r * 2., r * 2.)),
                                rgb(MARKER),
                                gpui::BorderStyle::Solid,
                            ));
                        }
                    },
                )
                .size_full(),
            )
    }

    /// The four pictures in a row under the photo, sharing its width: what the views show.
    fn thumbnails(&self, native: bool) -> impl IntoElement {
        let prophoto = model::prophoto_slot(self.settings.storage, self.settings.mapping);
        let tiles = [
            (SRGB, "WebKit sRGB", false),
            (prophoto, "ProPhoto mapped", native),
            (OVERLAY + self.settings.storage, "Our overlay", false),
            (OOG, "WebKit overlay", false),
        ];
        div().flex().w_full().gap_3().children(tiles.map(|(slot, label, wide)| {
            let image = self.images[slot].clone();
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div().w_full().aspect_ratio(WIDTH as f32 / HEIGHT as f32).overflow_hidden().child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                if let Some(image) = &image {
                                    Self::paint_image(image, bounds, wide, window);
                                }
                            },
                        )
                        .size_full(),
                    ),
                )
                .child(text(&self.look, TextRole::Label, label))
        }))
    }

    fn cards(&self) -> Vec<LabCard> {
        let percent = |count: usize| {
            self.analysis
                .as_ref()
                .map_or("—".into(), |a| format!("{:.2}%", count as f64 * 100. / a.pixels.max(1) as f64))
        };
        let outside = |i: usize| self.analysis.as_ref().map_or("—".into(), |a| percent(a.outside[i]));
        let fmt = |v: [f64; 3]| format!("{:.4} {:.4} {:.4}", v[0], v[1], v[2]);
        let flag = |v: [f64; 3]| if model::inside(v) { "inside" } else { "outside" }.to_owned();
        let (x, y) = self.settings.selected;
        let photo = LabCard::new("Photo").icon(Icon::Image).subtitle("Before mapping, of 1200 × 795 pixels").values([
            ("outside sRGB", outside(0)),
            ("outside P3", outside(1)),
            ("outside Rec.2020", outside(2)),
        ]);
        match &self.inspection {
            Some(Ok(i)) => vec![
                photo,
                LabCard::new(format!("Pixel ({x}, {y})")).icon(Icon::Crosshair).subtitle("Raw JPEG codes").values([
                    ("ProPhoto", format!("{:?}", i.codes)),
                    ("WebKit sRGB", format!("{:?}", i.reference)),
                    ("linear ROMM", fmt(i.linear)),
                    ("XYZ D65", fmt(i.xyz)),
                ]),
                LabCard::new("Before mapping").icon(Icon::Scan).subtitle("The pixel in each gamut").values([
                    ("sRGB", flag(i.before[0])),
                    ("P3", flag(i.before[1])),
                    ("Rec.2020", flag(i.before[2])),
                ]),
                LabCard::new("Stored")
                    .icon(Icon::Database)
                    .subtitle(format!(
                        "{}, {}",
                        STORAGE_NAMES[self.settings.storage], MAPPING_NAMES[self.settings.mapping]
                    ))
                    .values([
                        ("linear", format!("{:.4} {:.4} {:.4}", i.stored[0], i.stored[1], i.stored[2])),
                        ("alpha", format!("{:.2}", i.stored[3])),
                    ]),
            ],
            Some(Err(error)) => vec![photo, LabCard::new(format!("Pixel ({x}, {y})")).subtitle(format!("{error:#}"))],
            None => vec![photo, LabCard::new("Pixel").subtitle("Available once decoding finishes")],
        }
    }
}

impl MiniApp for FlowersLab {
    fn enter(&mut self, _page: &'static str, cx: &mut Context<Self>) {
        self.presentation_requested = false;
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {
        self.drag = None;
    }

    fn ready_for_capture(&self, _cx: &gpui::App) -> bool {
        self.receiver.is_none() && self.jobs.iter().all(Option::is_none)
    }
}

impl Render for FlowersLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.presentation_requested && !self.settings.preview {
            self.presentation_requested = true;
            cx.defer_in(window, |lab, window, cx| {
                lab.extended_unavailable =
                    window.set_color_mode(WindowColorMode::WideGamutSdr).err().map(|error| error.to_string());
                cx.notify();
            });
        }
        self.poll(window);
        let effective = window.color_status().effective();
        let native = !self.settings.preview && effective == WindowColorMode::WideGamutSdr;
        let fallback = (!self.settings.preview && !native).then(|| {
            let reason = self.extended_unavailable.as_ref().map_or(String::new(), |reason| format!(" ({reason})"));
            format!("Extended output is not active on this window{reason}, so both sides of the wipe are sRGB and look the same.")
        });
        let prophoto = model::prophoto_slot(self.settings.storage, self.settings.mapping);
        let loading = if self.receiver.is_some() {
            Some("Decoding WebKit's Flowers JPEGs and preparing the storage variants…".to_owned())
        } else {
            self.jobs[prophoto].is_some().then(|| {
                format!(
                    "Mapping the ProPhoto photo into {} with {}…",
                    STORAGE_NAMES[self.settings.storage], MAPPING_NAMES[self.settings.mapping]
                )
            })
        };
        let choice = |choice: &Choice| labeled_control(&self.look, choice.clone().into_element());
        let controls = div()
            .debug_selector(|| "flowers-controls".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(choice(&self.controls.view))
            .child(choice(&self.controls.storage))
            .child(choice(&self.controls.mapping))
            .child(choice(&self.controls.presentation))
            .child(self.reset.clone());
        let hero = div()
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .child(controls)
            .child(self.photo(native, cx))
            .child(self.thumbnails(native));
        LabScreen::new("flowers", self.look.clone())
            .crumb("xgpui-color", "Flowers Photo Comparison")
            .title("Flowers Photo Comparison")
            .lede("A ProPhoto RGB photograph through xgpui's ProPhoto pipeline into Display P3 or Rec.2020 storage, beside WebKit's sRGB version. Drag the yellow wipe to compare; pinch or scroll to zoom, drag to pan, click to inspect a pixel, double-click to reset.")
            .hero(Hero::fixed(hero, px(PHOTO_MAX_WIDTH)))
            .caption(format!(
                "Storage {} · {} · {} · zoom {:.1}× · window output {effective:?}",
                STORAGE_NAMES[self.settings.storage],
                MAPPING_NAMES[self.settings.mapping],
                if native { "extended" } else { "sRGB" },
                self.settings.zoom,
            ))
            .notice(loading)
            .notice(fallback)
            .notice(self.error.clone())
            .cards(self.cards())
            .note(NOTE)
            .credits(CREDITS)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests;

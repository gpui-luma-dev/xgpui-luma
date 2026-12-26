//! Offline media-lab fixtures, bounded image loading and native video presentation.
mod fixtures;
mod video_source;
mod views;
mod advanced;
mod tiled;
pub(crate) mod image_camera;
mod filters_screen;
mod image_screens;
mod adjustment_screens;
mod resource_screen;
mod resource_model;
mod palette;
mod video_screen;
#[cfg(all(test, feature = "test-support"))]
mod screen_tests;
pub(crate) mod benchmarks;

use crate::language::LabLabel as _;
use std::{sync::Arc, time::Instant};
use gpui::{AppContext, Context, Entity, SharedString, Pixels, Bounds};
use xgpui_luma::{
    interaction::surface::{Navigation, Surface, SurfaceExt, SurfacePolicy},
    controls::{button::Button, slider::Slider, switch::Switch, textfield::TextField},
};
use xgpui_luma_look_radix::{self as radix, Look};
use xgpui_media::{ImageJob, MediaImage, MediaLoader, MediaLimits, UploadLimits, UploadStatus, LoadStatus, ImageFilter};
use fixtures::Fixtures;

const MIB: usize = 1024 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Sample,
    Reload,
    Burst,
    Jobs,
    Budget,
    Reset,
    Filters,
    Tint,
    Stop,
    Format,
    Pause,
    VideoBurst,
    Open,
    Sweep,
    Animate,
    Blur,
    Quality,
    Wide,
    Restart,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parameter {
    Zoom,
    PanX,
    PanY,
    Opacity,
    Radius,
    Brightness,
    Contrast,
    Saturation,
    Hue,
    Exposure,
    LinearContrast,
    LinearSaturation,
    Vignette,
}
impl Parameter {
    fn config(self) -> (&'static str, f32, f32, f32) {
        match self {
            Self::Zoom => ("Zoom", 0.1, 4., 1.),
            Self::PanX => ("Pan X", -300., 300., 0.),
            Self::PanY => ("Pan Y", -200., 200., 0.),
            Self::Opacity => ("Opacity", 0., 1., 1.),
            Self::Radius => ("Corners", 0., 64., 16.),
            Self::Brightness => ("Brightness", 0., 2., 1.),
            Self::Contrast => ("Contrast", 0., 2., 1.),
            Self::Saturation => ("Saturation", 0., 2., 1.),
            Self::Exposure => ("Exposure EV", -2., 2., 0.),
            Self::LinearContrast => ("Linear contrast", 0., 2., 1.),
            Self::LinearSaturation => ("Linear saturation", 0., 2., 1.),
            Self::Vignette => ("Vignette", 0., 0.8, 0.),
            Self::Hue => ("Hue rotation", 0., 360., 0.),
        }
    }
    /// Accepted range as shown next to a parameter label.
    fn range_label(self) -> &'static str {
        match self {
            Self::Radius => "0–64 px",
            Self::Hue => "0–360°",
            Self::Opacity => "0–1",
            Self::Zoom => "0.1–4×",
            Self::PanX => "−300–300 px",
            Self::PanY => "−200–200 px",
            Self::Exposure => "−2–2 EV",
            Self::Vignette => "0–0.8",
            _ => "0–2",
        }
    }
    /// Fixed decimals per quantity: factors `0.00`, pixels `0`, angles `0.0`.
    fn format(self, value: f32) -> String {
        match self {
            Self::Radius => format!("{value:.0}"),
            Self::Hue => format!("{value:.1}"),
            _ => format!("{value:.2}"),
        }
    }
    fn parse(self, text: &str) -> Option<f32> {
        let (_, min, max, _) = self.config();
        text.trim().parse::<f32>().ok().filter(|value| value.is_finite() && (min..=max).contains(value))
    }
}

const ALL_FIELDS: [Parameter; 13] = [
    Parameter::Zoom,
    Parameter::PanX,
    Parameter::PanY,
    Parameter::Opacity,
    Parameter::Radius,
    Parameter::Brightness,
    Parameter::Contrast,
    Parameter::Saturation,
    Parameter::Hue,
    Parameter::Exposure,
    Parameter::LinearContrast,
    Parameter::LinearSaturation,
    Parameter::Vignette,
];

/// Image Filters parameters with a value field, in screen order.
const FILTER_FIELDS: [Parameter; 6] = [
    Parameter::Opacity,
    Parameter::Radius,
    Parameter::Brightness,
    Parameter::Contrast,
    Parameter::Saturation,
    Parameter::Hue,
];

pub struct MediaPage {
    zoom_player: crate::lab_controls::playback::Player,
    adjust_player: crate::lab_controls::playback::Player,
    video_player: crate::lab_controls::playback::Player,
    look: Arc<Look>,
    active_tab: SharedString,
    fixtures: Option<Fixtures>,
    loading: bool,
    error: Option<String>,
    loader: anyhow::Result<MediaLoader>,
    job: Option<ImageJob>,
    image: Option<MediaImage>,
    selected: usize,
    resources: resource_model::ResourceLab,
    values: [f32; 13],
    surfaces: [Surface<Self>; 2],
    bounds: [Bounds<Pixels>; 2],
    sweep: bool,
    animate: bool,
    started: Instant,
    mode: usize,
    tab_values: std::collections::HashMap<SharedString, [f32; 13]>,
    blur_index: usize,
    full_quality: bool,
    wide: bool,
    float_job: Option<ImageJob>,
    float_image: Option<MediaImage>,
    float_loader: anyhow::Result<MediaLoader>,
    tiled: Option<Entity<tiled::TiledDemo>>,
    video_stopped: bool,
    import_request: u64,
    buttons: Vec<(Action, Entity<Button>)>,
    choices: Vec<(Action, crate::lab_controls::Choice)>,
    sliders: Vec<(Parameter, Slider)>,
    filter_fields: Vec<(Parameter, TextField)>,
    state_switches: Vec<(Action, Switch)>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    video: Option<video_source::Demo>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    format: video_source::SourceFormat,
    video_paused: bool,
    tint_index: usize,
    cadence: Option<benchmarks::cadence::Run>,
}

impl MediaPage {
    fn init_choices(&mut self, cx: &mut Context<Self>) {
        self.choices = [Action::Blur, Action::Sample, Action::Jobs, Action::Budget, Action::Tint, Action::Format]
            .into_iter()
            .map(|action| {
                let (label, options, selected) = self.choice_options(action);
                let choice = crate::lab_controls::Choice::new(
                    format!("media_lab-{action:?}"),
                    label,
                    &self.look,
                    options,
                    selected,
                    cx,
                    move |this: &mut Self, index, cx| this.select_choice(action, index, cx),
                );
                (action, choice)
            })
            .collect();
    }
    fn sync_choices(&self, cx: &mut gpui::App) {
        for (action, choice) in &self.choices {
            let (_, options, selected) = self.choice_options(*action);
            choice.sync(options, selected, cx);
        }
    }
    fn choice_options(&self, action: Action) -> (&'static str, Vec<String>, usize) {
        match action {
            Action::Blur => {
                ("Blur radius", crate::lab_controls::labels(&["0 px", "4 px", "8 px", "16 px"]), self.blur_index)
            }
            Action::Sample => (
                "Sample",
                self.fixtures
                    .as_ref()
                    .map(|f| f.samples.iter().map(|s| s.name.clone()).collect())
                    .unwrap_or_default(),
                self.selected,
            ),
            Action::Jobs => (
                "Uploads / frame",
                crate::lab_controls::labels(&["1", "2", "4"]),
                resource_model::COUNTS.iter().position(|&n| n == self.resources.count_limit).unwrap_or(0),
            ),
            Action::Budget => (
                "Bytes / frame",
                crate::lab_controls::labels(&["16 MiB", "32 MiB", "64 MiB"]),
                resource_model::BYTES.iter().position(|&n| n == self.resources.byte_limit).unwrap_or(0),
            ),
            Action::Tint => ("Tint", crate::lab_controls::labels(&["Identity", "Warm", "Cool"]), self.tint_index),
            Action::Format => {
                #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
                {
                    let formats = video_source::SourceFormat::ALL;
                    let labels = formats.iter().map(|format| format.label().to_owned()).collect();
                    let selected = formats.iter().position(|&format| format == self.format).unwrap_or(0);
                    ("Video format", labels, selected)
                }
                #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
                {
                    ("Video format", crate::lab_controls::labels(&["BGRA8"]), 0)
                }
            }
            _ => unreachable!("action has no selector"),
        }
    }
    fn select_choice(&mut self, action: Action, index: usize, cx: &mut Context<Self>) {
        match action {
            Action::Blur => {
                self.blur_index = index;
            }
            Action::Sample => {
                self.selected = index;
                self.reload();
            }
            Action::Jobs => {
                self.resources.policy(resource_model::COUNTS[index], self.resources.byte_limit);
            }
            Action::Budget => {
                self.resources.policy(self.resources.count_limit, resource_model::BYTES[index]);
            }
            Action::Tint => {
                self.tint_index = index;
            }
            Action::Format => {
                #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
                {
                    let Some(&format) = video_source::SourceFormat::ALL.get(index) else {
                        return;
                    };
                    if self.format != format {
                        self.stop_video();
                        self.format = format;
                        self.video_stopped = false;
                    }
                }
            }
            _ => unreachable!("action has no selector"),
        }

        cx.notify();
    }

    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let buttons = [
            (Action::Open, "Open image…"),
            (Action::Quality, "Toggle blur quality"),
            (Action::Wide, "Toggle wide output"),
            (Action::Reload, "Reload image"),
            (Action::Burst, "Burst ×12"),
            (Action::Reset, "Reset view"),
            (Action::Filters, "Reset filters"),
            (Action::VideoBurst, "Burst 120 frames"),
        ]
        .map(|(action, label)| {
            let button = radix::Button::new(format!("media-{action:?}"))
                .look(look.as_ref())
                .outline()
                .lab_label(label)
                .on_activate(cx, move |this: &mut Self, cx| this.action(action, cx))
                .spawn(cx);
            button.update(cx, |button, cx| button.set_aria_label(Some(crate::language::ui(label)), cx));
            (action, button)
        })
        .to_vec();
        let sliders = [
            Parameter::Zoom,
            Parameter::PanX,
            Parameter::PanY,
            Parameter::Opacity,
            Parameter::Radius,
            Parameter::Brightness,
            Parameter::Contrast,
            Parameter::Saturation,
            Parameter::Hue,
            Parameter::Exposure,
            Parameter::LinearContrast,
            Parameter::LinearSaturation,
            Parameter::Vignette,
        ]
        .map(|parameter| {
            let (_, min, max, value) = parameter.config();
            (
                parameter,
                radix::Slider::new(format!("media-{parameter:?}"))
                    .look(look.as_ref())
                    .size(radix::SliderSize::One)
                    .range(min..max)
                    .value(value as f64)
                    .step(
                        if matches!(parameter, Parameter::PanX | Parameter::PanY | Parameter::Radius | Parameter::Hue) {
                            1.
                        } else {
                            0.01
                        },
                    )
                    .on_value_changed(cx, move |this: &mut Self, _, value, cx| {
                        this.values[parameter as usize] = value;
                        this.sync_field(parameter, cx);
                        cx.notify();
                    })
                    .spawn(cx),
            )
        })
        .to_vec();
        // Each value field is declared with its callbacks: a valid edit moves the value and its
        // slider; leaving the field rewrites it in the parameter's fixed format.
        let filter_fields = ALL_FIELDS
            .map(|parameter| {
                let (_, _, _, value) = parameter.config();
                let field = radix::TextField::new(format!("media-field-{parameter:?}"))
                    .look(look.as_ref())
                    .surface()
                    .overrides(crate::screen::value_field_overrides(&look))
                    .full_width(true)
                    .value(parameter.format(value))
                    .select_all_on_tab_focus(true)
                    .validator(Arc::new(move |text| parameter.parse(text).is_some()))
                    .on_value_changed(cx, move |this: &mut Self, text, cx| {
                        if let Some(value) = parameter.parse(text) {
                            this.values[parameter as usize] = value;
                            if let Some((_, slider)) = this.sliders.iter().find(|(id, _)| *id == parameter) {
                                slider.update(cx, |slider, cx| slider.set_value(value, cx));
                            }
                            cx.notify();
                        }
                    })
                    .on_focus_changed(cx, move |this: &mut Self, focused, cx| {
                        if !focused {
                            this.sync_field(parameter, cx);
                        }
                    })
                    .on_submit(cx, move |this: &mut Self, _, cx| this.sync_field(parameter, cx))
                    .spawn(cx);
                (parameter, field)
            })
            .to_vec();
        let state_switches = [(Action::Wide, "Wide output", true), (Action::Quality, "Full blur quality", false)]
            .map(|(action, label, checked)| {
                let switch = radix::Switch::new(format!("media-switch-{action:?}"))
                    .look(look.as_ref())
                    .lab_label(label)
                    .aria_label(crate::language::ui(label))
                    .checked(checked)
                    .on_value_changed(cx, move |this: &mut Self, on, cx| {
                        match action {
                            Action::Wide => this.wide = on,
                            Action::Quality => this.full_quality = on,
                            _ => {}
                        }
                        cx.notify();
                    })
                    .spawn(cx);
                (action, switch)
            })
            .to_vec();
        let mut page = Self {
            zoom_player: crate::lab_controls::playback::Player::new("media-sweep", &look, cx, |page: &mut Self, cx| {
                page.action(Action::Sweep, cx);
            }),
            adjust_player: crate::lab_controls::playback::Player::new(
                "media-adjust",
                &look,
                cx,
                |page: &mut Self, cx| {
                    page.action(Action::Animate, cx);
                },
            ),
            video_player: crate::lab_controls::playback::Player::new("media-play", &look, cx, |page: &mut Self, cx| {
                page.action(
                    if page.video_stopped {
                        Action::Restart
                    } else {
                        Action::Pause
                    },
                    cx,
                );
            })
            .action("media-restart", "Restart", lucide_svg_static::Icon::RotateCcw, cx, |page, cx| {
                page.action(Action::Restart, cx)
            })
            .action("media-stop", "Stop source", lucide_svg_static::Icon::Square, cx, |page, cx| {
                page.action(Action::Stop, cx)
            }),
            look,
            active_tab: "Images".into(),
            fixtures: None,
            loading: false,
            error: None,
            loader: Self::loader(2, 64 * MIB),
            job: None,
            image: None,
            selected: 0,
            resources: resource_model::ResourceLab::new(),
            values: [1., 0., 0., 1., 16., 1., 1., 1., 0., 0., 1., 1., 0.],
            surfaces: std::array::from_fn(|_| SurfacePolicy::viewer().on_navigate_in(Self::navigate).bind(cx)),
            bounds: [Bounds::default(); 2],
            sweep: false,
            animate: false,
            started: Instant::now(),
            mode: 0,
            tab_values: Default::default(),
            blur_index: 0,
            full_quality: false,
            wide: true,
            float_job: None,
            float_image: None,
            float_loader: Self::loader(2, 64 * MIB),
            tiled: None,
            video_stopped: false,
            import_request: 0,
            buttons,
            choices: Vec::new(),
            sliders,
            filter_fields,
            state_switches,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            video: None,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            format: Default::default(),
            video_paused: false,
            tint_index: 0,
            cadence: None,
        };
        page.init_choices(cx);
        page
    }
    fn loader(jobs: usize, bytes: usize) -> anyhow::Result<MediaLoader> {
        MediaLoader::with_upload_limits(
            MediaLimits {
                max_jobs: jobs,
                max_resident_bytes: bytes,
                max_image_bytes: 16 * MIB,
                max_encoded_bytes: 32 * MIB,
            },
            UploadLimits { max_jobs: jobs, max_staging_bytes: bytes },
        )
    }
    pub fn activate(&mut self, tab: SharedString, cx: &mut Context<Self>) {
        self.cancel_navigation();
        if tab != "Video Frames" {
            self.stop_video();
            self.video_stopped = false;
        } else if self.active_tab != tab {
            self.video_stopped = false;
        }
        if self.active_tab != tab {
            if self.active_tab == "Resource Limits" {
                self.resources.reload();
            }
            self.tab_values.insert(self.active_tab.clone(), self.values);
            self.values =
                self.tab_values.get(&tab).copied().unwrap_or([1., 0., 0., 1., 16., 1., 1., 1., 0., 0., 1., 1., 0.]);
            self.sweep = false;
            self.animate = false;
            for (parameter, slider) in &self.sliders {
                slider.update(cx, |slider, cx| slider.set_value(self.values[*parameter as usize], cx));
            }
            self.sync_fields(cx);
        }
        self.mode = match tab.as_ref() {
            "Linear Adjustments" => 1,
            "Float / P3" => 2,
            "Tiled Canvas" => 3,
            _ => 0,
        };
        if self.mode == 2 {
            self.load_float();
        }
        if self.mode == 3 && self.tiled.is_none() {
            let look = self.look.clone();
            self.tiled = Some(cx.new(|cx| tiled::TiledDemo::new(look, cx)));
        }
        if tab == "Resource Limits" && self.active_tab != tab {
            self.resources.reload();
        }
        self.active_tab = tab;
        cx.notify();
    }
    pub fn requires_sdr(&self, cx: &gpui::App) -> bool {
        (self.active_tab == "Video Frames" && self.blur_index > 0)
            || (self.active_tab == "Tiled Canvas"
                && self.tiled.as_ref().is_some_and(|tile| tile.read(cx).requires_sdr()))
    }
    pub fn suspend(&mut self) {
        self.stop_video();
        self.video_stopped = false;
        self.cancel_navigation();
        self.sweep = false;
        self.animate = false;
        self.resources.reload();
    }
    fn has_video(&self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        {
            self.video.is_some()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            false
        }
    }
    pub fn stop_video(&mut self) {
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        {
            self.video = None;
        }
        self.video_paused = false;
    }
    fn ensure_fixtures(&mut self, cx: &mut Context<Self>) {
        if self.fixtures.is_some() || self.loading || self.error.is_some() {
            return;
        }
        self.loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async { Fixtures::new(None) }).await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(fixtures) => {
                        this.fixtures = Some(fixtures);
                        this.reload();
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn reload(&mut self) {
        if self.active_tab == "Resource Limits" {
            self.resources.reload();
            self.error = None;
            return;
        }
        self.job = None;
        self.image = None;
        self.error = None;
        if let (Some(fixtures), Ok(loader)) = (&self.fixtures, &self.loader) {
            match loader.load(fixtures.samples[self.selected].path.clone()) {
                Ok(job) => self.job = Some(job),
                Err(error) => self.error = Some(error.to_string()),
            }
        }
    }
    fn poll(&mut self) {
        if let Some(job) = &mut self.job {
            if let Some(image) = job.try_take() {
                self.image = Some(image);
                self.job = None;
            } else if let LoadStatus::Failed(error) = job.status() {
                self.error = Some(error);
                self.job = None;
            }
        }
        if self.active_tab == "Resource Limits"
            && let Some(fixtures) = &self.fixtures
        {
            self.resources.poll(&fixtures.samples[self.selected].path);
        }
    }

    fn action(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::Blur | Action::Sample | Action::Jobs | Action::Budget | Action::Tint | Action::Format => {
                unreachable!("selector setting")
            }
            Action::Open => self.open_image(cx),
            Action::Sweep => {
                self.sweep = !self.sweep;
                self.started = Instant::now();
            }
            Action::Animate => {
                self.animate = !self.animate;
                self.started = Instant::now();
            }
            Action::Quality => self.full_quality = !self.full_quality,
            Action::Wide => self.wide = !self.wide,
            Action::Restart => {
                self.stop_video();
                self.video_stopped = false;
            }
            Action::Reload => {
                self.error = None;
                self.reload();
            }
            Action::Burst => self.resources.start_burst(),
            Action::Reset | Action::Filters => {
                if action == Action::Reset {
                    self.sweep = false;
                    self.animate = false;
                    self.blur_index = 0;
                    self.full_quality = false;
                }
                if action == Action::Filters
                    || matches!(self.active_tab.as_ref(), "Video Frames" | "Linear Adjustments" | "Float / P3")
                {
                    self.tint_index = 0;
                }
                for (parameter, slider) in &self.sliders {
                    if action == Action::Reset
                        || matches!(
                            parameter,
                            Parameter::Brightness
                                | Parameter::Contrast
                                | Parameter::Saturation
                                | Parameter::Hue
                                | Parameter::Exposure
                                | Parameter::LinearContrast
                                | Parameter::LinearSaturation
                                | Parameter::Vignette
                        )
                    {
                        self.values[*parameter as usize] = parameter.config().3;
                        slider.update(cx, |slider, cx| slider.set_value(parameter.config().3, cx));
                    }
                }
                self.sync_fields(cx);
            }
            Action::Stop =>
            {
                #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
                if let Some(video) = &self.video {
                    video.stop();
                    self.video_stopped = true;
                }
            }
            Action::Pause => {
                self.video_paused = !self.video_paused;
                #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
                if let Some(video) = &self.video {
                    video.stream.set_playing(!self.video_paused);
                }
            }
            Action::VideoBurst =>
            {
                #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
                if let Some(video) = &self.video {
                    video.burst();
                }
            }
        }
        cx.notify();
    }
    fn sync_field(&self, parameter: Parameter, cx: &mut gpui::App) {
        if let Some((_, field)) = self.filter_fields.iter().find(|(id, _)| *id == parameter) {
            let text = parameter.format(self.values[parameter as usize]);
            field.update(cx, |field, cx| field.set_value(text, cx));
        }
    }
    fn sync_fields(&self, cx: &mut gpui::App) {
        for parameter in ALL_FIELDS {
            self.sync_field(parameter, cx);
        }
    }
    fn filter(&self) -> ImageFilter {
        ImageFilter::new()
            .brightness(self.values[5])
            .contrast(self.values[6])
            .saturation(self.values[7])
            .hue_rotate(self.values[8])
            .tint([[0., 0., 0., 0.], [1., 0.4, 0.1, 0.3], [0.1, 0.6, 1., 0.3]][self.tint_index])
    }
}

#[cfg(test)]
mod tests {
    use super::{Fixtures, MediaPage, MIB};
    use std::time::{Duration, Instant};

    #[test]
    fn selectors_pick_nonadjacent_values_and_follow_filter_reset() {
        use super::Action;
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| MediaPage::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| {
            page.fixtures = Some(Fixtures::new(None).unwrap());
            page.sync_choices(cx);
        });
        for (action, index) in
            [(Action::Sample, 2), (Action::Jobs, 2), (Action::Budget, 2), (Action::Tint, 2), (Action::Blur, 3)]
        {
            let choice =
                cx.update(|_, cx| page.read(cx).choices.iter().find(|(key, _)| *key == action).unwrap().1.clone());
            cx.update(|_, cx| choice.select(index, cx));
        }
        page.update(cx, |page, cx| {
            assert_eq!(page.selected, 2);
            assert_eq!(page.resources.count_limit, 4);
            assert_eq!(page.resources.byte_limit, 64 * MIB);
            assert_eq!(page.tint_index, 2);
            assert_eq!(page.blur_index, 3);
            page.action(Action::Filters, cx);
            page.sync_choices(cx);
            let tint = &page.choices.iter().find(|(key, _)| *key == Action::Tint).unwrap().1;
            assert_eq!(page.tint_index, 0);
            assert_eq!(tint.selector.read(cx).selected_id().unwrap().as_ref(), "0");
        });
    }

    #[test]
    fn source_lab_fixtures_decode_with_mips_and_release_loader_reservations() {
        let fixtures = Fixtures::new(None).expect("offline lab fixtures");
        assert_eq!(fixtures.samples.len(), 3);
        let loader = MediaPage::loader(1, 16 * MIB).expect("bounded loader");
        let mut job = loader.load(fixtures.samples[0].path.clone()).expect("admit first image");
        assert!(loader.load(fixtures.samples[1].path.clone()).is_err());
        let start = Instant::now();
        let image = loop {
            if let Some(image) = job.try_take() {
                break image;
            }
            assert!(start.elapsed() < Duration::from_secs(15), "image decode timed out: {:?}", job.status());
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(image.width(), fixtures.samples[0].width);
        assert!(image.mip_count() > 1);
        assert_eq!(image.upload_count(), 0, "CPU decode must not imply GPU upload");
        assert!(loader.load(fixtures.samples[1].path.clone()).is_err());
        drop(image);
        drop(job);
        assert!(loader.load(fixtures.samples[1].path.clone()).is_ok(), "retired snapshots release source admission");
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn luma_media_controls_update_filters_and_release_native_video() {
        use gpui::TestAppContext;
        use xgpui_luma::controls::button::ButtonEvent;
        use super::{Action, Parameter};
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).expect("initialize SDK"));
        let (page, cx) = app.add_window_view(|_, cx| MediaPage::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| page.activate("Video Frames".into(), cx));
        cx.run_until_parked();
        let (saturation, reset) = cx.update(|_, cx| {
            let page = page.read(cx);
            let (_, labels, selected) = page.choice_options(Action::Format);
            assert_eq!(labels[selected], "BGRA8");
            assert_eq!(labels.len(), if cfg!(target_os = "macos") { 5 } else { 1 });
            (
                page.sliders.iter().find(|(id, _)| *id == Parameter::Saturation).unwrap().1.clone(),
                page.buttons.iter().find(|(id, _)| *id == Action::Filters).unwrap().1.clone(),
            )
        });
        saturation.update(cx, |slider, cx| {
            crate::lab_controls::move_thumb(slider, 0., cx);
        });
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(page.read(cx).values[7], 0.));
        reset.update(cx, |_, cx| cx.emit(ButtonEvent::Activate));
        cx.run_until_parked();
        page.update(cx, |page, cx| {
            assert_eq!(page.values[7], 1.);
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            {
                let stream = page.video.as_ref().expect("video started").stream.clone();
                page.select_choice(Action::Format, usize::MAX, cx);
                assert!(!stream.stats().closed);
                page.action(Action::Pause, cx);
                assert!(!stream.stats().playing);
                page.action(Action::VideoBurst, cx);
                page.action(Action::Stop, cx);
                assert!(page.video_stopped && stream.snapshot().is_some());
                page.action(Action::Restart, cx);
                assert!(stream.stats().closed);
                assert!(!page.video_paused && !page.video_stopped);
            }
        });
        cx.run_until_parked();
        page.update(cx, |page, cx| {
            assert_eq!(page.has_video(), cfg!(any(target_os = "macos", target_os = "windows", target_os = "linux")));
            page.activate("Images".into(), cx);
            assert!(!page.has_video());
        });
    }
    #[cfg(feature = "test-support")]
    #[test]
    fn image_filters_screen_syncs_fields_sliders_and_chain() {
        use super::{Action, Parameter};
        use xgpui_luma::controls::textfield::TextFieldEvent;
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| MediaPage::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| {
            page.fixtures = Some(Fixtures::new(None).unwrap());
            page.activate("Image Filters".into(), cx);
        });
        cx.run_until_parked();
        for slot in [
            "image-filters-crumb",
            "image-filters-hero",
            "image-filters-controls",
            "image-filters-cards",
            "image-filters-panels",
        ] {
            assert!(cx.debug_bounds(slot).is_some(), "{slot} is rendered");
        }
        let field =
            |page: &MediaPage, parameter| page.filter_fields.iter().find(|(id, _)| *id == parameter).unwrap().1.clone();
        let contrast = cx.update(|_, cx| field(page.read(cx), Parameter::Contrast));
        for (text, expected) in [("1.5", 1.5), ("3", 1.5), ("nan", 1.5)] {
            contrast.update(cx, |field, cx| {
                field.set_value(text, cx);
                cx.emit(TextFieldEvent::ValueChanged { value: text.into() });
            });
            cx.run_until_parked();
            cx.update(|_, cx| assert_eq!(page.read(cx).values[Parameter::Contrast as usize], expected));
        }
        cx.update(|_, cx| {
            let page = page.read(cx);
            let active: Vec<_> = page.filter_steps().into_iter().filter(|step| step.2).map(|step| step.0).collect();
            assert_eq!(active, ["Contrast", "Corner mask"]);
        });
        let hue =
            cx.update(|_, cx| page.read(cx).sliders.iter().find(|(id, _)| *id == Parameter::Hue).unwrap().1.clone());
        hue.update(cx, |slider, cx| crate::lab_controls::move_thumb(slider, 0.25, cx));
        cx.run_until_parked();
        cx.update(|_, cx| assert_eq!(field(page.read(cx), Parameter::Hue).read(cx).value(), "90.0"));
        page.update(cx, |page, cx| page.action(Action::Filters, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = page.read(cx);
            assert_eq!(field(page, Parameter::Contrast).read(cx).value(), "1.00");
            assert_eq!(field(page, Parameter::Hue).read(cx).value(), "0.0");
        });
    }
    #[cfg(feature = "test-support")]
    #[test]
    fn media_camera_keeps_pointer_anchor_and_suspension_clears_motion() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| MediaPage::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| {
            page.values[1] = 20.;
            page.values[2] = -10.;
            let anchor = gpui::point(gpui::px(80.), gpui::px(30.));
            page.zoom_at(anchor, 2., cx);
            assert_eq!(page.values[0], 2.);
            assert_eq!(page.values[1], -40.);
            assert_eq!(page.values[2], -50.);
            page.sweep = true;
            page.animate = true;
            page.video_stopped = true;
            page.suspend();
            assert!(!page.sweep && !page.animate && !page.video_stopped);
            assert!(page.surfaces.iter().all(|surface| !surface.is_active()));
        });
    }
    #[cfg(feature = "test-support")]
    #[test]
    fn specialized_tabs_restore_independent_camera_and_filter_values() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (page, cx) = app.add_window_view(|_, cx| MediaPage::new(crate::theme::default_look(), cx));
        page.update(cx, |page, cx| {
            page.values[0] = 2.;
            page.activate("Image Filters".into(), cx);
            assert_eq!(page.values[0], 1.);
            page.values[7] = 0.2;
            page.activate("Linear Adjustments".into(), cx);
            assert_eq!(page.mode, 1);
            assert_eq!(page.values[7], 1.);
            page.activate("Image Filters".into(), cx);
            assert_eq!(page.mode, 0);
            assert_eq!(page.values[7], 0.2);
            page.activate("Images".into(), cx);
            assert_eq!(page.values[0], 2.);
        });
    }
}

/// The page entity that serves a media page: the tabbed lab, or the photo viewer.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Tabs,
    Photo,
}

impl crate::mini_app::PageSet for Slot {
    fn for_page(page: &'static str) -> Self {
        match page {
            "Photo Viewer" => Self::Photo,
            _ => Self::Tabs,
        }
    }

    fn build(self, services: &crate::mini_app::Services, cx: &mut gpui::App) -> Box<dyn crate::mini_app::Mounted> {
        use gpui::AppContext as _;
        let look = services.look.clone();
        match self {
            Self::Tabs => Box::new(cx.new(|cx| MediaPage::new(look, cx))),
            Self::Photo => Box::new(cx.new(|cx| crate::photo_viewport::PhotoViewport::new(look, cx))),
        }
    }
}

impl crate::mini_app::MiniApp for MediaPage {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.activate(page.into(), cx);
    }

    /// Releases video sources and stops playback.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.zoom_player.leave(cx);
        self.adjust_player.leave(cx);
        self.video_player.leave(cx);
        self.suspend();
    }

    /// Some media pages capture the frame, which only works in SDR.
    fn presentation(&self, cx: &gpui::App) -> crate::mini_app::Presentation {
        if self.requires_sdr(cx) {
            crate::mini_app::Presentation::SDR
        } else {
            crate::mini_app::Presentation::default()
        }
    }
}

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("xgpui-media"),
    label: "xgpui-media",
    group: crate::mini_app::Group::Extension,
    pages: &[
        ("Images", "Images"),
        ("Textures & Mipmaps", "Textures & Mipmaps"),
        ("Image Filters", "Image Filters"),
        ("Linear Adjustments", "Linear Adjustments"),
        ("Float / P3", "Float / P3"),
        ("Tiled Canvas", "Tiled Canvas"),
        ("Photo Viewer", "Photo Viewer"),
        ("Video Frames", "Video Frames"),
        ("Resource Limits", "Resource Limits"),
    ],
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|_| crate::mini_app::Router::<Slot>::new(services.clone())))
    },
};

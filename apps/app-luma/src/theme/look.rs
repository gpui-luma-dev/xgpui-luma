//! The app's theme handle: the SDK's look ([`SdkLook`]) plus this app's scales, profiles and customization.
//!
//! The SDK has no scale vocabulary, so `gray` / `accent` steps are mixed from the SDK palette here.

use std::sync::{Arc, RwLock};

use super::custom::{Colors, Customization};
use super::profile::{Profile, Scale};
use gpui::Hsla;
use xgpui_luma::look::{SdkLook, SdkLookSource};
use xgpui_luma::style::lss::{Color, FunctionSig, Source, Theme, TokenCx, TokenSource, Value};
use xgpui_luma::theme::{MetricTokens, MotionDefaults, ThemeMode, ThemeTokens};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ScaleFamily {
    Gray,
    Color,
}

/// A resolved scale step.
#[derive(Clone, Copy)]
pub(crate) struct Step(Hsla);
impl Step {
    pub(crate) fn hsla(self) -> Hsla {
        self.0
    }
}

/// Corner radii in pixels, from the SDK control radius.
#[derive(Clone, Copy)]
pub(crate) struct Radii {
    pub small: f32,
    pub large: f32,
    pub xl: f32,
}

/// What the user changed about the theme.
#[derive(Clone, Default)]
struct Custom {
    colors: [Customization; 2],
    font: Option<String>,
}

/// The shared, mode-switchable theme handle. Clones share the mode.
#[derive(Clone)]
pub(crate) struct Look {
    /// The SDK looks for the two density profiles; they share the mode.
    shell: SdkLook,
    studio: SdkLook,
    profile: Profile,
    state: State,
}

/// What both profiles' stylesheets are built from.
#[derive(Clone)]
struct State {
    /// The user's text-and-layout size, shared by every clone like the mode.
    scale: Arc<RwLock<Scale>>,
    /// The colors chosen for light and dark, and the font; shared by every clone.
    custom: Arc<RwLock<Custom>>,
    light: Arc<ThemeTokens>,
    dark: Arc<ThemeTokens>,
}

impl State {
    fn colors_for(&self, mode: ThemeMode) -> Colors {
        let (tokens, index) = match mode {
            ThemeMode::Light => (&self.light, 0),
            ThemeMode::Dark => (&self.dark, 1),
        };
        Colors::of(tokens, self.custom.read().unwrap_or_else(|e| e.into_inner()).colors[index])
    }

    fn ui_scale(&self) -> Scale {
        *self.scale.read().unwrap_or_else(|e| e.into_inner())
    }
}

/// One profile's additions to the SDK stylesheet.
struct AppSource {
    profile: Profile,
    state: State,
}

impl SdkLookSource for AppSource {
    fn layer(&self, mode: ThemeMode) -> Vec<Source> {
        let scale = self.state.ui_scale();
        let custom = self.state.custom.read().unwrap_or_else(|e| e.into_inner()).clone();
        // Switches keep the SDK default size (a 40 x 18 track and 14 thumb, what the Workshop shows) in fixed
        // lengths, so the Shell and Studio profiles don't shrink them; only the text-size menu scales them.
        let k = scale.factor();
        let switch = format!(
            "switch {{ track_width := {:.1}  track_height := {:.1}  thumb_size := {:.1} }}",
            40.0 * k,
            18.0 * k,
            14.0 * k
        );
        let dark = mode == ThemeMode::Dark;
        let tokens = if dark { &self.state.dark } else { &self.state.light };
        let chosen = custom.colors[usize::from(dark)];
        let palette = if chosen.is_default() {
            String::new()
        } else {
            Colors::of(tokens, chosen).lss(dark)
        };
        let font = custom
            .font
            .as_ref()
            .map(|family| format!("\ntokens {{ typography {{ font {{ sans = \"{family}\" }} }} }}"))
            .unwrap_or_default();
        let source = format!("{APP_LSS}\n{}\n{switch}\n{palette}{font}", self.profile.lss(scale));
        vec![Source::new("app-look.lss", source)]
    }

    fn tokens(&self) -> Arc<dyn TokenSource> {
        Arc::new(Scales {
            light: self.state.colors_for(ThemeMode::Light),
            dark: self.state.colors_for(ThemeMode::Dark),
        })
    }
}

fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    gpui::Rgba { r: lerp(a.r, b.r), g: lerp(a.g, b.g), b: lerp(a.b, b.b), a: lerp(a.a, b.a) }.into()
}

/// How far each of the twelve steps sits from the background toward the foreground / accent.
const GRAY_T: [f32; 12] = [0.0, 0.03, 0.07, 0.11, 0.15, 0.2, 0.28, 0.4, 0.55, 0.62, 0.72, 0.92];
const ACCENT_T: [f32; 12] = [0.02, 0.05, 0.1, 0.16, 0.24, 0.34, 0.5, 0.7, 1.0, 0.92, 0.78, 0.55];

impl Look {
    pub(crate) fn sdk_default() -> Self {
        let state = State {
            scale: Arc::new(RwLock::new(Scale::default())),
            custom: Arc::new(RwLock::new(Custom::default())),
            light: Arc::new(ThemeTokens::light()),
            dark: Arc::new(ThemeTokens::dark()),
        };
        let source = |profile| Arc::new(AppSource { profile, state: state.clone() });
        let shell = SdkLook::with_source(ThemeMode::Light, source(Profile::Shell))
            .unwrap_or_else(|d| panic!("app-look.lss compiles and binds:\n{d}"));
        let studio = shell
            .variant(source(Profile::Studio))
            .unwrap_or_else(|d| panic!("app-look.lss compiles and binds:\n{d}"));
        Self { shell, studio, profile: Profile::Shell, state }
    }

    /// The SDK look for this profile.
    pub(crate) fn sdk(&self) -> &SdkLook {
        match self.profile {
            Profile::Shell => &self.shell,
            Profile::Studio => &self.studio,
        }
    }

    /// Rebuild both profiles' themes after the scale or a customization changed.
    fn refresh(&self) {
        for look in [&self.shell, &self.studio] {
            look.refresh().unwrap_or_else(|d| panic!("app-look.lss compiles and binds:\n{d}"));
        }
    }

    pub(crate) fn mode(&self) -> ThemeMode {
        self.sdk().mode()
    }

    pub(crate) fn set_mode(&self, mode: ThemeMode) {
        self.sdk().set_mode(mode);
    }

    pub(crate) fn tokens(&self) -> &ThemeTokens {
        match self.mode() {
            ThemeMode::Light => &self.state.light,
            ThemeMode::Dark => &self.state.dark,
        }
    }

    /// The colors in use for `mode`: the SDK's own or the ones derived from the user's choices.
    pub(crate) fn colors_for(&self, mode: ThemeMode) -> Colors {
        self.state.colors_for(mode)
    }

    /// The colors in use for the current mode.
    pub(crate) fn colors(&self) -> Colors {
        self.colors_for(self.mode())
    }

    /// What the user chose for the current mode.
    pub(crate) fn customization(&self) -> Customization {
        let custom = self.state.custom.read().unwrap_or_else(|e| e.into_inner());
        custom.colors[usize::from(self.mode() == ThemeMode::Dark)]
    }

    /// Change the colors chosen for the current mode. The caller refreshes the app.
    pub(crate) fn customize(&self, change: impl FnOnce(&mut Customization)) {
        let dark = self.mode() == ThemeMode::Dark;
        change(&mut self.state.custom.write().unwrap_or_else(|e| e.into_inner()).colors[usize::from(dark)]);
        self.refresh();
    }

    /// Drop every customization: colors in both modes and the font.
    pub(crate) fn reset_customization(&self) {
        *self.state.custom.write().unwrap_or_else(|e| e.into_inner()) = Custom::default();
        self.refresh();
    }

    /// The user's font family for interface text, if they chose one.
    pub(crate) fn font(&self) -> Option<String> {
        self.state.custom.read().unwrap_or_else(|e| e.into_inner()).font.clone()
    }

    pub(crate) fn set_font(&self, family: Option<String>) {
        self.state.custom.write().unwrap_or_else(|e| e.into_inner()).font = family;
        self.refresh();
    }

    /// This look in another density profile. The mode stays shared with the original.
    pub(crate) fn with_profile(&self, profile: Profile) -> Self {
        Self { profile, ..self.clone() }
    }

    /// The workspace profile: small text, condensed controls and spacing.
    pub(crate) fn studio(&self) -> Self {
        self.with_profile(Profile::Studio)
    }

    /// A literal layout length (padding or gap) scaled for this profile: the Studio condenses it,
    /// the Shell tightens it a little. Rounded to half a pixel.
    pub(crate) fn space(&self, value: f32) -> f32 {
        self.profile.space(value, self.ui_scale())
    }

    /// The text-and-layout size, shared with every clone of this look.
    pub(crate) fn ui_scale(&self) -> Scale {
        self.state.ui_scale()
    }

    pub(crate) fn set_ui_scale(&self, scale: Scale) {
        *self.state.scale.write().unwrap_or_else(|e| e.into_inner()) = scale;
        self.refresh();
    }

    pub(crate) fn profile(&self) -> Profile {
        self.profile
    }

    pub(crate) fn metrics(&self) -> MetricTokens {
        self.profile.metrics(self.tokens().metrics, self.ui_scale())
    }

    pub(crate) fn typography(&self) -> xgpui_luma::theme::LumaTypography {
        self.profile.typography(&self.tokens().typography, self.ui_scale())
    }

    pub(crate) fn motion_defaults(&self) -> MotionDefaults {
        MotionDefaults::vanilla().clone()
    }

    pub(crate) fn radii(&self) -> Radii {
        let r = self.metrics().radius();
        Radii { small: r * 0.5, large: r * 1.5, xl: r * 2.0 }
    }

    fn scale(colors: &Colors, family: ScaleFamily, step: u8) -> Hsla {
        let i = usize::from(step.clamp(1, 12)) - 1;
        match family {
            ScaleFamily::Gray => mix(colors.background, colors.foreground, GRAY_T[i]),
            ScaleFamily::Color => mix(colors.background, colors.accent, ACCENT_T[i]),
        }
    }

    pub(crate) fn resolve_step(&self, family: ScaleFamily, step: u8) -> Step {
        Step(Self::scale(&self.colors(), family, step))
    }

    pub(crate) fn accent(&self, step: u8) -> Hsla {
        self.resolve_step(ScaleFamily::Color, step).hsla()
    }

    /// The SDK stylesheet bound to this look's scales in the current mode.
    pub(crate) fn style_theme(&self) -> Theme {
        self.sdk().style_theme()
    }

    /// A theme provider that follows this look's mode, for the SDK's live templates.
    pub(crate) fn provider(&self) -> Arc<dyn Fn() -> Theme + Send + Sync> {
        self.sdk().theme_provider()
    }

    pub(crate) fn switch_template(
        &self,
    ) -> Arc<dyn xgpui_luma::controls::button::ButtonTemplate<xgpui_luma::controls::switch::SwitchData>> {
        self.sdk().switch_template()
    }

    pub(crate) fn checkbox_template(
        &self,
    ) -> Arc<dyn xgpui_luma::controls::button::ButtonTemplate<xgpui_luma::controls::checkbox::CheckboxData>> {
        self.sdk().checkbox_template()
    }

    pub(crate) fn tree_view_template<T: Send + Sync + 'static>(
        &self,
    ) -> Arc<dyn xgpui_luma::controls::tree_view::TreeViewTemplate<T>> {
        self.sdk().tree_view_template()
    }

    pub(crate) fn pager_template(&self) -> Arc<dyn xgpui_luma::controls::pager::PagerTemplate> {
        self.sdk().pager_template()
    }

    pub(crate) fn tabs_template(&self) -> Arc<dyn xgpui_luma::controls::tabs::TabsTemplate> {
        self.sdk().tabs_template()
    }

    pub(crate) fn button_template<D: Clone + 'static>(&self) -> xgpui_luma::controls::button::StyledButtonTemplate<D> {
        self.sdk().button_template()
    }

    pub(crate) fn button(&self, id: impl Into<gpui::SharedString>) -> xgpui_luma::controls::button::ButtonBuilder {
        self.sdk().button(id)
    }

    /// The SDK button drawn as a ghost: no fill, outline or shadow of its own. Rows paint hover and selection on top.
    pub(crate) fn ghost_button_template<D: Clone + 'static>(
        &self,
    ) -> xgpui_luma::controls::button::StyledButtonTemplate<D> {
        use xgpui_luma::style::lss::{Color, Overrides, PartId, Prop, Value};
        let clear = xgpui_luma::style::lss_color(gpui::transparent_black());
        let root = PartId::ROOT;
        self.button_template::<D>().with_overrides(
            &Overrides::new()
                .set(root, Prop::<Color>::new("background"), clear)
                .set(root, Prop::<Color>::new("border"), clear)
                .set(root, Prop::<Value>::new("shadow"), Value::Shadow(Vec::new().into())),
        )
    }

    pub(crate) fn slider_theme(&self) -> Arc<dyn xgpui_luma::controls::slider::SliderTheme> {
        self.sdk().slider_theme()
    }

    pub(crate) fn slider_template(&self) -> Arc<dyn xgpui_luma::controls::slider::SliderTemplate> {
        self.sdk().slider_template()
    }

    pub(crate) fn textfield_template(&self) -> Arc<dyn xgpui_luma::controls::textfield::TextFieldTemplate> {
        self.sdk().textfield_template()
    }

    pub(crate) fn textarea_theme(&self) -> Arc<dyn xgpui_luma::controls::textarea::TextAreaTheme> {
        self.sdk().textarea_theme()
    }

    pub(crate) fn selector_template<T>(&self) -> Arc<dyn xgpui_luma::controls::selector::SelectorTemplate<T>>
    where
        T: xgpui_luma::controls::selector::SelectorItemLike + 'static,
    {
        self.sdk().selector_template()
    }

    pub(crate) fn accordion_template(&self) -> Arc<dyn xgpui_luma::controls::accordion::AccordionTemplate> {
        self.sdk().accordion_template()
    }

    pub(crate) fn listbox_template(&self) -> Arc<dyn xgpui_luma::controls::listbox::ListBoxTemplate> {
        self.sdk().listbox_template()
    }

    pub(crate) fn tooltip_theme(&self) -> Arc<dyn xgpui_luma::controls::tooltip::TooltipTheme> {
        self.sdk().tooltip_theme()
    }

    pub(crate) fn sidebar_template(&self) -> Arc<dyn xgpui_luma::controls::sidebar::SidebarPanelTemplate> {
        self.sdk().sidebar_template()
    }

    pub(crate) fn resizable_panels_theme(
        &self,
    ) -> Arc<dyn xgpui_luma::controls::resizable_panels::ResizablePanelsTheme> {
        self.sdk().resizable_panels_theme()
    }
}

/// `gray[n]`, `accent[n]` and `tone[n]` for app-owned `.lss`, from the SDK palette.
struct Scales {
    light: Colors,
    dark: Colors,
}
impl TokenSource for Scales {
    fn roots(&self) -> &[&str] {
        &["gray", "accent", "tone"]
    }
    fn token(&self, _path: &str, _cx: &TokenCx<'_>) -> Option<Value> {
        None
    }
    fn index(&self, root: &str, index: i64, cx: &TokenCx<'_>) -> Option<Value> {
        let step = u8::try_from(index).ok().filter(|n| (1..=12).contains(n))?;
        let family = match root {
            "gray" => ScaleFamily::Gray,
            "accent" => ScaleFamily::Color,
            "tone" if cx.attr("tone") == Some("gray") => ScaleFamily::Gray,
            "tone" => ScaleFamily::Color,
            _ => return None,
        };
        let colors = if cx.scheme() == "dark" { &self.dark } else { &self.light };
        let rgb = Look::scale(colors, family, step).to_rgb();
        Some(Value::Color(Color::srgb(rgb.r, rgb.g, rgb.b, rgb.a)))
    }
    fn function(&self, _name: &str) -> Option<FunctionSig> {
        None
    }
}

/// The app's overrides of the SDK's own `.lss`.
const APP_LSS: &str = "
resizable_panels {
  /// Dividers match the app's other 1 px lines.
  divider := palette.border.default
}
switch {
  /// An off track is a visible, tinted channel in both modes (the SDK's is the input background).
  part track {
    background := gray[4]
    border     := gray[7]
    :checked  { background = palette.state.selected.background  border = background }
    :disabled { background = palette.state.disabled.background  border = palette.border.default }
  }
}
";

//! App Luma density profiles and the user's text and layout scale.

use std::sync::{RwLock, RwLockReadGuard};

use xgpui_luma::look::SdkLook;
use xgpui_luma::style::lss::Source;
use xgpui_luma::theme::{LumaThemeMode, LumaTypography, MetricTokens};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Profile {
    #[default]
    Shell,
    Studio,
}

impl Profile {
    pub(super) fn source(self) -> Source {
        match self {
            Self::Shell => Source::new("shell.lss", include_str!("shell.lss")),
            Self::Studio => Source::new("studio.lss", include_str!("studio.lss")),
        }
    }
}

/// Keep a typed snapshot for Rust layout code so rendering never has to decode the token tables.
/// Both profiles share the app's mode. Density is the same in light and dark.
pub(super) struct ProfileLook {
    pub sdk: SdkLook,
    density: RwLock<Density>,
}

impl ProfileLook {
    pub(super) fn new(sdk: SdkLook) -> Self {
        Self { density: RwLock::new(Density::read(&sdk)), sdk }
    }

    pub(super) fn refresh(&self) {
        self.sdk.refresh().unwrap_or_else(|d| panic!("App Luma styles compile and bind:\n{d}"));
        let density = Density::read(&self.sdk);
        *self.density.write().unwrap_or_else(|e| e.into_inner()) = density;
    }

    pub(super) fn density(&self) -> RwLockReadGuard<'_, Density> {
        self.density.read().unwrap_or_else(|e| e.into_inner())
    }
}

pub(super) struct Density {
    pub metrics: MetricTokens,
    pub typography: LumaTypography,
    pub spacing_factor: f32,
}

impl Density {
    fn read(sdk: &SdkLook) -> Self {
        let theme = sdk.style_theme();
        let tokens = LumaThemeMode::from_theme(&theme).unwrap_or_else(|e| panic!("App Luma theme tokens: {e:#}"));
        let spacing_factor =
            theme.token("layout.spacing_factor").expect("profile spacing").as_number().expect("numeric spacing");
        Self { metrics: tokens.metrics, typography: tokens.typography, spacing_factor }
    }
}

/// The text-and-layout size the user picked: a multiplier on every profile's type and density.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scale {
    S90,
    #[default]
    S100,
    S115,
    S130,
}

impl Scale {
    pub(crate) const ALL: [Self; 4] = [Self::S90, Self::S100, Self::S115, Self::S130];

    pub(crate) fn factor(self) -> f32 {
        match self {
            Self::S90 => 0.9,
            Self::S100 => 1.0,
            Self::S115 => 1.15,
            Self::S130 => 1.3,
        }
    }

    pub(crate) fn percent(self) -> u32 {
        (self.factor() * 100.0).round() as u32
    }

    /// Round to half a pixel so scaled sizes stay crisp.
    pub(super) fn length(self, value: f32) -> f32 {
        (value * self.factor() * 2.0).round() / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Look;
    use xgpui_luma::theme::ThemeMode;

    #[test]
    fn layout_and_controls_follow_the_same_density_after_settings_change() {
        let shell = Look::sdk_default();
        let studio = shell.studio();
        shell.set_font(Some("Inter".into()));
        for scale in Scale::ALL {
            shell.set_ui_scale(scale);
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                shell.set_mode(mode);
                for (look, height, body, spacing) in [(&shell, 32., 15., 16.), (&studio, 24., 12.5, 11.)] {
                    let theme = look.style_theme();
                    let tokens = LumaThemeMode::from_theme(&theme).unwrap();
                    assert_eq!(look.metrics(), tokens.metrics);
                    assert_eq!(look.typography(), tokens.typography);
                    let control = tokens.metrics.control;
                    assert_eq!(control.height, scale.length(height));
                    assert_eq!(control.control_height, control.height);
                    assert_eq!(look.space(20.), scale.length(spacing));
                    let text = tokens.typography.text;
                    assert_eq!(text.body.size, scale.length(body));
                    assert_eq!(text.body.weight.0, 400.);
                    assert_eq!(text.role.p, text.body);
                    assert_eq!(text.title, text.role.h3);
                    assert_eq!(tokens.typography.font.sans.family, "Inter");
                    let switch = theme.resolve(&theme.key_named("switch", &[], &[]).unwrap());
                    assert_eq!(switch.root().value("track_width").unwrap().as_number(), Some(40. * scale.factor()));
                }
            }
        }
    }
}

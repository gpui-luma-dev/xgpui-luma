//! `Status`: what a form control reports about its value, apart from hover, focus and disabled.
//!
//! Prototype for #482. In the SDK this becomes a field of `InteractionState` and the paint below
//! becomes `.lss` rules (`:invalid`, `:pending`, `:warning`, `:focused:invalid`). Here a look is a
//! function from status to `Overrides`, so the same controls can be shown in two looks.
use std::sync::Arc;

use gpui::{Context, Hsla, hsla};
use xgpui_luma::style::{
    lss::{Color, Overrides, PartId, Prop, ShadowLayer},
    lss_color,
};

/// What validation says about the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Validity {
    #[default]
    Valid,
    /// An asynchronous check is running.
    Pending,
    Warning,
    Invalid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub required: bool,
    pub validity: Validity,
}

/// A control a `Field` can decorate: it takes a `Status` and draws its own face from it.
pub trait HasStatus: Sized + 'static {
    fn set_status(&mut self, status: Status, cx: &mut Context<Self>);
}

/// The two looks the prototype compares. Both read the same `Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldLook {
    /// An offset focus ring, tinted by validity.
    Ring,
    /// No ring: focus recolors the border and adds a soft glow.
    Glow,
}

pub const BLUE: Hsla = Hsla { h: 0.62, s: 0.8, l: 0.5, a: 1.0 };
pub const RED: Hsla = Hsla { h: 0.0, s: 0.65, l: 0.55, a: 1.0 };
pub const AMBER: Hsla = Hsla { h: 0.11, s: 0.85, l: 0.5, a: 1.0 };

impl Validity {
    /// The color validity paints with, if it paints at all.
    pub fn accent(self) -> Option<Hsla> {
        match self {
            Self::Valid => None,
            Self::Pending => Some(BLUE),
            Self::Warning => Some(AMBER),
            Self::Invalid => Some(RED),
        }
    }
}

impl FieldLook {
    /// Border, focus ring and glow for a face in `status`. `part` is the face part the border belongs
    /// to; the ring and glow always belong to the root.
    pub fn overrides(self, part: PartId, status: Status, focused: bool, enabled: bool) -> Overrides {
        let border = Prop::<Color>::new("border");
        let ring = Prop::<Color>::new("focus_border");
        let shadow = Prop::<Arc<[ShadowLayer]>>::new("shadow");
        let clear = lss_color(hsla(0.0, 0.0, 0.0, 0.0));
        if !enabled {
            return Overrides::new().set(PartId::ROOT, ring, clear);
        }
        let accent = status.validity.accent();
        let mut overrides = Overrides::new();
        match self {
            Self::Ring => {
                if let Some(accent) = accent {
                    overrides = overrides.set(part, border, lss_color(accent));
                }
                if status.validity == Validity::Invalid {
                    overrides = overrides.set(PartId::ROOT, ring, lss_color(RED));
                }
            }
            Self::Glow => {
                overrides = overrides.set(PartId::ROOT, ring, clear);
                let color = if focused { Some(accent.unwrap_or(BLUE)) } else { accent };
                if let Some(color) = color {
                    overrides = overrides.set(part, border, lss_color(color));
                }
                if focused {
                    let glow = ShadowLayer {
                        x: 0.0,
                        y: 0.0,
                        blur: 8.0,
                        spread: 1.0,
                        color: lss_color(Hsla { a: 0.35, ..accent.unwrap_or(BLUE) }),
                        inset: false,
                    };
                    let layers: Arc<[ShadowLayer]> = Arc::from([glow]);
                    overrides = overrides.set(PartId::ROOT, shadow, layers);
                }
            }
        }
        overrides
    }
}

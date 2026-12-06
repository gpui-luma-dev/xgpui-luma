//! Two-dimensional color fields with pointer and keyboard adjustment.
//!
//! Enabled fields are one Tab stop and focus on pointer press by default.
//! Arrows move spatially by 1% of the normalized field; Shift+Arrow uses 10%.
//! `ColorFieldState::keyboard_steps`, `tab_stop`, and `pointer_focus_policy`
//! configure these behaviors. Only the field's own focus accepts adjustment keys.
//! Wheel input passes through. Keyboard edits emit `Change` and one final `Release`,
//! without pointer drag events. Focus emits `FocusChanged`; the field's look comes from
//! `color_field.lss` (#545), where `:focused` rings the thumb in the focus color.
//! `ColorFieldState::rotation` turns a field's whole picture about its box's center (see `FieldRotation`).
//! Screen-reader semantics remain a separate follow-up.

mod callback;
pub use callback::ColorFieldEventExt;

pub mod control;
pub mod domain;
pub mod field;
pub mod model;
mod rotation;
pub mod surface;
pub mod wheel_models;

#[allow(unused_imports)]
pub use control::{
    COLOR_FIELD_STYLE, ColorFieldBackgroundPainter, ColorFieldEvent, ColorFieldMouseBehavior, ColorFieldMouseContext,
    ColorFieldMousePreset, ColorFieldRenderer, ColorFieldState, FieldThumbPosition,
};
#[allow(unused_imports)]
pub use domain::{CircleDomain, FieldDomain2D, PolygonDomain, RectDomain, TriangleDomain};
#[allow(unused_imports)]
pub use model::{
    ColorFieldModel2D, HsAtValueModel, HueSaturationLightnessModel, HueSaturationWheelModel, HvAtSaturationModel,
    SvAtHueModel,
};
#[allow(unused_imports)]
pub use rotation::FieldRotation;
#[allow(unused_imports)]
pub use surface::ColorField;
#[allow(unused_imports)]
pub use wheel_models::{GammaCorrectedHsvWheelModel, HslWheelModel, OklchWheelModel, WhiteMixHueWheelModel};

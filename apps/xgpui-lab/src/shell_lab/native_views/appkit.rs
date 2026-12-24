//! Typed AppKit controls. GPUI owns the attachment, frame, stacking and visibility.
use anyhow::{Context as _, Result};
use gpui::{App, NativeView, Window};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAutoresizingMaskOptions as Mask, NSBox, NSBoxType, NSButton, NSButtonType, NSColor, NSSlider, NSTextField,
    NSTitlePosition, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::ptr::NonNull;

use crate::language::ui;

fn attach(view: &NSView, window: &mut Window, cx: &mut App) -> Result<NativeView> {
    view.setWantsLayer(true);
    // SAFETY: The caller owns a newly created, unattached NSView on the main thread.
    // NativeView retains it until the last handle is dropped.
    unsafe { NativeView::new(NonNull::from(view).cast(), window, cx) }
}

// The Metal opening is rectangular even when AppKit rounds the control.
// Back the transparent corners locally so the window catch-up color remains
// independently testable while moving or resizing the native view.
fn back_corners(view: &NSView, panel: gpui::Hsla) {
    let gpui::Rgba { r, g, b, .. } = panel.into();
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(r.into(), g.into(), b.into(), 1.);
    if let Some(layer) = view.layer() {
        layer.setBackgroundColor(Some(&color.CGColor()));
    }
    view.setNeedsDisplay(true);
}

pub(super) struct Field {
    pub handle: NativeView,
    field: Retained<NSTextField>,
}

impl Field {
    pub fn set_panel_color(&self, panel: gpui::Hsla) {
        back_corners(&self.field, panel);
    }

    pub fn new(window: &mut Window, cx: &mut App) -> Result<Self> {
        let mtm = MainThreadMarker::new().context("AppKit requires the main thread")?;
        let field = NSTextField::textFieldWithString(&NSString::from_str(""), mtm);
        field.setPlaceholderString(Some(&NSString::from_str("AppKit NSTextField")));
        Ok(Self { handle: attach(&field, window, cx)?, field })
    }
}

pub(super) struct Controls {
    pub handle: NativeView,
    container: Retained<NSBox>,
    checkbox: Retained<NSButton>,
    slider: Retained<NSSlider>,
}

impl Controls {
    pub fn set_panel_color(&self, panel: gpui::Hsla) {
        back_corners(&self.container, panel);
    }

    pub fn new(window: &mut Window, cx: &mut App) -> Result<Self> {
        let mtm = MainThreadMarker::new().context("AppKit requires the main thread")?;
        let frame = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let container = NSBox::initWithFrame(NSBox::alloc(mtm), frame(0., 0., 320., 120.));
        container.setBoxType(NSBoxType::Custom);
        container.setTitlePosition(NSTitlePosition::NoTitle);
        container.setBorderWidth(0.);
        container.setFillColor(&NSColor::controlBackgroundColor());
        container.setContentViewMargins(NSSize::new(16., 12.));
        let content = container.contentView().context("NSBox has no content view")?;
        let checkbox = NSButton::initWithFrame(NSButton::alloc(mtm), frame(0., 55., 280., 24.));
        checkbox.setButtonType(NSButtonType::Switch);
        checkbox.setTitle(&NSString::from_str(&ui("AppKit checkbox").resolve(cx)));
        checkbox.setAutoresizingMask(Mask::ViewWidthSizable | Mask::ViewMinYMargin);
        content.addSubview(&checkbox);
        let slider = NSSlider::initWithFrame(NSSlider::alloc(mtm), frame(0., 14., 280., 26.));
        slider.setMinValue(0.);
        slider.setMaxValue(100.);
        slider.setDoubleValue(40.);
        slider.setAutoresizingMask(Mask::ViewWidthSizable);
        content.addSubview(&slider);
        Ok(Self { handle: attach(&container, window, cx)?, container, checkbox, slider })
    }

    pub fn round(&self, rounded: bool) {
        self.container.setCornerRadius(if rounded { 16. } else { 0. });
    }

    pub fn values(&self) -> (bool, f64) {
        (self.checkbox.state() == 1, self.slider.doubleValue())
    }
}

pub(super) fn responder(field: Option<&Field>, controls: Option<&Controls>) -> String {
    let window = field.and_then(|f| f.field.window()).or_else(|| controls.and_then(|c| c.container.window()));
    window
        .and_then(|w| w.firstResponder())
        .map(|responder| responder.class().name().to_string_lossy().into_owned())
        .unwrap_or_else(|| "—".into())
}

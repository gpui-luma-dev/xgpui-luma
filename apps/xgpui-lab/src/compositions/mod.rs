//! Local copies of Studio's color composition examples and their event streams.

mod color_compositions;
mod color_exposition_common;
mod color_harmonies;
mod color_hsv_plane;
mod color_hsv_wheel;
mod color_picker;
mod color_split_ring;
mod color_stop_list;
mod color_sv_triangle;
mod color_wheel_models;
mod event_log_view;
mod event_stream;
mod template;

use std::sync::Arc;

use gpui::{AnyView, Context, Render, Window, div, prelude::*};
use xgpui_luma_look_radix::Look;

use color_harmonies::ColorHarmoniesControlExposition;
use color_hsv_plane::ColorHsvPlaneControlExposition;
use color_hsv_wheel::ColorHsvWheelControlExposition;
use color_picker::ColorPickerControlExposition;
use color_split_ring::ColorSplitRingControlExposition;
use color_stop_list::ColorStopListExposition;
use color_sv_triangle::ColorSvTriangleControlExposition;
use color_wheel_models::ColorWheelModelsControlExposition;

const EXAMPLES: [(&str, &str); 8] = [
    ("picker", "Color Picker"),
    ("hsv-plane", "HSV Plane"),
    ("hsv-wheel", "HSV Wheel"),
    ("wheel-models", "Wheel Models"),
    ("sv-triangle", "SV Triangle"),
    ("split-ring", "Split Ring"),
    ("harmonies", "Color Harmonies"),
    ("color-stops", "Color Stop List"),
];

pub struct ColorCompositions {
    pages: [AnyView; 8],
    active: usize,
}

impl ColorCompositions {
    pub(crate) fn activate_page(&mut self, page: &str, cx: &mut Context<Self>) {
        if let Some(index) = EXAMPLES.iter().position(|(id, _)| *id == page) {
            self.active = index;
            cx.notify();
        }
    }

    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        // Retain every example so switching pages preserves edits and event history.
        let pages = [
            cx.new(|cx| ColorPickerControlExposition::new(cx, look.clone())).into(),
            cx.new(|cx| ColorHsvPlaneControlExposition::new(cx, look.clone())).into(),
            cx.new(|cx| ColorHsvWheelControlExposition::new(cx, look.clone())).into(),
            cx.new(|cx| ColorWheelModelsControlExposition::new(cx, look.clone())).into(),
            cx.new(|cx| ColorSvTriangleControlExposition::new(cx, look.clone())).into(),
            cx.new(|cx| ColorSplitRingControlExposition::new(cx, look.clone())).into(),
            cx.new(|cx| ColorHarmoniesControlExposition::new(cx, look.clone())).into(),
            cx.new(|cx| ColorStopListExposition::new(cx, look.clone())).into(),
        ];
        Self { pages, active: 0 }
    }
}

impl crate::mini_app::MiniApp for ColorCompositions {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.activate_page(page, cx);
    }

    /// Every example is retained as it was left; nothing animates or runs in the background.
    fn leave(&mut self, _cx: &mut Context<Self>) {}
}

impl Render for ColorCompositions {
    /// Each page is a `LabScreen`, which scrolls itself and keeps its own scroll position.
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.pages[self.active].clone())
    }
}

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("compositions"),
    label: "Compositions",
    group: crate::mini_app::Group::Lab,
    pages: &[
        ("picker", "Color Picker"),
        ("hsv-plane", "HSV Plane"),
        ("hsv-wheel", "HSV Wheel"),
        ("wheel-models", "Wheel Models"),
        ("sv-triangle", "SV Triangle"),
        ("split-ring", "Split Ring"),
        ("harmonies", "Color Harmonies"),
        ("color-stops", "Color Stop List"),
    ],
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|cx| ColorCompositions::new(services.look.clone(), cx)))
    },
};

#[cfg(all(test, feature = "test-support"))]
mod screen_tests {
    //! Headless layout regressions; no native application is launched.
    use super::*;
    use gpui::{TestAppContext, px, size};
    use xgpui_luma::theme::ThemeMode;

    /// A page id, its `LabScreen` slots that must fit, and its caption selector.
    /// `debug_bounds` takes `'static` selectors, so they are spelled out with `concat!`.
    macro_rules! screen {
        ($page:literal, $id:literal) => {
            (
                $page,
                [
                    concat!($id, "-crumb"),
                    concat!($id, "-title"),
                    concat!($id, "-lede"),
                    concat!($id, "-hero"),
                    concat!($id, "-section"),
                ],
                concat!($id, "-caption"),
            )
        };
    }

    const SCREENS: [(&str, [&str; 5], &str); 8] = [
        screen!("picker", "color-picker"),
        screen!("hsv-plane", "color-hsv-plane"),
        screen!("hsv-wheel", "color-hsv-wheel"),
        screen!("wheel-models", "color-wheel-models"),
        screen!("sv-triangle", "color-sv-triangle"),
        screen!("split-ring", "color-split-ring"),
        screen!("harmonies", "color-harmonies"),
        screen!("color-stops", "color-stop-list"),
    ];

    #[test]
    fn composition_screens_fit_both_themes_and_widths() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut app = TestAppContext::single();
            app.update(|cx| xgpui_luma::init(cx).unwrap());
            let look = crate::theme::default_look();
            look.set_mode(mode);
            let (gallery, cx) = app.add_window_view(|_, cx| ColorCompositions::new(look, cx));
            for (page, slots, caption) in SCREENS {
                gallery.update(cx, |gallery, cx| gallery.activate_page(page, cx));
                for width in [1280., 720.] {
                    cx.simulate_resize(size(px(width), px(1800.)));
                    cx.run_until_parked();
                    for slot in slots {
                        let bounds = cx.debug_bounds(slot).unwrap_or_else(|| panic!("{slot}"));
                        assert!(bounds.right() <= px(width), "{slot} overflows at {width}");
                    }
                    // Every single-control page reports its color; the stop lists have no one color.
                    assert_eq!(cx.debug_bounds(caption).is_some(), page != "color-stops", "{caption}");
                }
            }
        }
    }

    #[test]
    fn color_stop_lists_sit_two_to_a_row_at_full_width() {
        let mut app = TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (gallery, cx) = app.add_window_view(|_, cx| ColorCompositions::new(crate::theme::default_look(), cx));
        gallery.update(cx, |gallery, cx| gallery.activate_page("color-stops", cx));
        cx.simulate_resize(size(px(1280.), px(1800.)));
        cx.run_until_parked();
        let mut pane = |selector: &'static str| cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector}"));
        let gradient = pane("color-stop-list-pane-Gradient stops");
        let palette = pane("color-stop-list-pane-Palette");
        let numbered = pane("color-stop-list-pane-Custom stop template");
        let single = pane("color-stop-list-pane-Single ColorStop");
        assert_eq!(gradient.top(), palette.top(), "first row");
        assert_eq!(numbered.top(), single.top(), "second row");
        assert!(numbered.top() > gradient.bottom(), "two rows");
        assert!(gradient.size.width >= px(320.), "a list keeps the inspector width");
    }
}

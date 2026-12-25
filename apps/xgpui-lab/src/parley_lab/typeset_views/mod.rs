//! Pages for xgpui-parley's paragraph features behind `typeset()`: alignment, run styles, inline
//! icons, badges and chips, COLRv1 palettes and bitmap strikes. One entity serves all of them; each
//! page's screen is built in its own module. Ported from `xgpui-ext-lab`'s text lab.
//!
//! `typeset()` lays text out on the application's Parley backend, installed at startup unless the
//! lab runs with `--text-system=native`; the pages say so when it is missing.
mod alignment;
mod bitmap_strikes;
mod color_glyphs;
mod inline;
mod run_styles;

use std::sync::Arc;

use gpui::{Context, Div, FocusHandle, Font, FontFallbacks, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use xgpui_luma_look_radix::Look;

use crate::lab_controls::Choice;
use crate::mini_app::MiniApp;
use crate::screen::{LabScreen, TextRole, text};

/// The pages this entity serves, in navigation order.
pub(crate) const PAGES: [&str; 7] = [
    "Alignment",
    "Run Styles",
    "Inline Icons",
    "Inline Badges",
    "Inline Chips",
    "Color Glyphs",
    "Bitmap Strikes",
];

/// Fonts the pages name: the COLRv1 test glyphs and the Cozette bitmap font. IBM Plex and the Noto
/// fallbacks are registered with the application's text system already.
const FONTS: [&[u8]; 2] = [
    include_bytes!("../../../assets/samples/fonts/test_glyphs-glyf_colr_1.ttf"),
    include_bytes!("../../../assets/samples/fonts/cozette.otb"),
];

/// A specimen plate's padding, and what its padding and border add to a narrow text column.
const PLATE_PADDING: f32 = 12.;
const PLATE_INSET: f32 = 2. * PLATE_PADDING + 2.;

/// IBM Plex Sans with the Hebrew and Arabic fallbacks the samples need.
fn sample_font() -> Font {
    let mut font = gpui::font("IBM Plex Sans");
    font.fallbacks = Some(FontFallbacks::from_fonts(vec!["Noto Sans Hebrew".into(), "Noto Sans Arabic".into()]));
    font
}

pub(crate) struct TypesetViewsLab {
    look: Arc<Look>,
    page: &'static str,
    /// Whether `typeset()` runs on the application's Parley backend.
    typeset_active: bool,
    /// Color Glyphs: the CPAL palette and the control that picks it.
    palette: u16,
    palette_choice: Choice,
    /// Inline Chips: the focus that receives chip actions, and how often the chip was activated.
    chips_focus: FocusHandle,
    /// Set on entering Inline Chips: the next frame focuses the page so chip actions reach it.
    focus_chips: bool,
    activations: usize,
}

impl TypesetViewsLab {
    pub(crate) fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let _ = cx.text_system().add_fonts(FONTS.iter().map(|data| (*data).into()).collect());
        Self {
            palette_choice: color_glyphs::palette_choice(&look, cx),
            look,
            page: PAGES[0],
            typeset_active: super::paragraph_api::typeset_installed(cx),
            palette: 0,
            chips_focus: cx.focus_handle(),
            focus_chips: false,
            activations: 0,
        }
    }

    /// The screen every page starts from: crumb, title, lede and the backend notice.
    fn screen(&self, id: &'static str, title: &'static str, lede: &'static str) -> LabScreen {
        LabScreen::new(id, self.look.clone())
            .crumb("xgpui-parley", title)
            .title(title)
            .lede(lede)
            .notice((!self.typeset_active).then_some(
                "typeset() needs the Parley text system. These samples fall back to the native backend; relaunch without --text-system=native to see them as intended.",
            ))
    }

    /// A labeled specimen: a caption over a plate holding the sample text.
    fn specimen(&self, label: impl Into<SharedString>, sample: impl IntoElement) -> Div {
        self.plate(label, None, sample)
    }

    /// A specimen whose text wraps in a column `width` pixels wide. Only the plate narrows, so the
    /// caption above it keeps one line.
    fn narrow_specimen(&self, label: impl Into<SharedString>, width: f32, sample: impl IntoElement) -> Div {
        self.plate(label, Some(width), sample)
    }

    fn plate(&self, label: impl Into<SharedString>, width: Option<f32>, sample: impl IntoElement) -> Div {
        let chrome = {
            use crate::theme::ColorVizLookExt as _;
            self.look.chrome()
        };
        div().flex().flex_col().gap_1().min_w_0().child(text(&self.look, TextRole::Label, label)).child(
            div()
                // The text column plus the plate's padding and border.
                .when_some(width, |plate, width| plate.w(px(width + PLATE_INSET)))
                .p(px(PLATE_PADDING))
                .border_1()
                .border_color(chrome.border)
                // Cozette's fixed white, peach and mint samples need the same dark field in both themes.
                .bg(if self.page == "Bitmap Strikes" {
                    gpui::rgb(0x111827).into()
                } else {
                    chrome.panel_background
                })
                .text_color(chrome.body_text)
                .font(sample_font())
                .child(sample),
        )
    }
}

impl MiniApp for TypesetViewsLab {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.page = page;
        self.focus_chips = page == "Inline Chips";
        cx.notify();
    }

    fn leave(&mut self, _cx: &mut Context<Self>) {}
}

impl Render for TypesetViewsLab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = match self.page {
            "Run Styles" => run_styles::screen(self),
            "Inline Icons" => inline::icons(self),
            "Inline Badges" => inline::badges(self),
            "Inline Chips" => inline::chips(self, window, cx),
            "Color Glyphs" => color_glyphs::screen(self, cx),
            "Bitmap Strikes" => bitmap_strikes::screen(self, window.scale_factor()),
            _ => alignment::screen(self),
        };
        screen
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests;

//! The card around a sample: title, subtitle, the sample space, and a footer.
//!
//! Every card has the same four parts in the same places whatever its size; a control family that
//! needs more room (progress bars, say) picks a bigger `CardSize` and the parts stay put. The card
//! also owns activation: a press anywhere on it activates it, in the capture phase, and is not
//! eaten, so the same press reaches the control inside.
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, BoxShadow, Div, FontWeight, MouseDownEvent, Window, div, ease_out_quint,
    point, prelude::*, px,
};
use xgpui_luma_look_radix::{Look, ScaleFamily};

use super::type_scale::{CARD_SUBTITLE, CARD_TITLE, FIELD_LABEL, card_text};
use crate::screen::{TextRole, card_surface};
use crate::theme::ColorVizLookExt;

/// The width of a standard card, and the gap between cards in a grid, in pixels.
const STANDARD_WIDTH: f32 = 210.;
pub(crate) const GRID_GAP: f32 = 24.;
/// The active card grows by this factor, like a focus gesture. Its cell keeps room for it, so the
/// grid never reflows.
const GROW: f32 = 1.07;
const GROW_TIME: Duration = Duration::from_millis(160);
/// Where a footer's link goes, and what it says.
const ATTRIBUTION: &str = "Inspired by ale.uiux";
const ATTRIBUTION_URL: &str = "https://www.instagram.com/ale.uiux/";

/// A card's size, in pixels.
#[derive(Clone, Copy)]
pub(crate) struct CardSize {
    pub width: f32,
    pub height: f32,
}

impl CardSize {
    /// The phone-shaped card most samples use.
    pub(crate) const STANDARD: Self = Self { width: STANDARD_WIDTH, height: 258. };
    /// Two standard cards wide, including the gap between them, so a wide card lines up with the
    /// grid.
    #[allow(dead_code)]
    pub(crate) const WIDE: Self = Self { width: STANDARD_WIDTH * 2. + GRID_GAP, height: 258. };
}

/// What runs when a press lands on the card.
type ActivateHandler = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

pub(crate) struct Card<'a> {
    look: &'a Look,
    index: usize,
    size: CardSize,
    title: String,
    subtitle: String,
    active: bool,
    attributed: bool,
    body: AnyElement,
    on_activate: ActivateHandler,
}

impl<'a> Card<'a> {
    pub(crate) fn new(
        look: &'a Look,
        index: usize,
        size: CardSize,
        body: AnyElement,
        on_activate: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            look,
            index,
            size,
            title: String::new(),
            subtitle: String::new(),
            active: false,
            attributed: true,
            body,
            on_activate: Box::new(on_activate),
        }
    }

    /// The card's title and subtitle, shown in caps at its top left.
    pub(crate) fn heading(mut self, title: &str, subtitle: &str) -> Self {
        self.title = title.to_uppercase();
        self.subtitle = subtitle.to_uppercase();
        self
    }

    /// Whether the footer credits the designs the samples follow. On unless a page says it has none.
    pub(crate) fn attributed(mut self, attributed: bool) -> Self {
        self.attributed = attributed;
        self
    }

    pub(crate) fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// The card in its cell. The cell keeps room for the active size, so activating a card never
    /// moves its neighbors.
    pub(crate) fn into_cell(self) -> Div {
        let Self { look, index, size, title, subtitle, active, attributed, body, on_activate } = self;
        let chrome = look.chrome();
        // The card colors come from the look's gray scale, which follows light and dark. Solid,
        // never see-through: the page's own base gray, one step lighter when active.
        let gray = |step| look.resolve_step(ScaleFamily::Gray, step).hsla();
        let (surface, ring, glow) = (if active { gray(2) } else { gray(1) }, gray(11), gray(9));

        let panel = card_surface(div().relative().flex().flex_col().gap_3(), look)
            .w(px(size.width))
            .h(px(size.height))
            .gap(px(4.))
            .py(px(12.))
            .px(px(15.))
            .rounded_2xl()
            .bg(surface)
            .border_color(if active { ring } else { chrome.border })
            .when(active, |panel| {
                panel.border_2().shadow(vec![BoxShadow {
                    color: glow.opacity(0.25),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(14.),
                    spread_radius: px(0.),
                    inset: false,
                }])
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(card_text(look, TextRole::Label, CARD_TITLE, FontWeight::SEMIBOLD, title))
                    .child(card_text(look, TextRole::Caption, CARD_SUBTITLE, FontWeight::NORMAL, subtitle)),
            )
            // An inactive card sits back through its own surface and border only: dimming the
            // whole card would make the slider knobs see-through.
            .when(!active, |panel| panel.border_color(chrome.border.opacity(0.5)))
            .capture_any_mouse_down(on_activate)
            .child(div().flex_1().flex().items_center().justify_center().child(body))
            .when(attributed, |panel| panel.child(footer(look, index)));
        // The card grows from its base size to the focused size when it becomes active.
        let panel = if active {
            panel
                .with_animation(
                    ("custom-controls-grow", index),
                    Animation::new(GROW_TIME).with_easing(ease_out_quint()),
                    move |panel, delta| {
                        let scale = 1. + (GROW - 1.) * delta;
                        panel.w(px(size.width * scale)).h(px(size.height * scale))
                    },
                )
                .into_any_element()
        } else {
            panel.into_any_element()
        };
        let room = div()
            .w(px(size.width * GROW))
            .h(px(size.height * GROW))
            .flex()
            .items_center()
            .justify_center()
            .child(panel);
        div().flex().flex_col().gap_2().items_center().child(room)
    }
}

/// The footer line of every card: the attribution, underlined like the link it is.
fn footer(look: &Look, index: usize) -> impl IntoElement {
    div()
        .id(("custom-controls-attribution", index))
        .cursor_pointer()
        .child(card_text(look, TextRole::Caption, FIELD_LABEL, FontWeight::NORMAL, ATTRIBUTION).underline())
        .on_click(|_, _, cx| cx.open_url(ATTRIBUTION_URL))
}

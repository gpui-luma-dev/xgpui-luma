//! The page that lays a list of samples out as cards.
//!
//! One press on a card *activates* it (and still reaches its control): the active card gets a ring
//! and its control takes input, while the others sit back. A control that changes for any other
//! reason (the keyboard, say) activates its card too, so a control never moves without its card.
use std::sync::Arc;

use gpui::{Context, Div, IntoElement, ParentElement, Render, Styled, Window, div, px};
use xgpui_luma_look_radix::Look;

use super::backdrop::Backdrop;
use super::card::{Card, GRID_GAP};
use super::sample::Sample;
use crate::screen::{Hero, LabScreen};

/// What a page says about itself, and the samples it lists.
pub(crate) struct PageSpec {
    /// The page's element id.
    pub id: &'static str,
    /// The page's title and its breadcrumb entry.
    pub title: &'static str,
    pub lede: &'static str,
    pub samples: Vec<Sample>,
    /// The card that starts active, if any.
    pub active: Option<usize>,
    /// Whether each card's footer credits the designs the samples follow.
    pub attributed: bool,
}

pub(crate) struct Gallery {
    look: Arc<Look>,
    page: PageSpec,
}

impl Gallery {
    pub(crate) fn new(look: Arc<Look>, page: PageSpec) -> Self {
        Self { look, page }
    }

    /// Makes the sample called `name` the card that takes input.
    pub(crate) fn activate(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(index) = self.page.samples.iter().position(|sample| sample.name.eq_ignore_ascii_case(name)) {
            self.activate_index(index, cx);
        }
    }

    /// A control in sample `index` changed: that card is the active one. Whatever moves a control,
    /// pointer or keyboard, activates its card first.
    pub(crate) fn activate_index(&mut self, index: usize, cx: &mut Context<Self>) {
        self.page.active = Some(index);
        cx.notify();
    }

    /// Nothing here runs while the destination is hidden; the page keeps its state.
    pub(crate) fn leave(&mut self, _cx: &mut Context<Self>) {}

    fn cell(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let sample = &self.page.samples[index];
        let look = &*self.look;
        Card::new(
            look,
            index,
            sample.size,
            (sample.body)(look, cx),
            cx.listener(move |this, _, _, cx| {
                if this.page.active != Some(index) {
                    this.activate_index(index, cx);
                }
            }),
        )
        .heading(sample.name, sample.rung.label())
        .active(self.page.active == Some(index))
        .attributed(self.page.attributed)
        .into_cell()
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look.clone();
        let grid = div()
            .flex()
            .flex_wrap()
            .gap(px(GRID_GAP))
            .children((0..self.page.samples.len()).map(|index| self.cell(index, cx)));
        let backdrop = Backdrop::for_look(&look);
        LabScreen::new(self.page.id, look)
            .background(backdrop.base())
            .backdrop(backdrop.painter())
            .crumb("Custom Control Examples", self.page.title)
            .title(self.page.title)
            .lede(self.page.lede)
            .hero(Hero::full(grid))
    }
}

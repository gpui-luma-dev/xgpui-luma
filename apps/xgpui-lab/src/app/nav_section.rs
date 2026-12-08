//! One sidebar section's page buttons, built the first time the section is shown.
//!
//! Building a navigation button (a control plus its template) costs about half a millisecond, and the
//! sidebar has dozens of them under collapsed sections. A section is a small view that creates its
//! rows in its first render, so a collapsed section costs nothing until it is opened.
use std::{
    cell::OnceCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{Context, Entity, IntoElement, Render, WeakEntity, Window, div, prelude::*, px};
use xgpui_luma::controls::button::Button;
use xgpui_luma::prelude::HasPresenter as _;
use xgpui_luma_look_radix::Look;

use super::XgpuiLabApp;
use crate::mini_app::Workspace;

/// Filled with the page's button once its section has been built.
pub(super) type ButtonSlot = Rc<OnceCell<Entity<Button>>>;

/// A page's row in the sidebar. The shell keeps the selection flag; the button appears once built.
pub(super) struct NavigationEntry {
    pub(super) workspace: Workspace,
    pub(super) page: &'static str,
    pub(super) selected: Arc<AtomicBool>,
    pub(super) button: ButtonSlot,
}

pub(super) struct NavSection {
    workspace: Workspace,
    label: &'static str,
    titles: Vec<(&'static str, &'static str)>,
    shell: WeakEntity<XgpuiLabApp>,
    look: Arc<Look>,
    rows: Vec<(Arc<AtomicBool>, ButtonSlot)>,
    built: bool,
}

impl NavSection {
    pub(super) fn new(
        workspace: Workspace,
        label: &'static str,
        titles: &'static [(&'static str, &'static str)],
        entries: &[NavigationEntry],
        shell: WeakEntity<XgpuiLabApp>,
        look: Arc<Look>,
    ) -> Self {
        let rows = entries.iter().map(|entry| (entry.selected.clone(), entry.button.clone())).collect();
        Self { workspace, label, titles: titles.to_vec(), shell, look, rows, built: false }
    }

    /// Create the section's buttons if they do not exist yet.
    pub(super) fn ensure_built(&mut self, cx: &mut Context<Self>) {
        if self.built {
            return;
        }
        self.built = true;
        for (&(page, title), (selected, slot)) in self.titles.iter().zip(&self.rows) {
            let (workspace, shell) = (self.workspace, self.shell.clone());
            let paint_selected = selected.clone();
            let label_selected = selected.clone();
            let (entry_look, label_look) = (self.look.clone(), self.look.clone());
            let button = xgpui_luma_look_radix::Button::new(format!("index-{}-{page}", self.label))
                .look(self.look.as_ref())
                .ghost()
                .gray()
                .size(xgpui_luma_look_radix::ButtonSize::One)
                .content(move |_, _| {
                    let step = if label_selected.load(Ordering::Relaxed) { 12 } else { 11 };
                    div()
                        .text_color(label_look.resolve_step(xgpui_luma_look_radix::ScaleFamily::Gray, step).hsla())
                        .child(title)
                })
                .with_template_modifier(|row, _| row.w_full())
                .on_activate(cx, move |_: &mut Self, cx| {
                    shell.update(cx, |shell, cx| shell.activate(workspace, page, cx)).ok();
                })
                .spawn(cx);
            let template =
                xgpui_luma_look_radix::button_template_for::<()>(
                    &self.look,
                    xgpui_luma_look_radix::ButtonVariant::Ghost,
                    xgpui_luma_look_radix::Paint::gray(),
                )
                .with_modifier(move |row, model| {
                    use crate::theme::ColorVizLookExt as _;
                    let colors = entry_look.interaction_colors();
                    row.w_full().justify_start().text_align(gpui::TextAlign::Left).when_some(
                        colors.background(paint_selected.load(Ordering::Relaxed), model.state),
                        |row, color| row.bg(color),
                    )
                });
            button.update(cx, |button, cx| button.set_template(Arc::new(template), cx));
            let _ = slot.set(button);
        }
    }
}

impl Render for NavSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_built(cx);
        div()
            .w_full()
            .flex()
            .flex_col()
            .pl(px(20.))
            .gap_1()
            .children(self.rows.iter().filter_map(|(_, slot)| slot.get().cloned()))
    }
}

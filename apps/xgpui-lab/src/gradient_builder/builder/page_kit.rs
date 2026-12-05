//! Pieces the renderer-comparison pages (Linear, Mesh) share: the flat settings panel,
//! a renderer switch, and the Renderers matrix with each renderer's last measured cost.

use gpui::{AnyElement, Div, Entity, IntoElement, ParentElement, Styled, div, prelude::*, px};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupItem};
use xgpui_luma::controls::scroll_container::ScrollContainer;
use xgpui_luma::controls::scrollbar::ScrollbarEvent;
use xgpui_luma::controls::slider::SliderControl;
use xgpui_luma_look_radix as radix;

use super::view::compact_slider_row;
use crate::screen::{PanelShell, TextRole, text};
use crate::theme::{ColorVizLookExt, Look, TextSize};

/// Width of the settings panel beside the canvas.
const SETTINGS_WIDTH: f32 = 300.0;
/// The panel's height when it wraps below the canvas and has no column to match.
const SETTINGS_MIN_HEIGHT: f32 = 400.0;

/// The last measured cost of one renderer on a page.
#[derive(Clone, Copy, Default)]
pub(super) struct Stats {
    pub cpu_ms: f64,
    pub fps: Option<f64>,
    pub raster_ms: Option<f32>,
}

impl Stats {
    fn words(stats: Option<Self>) -> String {
        match stats {
            Some(stats) => {
                let fps = stats.fps.map(|fps| format!(" · {fps:.0}")).unwrap_or_default();
                let raster = stats.raster_ms.map(|ms| format!(" · raster {ms:.1} ms")).unwrap_or_default();
                format!("{:.2} ms{fps}{raster}", stats.cpu_ms)
            }
            None => "not drawn yet".into(),
        }
    }
}

/// A single-choice renderer switch: one segment per renderer, the first selected.
/// A renderer that can't run on this platform is shown disabled.
pub(super) fn renderer_switch<M: 'static>(
    look: &Look,
    id: &'static str,
    renderers: &[(&'static str, bool)],
    cx: &mut gpui::Context<M>,
) -> ControlGroup<ControlGroupItem> {
    radix::control_group_builder(look, id, look.size())
        .horizontal()
        .single_required()
        .items(
            renderers.iter().enumerate().map(|(index, (label, enabled))| {
                ControlGroupItem::new(index.to_string()).label(*label).enabled(*enabled)
            }),
        )
        .selected_ids(["0".to_string()])
        .spawn(cx)
}

/// The settings panel's scroll area, with an overlay scrollbar that hides when idle.
/// `pick` finds it again on the owner, to follow the scrollbar.
pub(super) fn settings_scroll<M: 'static>(
    look: &Look,
    id: &'static str,
    pick: fn(&M) -> &ScrollContainer,
    cx: &mut gpui::Context<M>,
) -> ScrollContainer {
    let scroll = ScrollContainer::new(id, look.scrollbar_template(), cx).overlay(true).auto_hide(true);
    cx.subscribe(&scroll.scrollbar(), move |owner: &mut M, _, event: &ScrollbarEvent, cx| {
        if let ScrollbarEvent::Change { value } = event {
            pick(owner).set_vertical_offset(*value, cx);
        }
    })
    .detach();
    scroll
}

/// The settings panel: groups divided by rules in a scroll area, and a pinned footer.
///
/// The panel takes the height of the row it sits in (the canvas column) and does not
/// add height of its own, so a long settings list scrolls instead of stretching the page.
/// Call `scroll.sync_scrollbar` while rendering.
pub(super) fn settings_panel(
    look: &Look,
    scroll: &ScrollContainer,
    groups: impl IntoIterator<Item = Div>,
    footer: Div,
) -> Div {
    let chrome = look.chrome();
    let content = div().flex().flex_col().children(
        groups
            .into_iter()
            .enumerate()
            .map(|(index, group)| group.when(index > 0, |group| group.border_t_1().border_color(chrome.border))),
    );
    let panel = div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .rounded_lg()
        .overflow_hidden()
        .bg(chrome.panel_background)
        .border_1()
        .border_color(chrome.border)
        .child(div().flex_1().min_h_0().child(scroll.render(content.into_any_element()).size_full()))
        .child(footer.border_t_1().border_color(chrome.border));
    div()
        .w(px(SETTINGS_WIDTH))
        .flex_shrink_0()
        .relative()
        .min_h(px(SETTINGS_MIN_HEIGHT))
        .debug_selector(|| "gradient-settings".into())
        .child(panel)
}

/// A titled group of settings rows. `note` is a muted word after the title, e.g. which renderer it applies to.
pub(super) fn settings_group(
    look: &Look,
    title: &'static str,
    note: Option<&'static str>,
    rows: Vec<AnyElement>,
) -> Div {
    let heading = div()
        .flex()
        .items_baseline()
        .justify_between()
        .child(text(look, TextRole::Name, title))
        .children(note.map(|note| text(look, TextRole::Label, note)));
    div().flex().flex_col().gap_2().p_3().child(heading).children(rows)
}

/// A labeled control, the label left and the control right.
pub(super) fn setting(look: &Look, label: &'static str, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(text(look, TextRole::Label, label))
        .child(control)
        .into_any_element()
}

/// A labeled slider with its value at the right.
pub(super) fn slider_setting(
    look: &Look,
    label: &'static str,
    slider: &Entity<SliderControl>,
    value: String,
) -> AnyElement {
    compact_slider_row(label, slider.clone(), value, look.typography_scale(TextSize::Sm), look.chrome())
        .into_any_element()
}

/// The panel's closing row: a count at the left, actions at the right.
pub(super) fn settings_footer(look: &Look, count: String, actions: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .p_3()
        .child(text(look, TextRole::Detail, count))
        .child(div().flex().items_center().gap_2().children(actions))
}

/// One feature row of the matrix: its label, whether it describes what is on the canvas,
/// and per renderer the cell's words and whether that renderer supports it as asked.
pub(super) struct MatrixRow {
    pub label: &'static str,
    pub current: bool,
    pub cells: Vec<(&'static str, bool)>,
}

/// Renderers by features, with the renderer in use and the current feature marked,
/// and each renderer's last measured cost on the page.
pub(super) fn renderer_matrix(
    look: &Look,
    renderers: &[&'static str],
    active: usize,
    rows: Vec<MatrixRow>,
    costs: &[Option<Stats>],
    footer: &'static str,
) -> PanelShell {
    let chrome = look.chrome();
    let cell = |content: Div| div().flex_1().min_w(px(0.)).px_2().child(content);
    let row = |label: Div, cells: Vec<Div>| {
        div()
            .flex()
            .items_center()
            .py_2()
            .border_b_1()
            .border_color(chrome.border)
            .child(div().w(px(190.)).flex_shrink_0().child(label))
            .children(cells.into_iter().map(cell))
    };
    // One size throughout: foreground for what is supported or in use, muted otherwise,
    // and a dot on the renderer in use and the feature on the canvas.
    let shown = |on: bool, words: String| text(look, if on { TextRole::Detail } else { TextRole::Label }, words);
    let marked = |on: bool, words: &str| shown(on, if on { format!("● {words}") } else { words.to_string() });
    let header = row(
        text(look, TextRole::Label, "Feature"),
        renderers.iter().enumerate().map(|(index, name)| marked(index == active, name)).collect(),
    );
    let features = rows.into_iter().map(|feature| {
        row(
            marked(feature.current, feature.label),
            feature.cells.into_iter().map(|(words, supported)| shown(supported, words.to_string())).collect(),
        )
    });
    let cost = row(
        text(look, TextRole::Label, "CPU prep · fps"),
        costs
            .iter()
            .enumerate()
            .map(|(index, stats)| shown(index == active, Stats::words(*stats)))
            .collect(),
    );
    PanelShell::new("Renderers")
        .subtitle(
            "What each renderer can draw, and its last measured cost on this page. A dot marks the renderer in use \
             and the feature on the canvas.",
        )
        .child(div().flex().flex_col().child(header).children(features).child(cost))
        .footer(footer)
}

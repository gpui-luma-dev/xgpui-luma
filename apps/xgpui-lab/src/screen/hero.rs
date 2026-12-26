//! The screen's main visualization.
//!
//! See `docs/lab-screen-api.md`.
use gpui::{App, Window, AnyElement, Div, Hsla, IntoElement, ParentElement, Pixels, SharedString, Styled, div, px};
use xgpui_luma::infra::ElementExt;
use xgpui_luma_look_radix::Look;

use super::{LabMetrics, TextRole, text};
use crate::theme::ColorVizLookExt;

const VIEWPORT_MIN_HEIGHT: Pixels = px(400.);

fn viewport_surface(visual: AnyElement) -> Div {
    div()
        .relative()
        .h(VIEWPORT_MIN_HEIGHT)
        .flex_grow(1.)
        .flex_shrink_0()
        .child(div().absolute().inset_0().child(visual))
}

fn update_measurement(state: &gpui::Entity<Pixels>, value: Pixels, cx: &mut App) {
    if *state.read(cx) != value {
        state.update(cx, |current, cx| {
            *current = value;
            cx.notify();
        });
    }
}

pub(crate) enum Hero {
    /// Full content width; the visual owns its height.
    Full(AnyElement),
    /// The drawing surface fills spare page height up to a square, with optional controls above or below.
    Viewport { visual: AnyElement, toolbar: Option<AnyElement>, footer: Option<AnyElement>, min_height: Pixels },
    /// Centered image which grows to the available width without stretching.
    Photo { visual: AnyElement, aspect: f32 },
    /// One headed viewport or two equal viewports that stack when narrow.
    ViewportPanes(ComparePane, Option<ComparePane>),
    /// Visual with a legend column to its right; the legend wraps below when narrow. Chromaticity.
    WithLegend { visual: AnyElement, legend: Legend },
    /// Panes side by side, each with its own heading; they wrap below each other when narrow.
    /// With `pairs`, every pane keeps the two-pane minimum, so four panes sit in two rows.
    Compare { panes: Vec<ComparePane>, pairs: bool },
    /// A visual that owns its geometry, centered at up to `max_width`.
    /// The screen's caption sits under it and the control row centers.
    Fixed { visual: AnyElement, max_width: Pixels },
    /// One full-width pane with a heading and badges over a surface. Typography stage.
    Stage(ComparePane),
}

impl Hero {
    pub fn full(visual: impl IntoElement) -> Self {
        Self::Full(visual.into_any_element())
    }

    pub fn viewport(visual: impl IntoElement, toolbar: Option<AnyElement>) -> Self {
        Self::Viewport { visual: visual.into_any_element(), toolbar, footer: None, min_height: VIEWPORT_MIN_HEIGHT }
    }

    /// Keep the editing tools above and the swatches and variations below the drawing surface.
    pub fn editor_viewport(visual: impl IntoElement, toolbar: impl IntoElement, footer: impl IntoElement) -> Self {
        Self::Viewport {
            visual: visual.into_any_element(),
            toolbar: Some(toolbar.into_any_element()),
            footer: Some(footer.into_any_element()),
            min_height: VIEWPORT_MIN_HEIGHT,
        }
    }

    pub fn viewport_with_footer(visual: impl IntoElement, footer: impl IntoElement, min_height: Pixels) -> Self {
        Self::Viewport {
            visual: visual.into_any_element(),
            toolbar: None,
            footer: Some(footer.into_any_element()),
            min_height,
        }
    }

    pub fn photo(visual: impl IntoElement, aspect: f32) -> Self {
        Self::Photo { visual: visual.into_any_element(), aspect }
    }

    pub fn viewport_pair(left: ComparePane, right: ComparePane) -> Self {
        Self::ViewportPanes(left, Some(right))
    }

    pub fn viewport_stage(pane: ComparePane) -> Self {
        Self::ViewportPanes(pane, None)
    }

    pub fn with_legend(visual: impl IntoElement, legend: Legend) -> Self {
        Self::WithLegend { visual: visual.into_any_element(), legend }
    }

    pub fn fixed(visual: impl IntoElement, max_width: Pixels) -> Self {
        Self::Fixed { visual: visual.into_any_element(), max_width }
    }

    pub fn stage(pane: ComparePane) -> Self {
        Self::Stage(pane)
    }

    pub fn compare(left: ComparePane, right: ComparePane) -> Self {
        Self::Compare { panes: vec![left, right], pairs: false }
    }

    /// Like [`Hero::compare`], for three or more panes. Gamut Mapping's three policies.
    pub fn compare_all(panes: impl IntoIterator<Item = ComparePane>) -> Self {
        Self::Compare { panes: panes.into_iter().collect(), pairs: false }
    }

    /// Panes two to a row (one when narrow), for visuals that need a pane's full width.
    /// Color Stop List's four lists.
    pub fn compare_pairs(panes: impl IntoIterator<Item = ComparePane>) -> Self {
        Self::Compare { panes: panes.into_iter().collect(), pairs: true }
    }

    /// `caption` is placed under a fixed visual; the other heroes leave it to the screen.
    pub(super) fn render(
        self,
        look: &Look,
        metrics: &LabMetrics,
        caption: Option<Div>,
        dock_height: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        match self {
            Self::Fixed { visual, max_width } => {
                div().flex().flex_col().w_full().max_w(max_width).mx_auto().gap_2().child(visual).children(caption)
            }
            Self::Full(visual) => div().flex().flex_col().w_full().flex_shrink_0().child(visual),
            Self::Viewport { visual, toolbar, footer, min_height } => {
                // Flex distributes spare height after wrapping the surrounding page content.
                // The cap depends only on width and control height, never on scroll position.
                let surface_index = usize::from(toolbar.is_some());
                // Absolute player layers are not part of the measured toolbar or footer.
                let last_index = surface_index + usize::from(footer.is_some());
                let cap = window.use_state(cx, |_, _| metrics.max_width);
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .flex_grow(1.)
                    .flex_shrink_0()
                    .min_h(min_height.min(*cap.read(cx)))
                    .max_h(*cap.read(cx) + dock_height)
                    .children(toolbar)
                    .child(viewport_surface(visual))
                    .children(footer)
                    .on_children_prepainted(move |bounds, _, cx| {
                        if let (Some(first), Some(surface), Some(last)) =
                            (bounds.first(), bounds.get(surface_index), bounds.get(last_index))
                        {
                            let controls = (surface.top() - first.top()) + (last.bottom() - surface.bottom());
                            let height = surface.size.width.max(VIEWPORT_MIN_HEIGHT) + controls;
                            update_measurement(&cap, height, cx);
                        }
                    })
            }
            Self::Photo { visual, aspect } => {
                let limit = window.use_state(cx, |_, _| metrics.max_width / aspect);
                let height = *limit.read(cx);
                div()
                    .w_full()
                    .relative()
                    .h(height.min(VIEWPORT_MIN_HEIGHT))
                    .max_h(height)
                    .flex_grow(1.)
                    .flex_shrink_0()
                    .child(div().absolute().inset_0().flex().justify_center().child(visual))
                    .on_prepaint(move |bounds, _, cx| {
                        let height = bounds.size.width / aspect;
                        update_measurement(&limit, height, cx);
                    })
            }
            Self::ViewportPanes(first, second) => {
                let width = window.use_state(cx, |_, _| metrics.max_width);
                let available = *width.read(cx);
                let gap = metrics.section_gap.to_pixels(window.rem_size());
                let stacked = second.is_some() && available < metrics.hero_min_width * 2. + gap;
                let pane_width = if stacked || second.is_none() {
                    available
                } else {
                    (available - gap) / 2.
                };
                let mut row =
                    div().flex().flex_wrap().content_stretch().w_full().gap(metrics.section_gap).flex_shrink_0();
                // Leave room for the plot minimum plus its heading and card padding.
                if pane_width > VIEWPORT_MIN_HEIGHT + window.rem_size() * 4. {
                    let cap = if stacked { pane_width * 2. + gap } else { pane_width };
                    row = row.flex_grow(1.).max_h(cap + dock_height);
                }
                row.children(
                    std::iter::once(first)
                        .chain(second)
                        .map(|pane| pane.render_inner(look, true).flex_1().min_w(metrics.hero_min_width)),
                )
                .on_prepaint(move |bounds, _, cx| update_measurement(&width, bounds.size.width, cx))
            }
            Self::WithLegend { visual, legend } => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(metrics.part_gap)
                .child(div().flex_1().min_w(metrics.hero_min_width).child(visual))
                .child(legend.render(look, metrics)),
            Self::Compare { panes, pairs } => {
                // Two panes keep the hero minimum; more panes share two panes' worth so
                // three still sit on one row at the usual window width, unless they go in pairs.
                let share = if pairs { 1.0 } else { 2.0 / panes.len().max(2) as f32 };
                let min_width = metrics.hero_min_width * share;
                div().flex().flex_wrap().gap(metrics.section_gap).children(
                    panes
                        .into_iter()
                        .map(|pane| pane.render(look, metrics).flex_1().flex_basis(px(0.)).min_w(min_width)),
                )
            }
            Self::Stage(pane) => pane.render(look, metrics).w_full(),
        }
    }
}

/// One side of a comparison: a one-line heading (title, subtitle, badge) over the visual.
pub(crate) struct ComparePane {
    title: SharedString,
    subtitle: Option<SharedString>,
    badge: Option<AnyElement>,
    visual: AnyElement,
    surface: bool,
}

impl gpui::prelude::FluentBuilder for ComparePane {}

impl ComparePane {
    pub fn new(title: impl Into<SharedString>, visual: impl IntoElement) -> Self {
        Self { title: title.into(), subtitle: None, badge: None, visual: visual.into_any_element(), surface: true }
    }

    pub fn subtitle(mut self, text: impl Into<SharedString>) -> Self {
        self.subtitle = Some(text.into());
        self
    }

    /// Any element at the right of the heading. The screen decides what a badge is.
    /// Leave the visual without the card surface, for a control that draws its own frame.
    pub fn without_surface(mut self) -> Self {
        self.surface = false;
        self
    }

    pub fn badge(mut self, badge: impl IntoElement) -> Self {
        self.badge = Some(badge.into_any_element());
        self
    }

    fn render(self, look: &Look, _metrics: &LabMetrics) -> Div {
        self.render_inner(look, false)
    }

    fn render_inner(self, look: &Look, responsive: bool) -> Div {
        // Title and subtitle share one line, so the heading costs a single row of height.
        let heading = div()
            .flex()
            .items_baseline()
            .gap_2()
            .flex_1()
            .min_w_0()
            .child(text(look, TextRole::Name, self.title).flex_shrink_0())
            .children(self.subtitle.map(|subtitle| text(look, TextRole::Caption, subtitle).truncate()));
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(heading)
            .children(self.badge.map(|badge| div().flex().flex_shrink_0().child(badge)));
        div().flex().flex_col().gap_2().child(header).child(if responsive {
            super::card_surface(div().flex().flex_col().flex_grow(1.), look).child(viewport_surface(self.visual))
        } else if self.surface {
            super::card_surface(div(), look).child(self.visual)
        } else {
            div().child(self.visual)
        })
    }
}

/// How a legend row is marked. Colors are data colors (see `screen::data`) or `None` for foreground.
pub(crate) enum Mark {
    /// A short line in an outline color.
    Line(Hsla),
    /// A point marker drawn like the diagram's: a 2 px cross over a 4 px halo.
    /// `None` uses the look's foreground (color) or background (halo).
    Cross { color: Option<Hsla>, halo: Option<Hsla> },
    /// Hatched region.
    Hatch,
}

struct LegendRow {
    mark: Mark,
    label: SharedString,
    value: Option<SharedString>,
}

/// A 12 px cross: 10 px arms, 2 px stroke, over a 1 px halo on every side.
fn cross(color: Hsla, halo: Hsla) -> Div {
    let bar = |left: f32, top: f32, width: f32, height: f32, fill: Hsla| {
        div().absolute().left(px(left)).top(px(top)).w(px(width)).h(px(height)).bg(fill)
    };
    div()
        .relative()
        .size(px(12.))
        .child(bar(0., 4., 12., 4., halo))
        .child(bar(4., 0., 4., 12., halo))
        .child(bar(1., 5., 10., 2., color))
        .child(bar(5., 1., 2., 10., color))
}

/// Series rows, an optional note on what the values mean, then marker rows.
#[derive(Default)]
pub(crate) struct Legend {
    items: Vec<LegendRow>,
    note: Option<SharedString>,
    markers: Vec<LegendRow>,
}

impl gpui::prelude::FluentBuilder for Legend {}

impl Legend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn item(mut self, mark: Mark, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.items.push(LegendRow { mark, label: label.into(), value: Some(value.into()) });
        self
    }

    pub fn note(mut self, text: impl Into<SharedString>) -> Self {
        self.note = Some(text.into());
        self
    }

    pub fn marker(mut self, mark: Mark, label: impl Into<SharedString>) -> Self {
        self.markers.push(LegendRow { mark, label: label.into(), value: None });
        self
    }

    fn render(self, look: &Look, metrics: &LabMetrics) -> Div {
        let chrome = look.chrome();
        let mark_width = metrics.legend_mark_width;
        let row = |row: LegendRow| {
            let mark = match row.mark {
                Mark::Line(color) => div().w(px(16.)).h(px(2.)).bg(color),
                Mark::Cross { color, halo } => {
                    cross(color.unwrap_or(chrome.body_text), halo.unwrap_or(chrome.content_background))
                }
                Mark::Hatch => text(look, TextRole::Label, "////"),
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(mark_width).flex_shrink_0().flex().items_center().child(mark))
                .child(text(look, TextRole::Detail, row.label).flex_1())
                .children(row.value.map(|value| text(look, TextRole::Value, value)))
        };
        let has_markers = !self.markers.is_empty();
        div()
            .w(metrics.legend_width)
            .flex_shrink_0()
            .flex()
            .flex_col()
            // Compact technical type: rows use the card detail roles, not body text.
            .gap_2()
            .children(self.items.into_iter().map(&row))
            .children(self.note.map(|note| text(look, TextRole::Label, note)))
            .children(has_markers.then(|| div().h(px(1.)).bg(chrome.border)))
            .children(self.markers.into_iter().map(&row))
    }
}

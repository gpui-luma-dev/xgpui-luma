//! SDK layout controls on the design surface page (issue #383): DockPanel (with DockSplitters, the part that
//! has an `.lss`), Resizable Panels and Split View. Splitters and dividers draw their grips (thumbs), as Luma
//! Studio shows them, so the thumb styling is on the stage. Each `.lss` has one state, `:disabled`; Design mode
//! pins it through the control's theme. Each State matrix cell is a small control of its own, drawn in that
//! cell's states.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyElement, AnyView, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use xgpui_luma::{DockPanel, DockSide};
use xgpui_luma::controls::button::Button;
use xgpui_luma::controls::dock_splitter::{
    DockSplitter, DockSplitterBuilder, DockSplitterEvent, DockSplitterTheme, StyledDockSplitterTheme,
    ThemedDockSplitterTemplate,
};
use xgpui_luma::controls::resizable_panels::{
    ResizablePanelSpec, ResizablePanels, ResizablePanelsBuilder, ResizablePanelsEvent, ResizablePanelsTheme,
    ResizeHandleMetrics, StyledResizablePanelsTheme, ResizeCollapseBehavior, ResizeCollapseDirection,
    ResizeCollapseMode,
};
use xgpui_luma::controls::split_view::{
    SplitView, SplitViewBuilder, SplitViewEvent, SplitViewPosition, SplitViewEdgeTrigger, SplitViewPreviewMode,
    SplitViewTheme, StyledSplitViewTheme,
};
use xgpui_luma::style::lss::Theme;
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::theme::ThemeTokens;

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;
use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages::*};
use xgpui_luma_l10n::L10nExt;
use xgpui_luma::infra::{label::ReadingDirection, popup_placement::LayoutDirection};

/// A passive pane of content in the SDK's panel colors (layout contents, not interactive chrome).
fn pane(label: impl Into<SharedString>) -> gpui::Div {
    let palette = ThemeTokens::default().palette.surface.panel;
    div()
        .size_full()
        .min_w_0()
        .min_h_0()
        .p(px(12.))
        .bg(palette.background)
        .text_color(palette.foreground)
        .child(label.into())
}

pub(super) fn localized_pane(text: SharedString, cx: &App) -> gpui::Div {
    let right = ReadingDirection::of(cx) == LayoutDirection::RightToLeft
        && !cx.text_system().paragraph_support().supports_bidi();
    pane(text).text_left().when(right, |pane| pane.text_right())
}

fn binding(control: &'static str, theme: Theme) -> StyleBinding {
    StyleBinding::new(control, ThemeSource::Fixed(theme))
}

/// Whether a pinned control draws enabled: `None` follows the control.
fn pinned_enabled(pinned: Option<&StateSet>) -> Option<bool> {
    pinned.map(|states| !states.has("disabled"))
}

/// Matrix cells, made with the theme last bound and cleared when the page binds again.
#[derive(Default)]
struct Cells(RefCell<HashMap<SharedString, AnyView>>);

impl Cells {
    fn get(&self, id: &SharedString, make: impl FnOnce() -> AnyView) -> AnyView {
        self.0.borrow_mut().entry(id.clone()).or_insert_with(make).clone()
    }

    fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// `binding` drawn disabled when `enabled` pins it off. Binding states only add, so a pinned enabled state draws as
/// the control is.
fn pin_disabled(binding: StyleBinding, enabled: Option<bool>) -> StyleBinding {
    if enabled == Some(false) {
        binding.state("disabled", true)
    } else {
        binding
    }
}

// --- DockPanel ---------------------------------------------------------------------------------------------

struct PinnedDockSplitterTheme {
    base: StyledDockSplitterTheme,
    enabled: Option<bool>,
}

impl DockSplitterTheme for PinnedDockSplitterTheme {
    /// The base style, drawn disabled when the picked state is (#433).
    fn style(&self) -> StyleBinding {
        pin_disabled(self.base.style(), self.enabled)
    }
}

fn dock_splitter_theme(theme: Theme, enabled: Option<bool>) -> Arc<PinnedDockSplitterTheme> {
    Arc::new(PinnedDockSplitterTheme { base: StyledDockSplitterTheme::new(binding("dock_splitter", theme)), enabled })
}

/// The library's and the console's sizes at rest, and how far a drag can take them.
const LIBRARY_WIDTH: f32 = 140.;
const BOTTOM_HEIGHT: f32 = 80.;
const LIBRARY_RANGE: (f32, f32) = (80., 260.);
const BOTTOM_RANGE: (f32, f32) = (40., 160.);
/// The docked layout's size on the stage.
const DOCK_SIZE: (f32, f32) = (520., 300.);
/// The split view's size on the stage, at actual size.
const SPLIT_SIZE: (f32, f32) = (460., 240.);

/// A splitter drawn with its grip (the thumb), as Luma Studio shows them.
fn library_splitter(id: impl Into<SharedString>, width: f32) -> DockSplitterBuilder {
    DockSplitter::for_pane(id, DockSide::Start, px(width), px(LIBRARY_RANGE.0)..=px(LIBRARY_RANGE.1))
        .aria_label(msg_dock_library())
        .template(Arc::new(ThemedDockSplitterTemplate::new(true)))
}

/// A toolbar, a library, a console and a playground, docked in order; a splitter (with its grip) resizes
/// the library and another the console, so both orientations show.
struct DockHost {
    library_splitter: Entity<DockSplitter>,
    bottom_splitter: Entity<DockSplitter>,
    library_width: f32,
    bottom_height: f32,
    library_start: f32,
    console_start: f32,
}

impl DockHost {
    fn new(cx: &mut Context<Self>) -> Self {
        let library_splitter = library_splitter("workshop-sdk-dock-splitter", LIBRARY_WIDTH).spawn(cx);
        let bottom_splitter = DockSplitter::for_pane(
            "workshop-sdk-dock-bottom-splitter",
            DockSide::Bottom,
            px(BOTTOM_HEIGHT),
            px(BOTTOM_RANGE.0)..=px(BOTTOM_RANGE.1),
        )
        .aria_label(msg_dock_console())
        .template(Arc::new(ThemedDockSplitterTemplate::new(true)))
        .spawn(cx);
        cx.subscribe(&library_splitter, |this: &mut Self, splitter, event: &DockSplitterEvent, cx| match event {
            DockSplitterEvent::ResizeStarted => this.library_start = this.library_width,
            DockSplitterEvent::Resized { total_delta } => {
                let delta = DockSide::Start.resize_delta(*total_delta, cx);
                this.library_width = (this.library_start + delta).clamp(LIBRARY_RANGE.0, LIBRARY_RANGE.1);
                splitter.update(cx, |control, cx| control.set_pane_size(px(this.library_width), cx));
                cx.notify();
            }
            _ => {}
        })
        .detach();
        cx.subscribe(&bottom_splitter, |this: &mut Self, splitter, event: &DockSplitterEvent, cx| match event {
            DockSplitterEvent::ResizeStarted => this.console_start = this.bottom_height,
            DockSplitterEvent::Resized { total_delta } => {
                let delta = DockSide::Bottom.resize_delta(*total_delta, cx);
                this.bottom_height = (this.console_start + delta).clamp(BOTTOM_RANGE.0, BOTTOM_RANGE.1);
                splitter.update(cx, |control, cx| control.set_pane_size(px(this.bottom_height), cx));
                cx.notify();
            }
            _ => {}
        })
        .detach();
        Self {
            library_splitter,
            bottom_splitter,
            library_width: LIBRARY_WIDTH,
            bottom_height: BOTTOM_HEIGHT,
            library_start: 0.,
            console_start: 0.,
        }
    }
}

impl Render for DockHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "workshop-layout-viewport".into()).size_full().child(
            DockPanel::new()
                .top(
                    div()
                        .debug_selector(|| "workshop-dock-top".into())
                        .h(px(40.))
                        .flex_none()
                        .child(localized_pane(cx.tr_message(msg_dock_toolbar()), cx)),
                )
                .start(
                    div()
                        .debug_selector(|| "workshop-dock-library".into())
                        .w(px(self.library_width))
                        .flex_none()
                        .child(localized_pane(cx.tr_message(msg_dock_library()), cx)),
                )
                .start(self.library_splitter.clone())
                .bottom(
                    div()
                        .debug_selector(|| "workshop-dock-bottom".into())
                        .h(px(self.bottom_height))
                        .flex_none()
                        .child(localized_pane(cx.tr_message(msg_dock_console()), cx)),
                )
                .bottom(self.bottom_splitter.clone())
                .fill(
                    div()
                        .debug_selector(|| "workshop-dock-fill".into())
                        .size_full()
                        .child(localized_pane(cx.tr_message(msg_dock_playground()), cx)),
                ),
        )
    }
}

pub(super) struct DockPanelSurface {
    host: Entity<DockHost>,
    splitters: [Entity<DockSplitter>; 2],
    cells: Cells,
}

impl DockPanelSurface {
    pub(super) fn make(_: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let host = cx.new(DockHost::new);
        let splitters = {
            let host = host.read(cx);
            [host.library_splitter.clone(), host.bottom_splitter.clone()]
        };
        Box::new(Self { host, splitters, cells: Cells::default() })
    }
}

impl SurfaceControl for DockPanelSurface {
    fn title(&self) -> &'static str {
        "Dock Panel"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    /// The host fills the size the stage gives it, which can be dragged.
    fn stage_width(&self) -> Option<f32> {
        Some(DOCK_SIZE.0)
    }

    fn stage_height(&self) -> Option<f32> {
        Some(DOCK_SIZE.1)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        for splitter in &self.splitters {
            let styled = dock_splitter_theme(theme.clone(), pinned_enabled(pinned));
            splitter.update(cx, |splitter, cx| splitter.set_theme(styled, cx));
        }
        self.cells.clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        for splitter in &self.splitters {
            splitter.update(cx, |splitter, cx| splitter.set_enabled(enabled, cx));
        }
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let follow = |splitter: &Entity<DockSplitter>, name: &'static str, cx: &mut Context<ControlSide>| {
            cx.subscribe(splitter, move |side: &mut ControlSide, _, event: &DockSplitterEvent, cx| {
                // Enabling is the page's own doing; every drag frame is noise.
                if matches!(event, DockSplitterEvent::Resized { .. }) {
                    return;
                }
                on_event(side, SurfaceEvent { line: format!("{name}: {event:?}"), state: None }, cx);
            })
        };
        let library = follow(&self.splitters[0], "library", cx);
        let bottom = follow(&self.splitters[1], "console", cx);
        Subscription::join(library, bottom)
    }

    /// A library, a playground and the splitter (with its grip) between them.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let splitter = self.cells.get(&id, || {
            library_splitter(id.clone(), 100.)
                .enabled(false)
                .theme(dock_splitter_theme(theme.clone(), pinned_enabled(Some(states))))
                .spawn(cx)
                .into()
        });
        div()
            .w(px(240.))
            .h(px(96.))
            .child(
                DockPanel::new()
                    .start(div().w(px(100.)).flex_none().child(localized_pane(cx.tr_message(msg_dock_library()), cx)))
                    .start(splitter)
                    .fill(localized_pane(cx.tr_message(msg_dock_playground()), cx)),
            )
            .into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// --- Resizable Panels --------------------------------------------------------------------------------------

struct PinnedResizablePanelsTheme {
    base: StyledResizablePanelsTheme,
    enabled: Option<bool>,
}

impl ResizablePanelsTheme for PinnedResizablePanelsTheme {
    fn resize_handle_metrics(&self) -> ResizeHandleMetrics {
        self.base.resize_handle_metrics()
    }

    /// The base style, drawn disabled when the picked state is (#433).
    fn style(&self) -> StyleBinding {
        pin_disabled(self.base.style(), self.enabled)
    }
}

fn resizable_theme(theme: Theme, enabled: Option<bool>) -> Arc<PinnedResizablePanelsTheme> {
    Arc::new(PinnedResizablePanelsTheme {
        base: StyledResizablePanelsTheme::new(binding("resizable_panels", theme)),
        enabled,
    })
}

fn typography() -> ResizablePanelSpec {
    ResizablePanelSpec::new_render_with(|cx| {
        localized_pane(cx.tr_message(msg_resizable_typography()), cx).debug_selector(|| "workshop-layout-first".into())
    })
    .aria_label(msg_resizable_typography())
    .min(px(60.))
}

fn display() -> ResizablePanelSpec {
    ResizablePanelSpec::new_render_with(|cx| {
        localized_pane(cx.tr_message(msg_resizable_display()), cx).debug_selector(|| "workshop-layout-display".into())
    })
    .aria_label(msg_resizable_display())
    .min(px(40.))
}

/// Gives the panels, which fill their parent, a size on the stage.
struct PanelsHost {
    panels: Entity<ResizablePanels>,
}

impl Render for PanelsHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "workshop-layout-viewport".into()).size_full().child(self.panels.clone())
    }
}

pub(super) struct ResizablePanelsSurface {
    /// The outer, side-by-side split and the stacked split nested in its second panel.
    panels: [Entity<ResizablePanels>; 2],
    host: Entity<PanelsHost>,
    cells: Cells,
}

impl ResizablePanelsSurface {
    pub(super) fn make(_: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let stacked = ResizablePanelsBuilder::vertical("workshop-sdk-resizable-stacked")
            .show_handle(true)
            .handle_grip(true)
            .double_click_collapse(Some(ResizeCollapseBehavior::new(
                ResizeCollapseMode::ToMinSize,
                ResizeCollapseDirection::Top,
            )))
            .panel(display())
            .panel(
                ResizablePanelSpec::new_render_with(|cx| {
                    localized_pane(cx.tr_message(msg_resizable_spacing()), cx)
                        .debug_selector(|| "workshop-layout-spacing".into())
                })
                .min(px(40.)),
            )
            .spawn(cx);
        let nested = stacked.clone();
        let outer = ResizablePanelsBuilder::new("workshop-sdk-resizable-panels")
            .show_handle(true)
            .handle_grip(true)
            .double_click_collapse(Some(ResizeCollapseBehavior::new(
                ResizeCollapseMode::Completely,
                ResizeCollapseDirection::Start,
            )))
            .panel(typography().weight(2.))
            .panel(
                ResizablePanelSpec::new_render(move || {
                    div().debug_selector(|| "workshop-layout-second".into()).size_full().child(nested.clone())
                })
                .weight(3.)
                .min(px(60.)),
            )
            .spawn(cx);
        let host = cx.new(|_| PanelsHost { panels: outer.clone() });
        Box::new(Self { panels: [outer, stacked], host, cells: Cells::default() })
    }
}

impl SurfaceControl for ResizablePanelsSurface {
    fn title(&self) -> &'static str {
        "Resizable Panels"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    /// The host fills the size the stage gives it, which can be dragged.
    fn stage_width(&self) -> Option<f32> {
        Some(DOCK_SIZE.0)
    }

    fn stage_height(&self) -> Option<f32> {
        Some(DOCK_SIZE.1)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        for panels in &self.panels {
            let styled = resizable_theme(theme.clone(), pinned_enabled(pinned));
            panels.update(cx, |panels, cx| panels.set_theme(styled, cx));
        }
        self.cells.clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        for panels in &self.panels {
            panels.update(cx, |panels, cx| panels.set_enabled(enabled, cx));
        }
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let follow = |panels: &Entity<ResizablePanels>, name: &'static str, cx: &mut Context<ControlSide>| {
            cx.subscribe(panels, move |side: &mut ControlSide, _, event: &ResizablePanelsEvent, cx| {
                // Enabling is the page's own doing; size reports arrive every frame.
                if matches!(event, ResizablePanelsEvent::SizesChanged { .. }) {
                    return;
                }
                on_event(side, SurfaceEvent { line: format!("{name}: {event:?}"), state: None }, cx);
            })
        };
        let outer = follow(&self.panels[0], "side by side", cx);
        let stacked = follow(&self.panels[1], "stacked", cx);
        Subscription::join(outer, stacked)
    }

    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let panels = self.cells.get(&id, || {
            ResizablePanelsBuilder::new(id.clone())
                .show_handle(true)
                .handle_grip(true)
                .panel(typography())
                .panel(display().min(px(60.)))
                .enabled(false)
                .theme(resizable_theme(theme.clone(), pinned_enabled(Some(states))))
                .spawn(cx)
                .into()
        });
        div().w(px(240.)).h(px(96.)).child(panels).into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// --- Split View --------------------------------------------------------------------------------------------

struct PinnedSplitViewTheme {
    base: StyledSplitViewTheme,
    enabled: Option<bool>,
}

impl SplitViewTheme for PinnedSplitViewTheme {
    /// The base style, drawn disabled when the picked state is (#433).
    fn style(&self) -> StyleBinding {
        pin_disabled(self.base.style(), self.enabled)
    }
}

fn split_theme(theme: Theme, enabled: Option<bool>) -> Arc<PinnedSplitViewTheme> {
    Arc::new(PinnedSplitViewTheme { base: StyledSplitViewTheme::new(binding("split_view", theme)), enabled })
}

const SPLIT_POSITIONS: [SplitViewPosition; 4] =
    [SplitViewPosition::Start, SplitViewPosition::End, SplitViewPosition::Left, SplitViewPosition::Right];

fn split(id: impl Into<SharedString>) -> SplitViewBuilder {
    SplitViewBuilder::new(id)
        .separator_aria_label(msg_split_view_separator())
        .sidebar_with(|cx| {
            localized_pane(cx.tr_message(msg_split_view_sidebar()), cx)
                .debug_selector(|| "workshop-layout-sidebar".into())
        })
        .content_with(|cx| {
            localized_pane(cx.tr_message(msg_split_view_content()), cx)
                .debug_selector(|| "workshop-layout-content".into())
        })
}

/// Gives the split view, which fills its parent, a size on the stage.
struct SplitHost {
    split: Entity<SplitView>,
}

impl Render for SplitHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "workshop-layout-viewport".into()).size_full().child(self.split.clone())
    }
}

pub(super) struct SplitViewSurface {
    split: Entity<SplitView>,
    host: Entity<SplitHost>,
    toggle: Entity<Button>,
    position: Choice,
    preview: Choice,
    cells: Cells,
}

impl SplitViewSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        let split = split("workshop-sdk-split-view")
            .preview_mode(SplitViewPreviewMode::Overlay)
            .edge_trigger(SplitViewEdgeTrigger::Both)
            .content_min_width(px(64.))
            .spawn(cx);
        let target = split.clone();
        let toggle = look
            .button("split-view-toggle")
            .label(msg_split_view_collapse())
            .on_activate(cx, move |_, cx| target.update(cx, |split, cx| split.toggle_collapsed(cx)))
            .spawn(cx);
        let target = split.clone();
        let preview = Choice::new(
            "split-view-preview",
            msg_split_view_preview(),
            look,
            labels(&["Overlay", "Resize"]),
            0,
            cx,
            move |_, index, cx| {
                let mode = if index == 0 {
                    SplitViewPreviewMode::Overlay
                } else {
                    SplitViewPreviewMode::Resize
                };
                target.update(cx, |split, cx| split.set_preview_mode(mode, cx));
            },
        );
        super::group_surface::localize_options(&preview, &[msg_split_view_overlay, msg_split_view_resize], cx);
        let host = cx.new(|_| SplitHost { split: split.clone() });
        let target = split.clone();
        let position = Choice::new(
            "split-view-position",
            crate::language::messages::msg_wss_sidebar(),
            look,
            labels(&["Start", "End", "Left", "Right"]),
            0,
            cx,
            move |_, index, cx| {
                target.update(cx, |split, cx| split.set_sidebar_position(SPLIT_POSITIONS[index], cx));
                cx.notify();
            },
        );
        super::group_surface::localize_options(
            &position,
            &[
                crate::language::messages::msg_wss_start,
                crate::language::messages::msg_wss_end,
                crate::language::messages::msg_wss_left,
                crate::language::messages::msg_wss_right,
            ],
            cx,
        );
        Box::new(Self { split, host, toggle, position, preview, cells: Cells::default() })
    }
}

impl SurfaceControl for SplitViewSurface {
    fn title(&self) -> &'static str {
        "Split View"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    /// The host fills the size the stage gives it, which can be dragged.
    fn stage_width(&self) -> Option<f32> {
        Some(SPLIT_SIZE.0)
    }

    fn stage_height(&self) -> Option<f32> {
        Some(SPLIT_SIZE.1)
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        let styled = split_theme(theme, pinned_enabled(pinned));
        self.split.update(cx, |split, cx| split.set_theme(styled, cx));
        self.cells.clear();
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.split.update(cx, |split, cx| split.set_enabled(enabled, cx));
        self.toggle.update(cx, |button, cx| button.set_enabled(enabled, cx));
    }

    fn template_states(&self) -> Vec<&'static str> {
        vec!["disabled"]
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        let toggle = self.toggle.clone();
        cx.subscribe(&self.split, move |side: &mut ControlSide, _, event: &SplitViewEvent, cx| {
            if let SplitViewEvent::CollapsedChanged { collapsed } = event {
                let action = if *collapsed {
                    msg_split_view_expand()
                } else {
                    msg_split_view_collapse()
                };
                toggle.update(cx, |button, cx| button.set_label(action, cx));
            }
            // Enabling is the page's own doing; width reports arrive every frame.
            if matches!(event, SplitViewEvent::SidebarWidthChanged { .. }) {
                return;
            }
            on_event(side, SurfaceEvent { line: format!("{event:?}"), state: None }, cx);
        })
    }

    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let position = self.split.read(cx).sidebar_position();
        let key = SharedString::from(format!("{id}-{position:?}"));
        let split = self.cells.get(&key, || {
            split(id.clone())
                .sidebar_position(position)
                .sidebar_min_width(px(60.))
                .sidebar_width(px(90.))
                .enabled(false)
                .theme(split_theme(theme.clone(), pinned_enabled(Some(states))))
                .spawn(cx)
                .into()
        });
        div().w(px(240.)).h(px(72.)).child(split).into_any_element()
    }

    fn options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.))
                .child(self.position.clone())
                .child(self.preview.clone())
                .child(self.toggle.clone())
                .child(crate::language::label(msg_split_view_hint))
                .into_any_element(),
        )
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::{MouseButton, TestAppContext, point};

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    #[test]
    fn the_dock_panel_page_docks_in_order_and_its_splitter_resizes() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "dock-panel");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<DockPanelSurface>().is_some()));
        let top = cx.debug_bounds("workshop-dock-top").expect("top");
        let left = cx.debug_bounds("workshop-dock-library").expect("left");
        let fill = cx.debug_bounds("workshop-dock-fill").expect("fill");
        assert_eq!(top.size.height, px(40.));
        assert_eq!(left.size.width, px(LIBRARY_WIDTH));
        assert_eq!(fill.top(), top.bottom());
        assert!(fill.left() >= left.right(), "the splitter and fill follow the library");

        let start = point((left.right() + fill.left()) / 2., left.center().y);
        let end = start + point(px(30.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("workshop-dock-library").expect("left").size.width > left.size.width,
            "dragging resizes"
        );

        // The console docks at the bottom under its own splitter; dragging that splitter up grows it.
        let bottom = cx.debug_bounds("workshop-dock-bottom").expect("console");
        let fill = cx.debug_bounds("workshop-dock-fill").expect("fill");
        assert_eq!(bottom.size.height, px(BOTTOM_HEIGHT));
        let start = point(fill.center().x, (fill.bottom() + bottom.top()) / 2.);
        let end = start - point(px(0.), px(30.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-dock-bottom").expect("console").size.height > bottom.size.height, "grows");
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("console: ResizeEnd"), "each splitter's events are labelled: {text}");

        pin_disabled_and_show_matrix(&side, cx);
    }

    #[test]
    fn dock_panel_preserves_sizes_and_focus_and_only_mirrors_the_library() {
        use gpui::Focusable;
        let mut app = TestAppContext::single();
        app.update(xgpui_luma::focus::bind_default_focus_keys);
        let (page, cx) = open_surface(&mut app, "dock-panel");
        let [library, console] = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<DockPanelSurface>().unwrap();
            surface.splitters.clone()
        });
        let library_bounds = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-dock-library").unwrap();
        let bottom = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-dock-bottom").unwrap();
        let fill = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-dock-fill").unwrap();
        let top = cx.debug_bounds("workshop-dock-top").unwrap();
        cx.update(|window, cx| library.focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("shift-right up");
        cx.run_until_parked();
        let before = library_bounds(cx);
        assert_eq!(before.size.width, px(LIBRARY_WIDTH + 10.));
        assert_eq!(before.left(), top.left());
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        let mirrored = library_bounds(cx);
        assert_eq!(mirrored.size, before.size);
        assert_eq!(mirrored.right(), top.right());
        assert!(fill(cx).right() <= mirrored.left());
        assert_eq!(bottom(cx).left(), fill(cx).left());
        assert!(cx.update(|window, cx| library.focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("left");
        cx.run_until_parked();
        assert_eq!(library_bounds(cx).size.width, mirrored.size.width + px(2.));
        let start = point((library_bounds(cx).left() + fill(cx).right()) / 2., mirrored.center().y);
        let moved = start - point(px(32.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(start - point(px(12.), px(0.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(moved, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert_eq!(library_bounds(cx).size.width, mirrored.size.width + px(34.));
        cx.simulate_mouse_move(start, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert_eq!(library_bounds(cx).size.width, mirrored.size.width + px(2.));
        cx.simulate_mouse_move(moved, MouseButton::Left, Default::default());
        cx.run_until_parked();
        cx.update(|_, cx| crate::language::set_language(0, cx));
        cx.run_until_parked();
        let beyond = moved - point(px(12.), px(0.));
        cx.simulate_mouse_move(beyond, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(beyond, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert_eq!(library_bounds(cx).size.width, mirrored.size.width + px(34.));
        assert_eq!(library_bounds(cx).left(), top.left());

        cx.update(|window, cx| console.focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("shift-up left");
        cx.run_until_parked();
        assert_eq!(bottom(cx).size.height, px(BOTTOM_HEIGHT + 10.));
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert_eq!(bottom(cx).size.height, px(BOTTOM_HEIGHT + 10.));
        assert!(cx.update(|window, cx| console.focus_handle(cx).is_focused(window)));
        for (splitter, range, vertical) in [(library, LIBRARY_RANGE, true), (console, BOTTOM_RANGE, false)] {
            cx.update(|window, cx| splitter.focus_handle(cx).focus(window, cx));
            for (key, expected) in [("home", range.0), ("end", range.1)] {
                cx.simulate_keystrokes(key);
                cx.run_until_parked();
                let actual = if vertical {
                    library_bounds(cx).size.width
                } else {
                    bottom(cx).size.height
                };
                assert_eq!(actual, px(expected), "{key}");
            }
        }
    }

    #[test]
    fn resizable_panels_mirror_the_horizontal_split_and_restore_both_handles_in_place() {
        use xgpui_luma::controls::resizable_panels::PanelHideMode;
        let mut app = TestAppContext::single();
        app.update(xgpui_luma::focus::bind_default_focus_keys);
        let (page, cx) = open_surface(&mut app, "resizable-panels");
        let [outer, stacked] = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<ResizablePanelsSurface>().unwrap();
            surface.panels.clone()
        });
        cx.update(|_, cx| outer.update(cx, |panels, cx| panels.set_motion_enabled(false, cx)));
        let first = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-layout-first").unwrap();
        let second = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-layout-second").unwrap();
        let display = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-layout-display").unwrap();
        let spacing = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-layout-spacing").unwrap();
        let original = first(cx);
        let height = display(cx).size.height;
        let start = point(original.right(), original.center().y);
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        for dx in [12., 32., 0.] {
            cx.simulate_mouse_move(start + point(px(dx), px(0.)), MouseButton::Left, Default::default());
            cx.run_until_parked();
            if dx != 12. {
                assert_eq!(first(cx).size.width, original.size.width + px(dx));
            }
        }
        cx.simulate_mouse_up(start, MouseButton::Left, Default::default());
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert_eq!(first(cx).size, original.size);
        assert_eq!(second(cx).right(), first(cx).left());
        assert_eq!(display(cx).bottom(), spacing(cx).top());
        assert_eq!(display(cx).size.height, height);
        cx.simulate_keystrokes("shift-left down");
        cx.run_until_parked();
        assert_eq!(first(cx).size.width, original.size.width + px(10.));
        let start = point(first(cx).left(), original.center().y);
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        for dx in [12., 30.] {
            cx.simulate_mouse_move(start - point(px(dx), px(0.)), MouseButton::Left, Default::default());
        }
        cx.run_until_parked();
        let resized = first(cx).size.width;
        assert_eq!(resized, original.size.width + px(40.));
        cx.update(|_, cx| crate::language::set_language(0, cx));
        cx.run_until_parked();
        let end = start - point(px(50.), px(0.));
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        assert_eq!(first(cx).size.width, resized);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| outer.read(cx).panel_sizes_px()[0]), 0.);
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        assert_eq!(first(cx).size.width, resized);

        cx.update(|_, cx| stacked.update(cx, |panels, cx| panels.hide_panel(0, PanelHideMode::ToMinSize, cx)));
        cx.run_until_parked();
        assert_eq!(display(cx).size.height, px(40.));
        let handle = point(display(cx).center().x, display(cx).bottom());
        cx.simulate_click(handle, Default::default());
        cx.simulate_keystrokes("down right");
        cx.run_until_parked();
        assert_eq!(display(cx).size.height, px(42.));
        assert!(!cx.update(|_, cx| stacked.read(cx).is_panel_hidden(0)));
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        assert_eq!(spacing(cx).size.height, px(40.));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(display(cx).size.height, px(40.));
        cx.update(|_, cx| crate::language::set_language(0, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(spacing(cx).size.height, px(40.));
        cx.simulate_keystrokes("home");
        cx.run_until_parked();
        assert_eq!(display(cx).size.height, px(40.));
    }

    #[test]
    fn the_resizable_and_split_view_pages_resize_and_pin_disabled() {
        for (id, first, second) in [
            ("resizable-panels", "workshop-layout-first", "workshop-layout-second"),
            ("split-view-unified", "workshop-layout-sidebar", "workshop-layout-content"),
        ] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            let before = cx.debug_bounds(first).expect("first pane");
            let next = cx.debug_bounds(second).expect("second pane");
            let start = point((before.right() + next.left()) / 2., before.center().y);
            let end = start + point(px(32.), px(0.));
            cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
            cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
            cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
            cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds(first).expect("first pane").size.width > before.size.width, "{id} resizes");
            let text = cx.update(|_, cx| side.read(cx).events_text(cx));
            assert!(text.contains("ResizeEnd"), "{id} logs resizing: {text}");

            pin_disabled_and_show_matrix(&side, cx);
        }
    }

    #[test]
    fn split_view_workshop_previews_the_same_pane_over_or_beside_content() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "split-view-unified");
        let (split, preview) = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<SplitViewSurface>().unwrap();
            (surface.split.clone(), surface.preview.clone())
        });
        split.update(cx, |split, cx| split.set_motion_enabled(false, cx));
        let content = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-layout-content").unwrap();
        let pinned = content(cx);
        let toggle = |cx: &mut gpui::VisualTestContext| {
            let button = cx.debug_bounds("split-view-toggle-face").expect("worksheet toggle");
            cx.simulate_click(button.center(), Default::default());
            cx.run_until_parked();
        };
        toggle(cx);
        let closed = content(cx);
        assert!(closed.size.width > pinned.size.width);
        for (index, expected) in [(0, closed), (1, pinned)] {
            cx.update(|_, cx| preview.select(index, cx));
            let edge = cx.debug_bounds("split-view-separator").unwrap().center();
            cx.simulate_mouse_move(edge, None, Default::default());
            cx.run_until_parked();
            cx.executor().advance_clock(std::time::Duration::from_millis(310));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-layout-sidebar").is_some());
            assert_eq!(content(cx), expected);
            cx.simulate_mouse_move(closed.top_right() - point(px(10.), -px(10.)), None, Default::default());
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-layout-sidebar").is_some());
            cx.executor().advance_clock(std::time::Duration::from_millis(300));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-layout-sidebar").is_none());
        }
        toggle(cx);
        assert_eq!(content(cx), pinned);
        let side = cx.update(|_, cx| page.read(cx).side());
        let events = cx.update(|_, cx| side.read(cx).events_text(cx));
        for collapsed in [true, false] {
            assert!(events.contains(&format!("CollapsedChanged {{ collapsed: {collapsed} }}")), "{events}");
        }
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        toggle(cx);
        assert_eq!(content(cx), pinned);
    }

    #[test]
    fn split_view_mirrors_live_keeps_focus_and_resizes_from_either_side() {
        use gpui::Focusable;
        let mut app = TestAppContext::single();
        app.update(xgpui_luma::focus::bind_default_focus_keys);
        let (page, cx) = open_surface(&mut app, "split-view-unified");
        let (split, position) = cx.update(|_, cx| {
            let side = page.read(cx).side();
            let surface = side.read(cx).control_as::<SplitViewSurface>().unwrap();
            (surface.split.clone(), surface.position.clone())
        });
        let focus = cx.update(|window, cx| {
            split.update(cx, |split, cx| split.set_motion_enabled(false, cx));
            let focus = split.focus_handle(cx);
            focus.focus(window, cx);
            focus
        });
        cx.run_until_parked();
        let sidebar = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("workshop-layout-sidebar").unwrap();
        let separator = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("split-view-separator").unwrap();
        // GPUI turns an Enter press and release on the focused separator into a click.
        let press_enter = |cx: &mut gpui::VisualTestContext| {
            cx.simulate_keystrokes("enter");
            cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
            cx.run_until_parked();
        };
        let initial = sidebar(cx);
        assert_eq!(initial.right(), separator(cx).center().x);
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        let expanded = sidebar(cx);
        assert_eq!(expanded.size.width, initial.size.width + px(10.));
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        assert_eq!(sidebar(cx).size, expanded.size);
        assert_eq!(sidebar(cx).left(), separator(cx).center().x);
        assert!(cx.update(|window, _| focus.is_focused(window)));
        cx.simulate_keystrokes("left");
        cx.run_until_parked();
        assert_eq!(sidebar(cx).size.width, expanded.size.width + px(10.));
        let start = separator(cx).center();
        let end = start - point(px(32.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(start - point(px(12.), px(0.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        let resized = sidebar(cx);
        assert_eq!(resized.size.width, expanded.size.width + px(42.));
        press_enter(cx);
        let frame = cx.debug_bounds("workshop-layout-viewport").unwrap();
        assert!(cx.update(|_, cx| split.read(cx).collapsed()));
        assert_eq!(separator(cx).right(), frame.right());
        cx.update(|_, cx| crate::language::set_language(0, cx));
        cx.run_until_parked();
        assert_eq!(separator(cx).left(), frame.left());
        assert!(cx.update(|window, _| focus.is_focused(window)));
        press_enter(cx);
        assert_eq!(sidebar(cx).size, resized.size);
        for (index, english_right, arabic_right) in
            [(1, true, false), (2, false, false), (3, true, true), (0, false, true)]
        {
            cx.update(|_, cx| position.select(index, cx));
            for (lang, right) in [(0, english_right), (1, arabic_right)] {
                cx.update(|_, cx| crate::language::set_language(lang, cx));
                cx.run_until_parked();
                assert_eq!(sidebar(cx).center().x > separator(cx).center().x, right);
                assert_eq!(sidebar(cx).size, resized.size);
            }
        }
        cx.simulate_keystrokes("home");
        cx.run_until_parked();
        let min = sidebar(cx).size.width;
        assert!(min < initial.size.width);
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        let max = sidebar(cx).size.width;
        assert!(max > resized.size.width && separator(cx).left() >= frame.left());
        let handle = separator(cx).center();
        cx.simulate_click(handle, Default::default());
        cx.run_until_parked();
        assert!(cx.update(|_, cx| split.read(cx).collapsed()));
        // The workshop's resize grip covers the midpoint of the right edge.
        let edge = separator(cx);
        assert_eq!(edge.size.width, px(8.));
        let grip = cx.debug_bounds("workshop-surface-resize-width").unwrap();
        let target = point(edge.center().x, grip.top() - px(10.));
        assert!(edge.contains(&target));
        cx.simulate_click(target, Default::default());
        cx.run_until_parked();
        assert_eq!(sidebar(cx).size.width, max);
    }

    #[test]
    fn switching_sides_during_a_drag_finishes_it_once_and_keeps_the_last_width() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "split-view-unified");
        let side = cx.update(|_, cx| page.read(cx).side());
        let start = cx.debug_bounds("split-view-separator").unwrap().center();
        let end = start + point(px(30.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(start + point(px(12.), px(0.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.run_until_parked();
        let before = cx.debug_bounds("workshop-layout-sidebar").unwrap();
        cx.update(|_, cx| crate::language::set_language(1, cx));
        cx.run_until_parked();
        let moved = end + point(px(25.), px(0.));
        cx.simulate_mouse_move(moved, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(moved, MouseButton::Left, Default::default());
        cx.run_until_parked();
        let after = cx.debug_bounds("workshop-layout-sidebar").unwrap();
        assert_eq!(before.size, after.size);
        assert!(after.left() > before.left());
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert_eq!(text.matches("ResizeStarted").count(), 1, "{text}");
        assert_eq!(text.matches("ResizeEnded").count(), 1, "{text}");
    }

    fn pin_disabled_and_show_matrix(side: &Entity<ControlSide>, cx: &mut gpui::VisualTestContext) {
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("disabled", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert_eq!(pinned, StateSet::new(["disabled"]));

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "matrix cells draw the control");
    }
}

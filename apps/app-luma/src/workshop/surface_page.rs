//! Design surface page (issues #291, #376): an SDK control and its state matrix, the style key built
//! from what the control's `.lss` declares, with the `.lss` inspector and its Events tab in a
//! floating panel over the worksheet. What differs per control comes from its [`SurfaceControl`]; the page is the same for
//! every control.

use crate::app::workspace;
use std::sync::Arc;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Entity, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent,
    Pixels, Point, Render, ScrollEvent, Window, div, point, prelude::*, px, size, svg,
};
use xgpui_luma::theme::ThemeMode;
use xgpui_luma::{GridLayout, GridTrack};
use xgpui_luma::controls::button::Button;
use xgpui_luma::controls::toggle::{Toggle, ToggleData};
use xgpui_luma::infra::icon::lucide_icon;
use xgpui_luma::controls::tabs::{Tabs, TabsBuilder, TabsItem};
use xgpui_luma::controls::control_group::{ControlGroup, ControlGroupEvent, ControlGroupItem, ControlGroupItemLike};
use xgpui_luma::controls::slider::{Slider, StyledSliderTheme, ThemedSliderTemplate};
use xgpui_luma::style::{StyleBinding, ThemeSource};
use xgpui_luma::controls::button::ButtonContentContext;
use gpui::SharedString;
use xgpui_luma::controls::switch::{StyledSwitchTemplate, Switch, SwitchData};
use xgpui_luma_l10n::Message;
use xgpui_luma::infra::popup_placement::LayoutDirection;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma_l10n::{L10nExt, Localizer};
use xgpui_luma::style::lss::{ControlId, Source, StateId, StyleKey, Stylesheet, Theme};

use super::catalog;
use super::floating_panel::{
    PANEL_MARGIN, PANEL_RADIUS, PanelHost, PanelId, Panels, panel_gestures, panel_layers, section_toggle,
};
use super::event_stream::ControlEventStream;
use super::lss_inspector::{self, LssInspector};
use super::sample_layout::centered_ruled_background;
use super::state_icons::{state_icon, state_icon_in_text_color};
use super::surface_control::{MakeSurfaceControl, StateSet, SurfaceControl};
use super::pane_type;
use super::stage_rulers::{self, RULER_SIZE, RulerColors};
use crate::language::{self, Named, messages::*};
use crate::screen::text;
use crate::theme::{ColorVizLookExt, Look, TypographyExt};

const TOOLBAR_PADDING_Y: f32 = 2.;
/// The stage zoom's range and step: actual size up to ten times.
pub(super) const ZOOM_RANGE: std::ops::Range<f32> = 1.0..10.0;
pub(super) const ZOOM_STEP: f32 = 0.1;
pub(super) const ZOOM_SLIDER_WIDTH: f32 = 140.;
/// The stage grid's square at actual size; it scales with the zoom, like the control.
const STAGE_GRID_SPACING: f32 = 10.;
/// Ctrl+wheel (Cmd on macOS) zooms the Control stage: each pixel of scroll multiplies the zoom by
/// e^rate (as the canvas lab does).
pub(super) const WHEEL_ZOOM_RATE: f32 = 0.005;
/// A drag on the Control stage pans only once the pointer has moved this far, so a click on the
/// control stays a click.
const PAN_THRESHOLD: f32 = 3.;
/// The control's bounding box on the Control stage: dashed lines along its four edges across the whole
/// stage, with a solid angle at each corner whose arms point outward along the lines.
const BOX_LINE: f32 = 1.;
const BOX_DASH: f32 = 4.;
const BOX_GAP: f32 = 3.;
const BOX_CORNER_ARM: f32 = 32.;
const BOX_CORNER_THICKNESS: f32 = 2.;
/// The bounding box's color: a fixed mid gray, independent of the look's accent (like the grid, it
/// is stage chrome, not theme).
const BOX_COLOR: u32 = 0x8c8c8c;

/// The rectangles that draw `control`'s bounding box on `stage`: the dashes of two vertical lines
/// (just outside its left and right edges) and two horizontal lines (just outside its top and bottom),
/// each running the stage's full length, then a solid angle at each of the four intersections with its
/// arms pointing away from the control.
fn bounding_box_rects(stage: Bounds<Pixels>, control: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Bounds::new(point(px(x0), px(y0)), size(px(x1 - x0), px(y1 - y0)));
    let (left, right) = (f32::from(control.left()) - BOX_LINE, f32::from(control.right()));
    let (top, bottom) = (f32::from(control.top()) - BOX_LINE, f32::from(control.bottom()));
    let (stage_left, stage_right) = (f32::from(stage.left()), f32::from(stage.right()));
    let (stage_top, stage_bottom) = (f32::from(stage.top()), f32::from(stage.bottom()));
    let dashes = |from: f32, to: f32| {
        (0..)
            .map(move |i| from + i as f32 * (BOX_DASH + BOX_GAP))
            .take_while(move |start| *start < to)
            .map(move |start| (start, (start + BOX_DASH).min(to)))
    };
    let mut rects: Vec<Bounds<Pixels>> = Vec::new();
    for x in [left, right] {
        rects.extend(dashes(stage_top, stage_bottom).map(|(y0, y1)| rect(x, y0, x + BOX_LINE, y1)));
    }
    for y in [top, bottom] {
        rects.extend(dashes(stage_left, stage_right).map(|(x0, x1)| rect(x0, y, x1, y + BOX_LINE)));
    }
    // Each corner's thick band covers its line and grows outward; the arms run outward from the corner.
    let (arm, extra) = (BOX_CORNER_ARM, BOX_CORNER_THICKNESS - BOX_LINE);
    for (x, outward_x) in [(left, -1.), (right, 1.)] {
        for (y, outward_y) in [(top, -1.), (bottom, 1.)] {
            let band_x = if outward_x < 0. {
                (x - extra, x + BOX_LINE)
            } else {
                (x, x + BOX_LINE + extra)
            };
            let band_y = if outward_y < 0. {
                (y - extra, y + BOX_LINE)
            } else {
                (y, y + BOX_LINE + extra)
            };
            let arm_x = if outward_x < 0. {
                (x + BOX_LINE - arm, x + BOX_LINE)
            } else {
                (x, x + arm)
            };
            let arm_y = if outward_y < 0. {
                (y + BOX_LINE - arm, y + BOX_LINE)
            } else {
                (y, y + arm)
            };
            rects.push(rect(arm_x.0, band_y.0, arm_x.1, band_y.1));
            rects.push(rect(band_x.0, arm_y.0, band_x.1, arm_y.1));
        }
    }
    rects
}

/// A drag on the Control stage: where the pointer went down, the pan then, and whether it has moved far
/// enough to pan.
#[derive(Clone, Copy)]
struct PanDrag {
    start: Point<Pixels>,
    pan: Point<Pixels>,
    panning: bool,
}

/// A drag of a resize handle on the Control stage: which axes it sizes, where it started, and the
/// control's size (actual size) then.
struct ResizeDrag {
    width: bool,
    height: bool,
    start: Point<Pixels>,
    size: (f32, f32),
}

/// A resizable control never gets smaller than this on either axis, at actual size.
const MIN_STAGE_SIZE: f32 = 24.;
/// A resize handle's square.
const HANDLE_SIZE: f32 = 9.;

/// The zoom as the stage toolbar shows it: at most two decimals, no trailing zeros (`1×`, `2.5×`).
pub(super) fn zoom_label(zoom: f32) -> String {
    let text = format!("{zoom:.2}");
    format!("{}×", text.trim_end_matches('0').trim_end_matches('.'))
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Control,
    Matrix,
}

/// How the person works with the live control, like a designer's live and static previews.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WorkMode {
    /// The control is live: real pointer and keyboard input, the key follows it, events are logged.
    Test,
    /// The control ignores input and draws the states picked in the sidebar. Events are paused.
    Design,
}

/// The top row's Design button: outlined while testing, filled while designing.
fn design_toggle(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Toggle {
    let frame = look.clone();
    let template = look.ghost_button_template::<ToggleData>().with_modifier(move |root, model| {
        let accent = frame.colors().accent;
        let fill = match (model.data.selected, model.state.hovered || model.state.pressed) {
            (true, _) => accent.opacity(0.35),
            (false, true) => accent.opacity(0.15),
            (false, false) => gpui::transparent_black(),
        };
        root.border_1().border_color(frame.chrome().border).bg(fill)
    });
    let colors = look.clone();
    xgpui_luma::controls::toggle::new("workshop-surface-design")
        .template(Arc::new(template))
        .compact()
        .with_data(false)
        .aria_label(language::text(msg_wsc_work_design))
        .content(move |face, cx| {
            let colors = colors.colors();
            let color = if face.data.selected {
                face.foreground()
            } else {
                colors.muted
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(4.))
                .text_color(color)
                .child(lucide_icon(lucide_svg_static::Icon::Pencil, color, 13.))
                .child(cx.tr_message(msg_wsc_work_design()))
                .into_any_element()
        })
        .on_value_changed(cx, |this: &mut ControlSide, on, cx| {
            this.set_work_mode(if on { WorkMode::Design } else { WorkMode::Test }, cx);
        })
        .spawn(cx)
}

/// The stylesheet modes the light/dark switch moves between.
const LIGHT: &str = "light";
const DARK: &str = "dark";

/// The light/dark switch's track: a sun in the empty end beside the thumb when light, a moon when
/// dark, in the track's text color. The switch places the icon in that end.
fn mode_track_content(model: &ButtonContentContext<SwitchData>, _: &mut gpui::App) -> AnyElement {
    let (icon, selector) = if model.data.checked {
        (lucide_svg_static::Icon::MoonStar, "workshop-surface-mode-moon")
    } else {
        (lucide_svg_static::Icon::Sun, "workshop-surface-mode-sun")
    };
    // `look.icon_size` is the thumb; the icon stays smaller than it.
    let size = model.icon_size() * 0.6;
    div()
        .debug_selector(move || selector.into())
        .flex_none()
        .size(px(size))
        .child(svg().size_full().path(icon.asset_path()).text_color(model.foreground()))
        .into_any_element()
}

/// The state matrix's spacing: rows as tall as a control, tight gaps between rows and columns.
const MATRIX_ROW_HEIGHT: f32 = 36.;
const MATRIX_GAP_X: f32 = 12.;
const MATRIX_GAP_Y: f32 = 2.;
/// Room around the largest control the cells draw: columns and rows grow to fit it with this much.
const MATRIX_CELL_ROOM_X: f32 = 24.;
const MATRIX_CELL_ROOM_Y: f32 = 4.;
/// A cell's narrowest width: a control and its label.
const MATRIX_CELL_WIDTH: f32 = 96.;
/// Room after the widest row label.
const MATRIX_LABEL_PAD: f32 = 12.;
/// The state icons' size (see `state_icons`).
const MATRIX_ICON_SIZE: f32 = 14.;

/// A matrix label's text width in the pane's monospaced body text, at the bold weight the key's
/// labels use, so no label is wider than its column.
fn text_width(window: &Window, look: &Look, text: &str) -> f32 {
    let body = pane_type::body(look);
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::Font { weight: pane_type::LABEL_WEIGHT, ..gpui::font(pane_type::MONO) },
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().shape_line(text.to_string().into(), px(body.size), &[run], None).width)
}

/// The interaction picker's item for no interaction state: picking it turns the others off.
const NO_INTERACTION: &str = "none";

/// The work pane: a top row over the control's worksheet, with floating Design and Inspector panels.
pub(super) struct SurfacePage {
    look: Arc<Look>,
    theme: Theme,
    control: ControlId,
    /// The page title, from the control (see [`SurfaceControl::title`]).
    title: &'static str,
    side: Entity<ControlSide>,
    inspector: Entity<LssInspector>,
}

/// The `.lss` file a control's rules come from, e.g. `radio.lss`.
fn lss_file_name(theme: &Theme, control: ControlId) -> Option<String> {
    lss_inspector::control_source(&theme.inspect(&StyleKey::new(control), None)).map(|(file, _)| file.to_string())
}

/// The inspector column: the page's inspector, and when the control composes other `.lss` controls, a tab
/// per file above it to switch to each one's inspector.
struct InspectorColumn {
    inspectors: Vec<Entity<LssInspector>>,
    active: usize,
    tabs: Option<Entity<Tabs>>,
}

impl InspectorColumn {
    fn new(
        look: &Arc<Look>,
        primary: (gpui::SharedString, Entity<LssInspector>),
        composed: Vec<(gpui::SharedString, Entity<LssInspector>)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let files: Vec<gpui::SharedString> =
            std::iter::once(primary.0.clone()).chain(composed.iter().map(|(file, _)| file.clone())).collect();
        let tabs = (!composed.is_empty()).then(|| {
            let ids = files.clone();
            TabsBuilder::new("workshop-surface-stylesheets")
                .template(pane_type::tabs_template(look))
                .items(files.iter().map(|file| {
                    // Keep the source path as the ID. Three full paths obscure SearchSelector's inspector.
                    let name = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".lss");
                    TabsItem::new(file.clone()).label(name.to_owned())
                }))
                .aria_label(language::text(msg_wsc_stylesheets))
                .active(files[0].clone())
                .on_selection_changed(cx, move |this: &mut Self, id, _, cx| {
                    this.active = ids.iter().position(|file| *file == *id).unwrap_or(0);
                    cx.notify();
                })
                .spawn(cx)
        });
        let inspectors = std::iter::once(primary.1).chain(composed.into_iter().map(|(_, i)| i)).collect();
        Self { inspectors, active: 0, tabs }
    }
}

impl Render for InspectorColumn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(self.tabs.clone().map(|tabs| {
                div().debug_selector(|| "workshop-surface-stylesheets".into()).flex_none().px(px(6.5)).child(tabs)
            }))
            .child(div().flex_1().min_h_0().children(self.inspectors.get(self.active).cloned()))
    }
}

impl SurfacePage {
    /// `control` is the page's `.lss` control in `theme`; `make_control` makes the live control the page
    /// shows (see [`SurfaceControl`]).
    pub(super) fn new(
        look: Arc<Look>,
        theme: Theme,
        control: ControlId,
        make_control: MakeSurfaceControl,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = cx.new(|_| ControlEventStream::inspector(look.clone()));
        let inspector = cx.new(|cx| LssInspector::new(look.clone(), theme.clone(), control, events.clone(), cx));
        let side = cx.new(|cx| {
            ControlSide::new(look.clone(), theme.clone(), control, make_control, inspector.clone(), events.clone(), cx)
        });
        // Test mode: the key starts as the control is (e.g. a radio group that starts with a choice).
        side.update(cx, |side, cx| {
            let key = side.followed_key(cx);
            side.apply(key, cx);
        });
        let title = side.read(cx).surface.title();
        // An inspector of its own for each `.lss` control the live control composes.
        let composed: Vec<(gpui::SharedString, Entity<LssInspector>)> = side
            .read(cx)
            .surface
            .composed()
            .iter()
            .filter_map(|name| theme.stylesheet().control(name).map(|control| (*name, control)))
            .map(|(name, control)| {
                let file: gpui::SharedString =
                    lss_file_name(&theme, control).unwrap_or_else(|| format!("{name}.lss")).into();
                (file, cx.new(|cx| LssInspector::new(look.clone(), theme.clone(), control, events.clone(), cx)))
            })
            .collect();
        side.update(cx, |side, _| side.composed_inspectors = composed.iter().map(|(_, i)| i.clone()).collect());
        let primary: gpui::SharedString = lss_file_name(&theme, control).unwrap_or_default().into();
        let column = cx.new(|cx| InspectorColumn::new(&look, (primary, inspector.clone()), composed, cx));
        side.update(cx, |side, _| side.column = Some(column));
        Self { look, theme, control, title, side, inspector }
    }

    pub(super) fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        self.look = look.clone();
        self.side.update(cx, |side, cx| side.sync_look(look.clone(), cx));
        self.inspector.update(cx, |inspector, cx| inspector.sync_look(look.clone(), cx));
        for inspector in self.side.read(cx).composed_inspectors.clone() {
            inspector.update(cx, |inspector, cx| inspector.sync_look(look.clone(), cx));
        }
        cx.notify();
    }

    /// The top of the screen: the control's title and `.lss` file, then a line with the work mode and
    /// stage views, and the toggles that show or hide the two panels.
    fn top_rows(&self, cx: &gpui::App) -> AnyElement {
        let (look, chrome) = (self.look.as_ref(), self.look.chrome());
        let inspection = self.theme.inspect(&StyleKey::new(self.control), None);
        let source = lss_inspector::control_source(&inspection)
            .map_or_else(SharedString::default, |(file, layer)| cx.tr_message(msg_wsc_surface_source(file, layer)));
        let title = catalog::title_message(self.title).map_or_else(|| self.title.into(), |m| cx.tr_message(m()));
        let side = self.side.read(cx);
        let row = || div().flex().flex_wrap().items_center().px(px(look.space(12.))).gap(px(look.space(8.)));
        div()
            .debug_selector(|| "workshop-surface-title".into())
            .flex_none()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(chrome.border)
            .child(
                row()
                    .py(px(look.space(10.)))
                    .items_baseline()
                    .child(text(look, pane_type::TITLE, title))
                    .child(text(look, pane_type::CONTROL, source).text_color(chrome.muted_text)),
            )
            // Test/Design and the panels belong to the Control view; the State matrix shows every state
            // on its own. The view tabs lead, so they stay put when the rest goes.
            .child(
                row()
                    .pb(px(look.space(4.)))
                    .child(div().debug_selector(|| "workshop-surface-view-tabs".into()).child(side.stage_tabs.clone()))
                    .when(side.stage == Stage::Control, |row| {
                        row.child(div().flex_1())
                            .child(side.mode_toggle())
                            .child(side.panels.toggle(PanelId::Design))
                            .child(side.panels.toggle(PanelId::Inspector))
                    }),
            )
            .into_any_element()
    }

    /// The pane look's light/dark, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn look_mode(&self) -> xgpui_luma::theme::ThemeMode {
        self.look.mode()
    }

    pub(super) fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.side.update(cx, |side, cx| side.reset_view(cx));
    }

    /// Zoom the stage control by `factor`.
    pub(super) fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.side.update(cx, |side, cx| side.zoom_by(factor, cx));
    }

    /// The control side, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn side(&self) -> Entity<ControlSide> {
        self.side.clone()
    }

    /// The inspector, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn inspector(&self) -> Entity<LssInspector> {
        self.inspector.clone()
    }
}

impl Render for SurfacePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.look.chrome();
        div()
            .id("workshop-surface-pane")
            .debug_selector(|| "workshop-surface-pane".into())
            .size_full()
            .bg(chrome.content_background)
            .text_color(chrome.body_text)
            .typography_style(pane_type::body(&self.look))
            .flex()
            .flex_col()
            .child(self.top_rows(cx))
            .child(div().flex_1().min_h_0().child(self.side.clone()))
    }
}

/// One state of the style key and its switch.
struct KeyState {
    state: StateId,
    /// No rule in the file uses it; the template sets it in its key (and may draw it, e.g. the focus
    /// ring).
    template_only: bool,
    /// The live control can reach it (see [`SurfaceControl::unreachable_states`]).
    reachable: bool,
    switch: Switch,
}

/// The control's worksheet or state matrix, full size, with the floating panels and toolbar over it.
pub(super) struct ControlSide {
    look: Arc<Look>,
    /// The inspected theme in the mode chosen with `mode_switch`.
    theme: Theme,
    /// The app's light or dark the worksheet last took.
    app_mode: Option<ThemeMode>,
    /// Light/dark at the end of the toolbar: a Switch (size 2), on (thumb right) for dark,
    /// with a sun or moon in its track. Only when the stylesheet declares both modes.
    mode_switch: Option<Switch>,
    /// `theme`'s stylesheet plus a probe control reading the stage's colors (see [`STAGE_PROBE`]).
    stage_probe: Option<Stylesheet>,
    /// The mode's stage background (see [`stage_color`]), painted behind the control and its grid.
    stage_background: Option<Hsla>,
    /// The mode's text colors on the stage, for the matrix labels (see [`stage_text`]).
    stage_text: Option<StageText>,
    control: ControlId,
    /// The live control and what differs per control (see [`SurfaceControl`]).
    surface: Box<dyn SurfaceControl>,
    /// The live control's zoom on the Control stage, a visual aid: the control draws from `theme` with
    /// every length scaled by it. The matrix and the inspector stay at actual size.
    zoom: f32,
    zoom_slider: Slider,
    /// Whether the stage draws its grid, the control's bounding box and the rulers; off shows the
    /// control on a plain background.
    show_guides: bool,
    guides_switch: Switch,
    panels: Panels,
    /// The inspector column the right panel shows; the page sets it once its inspectors exist.
    column: Option<Entity<InspectorColumn>>,
    /// The Design panel's collapsible sections: options, states, override, not settable.
    sections: [Toggle; 4],
    /// How far the control (and the grid with it) is moved from the Control stage's center.
    pan: Point<Pixels>,
    /// The drag on the Control stage in progress, if any.
    pan_drag: Option<PanDrag>,
    /// The size the control was dragged to (actual size), on each axis the page gives a size; `None`
    /// keeps the page's.
    resized: (Option<f32>, Option<f32>),
    resize_drag: Option<ResizeDrag>,
    /// The control's bounds on the Control stage at the last paint, for its bounding box.
    control_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The Control stage's bounds at the last paint, to keep the panned control on it.
    stage_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The largest control the matrix cells drew at the last paint, which sizes its columns and rows;
    /// `matrix_cell_next` gathers this paint's (gpui measures elements only while painting).
    matrix_cell: Rc<Cell<gpui::Size<Pixels>>>,
    matrix_cell_next: Rc<Cell<gpui::Size<Pixels>>>,
    /// The states the live control draws in Design mode; `None` in Test mode, where it draws as it is.
    pinned: Option<StateSet>,
    stage: Stage,
    /// Tabs: Control · State matrix.
    stage_tabs: Entity<Tabs>,
    /// The key's states, in config order: those the file's rules use, then any the template sets
    /// that no rule uses.
    states: Vec<KeyState>,
    /// Test (live, the key follows the control) or Design (the key is picked and the control draws it).
    work_mode: WorkMode,
    /// Unlit tests the control live; lit is [`WorkMode::Design`].
    design_toggle: Toggle,
    /// The interaction states the key uses (e.g. hover, pressed, disabled), picked in `interaction`.
    interaction_states: Vec<StateId>,
    /// Toggle group: none, or any of `interaction_states`.
    interaction: Option<ControlGroup<ControlGroupItem>>,
    reset: Entity<Button>,
    key: StyleKey,
    inspector: Entity<LssInspector>,
    /// Inspectors for the `.lss` controls the live control composes, kept in step with the page's mode.
    composed_inspectors: Vec<Entity<LssInspector>>,
    events: Entity<ControlEventStream>,
}

impl ControlSide {
    fn new(
        look: Arc<Look>,
        theme: Theme,
        control: ControlId,
        make_control: MakeSurfaceControl,
        inspector: Entity<LssInspector>,
        events: Entity<ControlEventStream>,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = theme.stylesheet().config().clone();

        // Registered before the control's own observers, which read the key.
        language::install_messages(cx).expect("validated messages");
        cx.observe_global::<Localizer>(|side, cx| {
            side.refresh_inspector_key(cx);
            cx.notify();
        })
        .detach();
        let surface = make_control(&look, cx);
        // Design mode pauses the log.
        surface
            .subscribe(cx, |this, event, cx| {
                if this.work_mode == WorkMode::Design {
                    return;
                }
                this.events.update(cx, |events, cx| events.append_line(&event.line, cx));
                if let Some((name, on)) = event.state {
                    this.set_state(name, on, cx);
                }
            })
            .detach();

        let stage_tabs = TabsBuilder::new("workshop-surface-stage")
            .template(pane_type::tabs_template(&look))
            .items([
                TabsItem::new("control").label(language::text(msg_wsc_tab_control)),
                TabsItem::new("matrix").label(language::text(msg_wsc_tab_matrix)),
            ])
            .aria_label(language::text(msg_wsc_view_tabs))
            .active("control")
            .on_selection_changed(cx, |this: &mut Self, id, _, cx| {
                this.stage = if id.as_ref() == "matrix" {
                    Stage::Matrix
                } else {
                    Stage::Control
                };
                cx.notify();
            })
            .spawn(cx);
        // States the file's rules use, plus states the template sets with no rule (e.g. `focused`).
        let rule_states = theme.stylesheet().axes(control).states;
        let template_states: Vec<StateId> =
            surface.template_states().into_iter().filter_map(|n| config.state(n)).collect();
        let unreachable = surface.unreachable_states();
        let states: Vec<KeyState> = config
            .state_names()
            .filter_map(|name| config.state(name).map(|state| (state, name.to_string())))
            .filter(|(state, _)| rule_states.contains(state) || template_states.contains(state))
            .filter(|(_, name)| !surface.item_states().contains(&name.as_str()))
            .map(|(state, name)| {
                // A state the live control can never reach is shown but never settable.
                let reachable = !unreachable.contains(&name.as_str());
                let label = surface.state_label(&name).unwrap_or(&name);
                let switch = xgpui_luma::controls::switch::new(format!("workshop-surface-state-{name}"))
                    .template(look.switch_template())
                    .aria_label(format!(":{label}"))
                    .with_data(false)
                    .enabled(reachable)
                    .on_value_changed(cx, move |this: &mut Self, on, cx| {
                        // Ignore the switch catching up with the key; a person's toggle (Design mode) sets it.
                        if this.key.active_states().contains(state) == on {
                            return;
                        }
                        this.apply(this.key.set_state(state, on), cx);
                    })
                    .spawn(cx);
                KeyState { template_only: !rule_states.contains(&state), reachable, state, switch }
            })
            .collect();
        // The SDK builder, so the slider can carry a name.
        let zoom_slider = xgpui_luma::controls::slider::new("workshop-surface-zoom")
            .template(toolbar_slider(&theme))
            .motion_defaults(look.motion_defaults().slider)
            .aria_label(language::text(msg_wsc_zoom_name))
            .range(ZOOM_RANGE)
            .step(ZOOM_STEP)
            .value(ZOOM_RANGE.start)
            .on_value_changed(cx, |this: &mut Self, _, zoom, cx| this.set_zoom(zoom, cx))
            .spawn(cx);
        let guides_switch = xgpui_luma::controls::switch::new("workshop-surface-guides")
            .template(Arc::new(StyledSwitchTemplate::new(theme.clone())))
            .content(|_, _| div().child(language::label(msg_wsc_guides)))
            .aria_label(language::text(msg_wsc_guides))
            .with_data(true)
            .on_value_changed(cx, |this: &mut Self, on, cx| {
                this.show_guides = on;
                cx.notify();
            })
            .spawn(cx);
        let design_toggle = design_toggle(&look, cx);
        let key_states: Vec<StateId> = states.iter().map(|s| s.state).collect();
        let mut interaction_states: Vec<StateId> = config
            .exclusive_states()
            .filter_map(|n| config.state(n))
            .filter(|s| key_states.contains(s))
            .collect();
        interaction_states.reverse();
        let interaction = (!interaction_states.is_empty()).then(|| {
            let items =
                std::iter::once(ControlGroupItem::new(NO_INTERACTION).label(language::text(msg_wsc_interaction_none)))
                    .chain(interaction_states.iter().map(|s| {
                        let name = config.state_name(*s);
                        let label = surface.state_label(name).unwrap_or(name);
                        ControlGroupItem::new(name.to_string()).label(format!(":{label}"))
                    }));
            // Each item: its state's icon (the default icon for none), then its label (`:` and the state as
            // the control names it), on the toggle face.
            let group = xgpui_luma::controls::icon_group::new("workshop-surface-interaction")
                .template(look.control_group_template())
                .item_template(crate::lab_controls::labeled_group_item_template(
                    look.as_ref(),
                    |item: &ControlGroupItem, label| {
                        let state = (item.id().as_ref() != NO_INTERACTION).then_some(item.id().as_ref());
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .when(label.direction == LayoutDirection::RightToLeft, |row| row.flex_row_reverse())
                            .children(state_icon_in_text_color(state))
                            .child(label.title.clone())
                            .into_any_element()
                    },
                ))
                .aria_label(language::text(msg_wsc_interaction))
                .horizontal()
                .multiple()
                .independent_toggles(true)
                .items(items)
                .selected_ids([NO_INTERACTION])
                .spawn(cx);
            cx.subscribe(&group, |this: &mut Self, _, event: &ControlGroupEvent, cx| {
                if let ControlGroupEvent::SelectionChanged { item_id: changed_id, selected, .. } = event {
                    this.toggle_interaction(changed_id, *selected, cx);
                }
            })
            .detach();
            group
        });
        let reset = look
            .button("workshop-surface-reset")
            .content(|_, _| div().child(language::label(msg_wsc_reset)))
            .on_activate(cx, |this: &mut Self, cx| this.apply(StyleKey::new(this.control), cx))
            .spawn(cx)
            .named(language::text(msg_wsc_reset), cx);
        let panels = Panels::new(&look, cx);
        let sections = [
            section_toggle("workshop-surface-section-options", msg_wsc_options, &look, cx),
            section_toggle("workshop-surface-section-states", msg_wsc_states, &look, cx),
            section_toggle("workshop-surface-section-override", msg_wsc_override, &look, cx),
            section_toggle("workshop-surface-section-unsettable", msg_wsc_not_settable, &look, cx),
        ];
        let mode_names: Vec<String> = theme.stylesheet().modes();
        let has_mode = |name: &str| mode_names.iter().any(|m| m == name);
        let mode_switch = (has_mode(LIGHT) && has_mode(DARK)).then(|| {
            let switch = xgpui_luma::controls::switch::new("workshop-surface-mode")
                .template(look.switch_template())
                .aria_label(language::text(msg_wsc_dark_mode))
                .with_data(theme.mode() == DARK)
                .on_value_changed(cx, |this: &mut Self, dark, cx| this.set_mode(if dark { DARK } else { LIGHT }, cx))
                .spawn(cx);
            switch.update(cx, |switch, cx| switch.set_switch_track_content(mode_track_content, cx));
            switch
        });
        let stage_probe = theme.stylesheet().with_source("app", Source::new("workshop/stage.lss", STAGE_PROBE)).ok();
        let stage_background = stage_probe.as_ref().and_then(|probe| stage_color(&theme, probe));
        let stage_text = stage_probe.as_ref().and_then(|probe| stage_text(&theme, probe));
        surface.bind(theme.clone(), None, cx);
        Self {
            look,
            theme,
            app_mode: None,
            mode_switch,
            stage_probe,
            stage_background,
            stage_text,
            control,
            surface,
            zoom: ZOOM_RANGE.start,
            zoom_slider,
            show_guides: true,
            guides_switch,
            panels,
            column: None,
            sections,
            pan: Point::default(),
            pan_drag: None,
            resized: (None, None),
            resize_drag: None,
            control_bounds: Rc::default(),
            stage_bounds: Rc::default(),
            matrix_cell: Rc::default(),
            matrix_cell_next: Rc::default(),
            pinned: None,
            stage: Stage::Control,
            stage_tabs,
            states,
            work_mode: WorkMode::Test,
            design_toggle,
            interaction_states,
            interaction,
            reset,
            key: StyleKey::new(control),
            inspector,
            composed_inspectors: Vec::new(),
            events,
        }
    }

    /// Inspect in another declared mode: the live control, the matrix, the inspector and the stage
    /// background all use the same stylesheet bound in `mode`.
    fn set_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        let Ok(theme) = self.theme.with_mode(mode) else {
            return;
        };
        self.set_surface_theme(theme, cx);
    }

    /// Preview an in-memory LSS edit on the control, matrix and inspector together.
    pub(super) fn set_root_property(&mut self, property: &str, expression: &str, cx: &mut Context<Self>) {
        self.set_control_root_property(self.control, property, expression, cx);
    }

    pub(super) fn set_control_root_property(
        &mut self,
        control: ControlId,
        property: &str,
        expression: &str,
        cx: &mut Context<Self>,
    ) {
        use xgpui_luma::style::lss::{Edit, PartId};
        let Some(rule) = self.theme.explain(&StyleKey::new(control), PartId::ROOT, property).winner else {
            return;
        };
        let Ok((sheet, _)) = self.theme.stylesheet().apply(&[Edit::replace(&rule, expression)]) else {
            return;
        };
        if let Ok(theme) = self.theme.with_stylesheet(&sheet) {
            self.set_surface_theme(theme, cx);
        }
    }

    fn set_surface_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        let mode = theme.mode();
        for inspector in &self.composed_inspectors {
            inspector.update(cx, |inspector, cx| inspector.set_theme(theme.clone(), cx));
        }
        self.inspector.update(cx, |inspector, cx| inspector.set_theme(theme.clone(), cx));
        if let Some(switch) = &self.mode_switch
            && *switch.read(cx).data() != (mode == DARK)
        {
            switch.update(cx, |switch, cx| switch.set_data(mode == DARK, cx));
        }
        self.guides_switch
            .update(cx, |switch, cx| switch.set_template(Arc::new(StyledSwitchTemplate::new(theme.clone())), cx));
        self.zoom_slider.update(cx, |slider, cx| slider.set_template(toolbar_slider(&theme), cx));
        self.stage_background = self.stage_probe.as_ref().and_then(|probe| stage_color(&theme, probe));
        self.stage_text = self.stage_probe.as_ref().and_then(|probe| stage_text(&theme, probe));
        self.theme = theme;
        self.bind_control(cx);
        cx.notify();
    }

    /// Draw the stage control `zoom` times its actual size. Zoom never moves it: it grows and shrinks
    /// about its own center, wherever it has been panned to.
    fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let zoom = zoom.clamp(ZOOM_RANGE.start, ZOOM_RANGE.end);
        if zoom == self.zoom {
            return;
        }
        // The control grows or shrinks about its center, so the pan that kept it on the stage may not.
        let scale = zoom / self.zoom;
        self.zoom = zoom;
        self.pan = self.clamped_pan(self.pan, scale);
        self.bind_control(cx);
        cx.notify();
    }

    /// Zoom by `factor` (wheel, two-finger scroll and pinch), and move the slider to match.
    fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom * factor, cx);
        let zoom = self.zoom;
        self.zoom_slider.update(cx, |slider, cx| slider.set_value(zoom, cx));
    }

    /// Back to actual size with the control centered.
    fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.pan = Point::default();
        self.pan_drag = None;
        self.set_zoom(ZOOM_RANGE.start, cx);
        self.zoom_slider.update(cx, |slider, cx| slider.set_value(ZOOM_RANGE.start, cx));
        cx.notify();
    }

    /// Whether `position` is over the live control in Test mode, where the wheel and a left drag are the
    /// control's (in Design mode the control ignores input, so the stage takes them).
    fn over_live_control(&self, position: Point<Pixels>) -> bool {
        self.work_mode == WorkMode::Test && self.control_bounds.get().is_some_and(|bounds| bounds.contains(&position))
    }

    /// Pan by a wheel or two-finger scroll, like scrolling a page: the control moves with the content.
    /// With Shift a mouse wheel's vertical turn pans sideways.
    fn pan_by(&mut self, delta: Point<Pixels>, sideways: bool) {
        let delta = if sideways && delta.x == px(0.) {
            point(delta.y, px(0.))
        } else {
            delta
        };
        self.pan = self.clamped_pan(self.pan + delta, 1.);
    }

    /// `pan`, limited so the control can't leave the stage: a control smaller than the stage stays
    /// wholly on it; one larger (zoomed in) can be moved only until its edge meets the stage's, so it
    /// always fills the stage. `scale` is the control's size now over its size at the last paint.
    fn clamped_pan(&self, pan: Point<Pixels>, scale: f32) -> Point<Pixels> {
        let (Some(stage), Some(control)) = (self.stage_bounds.get(), self.control_bounds.get()) else {
            return pan;
        };
        let limit = |stage: Pixels, control: Pixels| (f32::from(stage) - f32::from(control) * scale).abs() / 2.;
        let (x, y) = (limit(stage.size.width, control.size.width), limit(stage.size.height, control.size.height));
        point(px(f32::from(pan.x).clamp(-x, x)), px(f32::from(pan.y).clamp(-y, y)))
    }

    /// A press on the Control stage starts a drag that pans once it moves past [`PAN_THRESHOLD`].
    /// The live control's size on the stage at actual size: the page's on each axis it gives one, or
    /// what it was dragged to.
    fn stage_size(&self) -> (Option<f32>, Option<f32>) {
        let (width, height) = self.page_size();
        (
            width.map(|width| self.resized.0.unwrap_or(width)),
            height.map(|height| self.resized.1.unwrap_or(height)),
        )
    }

    /// The size the page gives the live control at actual size, on each axis it gives one: a square control's
    /// side on both.
    fn page_size(&self) -> (Option<f32>, Option<f32>) {
        match self.surface.stage_square() {
            Some(side) => (Some(side), Some(side)),
            None => (self.surface.stage_width(), self.surface.stage_height()),
        }
    }

    fn start_resize(&mut self, width: bool, height: bool, position: Point<Pixels>) {
        let (w, h) = self.stage_size();
        self.pan_drag = None;
        self.resize_drag =
            Some(ResizeDrag { width, height, start: position, size: (w.unwrap_or(0.), h.unwrap_or(0.)) });
    }

    /// Follow a resize drag. The control is anchored at its top-left (see `control_stage`), so the handle
    /// stays under the pointer.
    fn drag_resize(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.resize_drag.as_ref() else {
            return;
        };
        let moved = position - drag.start;
        if self.surface.stage_square().is_some() {
            // A square follows the drag's mean move along the diagonal, on both axes.
            let moved = (f32::from(moved.x) + f32::from(moved.y)) / 2.;
            let side = (drag.size.0 + moved / self.zoom).max(MIN_STAGE_SIZE).round();
            self.resized = (Some(side), Some(side));
            self.surface.set_stage_size(side, side, cx);
            cx.notify();
            return;
        }
        if drag.width {
            let width = (drag.size.0 + f32::from(moved.x) / self.zoom).max(MIN_STAGE_SIZE).round();
            self.resized.0 = Some(width);
        }
        if drag.height {
            let height = (drag.size.1 + f32::from(moved.y) / self.zoom).max(MIN_STAGE_SIZE).round();
            self.resized.1 = Some(height);
        }
        cx.notify();
    }

    fn start_pan(&mut self, position: Point<Pixels>) {
        self.pan_drag = Some(PanDrag { start: position, pan: self.pan, panning: false });
    }

    /// Follow the drag: the control and the grid move with the pointer.
    fn drag_pan(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.pan_drag.as_mut() else {
            return;
        };
        let moved = position - drag.start;
        if !drag.panning && f32::from(moved.x).abs().max(f32::from(moved.y).abs()) < PAN_THRESHOLD {
            return;
        }
        drag.panning = true;
        let pan = drag.pan + moved;
        self.pan = self.clamped_pan(pan, 1.);
        cx.notify();
    }

    /// Give the live control `theme` scaled by the zoom, drawing the pinned states if any. Only the
    /// template changes; the control and its data are untouched.
    pub(super) fn bind_control(&mut self, cx: &mut Context<Self>) {
        let theme = self.theme.with_length_scale(self.zoom).unwrap_or_else(|_| self.theme.clone());
        self.surface.bind(theme, self.pinned.as_ref(), cx);
    }

    /// In Design mode the live control draws the key's states; in Test mode it draws as it is.
    fn sync_pinned(&mut self, cx: &mut Context<Self>) {
        let pinned = (self.work_mode == WorkMode::Design).then(|| {
            let states: Vec<StateId> =
                self.states.iter().map(|s| s.state).filter(|s| self.key.active_states().contains(*s)).collect();
            self.state_set(&states)
        });
        if pinned != self.pinned {
            self.pinned = pinned;
            self.bind_control(cx);
        }
    }

    fn sync_look(&mut self, look: Arc<Look>, cx: &mut Context<Self>) {
        self.look = look.clone();
        // The worksheet starts in the app's light or dark and follows it when it changes; the toolbar's
        // switch picks the other in between.
        let mode = look.mode();
        if self.app_mode != Some(mode) {
            self.app_mode = Some(mode);
            let name = if mode == ThemeMode::Dark { DARK } else { LIGHT };
            if self.theme.mode() != name {
                self.set_mode(name, cx);
            }
        }
        self.events.update(cx, |events, cx| events.sync_look(look, cx));
        cx.notify();
    }

    /// Set one state by name in the key; a state the control does not declare is ignored.
    fn set_state(&mut self, name: &str, on: bool, cx: &mut Context<Self>) {
        if let Some(state) = self.theme.stylesheet().config().state(name)
            && self.states.iter().any(|s| s.state == state)
        {
            self.apply(self.key.set_state(state, on), cx);
        }
    }

    /// Use `key` for the matrix highlight, the state switches and the inspector.
    fn apply(&mut self, key: StyleKey, cx: &mut Context<Self>) {
        self.key = key;
        for state in &self.states {
            let on = key.active_states().contains(state.state);
            if *state.switch.read(cx).data() != on {
                state.switch.update(cx, |switch, cx| switch.set_data(on, cx));
            }
        }
        if let Some(group) = &self.interaction {
            let ids = self.interaction_ids();
            if group.read(cx).selected_ids() != ids.as_slice() {
                group.update(cx, |group, cx| group.set_selected_ids(ids, cx));
            }
        }
        self.refresh_inspector_key(cx);
        self.sync_pinned(cx);
        cx.notify();
    }

    /// The inspector follows the same reading direction as the live template, even with pinned states.
    pub(super) fn refresh_inspector_key(&mut self, cx: &mut Context<Self>) {
        self.key = self.key.reading_direction(xgpui_luma::infra::label::ReadingDirection::of(cx));
        self.inspector.update(cx, |inspector, cx| inspector.set_key(self.key, cx));
    }

    /// The interaction picker's lit items: the key's interaction states, or none.
    fn interaction_ids(&self) -> Vec<gpui::SharedString> {
        let config = self.theme.stylesheet().config();
        let mut ids: Vec<gpui::SharedString> = self
            .interaction_states
            .iter()
            .filter(|s| self.key.active_states().contains(**s))
            .map(|s| config.state_name(*s).to_string().into())
            .collect();
        if ids.is_empty() {
            ids.push(NO_INTERACTION.into());
        }
        ids
    }

    /// Turn the interaction state `id` on or off in the key, as a click in the picker does; none turns
    /// them all off.
    fn toggle_interaction(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let config = self.theme.stylesheet().config().clone();
        let key = self.interaction_states.iter().fold(self.key, |key, s| {
            if id == NO_INTERACTION {
                key.set_state(*s, false)
            } else if config.state_name(*s) == id {
                key.set_state(*s, on)
            } else {
                key
            }
        });
        // Applied even when unchanged: clicking a lit None has already put it out in the picker.
        self.apply(key, cx);
    }

    /// Design keeps the key as it is (it becomes the picked states) and stops the control taking input;
    /// Test drops the picks and goes live, with the key following the control again.
    fn set_work_mode(&mut self, mode: WorkMode, cx: &mut Context<Self>) {
        if mode == self.work_mode {
            return;
        }
        self.work_mode = mode;
        let design = mode == WorkMode::Design;
        if *self.design_toggle.read(cx).data() != design {
            self.design_toggle.update(cx, |toggle, cx| toggle.set_data(design, cx));
        }
        self.surface.set_enabled(mode == WorkMode::Test, cx);
        match mode {
            WorkMode::Test => self.apply(self.followed_key(cx), cx),
            WorkMode::Design => self.sync_pinned(cx),
        }
        cx.notify();
    }

    /// The key for the control as it is: only its lasting states (e.g. `checked`), since hover, press
    /// and focus are transient.
    fn followed_key(&self, cx: &Context<Self>) -> StyleKey {
        let config = self.theme.stylesheet().config();
        self.surface.lasting_states(cx).into_iter().fold(StyleKey::new(self.control), |key, (name, on)| {
            match config.state(name) {
                Some(state) => key.set_state(state, on),
                None => key,
            }
        })
    }

    fn mode_toggle(&self) -> gpui::Div {
        div()
            .debug_selector(|| "workshop-surface-work-mode".into())
            .flex_none()
            .child(self.design_toggle.clone())
    }

    fn workspace_toolbar(&self, height: Pixels, cx: &gpui::App) -> AnyElement {
        let chrome = self.look.chrome();
        let text = self.stage_text.unwrap_or(StageText { strong: chrome.body_text, muted: chrome.muted_text });
        div()
            .debug_selector(|| "workshop-surface-toolbar".into())
            .id("workshop-surface-toolbar")
            .role(gpui::Role::Toolbar)
            .aria_label(cx.tr_message(msg_wsc_workspace()))
            .aria_orientation(gpui::Orientation::Horizontal)
            .max_w_full()
            .h(height)
            .flex_none()
            .occlude()
            .rounded(px(PANEL_RADIUS))
            .shadow_md()
            .bg(self.stage_background.unwrap_or(chrome.content_background))
            .text_color(text.strong)
            .py(px(TOOLBAR_PADDING_Y))
            .border_1()
            .border_color(chrome.border)
            .overflow_x_scroll()
            .flex()
            .items_center()
            .gap(px(self.look.space(16.)))
            .px(px(self.look.space(12.)))
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "workshop-surface-guides".into())
                    .child(self.guides_switch.clone()),
            )
            .when(self.stage == Stage::Control, |row| {
                row.child(
                    div()
                        .debug_selector(|| "workshop-surface-zoom".into())
                        .flex()
                        .items_center()
                        .flex_none()
                        .gap(px(self.look.space(10.)))
                        .child(
                            div()
                                .font_weight(pane_type::LABEL_WEIGHT)
                                .text_color(text.muted)
                                .child(language::label(msg_wsc_zoom)),
                        )
                        // Room at both ends for the thumb, which overhangs the track.
                        .child(div().w(px(ZOOM_SLIDER_WIDTH)).px(px(8.)).child(self.zoom_slider.clone()))
                        .child(
                            div()
                                .debug_selector(|| "workshop-surface-zoom-label".into())
                                .w(px(44.))
                                .font_family(pane_type::MONO)
                                .child(zoom_label(self.zoom)),
                        ),
                )
            })
            .children(
                self.mode_switch
                    .clone()
                    .map(|switch| div().debug_selector(|| "workshop-surface-modes".into()).flex_none().child(switch)),
            )
            .into_any_element()
    }

    /// The live control centered on the stage, with a tag saying whether it is live or drawing picked
    /// states.
    fn control_stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let chrome = self.look.chrome();
        let (width, height) = self.stage_size();
        let (anchor_width, anchor_height) = self.page_size();
        let tag = match self.work_mode {
            WorkMode::Test => msg_wsc_live,
            WorkMode::Design => msg_wsc_picked_states,
        };
        div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                // Above the control, below the top ruler.
                div()
                    .absolute()
                    .top(px(10. + if self.show_guides { RULER_SIZE } else { 0. }))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .debug_selector(|| "workshop-surface-stage-tag".into())
                            .px(px(self.look.space(8.)))
                            .py(px(2.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(chrome.border)
                            .bg(chrome.content_background)
                            .text_color(chrome.muted_text)
                            .child(language::label(tag)),
                    ),
            )
            // The anchor keeps the page's size, so it stays centered while the control is resized; the
            // control sits at its top-left. Re-centering a resized control would move its top-left by
            // half a pixel whenever the layout rounds its scaled size, and the rulers with it.
            .child(
                div()
                    .relative()
                    .flex_none()
                    .left(self.pan.x)
                    .top(self.pan.y)
                    .when_some(anchor_width, |anchor, width| anchor.w(px(width * self.zoom)))
                    .when_some(anchor_height, |anchor, height| anchor.h(px(height * self.zoom)))
                    .child(self.stage_control(width, height, cx)),
            )
            .into_any_element()
    }

    /// The live control at `width` × `height` (actual size, scaled by the zoom) where the page gives
    /// them, with its resize handles and the canvas that measures it.
    fn stage_control(&self, width: Option<f32>, height: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let guides = self.show_guides;
        let square = self.surface.stage_square().is_some();
        div()
            .debug_selector(|| "workshop-surface-control".into())
            .relative()
            .when_some(width, |control, width| control.w(px(width * self.zoom)))
            .when_some(height, |control, height| control.h(px(height * self.zoom)))
            .child(self.surface.view())
            // A handle on each axis the control can be sized on, over the control. They are guides
            // too: they hide with the grid, box and rulers.
            // A square control has only the corner handle, which keeps it square.
            .when(guides && width.is_some() && !square, |control| control.child(self.resize_handle(true, false, cx)))
            .when(guides && height.is_some() && !square, |control| control.child(self.resize_handle(false, true, cx)))
            .when(guides && width.is_some() && height.is_some(), |control| {
                control.child(self.resize_handle(true, true, cx))
            })
            // Measures the control for its bounding box, which the stage draws under it.
            .child({
                let measured = self.control_bounds.clone();
                gpui::canvas(move |bounds, _, _| measured.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0()
            })
            .into_any_element()
    }

    /// A square handle on the control's right edge (`width`), bottom edge (`height`) or bottom-right
    /// corner (both). Dragging it resizes the control; it takes the press, so the stage doesn't pan.
    fn resize_handle(&self, width: bool, height: bool, cx: &mut Context<Self>) -> AnyElement {
        let half = px(-HANDLE_SIZE / 2.);
        let name = match (width, height) {
            (true, false) => "workshop-surface-resize-width",
            (false, true) => "workshop-surface-resize-height",
            _ => "workshop-surface-resize-both",
        };
        div()
            .id(name)
            .debug_selector(move || name.into())
            .absolute()
            .size(px(HANDLE_SIZE))
            .rounded(px(2.))
            .border_1()
            .border_color(gpui::white())
            .bg(gpui::rgb(BOX_COLOR))
            .map(|handle| match (width, height) {
                (true, false) => handle.right(half).top(gpui::relative(0.5)).mt(half).cursor_ew_resize(),
                (false, true) => handle.bottom(half).left(gpui::relative(0.5)).ml(half).cursor_ns_resize(),
                _ => handle.right(half).bottom(half).cursor_nwse_resize(),
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.start_resize(width, height, event.position);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    /// The matrix axes, from the key's states. Columns are the config's exclusive group as one choice
    /// (none, then weakest to strongest), since only its strongest active state counts; rows are every
    /// combination of the other states.
    fn matrix_axes(&self) -> (Vec<Option<StateId>>, Vec<Vec<StateId>>) {
        let config = self.theme.stylesheet().config();
        let used: Vec<StateId> = self.states.iter().map(|s| s.state).collect();
        let mut exclusive: Vec<StateId> =
            config.exclusive_states().filter_map(|n| config.state(n)).filter(|s| used.contains(s)).collect();
        exclusive.reverse();
        let columns = std::iter::once(None).chain(exclusive.iter().copied().map(Some)).collect();
        let rest: Vec<StateId> = used.into_iter().filter(|s| !exclusive.contains(s)).collect();
        let rows = (0u32..1 << rest.len())
            .map(|mask| rest.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, s)| *s).collect())
            .collect();
        (columns, rows)
    }

    /// A set of states by name, for the control (see [`StateSet`]).
    fn state_set(&self, states: &[StateId]) -> StateSet {
        let config = self.theme.stylesheet().config();
        StateSet::new(states.iter().map(|s| config.state_name(*s)))
    }

    /// A state as the design controls show it: the control's word for it (a switch is `on`), else its
    /// `.lss` name (see [`SurfaceControl::state_label`]).
    fn label_of(&self, state: StateId) -> &str {
        let name = self.theme.stylesheet().config().state_name(state);
        self.surface.state_label(name).unwrap_or(name)
    }

    /// `states` as `:a:b`, or `empty` for none.
    fn states_label(&self, states: &[StateId], empty: &str) -> String {
        if states.is_empty() {
            empty.to_string()
        } else {
            states.iter().map(|s| format!(":{}", self.label_of(*s))).collect()
        }
    }

    /// The control's template rendered for each state combination, drawn bare (no cell chrome). The
    /// current key's row and column labels are highlighted.
    fn matrix(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let chrome = self.look.chrome();
        let config = self.theme.stylesheet().config();
        // The labels sit on the stage, so they take its mode's text colors, not the app's; the key's row
        // and column are in full-strength text and bold.
        let text = self.stage_text.unwrap_or(StageText { strong: chrome.body_text, muted: chrome.muted_text });
        // A header: each state's icon (the default icon for none), then the states as text.
        // `empty` names no states in ids; `shown` is what the person reads.
        let label = |states: &[StateId], empty: &str, shown: &str, current: bool| {
            let color = if current { text.strong } else { text.muted };
            let icons: Vec<AnyElement> = if states.is_empty() {
                state_icon(None, color).into_iter().collect()
            } else {
                states.iter().filter_map(|s| state_icon(Some(self.label_of(*s)), color)).collect()
            };
            let selector = format!("workshop-surface-matrix-label-{}", self.states_label(states, empty));
            let text = self.states_label(states, shown);
            div()
                .debug_selector(move || selector.clone())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .whitespace_nowrap()
                .font_family(pane_type::MONO)
                .text_color(color)
                .when(current, |d| d.font_weight(pane_type::LABEL_WEIGHT))
                .children(icons)
                .child(text)
        };
        let (columns, rows) = self.matrix_axes();
        let base = cx.tr_message(msg_wsc_matrix_base());
        let active = self.key.active_states();
        // The key's column: its strongest active member of the exclusive group.
        let current_column = config
            .exclusive_states()
            .filter_map(|n| config.state(n))
            .find(|s| active.contains(*s) && columns.contains(&Some(*s)));
        let rest: Vec<StateId> = rows.last().cloned().unwrap_or_default();
        let current_row = |row: &[StateId]| rest.iter().all(|s| active.contains(*s) == row.contains(s));
        // Fixed-width columns on the SDK's `GridLayout`, as Radix Studio's matrices: the label column
        // as wide as the widest row label, each state column as wide as its header or a cell.
        let label_width = |states: &[StateId], empty: &str| {
            let icons = states.len().max(1) as f32 * (MATRIX_ICON_SIZE + 4.);
            icons + text_width(window, &self.look, &self.states_label(states, empty))
        };
        let row_label_width = rows.iter().map(|r| label_width(r, &base)).fold(0., f32::max) + MATRIX_LABEL_PAD;
        // Columns and rows also fit the largest control the cells drew last paint, with room around it.
        let drawn = self.matrix_cell.get();
        let column_width = columns
            .iter()
            .map(|c| label_width(&c.iter().copied().collect::<Vec<_>>(), "—"))
            .fold(MATRIX_CELL_WIDTH.max(f32::from(drawn.width) + MATRIX_CELL_ROOM_X), f32::max);
        let row_height = MATRIX_ROW_HEIGHT.max(f32::from(drawn.height) + MATRIX_CELL_ROOM_Y);
        let tracks = std::iter::once(GridTrack::Px(row_label_width))
            .chain(std::iter::repeat_n(GridTrack::Px(column_width), columns.len()));
        let mut grid = GridLayout::new().columns(tracks).gap_x(MATRIX_GAP_X).gap_y(MATRIX_GAP_Y);
        let cell = || div().h(px(row_height)).flex().items_center();
        // Each cell's control reports its size to this paint's gathering.
        let measure = || {
            let next = self.matrix_cell_next.clone();
            gpui::canvas(
                move |bounds, _, _| {
                    let max = next.get();
                    next.set(size(max.width.max(bounds.size.width), max.height.max(bounds.size.height)));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        self.matrix_cell_next.set(gpui::Size::default());
        grid = grid.child(cell(), 0, 0);
        for (c, column) in columns.iter().enumerate() {
            let states: Vec<StateId> = column.iter().copied().collect();
            grid = grid.child(cell().child(label(&states, "—", "—", *column == current_column)), 0, c + 1);
        }
        for (r, row_states) in rows.iter().enumerate() {
            // Row labels end at the column's right edge, beside the controls they name.
            let row_label = cell().justify_end().child(label(row_states, "base", &base, current_row(row_states)));
            grid = grid.child(row_label, r + 1, 0);
            for (c, column) in columns.iter().enumerate() {
                let states: Vec<StateId> = row_states.iter().copied().chain(*column).collect();
                let id = format!("workshop-surface-matrix-{r}-{c}").into();
                let drawn = self.surface.cell(&self.theme, id, &self.state_set(&states), window, cx);
                let selector = format!("workshop-surface-matrix-cell-{r}-{c}");
                let control = format!("workshop-surface-matrix-control-{r}-{c}");
                let drawn =
                    div().debug_selector(move || control.clone()).relative().flex_none().child(drawn).child(measure());
                let drawn = cell().debug_selector(move || selector.clone()).child(drawn);
                grid = grid.child(drawn, r + 1, c + 1);
            }
        }
        // After every cell has reported: if the largest control changed, size the grid to it next frame.
        let (current, next, side) = (self.matrix_cell.clone(), self.matrix_cell_next.clone(), cx.entity_id());
        let settle = gpui::canvas(
            move |_, window, cx| {
                if next.get() != current.get() {
                    current.set(next.get());
                    window.defer(cx, move |_, cx| cx.notify(side));
                }
            },
            |_, _, _, _| {},
        );
        div()
            .debug_selector(|| "workshop-surface-matrix".into())
            .p(px(self.look.space(20.)))
            .child(grid.build().w_auto())
            .child(settle)
            .into_any_element()
    }

    /// Design mode's sidebar: the states the control draws, grouped like a designer's state
    /// picker. Any interaction states, any of the other states, and the states the
    /// control can never reach, shown but not settable.
    fn states_panel(&self, cx: &gpui::App) -> AnyElement {
        let chrome = self.look.chrome();
        let config = self.theme.stylesheet().config();
        let heading = |text: fn() -> Message<'static>| {
            div()
                .w_full()
                .flex_shrink_0()
                .font_weight(pane_type::LABEL_WEIGHT)
                .text_color(chrome.muted_text)
                .child(cx.tr_message(text()).to_uppercase())
        };
        let switch = |s: &KeyState| {
            let name = config.state_name(s.state);
            let selector = format!("workshop-surface-state-{name}");
            lss_inspector::property_row()
                .children(state_icon(Some(self.label_of(s.state)), chrome.muted_text))
                .child(div().flex_1().min_w_0().truncate().child(format!(":{}", self.label_of(s.state))))
                .child(div().debug_selector(move || selector.clone()).flex_none().child(s.switch.clone()))
        };
        let others: Vec<&KeyState> =
            self.states.iter().filter(|s| s.reachable && !self.interaction_states.contains(&s.state)).collect();
        let unreachable: Vec<&KeyState> = self.states.iter().filter(|s| !s.reachable).collect();
        // States no rule uses still change the drawing when the template reads them (the focus ring).
        let template_only: Vec<String> =
            others.iter().filter(|s| s.template_only).map(|s| format!(":{}", self.label_of(s.state))).collect();
        let section = || lss_inspector::property_section(&self.look).items_start();
        let open = |index: usize| *self.sections[index].read(cx).data();
        div()
            .debug_selector(|| "workshop-surface-states".into())
            .flex_none()
            .flex()
            .flex_col()
            .child(
                section()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(self.sections[1].clone())
                            .child(self.reset.clone()),
                    )
                    .when(open(1), |section| {
                        section
                            .child(div().text_color(chrome.muted_text).child(language::label(msg_wsc_states_hint)))
                            .children(
                                self.interaction.as_ref().map(|group| {
                                    div().w_full().child(heading(msg_wsc_interaction)).child(group.clone())
                                }),
                            )
                            .children(others.iter().map(|s| switch(s)))
                            .when(!template_only.is_empty(), |section| {
                                section.child(
                                    div()
                                        .text_color(chrome.muted_text)
                                        .child(cx.tr_message(msg_wsc_template_only(template_only.join(" ")))),
                                )
                            })
                    }),
            )
            .children(self.surface.design_options().map(|options| {
                section()
                    .debug_selector(|| "workshop-surface-design-options".into())
                    .child(self.sections[2].clone())
                    .when(open(2), |section| section.child(options))
            }))
            .when(!unreachable.is_empty(), |panel| {
                panel.child(section().child(self.sections[3].clone()).when(open(3), |section| {
                    section
                        .children(unreachable.iter().map(|s| switch(s)))
                        .child(div().text_color(chrome.muted_text).child(language::label(msg_wsc_unreachable_hint)))
                }))
            })
            .child(
                div()
                    .px(px(self.look.space(12.)))
                    .py(px(self.look.space(6.)))
                    .text_color(chrome.muted_text)
                    .child(cx.tr_message(msg_wsc_events_paused(self.events.read(cx).count()))),
            )
            .into_any_element()
    }

    /// Test mode's sidebar: the key's live states, the control's status and readout.
    fn live_panel(&self, cx: &gpui::App) -> AnyElement {
        let chrome = self.look.chrome();
        // Stack each label above its content.
        let labelled_row = |selector: &'static str, label: fn() -> Message<'static>| {
            lss_inspector::property_section(&self.look).debug_selector(move || selector.into()).child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .font_weight(pane_type::LABEL_WEIGHT)
                    .text_color(chrome.muted_text)
                    .child(language::label(label)),
            )
        };
        let live: Vec<&str> = self
            .states
            .iter()
            .filter(|s| self.key.active_states().contains(s.state))
            .map(|s| self.label_of(s.state))
            .collect();
        // "none" draws in the same box as a state, unbordered, so the row keeps its height either way
        // and the readout below never shifts.
        let tag_box = || {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(self.look.space(8.)))
                .py(px(2.))
                .rounded(px(6.))
                .border_1()
                .font_family(pane_type::MONO)
                .text_color(chrome.muted_text)
        };
        let tag = |name: &str| {
            tag_box()
                .border_color(chrome.border)
                .children(state_icon(Some(name), chrome.muted_text))
                .child(format!(":{name}"))
        };
        let none = || {
            tag_box()
                .border_color(gpui::transparent_black())
                .child(div().size(px(MATRIX_ICON_SIZE)).flex_none())
                .child(language::label(msg_wsc_live_none))
        };
        div()
            .debug_selector(|| "workshop-surface-live".into())
            .flex_none()
            .flex()
            .flex_col()
            .child(
                labelled_row("workshop-surface-live-row", msg_wsc_live_states).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(self.look.space(8.)))
                        .when(live.is_empty(), |row| row.child(none()))
                        .children(live.into_iter().map(tag)),
                ),
            )
            // The control's own status text and readout, here rather than on the stage.
            .children(self.surface.status_text().map(|status| {
                labelled_row("workshop-surface-status", msg_wsc_status)
                    .child(div().font_family(pane_type::MONO).text_color(chrome.muted_text).child(status.resolve(cx)))
            }))
            .children(
                self.surface
                    .readout(cx)
                    .map(|readout| labelled_row("workshop-surface-readout", msg_wsc_readout).child(readout)),
            )
            .into_any_element()
    }

    /// The states the live control is pinned to, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn pinned(&self) -> Option<StateSet> {
        self.pinned.clone()
    }

    /// Choose Test or Design as the picker would, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn choose_work_mode(&mut self, mode: WorkMode, cx: &mut Context<Self>) {
        self.set_work_mode(mode, cx);
    }

    /// Zoom the Control stage as the slider would, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn choose_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.set_zoom(zoom, cx);
    }

    /// Test or Design, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn work_mode(&self) -> WorkMode {
        self.work_mode
    }

    /// Leave just one interaction state (or `"none"`) on, as clicking None and then it would, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn choose_interaction(&mut self, id: &str, cx: &mut Context<Self>) {
        self.toggle_interaction(NO_INTERACTION, true, cx);
        self.toggle_interaction(id, true, cx);
    }

    /// The interaction picker's lit items, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn interaction_selection(&self, cx: &gpui::App) -> Vec<String> {
        let group = self.interaction.as_ref().expect("an interaction picker");
        group.read(cx).selected_ids().iter().map(ToString::to_string).collect()
    }

    /// Drag the corner resize handle `by` (window pixels), for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn drag_corner(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        self.start_resize(true, true, gpui::point(px(0.), px(0.)));
        self.drag_resize(by, cx);
        self.resize_drag = None;
    }

    /// Zoom the stage control as the slider would, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn zoom_to(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.set_zoom(zoom, cx);
    }

    /// The page's control as its concrete type, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn control_as<T: 'static>(&self) -> Option<&T> {
        self.surface.as_any().downcast_ref::<T>()
    }

    /// The SDK checkbox, for tests (the page shows the checkbox).
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn checkbox(&self) -> xgpui_luma::controls::checkbox::Checkbox {
        self.control_as::<super::checkbox_surface::CheckboxSurface>().expect("the checkbox page").checkbox()
    }

    /// Whether a state is on in the key, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn state_on(&self, name: &str) -> bool {
        self.theme.stylesheet().config().state(name).is_some_and(|s| self.key.active_states().contains(s))
    }

    /// Toggle a state in Design mode as a person would (switching to Design first), for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn toggle_state(&mut self, name: &str, cx: &mut Context<Self>) {
        let config = self.theme.stylesheet().config().clone();
        if let Some(state) = self.states.iter().find(|s| config.state_name(s.state) == name).map(|s| s.state) {
            self.set_work_mode(WorkMode::Design, cx);
            let on = !self.key.active_states().contains(state);
            self.apply(self.key.set_state(state, on), cx);
        }
    }

    /// The matrix's column and row labels, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn matrix_labels(&self) -> (Vec<String>, Vec<String>) {
        let (columns, rows) = self.matrix_axes();
        (
            columns.iter().map(|c| self.states_label(&c.iter().copied().collect::<Vec<_>>(), "—")).collect(),
            rows.iter().map(|r| self.states_label(r, "base")).collect(),
        )
    }

    /// The template-only states and whether each is reachable, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn template_only_states(&self) -> Vec<(String, bool)> {
        let config = self.theme.stylesheet().config();
        self.states
            .iter()
            .filter(|s| s.template_only)
            .map(|s| (config.state_name(s.state).to_string(), s.reachable))
            .collect()
    }

    /// Choose a mode as the picker would, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn choose_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.set_mode(mode, cx);
    }

    /// The stage's text colors, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn stage_text_colors(&self) -> Option<(Hsla, Hsla)> {
        self.stage_text.map(|t| (t.strong, t.muted))
    }

    /// The bound theme, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn bound_theme(&self) -> Theme {
        self.theme.clone()
    }

    /// The bound mode and stage background, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn mode_and_stage(&self) -> (String, Option<Hsla>) {
        (self.theme.mode().to_string(), self.stage_background)
    }

    /// The event log as text, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn events_text(&self, cx: &gpui::App) -> String {
        self.events.read(cx).text(cx)
    }

    /// Show the state matrix, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn show_matrix(&self, cx: &mut gpui::App) {
        lss_inspector::choose_tab(&self.stage_tabs, "matrix", cx);
    }
}

/// For tests: the shown matrix's controls don't touch their neighbors across or (when there's a second
/// row) down.
#[cfg(all(test, feature = "test-support"))]
pub(super) fn assert_matrix_controls_apart(cx: &mut gpui::VisualTestContext) {
    let mut at = |r: usize, c: usize| {
        let id: &'static str = Box::leak(format!("workshop-surface-matrix-control-{r}-{c}").into_boxed_str());
        cx.debug_bounds(id)
    };
    let first = at(0, 0).expect("a first cell");
    let across = at(0, 1).expect("a second column");
    assert!(first.right() + px(8.) <= across.left(), "apart across: {first:?} then {across:?}");
    if let Some(down) = at(1, 0) {
        assert!(first.bottom() + px(4.) <= down.top(), "apart down: {first:?} then {down:?}");
    }
}

impl ControlSide {
    /// The live-states row's height, for tests.
    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn live_row_height(cx: &mut gpui::VisualTestContext) -> Pixels {
        cx.debug_bounds("workshop-surface-live-row").expect("the live states row").size.height
    }
}

impl ControlSide {
    fn toolbar_height(&self) -> f32 {
        self.look.space(44.) + 2. * TOOLBAR_PADDING_Y
    }

    fn ruler_inset(&self) -> f32 {
        if self.stage == Stage::Control && self.show_guides {
            RULER_SIZE
        } else {
            0.
        }
    }

    fn stage_view(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // The grid zooms and pans with the control; the matrix is always at actual size and centered.
        let control = self.stage == Stage::Control;
        let chrome_background = self.look.chrome().content_background;
        let (stage, zoom, offset) = match self.stage {
            Stage::Control => (self.control_stage(cx), self.zoom, (f32::from(self.pan.x), f32::from(self.pan.y))),
            Stage::Matrix => (
                // Sized to the grid, so the stage scrolls to all of it; the padding clears the toolbar.
                div().flex_none().pb(px(60.)).child(self.matrix(window, cx)).into_any_element(),
                1.,
                (0., 0.),
            ),
        };
        let surface = div()
            .relative()
            .size_full()
            // Behind the stage rather than in it, so a scrolling matrix moves over a still grid.
            .when_some(self.stage_background, |surface, background| surface.bg(background))
            .when(self.show_guides, |surface| {
                surface.child(
                    div()
                        .debug_selector(|| "workshop-surface-grid".into())
                        .absolute()
                        .inset_0()
                        .child(centered_ruled_background(STAGE_GRID_SPACING * zoom, offset, self.stage_background)),
                )
            })
            .child(
                div()
                    .id("workshop-surface-stage")
                    .debug_selector(|| "workshop-surface-stage".into())
                    .relative()
                    .size_full()
                    // The matrix scrolls; the Control stage clips the panned and zoomed control.
                    .map(|stage| {
                        if control {
                            stage.overflow_hidden()
                        } else {
                            stage.flex().items_start().overflow_scroll()
                        }
                    })
                    // The control's bounding box, over the grid and under the control and the stage tag.
                    // The canvas stays when guides are hidden: it also records the stage's bounds for panning.
                    .when(control, |stage| {
                        let (measured, color): (_, Hsla) = (self.control_bounds.clone(), gpui::rgb(BOX_COLOR).into());
                        let show_guides = self.show_guides;
                        let stage_bounds = self.stage_bounds.clone();
                        let side = cx.weak_entity();
                        stage.child(
                            gpui::canvas(
                                move |bounds, window, cx| {
                                    if stage_bounds.replace(Some(bounds)).is_some_and(|old| old.size != bounds.size) {
                                        // Wait for the control measurement from this layout before limiting the pan.
                                        window.defer(cx, move |_, cx| {
                                            let _ = side.update(cx, |side, cx| {
                                                let pan = side.clamped_pan(side.pan, 1.);
                                                if side.pan != pan {
                                                    side.pan = pan;
                                                    cx.notify();
                                                }
                                            });
                                        });
                                    }
                                },
                                move |bounds, _, window, _| {
                                    let Some(control) = measured.get().filter(|_| show_guides) else {
                                        return;
                                    };
                                    for rect in bounding_box_rects(bounds, control) {
                                        window.paint_quad(gpui::fill(rect, color));
                                    }
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                    })
                    .map(|surround| {
                        if control {
                            surround.child(div().relative().size_full().child(stage))
                        } else {
                            surround.child(stage)
                        }
                    })
                    // Rulers over everything on the stage, measured from the control's top-left.
                    .when(control && self.show_guides, |stage| {
                        let measured = self.control_bounds.clone();
                        let zoom = self.zoom;
                        let colors = RulerColors {
                            background: self.stage_background.unwrap_or(chrome_background),
                            ink: gpui::rgb(BOX_COLOR).into(),
                        };
                        stage.child(
                            gpui::canvas(
                                |_, _, _| (),
                                move |bounds, _, window, cx| {
                                    if let Some(control) = measured.get() {
                                        stage_rulers::paint_rulers(bounds, control, zoom, colors, window, cx);
                                    }
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                    })
                    .when(control, |stage| {
                        // Ctrl+wheel (Cmd on macOS) and pinch zoom the control about its own center. A
                        // plain wheel or two-finger scroll pans (Shift: sideways), and so does a drag from
                        // the empty stage or a middle-button drag. In Test mode the wheel and a left drag
                        // over the live control go to the control, so scrollbars, lists and splitters work.
                        stage
                            // Space-drag and middle-drag pan even from over the live control.
                            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                if workspace::starts_pan(event.button, cx) {
                                    this.start_pan(event.position);
                                    cx.stop_propagation();
                                }
                            }))
                            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                                let delta = event.delta.pixel_delta(px(24.));
                                if event.modifiers.secondary(cx) {
                                    let delta = f32::from(delta.y);
                                    this.zoom_by((delta * WHEEL_ZOOM_RATE).clamp(-1., 1.).exp(), cx);
                                } else if this.over_live_control(event.position) {
                                    return;
                                } else {
                                    this.pan_by(delta, event.modifiers.shift);
                                    cx.notify();
                                }
                                cx.stop_propagation();
                            }))
                            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                                this.zoom_by((1. + event.delta).max(0.01), cx);
                                cx.stop_propagation();
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _, _| {
                                    if !this.over_live_control(event.position) {
                                        this.start_pan(event.position);
                                    }
                                }),
                            )
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                if event.pressed_button.is_none() {
                                    this.pan_drag = None;
                                    this.resize_drag = None;
                                } else if this.resize_drag.is_some() {
                                    this.drag_resize(event.position, cx);
                                } else {
                                    this.drag_pan(event.position, cx);
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseUpEvent, _, _| {
                                    this.pan_drag = None;
                                    this.resize_drag = None;
                                }),
                            )
                            .on_mouse_up(
                                MouseButton::Middle,
                                cx.listener(|this, _: &MouseUpEvent, _, _| this.pan_drag = None),
                            )
                    }),
            )
            .into_any_element();
        surface
    }

    /// The sidebar for the work mode: the control's options if it has any (both modes), then the
    /// state picker in Design or live states in Test, then the control's footnote if it has one.
    fn sidebar_view(&self, cx: &gpui::App) -> AnyElement {
        let chrome = self.look.chrome();
        div()
            .id("workshop-surface-sidebar")
            .debug_selector(|| "workshop-surface-sidebar".into())
            .flex_initial()
            .min_h_0()
            // The last section's line falls on the panel's own edge instead of doubling it.
            .mb(px(-1.))
            .overflow_y_scroll()
            .children(self.surface.options().map(|options| {
                lss_inspector::property_section(&self.look)
                    .debug_selector(|| "workshop-surface-options".into())
                    .items_start()
                    .child(self.sections[0].clone())
                    .when(*self.sections[0].read(cx).data(), |section| section.child(options))
            }))
            .child(match self.work_mode {
                WorkMode::Design => self.states_panel(cx),
                WorkMode::Test => self.live_panel(cx),
            })
            .children(self.surface.footnote().map(|note| {
                div()
                    .debug_selector(|| "workshop-surface-footnote".into())
                    .px(px(self.look.space(12.)))
                    .py(px(self.look.space(6.)))
                    .text_color(chrome.muted_text)
                    .child(note.resolve(cx))
            }))
            .into_any_element()
    }
}

impl PanelHost for ControlSide {
    fn panels(&self) -> &Panels {
        &self.panels
    }

    fn panels_mut(&mut self) -> &mut Panels {
        &mut self.panels
    }

    fn look(&self) -> &Arc<Look> {
        &self.look
    }

    fn panel_title(&self, id: PanelId) -> AnyElement {
        let title: fn() -> xgpui_luma_l10n::Message<'static> = match id {
            PanelId::Design => match self.work_mode {
                WorkMode::Test => msg_wsc_work_test,
                WorkMode::Design => msg_wsc_work_design,
            },
            PanelId::Inspector => msg_wsc_inspector_panel,
        };
        language::label(title).into_any_element()
    }

    fn panel_content(&self, id: PanelId, cx: &gpui::App) -> AnyElement {
        match id {
            PanelId::Design => self.sidebar_view(cx),
            PanelId::Inspector => div().flex_1().min_h_0().children(self.column.clone()).into_any_element(),
        }
    }

    fn panel_surround(&self) -> (Pixels, Pixels) {
        (px(self.ruler_inset()), px(self.toolbar_height()))
    }
}

impl Render for ControlSide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stage = self.stage_view(window, cx);
        let toolbar_height = px(self.toolbar_height());
        let toolbar = self.workspace_toolbar(toolbar_height, cx);
        let panels = match self.stage {
            Stage::Control => panel_layers(self, cx),
            Stage::Matrix => Vec::new(),
        };
        let chrome = self.look.chrome();
        let root = div()
            .debug_selector(|| "workshop-surface-workspace".into())
            .relative()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .text_color(chrome.body_text)
            .typography_style(pane_type::body(&self.look));
        panel_gestures(root, cx)
            .child(stage)
            .child(div().absolute().bottom(px(PANEL_MARGIN)).left_0().right_0().flex().justify_center().child(toolbar))
            .children(panels)
    }
}

fn toolbar_slider(theme: &Theme) -> Arc<ThemedSliderTemplate> {
    let binding = StyleBinding::new("slider", ThemeSource::Fixed(theme.clone()));
    Arc::new(ThemedSliderTemplate::new(Arc::new(StyledSliderTheme::new(binding))))
}

/// The stage's background in `theme`'s mode: `palette.app.background`, so samples sit on the canvas an app
/// gives them (subtle surfaces and shadows stay visible), read through the stage probe control.
fn stage_color(theme: &Theme, probe: &Stylesheet) -> Option<Hsla> {
    let theme = theme.with_stylesheet(probe).ok()?;
    let stage = probe.control("workshop_stage")?;
    theme.resolve(&StyleKey::new(stage)).root().background().map(Hsla::from)
}

/// The stage probe: the stage's background, and the text colors that read on it in each mode.
const STAGE_PROBE: &str = "workshop_stage {
  background = palette.app.background
  foreground = palette.app.foreground
  muted: color = palette.app.muted_foreground
}";

/// Text colors on the stage, from its mode.
#[derive(Clone, Copy, Debug, PartialEq)]
struct StageText {
    /// Full-strength text: `palette.app.foreground`.
    strong: Hsla,
    /// Secondary text: `palette.app.muted_foreground`.
    muted: Hsla,
}

/// The stage's text colors in `theme`'s mode, read through the stage probe control.
fn stage_text(theme: &Theme, probe: &Stylesheet) -> Option<StageText> {
    let theme = theme.with_stylesheet(probe).ok()?;
    let stage = probe.control("workshop_stage")?;
    let resolved = theme.resolve(&StyleKey::new(stage));
    let root = resolved.root();
    let strong = root.foreground().map(Hsla::from)?;
    let muted = root.value("muted").and_then(|v| v.as_color()).map(Hsla::from)?;
    Some(StageText { strong, muted })
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use crate::workshop::floating_panel::Layout;
    use gpui::{App, Bounds, Focusable, Pixels, TestAppContext, VisualTestContext, point};
    use crate::workshop::{Sample, Workshop};

    fn open(app: &mut TestAppContext) -> (Entity<Workshop>, Entity<SurfacePage>, &mut VisualTestContext) {
        open_with_look(app, crate::theme::default_look())
    }

    fn open_with_look(
        app: &mut TestAppContext,
        look: Arc<Look>,
    ) -> (Entity<Workshop>, Entity<SurfacePage>, &mut VisualTestContext) {
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            xgpui_luma::key_handling::bind_default_control_keys(cx);
        });
        let (workshop, cx) = app.add_window_view(|window, cx| {
            window.activate_window();
            Workshop::new(look, cx)
        });
        workshop.update(cx, |v, cx| v.select("checkbox", cx));
        cx.run_until_parked();
        let pane = cx.update(|_, cx| match &workshop.read(cx).samples["checkbox"] {
            Sample::Surface(v) => v.clone(),
            _ => panic!("missing checkbox pane"),
        });
        (workshop, pane, cx)
    }

    fn winner_states(pane: &Entity<SurfacePage>, part: &str, property: &str, cx: &mut VisualTestContext) -> String {
        cx.update(|_, cx| {
            let inspection = pane.read(cx).inspector().read(cx).inspection();
            let part = inspection.parts.iter().find(|p| p.part.name() == part).expect("part");
            let row = part.rows.iter().find(|r| r.property == property).expect("row");
            row.explanation.winner.as_ref().map(|w| w.states.clone()).unwrap_or_default()
        })
    }

    #[test]
    fn choice_labels_follow_language_and_lss_without_resetting_the_control() {
        use crate::workshop::{
            checkbox_surface::CheckboxSurface, choice_labels::ChoiceExamples, radio_button_surface::RadioButtonSurface,
            switch_surface::SwitchSurface,
        };
        use crate::lab_controls::Choice;
        use xgpui_luma::style::lss::PartId;
        use xgpui_luma_l10n::L10nExt;

        fn options<C: Focusable + 'static>(
            examples: &ChoiceExamples<C>,
            cx: &App,
        ) -> (Choice, Choice, gpui::FocusHandle) {
            (examples.position.clone(), examples.content.clone(), examples.current().read(cx).focus_handle(cx))
        }

        let mut app = TestAppContext::single();
        let (workshop, _, cx) = open(&mut app);
        for (id, state, label_id, description, indicator_id) in [
            (
                "checkbox",
                "checked",
                "workshop-sdk-checkbox-label",
                "workshop-sdk-checkbox-description",
                "workshop-sdk-checkbox-indicator",
            ),
            (
                "radio-button",
                "selected",
                "workshop-sdk-radio-button-label",
                "workshop-sdk-radio-button-description",
                "workshop-sdk-radio-button-indicator",
            ),
            (
                "switch",
                "checked",
                "workshop-sdk-switch-label",
                "workshop-sdk-switch-description",
                "workshop-sdk-switch-indicator",
            ),
        ] {
            workshop.update(cx, |workshop, cx| workshop.select(id, cx));
            cx.run_until_parked();
            let pane = cx.update(|_, cx| match &workshop.read(cx).samples[id] {
                Sample::Surface(v) => v.clone(),
                _ => panic!("missing {id} pane"),
            });
            let side = cx.update(|_, cx| pane.read(cx).side());
            let (position, content, focus) = cx.update(|_, cx| {
                let side = side.read(cx);
                match id {
                    "checkbox" => options(&side.control_as::<CheckboxSurface>().unwrap().examples, cx),
                    "radio-button" => options(&side.control_as::<RadioButtonSurface>().unwrap().examples, cx),
                    _ => options(&side.control_as::<SwitchSurface>().unwrap().examples, cx),
                }
            });
            let is_on = |cx: &App| side.read(cx).surface.lasting_states(cx).contains(&(state, true));
            let at = cx.debug_bounds(description).unwrap().center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
            cx.update(|window, cx| {
                assert!(is_on(cx));
                focus.focus(window, cx);
            });
            assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
            for (index, name, left_in_english, left_in_arabic) in [
                (0, "{ ltr: right, rtl: left }", false, true),
                (1, "{ ltr: left, rtl: right }", true, false),
                (2, "left", true, true),
                (3, "right", false, false),
            ] {
                cx.update(|_, cx| position.select(index, cx));
                cx.run_until_parked();
                for (lang, tag, left) in [(0, "en", left_in_english), (1, "ar", left_in_arabic)] {
                    cx.update(|_, cx| crate::language::set_language(lang, cx));
                    cx.run_until_parked();
                    let label = cx.debug_bounds(label_id).unwrap();
                    let indicator = cx.debug_bounds(indicator_id).unwrap();
                    assert_eq!(label.left() < indicator.left(), left, "{id} {tag} {name}");
                    assert!(cx.debug_bounds(description).unwrap().top() > label.top());
                    cx.update(|window, cx| {
                        assert_eq!(cx.locale().unwrap().language_tag(), tag);
                        assert!(focus.is_focused(window));
                        assert!(is_on(cx));
                        let inspection = pane.read(cx).inspector().read(cx).inspection();
                        let root = inspection.parts.iter().find(|part| part.part == PartId::ROOT).unwrap();
                        let row = root.rows.iter().find(|row| row.property == "label_position").unwrap();
                        assert_eq!(row.explanation.winner.as_ref().unwrap().expression, name);
                        assert_eq!(
                            row.explanation.value.as_ref().unwrap().to_lss(),
                            if left { "left" } else { "right" }
                        );
                    });
                }
            }
            let indicator_width = cx.debug_bounds(indicator_id).unwrap().size.width;
            for (index, title, details) in [(0, false, false), (1, true, false), (2, true, true)] {
                cx.update(|_, cx| content.select(index, cx));
                cx.run_until_parked();
                assert_eq!(cx.debug_bounds(label_id).is_some(), title);
                assert_eq!(cx.debug_bounds(description).is_some(), details);
                side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
                cx.run_until_parked();
                assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
                assert_eq!(cx.debug_bounds(label_id).is_some(), title);
                assert_eq!(cx.debug_bounds(description).is_some(), details);
                assert!(cx.update(|_, cx| is_on(cx)));
                if !title {
                    let bounds = cx.debug_bounds("workshop-surface-control").unwrap();
                    assert!(bounds.size.width <= indicator_width + px(2.), "{id} reserves label space: {bounds:?}");
                    for checked in [false, true] {
                        cx.simulate_click(bounds.center(), Default::default());
                        cx.run_until_parked();
                        assert_eq!(cx.update(|_, cx| is_on(cx)), checked);
                        assert_eq!(cx.update(|_, cx| side.read(cx).state_on(state)), checked);
                    }
                }
                side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
                cx.run_until_parked();
            }

            // Matrix cells render the template directly. They should match the Arabic live control.
            cx.update(|_, cx| position.select(0, cx));
            side.update(cx, |side, cx| side.show_matrix(cx));
            cx.run_until_parked();
            let label = cx.debug_bounds("workshop-surface-matrix-0-0-label").unwrap();
            let indicator = cx.debug_bounds("workshop-surface-matrix-0-0-indicator").unwrap();
            assert!(label.left() < indicator.left());
            assert!(cx.debug_bounds("workshop-surface-matrix-0-0-description").is_some());
            assert_matrix_controls_apart(cx);
            cx.update(|_, cx| content.select(0, cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("workshop-surface-matrix-0-0-label").is_none());
            assert!(cx.debug_bounds("workshop-surface-matrix-0-0-description").is_none());
        }
    }

    #[test]
    fn workshop_tabs_render_larger_than_standard_control_labels() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open_with_look(&mut app, Arc::new(crate::theme::default_look().studio()));
        let width = |cx: &mut VisualTestContext| cx.debug_bounds("workshop-surface-view-tabs").unwrap().size.width;
        let large = width(cx);
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| {
            side.stage_tabs.update(cx, |tabs, cx| tabs.set_template(side.look.tabs_template(), cx));
        });
        cx.run_until_parked();
        let normal = width(cx);
        assert!(large > normal * 1.1, "tab widths {large:?} vs {normal:?}");
    }

    #[test]
    fn checkbox_pane_shows_control_key_events_and_inspector() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        for id in [
            "workshop-surface-pane",
            "workshop-surface-modes",
            "workshop-surface-work-mode",
            "workshop-surface-control",
            "workshop-surface-live",
            "style-inspector",
            "lss-inspector-attributes",
        ] {
            assert!(cx.debug_bounds(id).is_some(), "{id} rendered");
        }
        assert!(cx.debug_bounds("workshop-style-column").is_none(), "no second inspector column");
        let (pane_bounds, title) = (
            cx.debug_bounds("workshop-surface-pane").unwrap(),
            cx.debug_bounds("workshop-surface-title").unwrap(),
        );
        assert_eq!(title.size.width, pane_bounds.size.width, "title spans both sides");
        // The page's controls sit in its own top row, above the worksheet and both panels.
        let toolbar = cx.debug_bounds("workshop-surface-toolbar").unwrap();
        for panel in ["workshop-surface-design-panel", "workshop-surface-inspector-panel"] {
            assert!(cx.debug_bounds(panel).unwrap().bottom() <= toolbar.top(), "{panel} clears the toolbar");
        }
        for id in ["workshop-surface-work-mode", "workshop-surface-view-tabs"] {
            let bounds = cx.debug_bounds(id).expect(id);
            assert!(bounds.top() >= title.top() && bounds.bottom() <= title.bottom(), "{id} is in the top row");
        }
        let (worksheet, design, inspector_panel) = (
            cx.debug_bounds("workshop-surface-workspace").unwrap(),
            cx.debug_bounds("workshop-surface-design-panel").unwrap(),
            cx.debug_bounds("workshop-surface-inspector-panel").unwrap(),
        );
        assert_eq!(worksheet.size.width, pane_bounds.size.width, "the worksheet is full width");
        assert!(design.left() >= worksheet.left() && inspector_panel.right() <= worksheet.right());
        assert!(design.right() < inspector_panel.left());

        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        inspector.update(cx, |inspector, cx| inspector.select_part("indicator", cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("style-inspector-part-indicator").is_some(), "indicator section rendered");
        assert!(cx.debug_bounds("style-inspector-row-indicator-background").is_some(), "background row rendered");
        assert!(cx.debug_bounds("style-inspector-box-indicator").is_none(), "box diagrams start off");
        inspector.update(cx, |inspector, cx| inspector.show_box_models(true, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("style-inspector-box-indicator").is_some(), "indicator box diagram rendered");

        inspector.update(cx, |inspector, cx| inspector.expand("indicator", "background", cx));
        cx.run_until_parked();
        inspector.update(cx, |inspector, cx| inspector.show_source(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("lss-inspector-source").is_some(), "source view rendered");
        inspector.update(cx, |inspector, cx| inspector.show_palette(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("lss-inspector-palette").is_some(), "palette view rendered");
        let (file, used) = cx.update(|_, cx| inspector.read(cx).palette_lines_used());
        assert!(file.ends_with("palette.lss"), "the default (light) palette: {file}");
        assert!(
            !used.is_empty() && used.iter().all(|l| l.contains(" = ")),
            "used lines are token assignments: {used:?}"
        );

        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix").is_some(), "state matrix rendered");
    }

    /// Long German labels at the largest size wrap onto more rows instead of running out of their pane.
    #[test]
    fn long_labels_stay_inside_their_pane() {
        let mut app = TestAppContext::single();
        app.update(|cx| {
            xgpui_luma::init(cx).unwrap();
            crate::language::set_language(5, cx);
        });
        let look = crate::theme::default_look();
        look.set_ui_scale(crate::theme::Scale::ALL[3]);
        let (workshop, cx) = app.add_window_view(|_, cx| Workshop::new(look, cx));
        cx.simulate_resize(gpui::size(px(1100.), px(900.)));
        workshop.update(cx, |workshop, cx| workshop.select("color-field", cx));
        cx.run_until_parked();
        for (inner, outer) in
            [("workshop-surface-view-tabs", "workshop-surface-title"), ("lss-inspector-show", "style-inspector")]
        {
            let (inner_bounds, outer_bounds) = (cx.debug_bounds(inner).unwrap(), cx.debug_bounds(outer).unwrap());
            assert!(
                inner_bounds.right() <= outer_bounds.right() && inner_bounds.bottom() <= outer_bounds.bottom(),
                "{inner} {inner_bounds:?} leaves {outer} {outer_bounds:?}"
            );
        }
    }

    #[test]
    fn panels_toggle_close_and_collapse_without_moving_the_control() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.run_until_parked();
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| {
            side.choose_work_mode(WorkMode::Design, cx);
            side.choose_interaction("hover", cx);
        });
        cx.run_until_parked();
        let click = |cx: &mut VisualTestContext, id: &'static str| {
            let at = cx.debug_bounds(id).expect(id).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
        };
        let bounds = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).expect(id);
        let control_x = |cx: &mut VisualTestContext| bounds(cx, "workshop-surface-control").center().x;
        let middle = bounds(cx, "workshop-surface-workspace").center().x;
        assert!((control_x(cx) - middle).abs() <= px(1.), "centered on the whole worksheet");

        // The top row's toggles hide and show each panel, over a control that stays where it is.
        let control = bounds(cx, "workshop-surface-control");
        for toggle in ["workshop-surface-left-panel", "workshop-surface-right-panel"] {
            click(cx, toggle);
            assert_eq!(bounds(cx, "workshop-surface-control"), control, "{toggle} off");
        }
        assert!(cx.debug_bounds("workshop-surface-design-panel").is_none());
        assert!(cx.debug_bounds("workshop-surface-inspector-panel").is_none());
        for toggle in ["workshop-surface-left-panel", "workshop-surface-right-panel"] {
            click(cx, toggle);
            assert_eq!(bounds(cx, "workshop-surface-control"), control, "{toggle} on");
        }

        // Close hides a panel; its toggle brings it back.
        click(cx, "workshop-surface-right-close");
        assert!(cx.debug_bounds("workshop-surface-inspector-panel").is_none());
        click(cx, "workshop-surface-right-panel");
        assert!(cx.debug_bounds("style-inspector").is_some());

        // Collapse leaves the header.
        click(cx, "workshop-surface-right-collapse");
        assert!(cx.debug_bounds("style-inspector").is_none());
        assert!(cx.debug_bounds("workshop-surface-right-header").is_some());
        click(cx, "workshop-surface-right-collapse");
        assert!(cx.debug_bounds("style-inspector").is_some());
        click(cx, "workshop-surface-left-collapse");
        assert!(cx.debug_bounds("workshop-surface-sidebar").is_none());
        click(cx, "workshop-surface-left-collapse");

        // None of it changes the picked state.
        assert_eq!(cx.update(|_, cx| side.read(cx).interaction_selection(cx)), ["hover"]);
    }

    /// Drag from the middle of `from` to `to`.
    fn drag_to(cx: &mut VisualTestContext, from: &'static str, to: Point<Pixels>) {
        let from = cx.debug_bounds(from).expect(from).center();
        drag(cx, from, to);
    }

    fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(from + point(px(8.), px(8.)), MouseButton::Left, none);
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        cx.run_until_parked();
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        cx.run_until_parked();
    }

    #[test]
    fn a_panel_drags_to_float_or_dock() {
        let mut app = TestAppContext::single();
        let (_, _, cx) = open(&mut app);
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.run_until_parked();
        let bounds = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).expect(id);
        let worksheet = bounds(cx, "workshop-surface-workspace");
        let home = bounds(cx, "workshop-surface-design-panel");

        // No unpinning needed: it follows the header and floats where dropped.
        let grab = bounds(cx, "workshop-surface-left-drag").center();
        drag_to(cx, "workshop-surface-left-drag", grab + point(px(400.), px(100.)));
        let floated = bounds(cx, "workshop-surface-design-panel");
        assert_eq!(floated.origin, home.origin + point(px(400.), px(100.)));

        // The Inspector is one height, docked or floating, and only moves sideways.
        let docked = bounds(cx, "workshop-surface-inspector-panel");
        let grab = bounds(cx, "workshop-surface-right-drag").center();
        drag_to(cx, "workshop-surface-right-drag", grab + point(px(-300.), px(200.)));
        let floating = bounds(cx, "workshop-surface-inspector-panel");
        assert_eq!(floating.size, docked.size);
        assert_eq!(floating.origin, docked.origin - point(px(300.), px(0.)));
        drag_to(cx, "workshop-surface-right-drag", point(worksheet.right() - px(20.), grab.y));
        assert_eq!(bounds(cx, "workshop-surface-inspector-panel"), docked);

        // Dropped at the right edge, the Design panel docks beside the Inspector, which keeps its height.
        drag_to(cx, "workshop-surface-left-drag", point(worksheet.right() - px(20.), worksheet.center().y));
        let (design, inspector) =
            (bounds(cx, "workshop-surface-design-panel"), bounds(cx, "workshop-surface-inspector-panel"));
        assert!(inspector.right() <= design.left(), "side by side: {design:?} {inspector:?}");
        assert_eq!(inspector.size, docked.size);
    }

    #[test]
    fn the_inspector_resizes_from_the_edges_that_face_the_worksheet() {
        let mut app = TestAppContext::single();
        let (_, _, cx) = open(&mut app);
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.run_until_parked();
        let panel =
            |cx: &mut VisualTestContext| cx.debug_bounds("workshop-surface-inspector-panel").expect("inspector");
        let docked = panel(cx);
        assert!(
            cx.debug_bounds("workshop-surface-inspector-resize-right").is_none(),
            "none against the worksheet's side"
        );
        let edge = cx.debug_bounds("workshop-surface-inspector-resize-left").expect("edge").center();
        drag_to(cx, "workshop-surface-inspector-resize-left", edge - point(px(100.), px(0.)));
        let wide = panel(cx);
        assert_eq!((wide.size.width, wide.right()), (docked.size.width + px(100.), docked.right()));
        let edge = cx.debug_bounds("workshop-surface-inspector-resize-left").expect("edge").center();
        drag_to(cx, "workshop-surface-inspector-resize-left", edge + point(px(600.), px(0.)));
        assert_eq!(panel(cx).size.width, px(300.), "no narrower than its contents need");

        // Floating, either edge.
        let grab = cx.debug_bounds("workshop-surface-right-drag").expect("header").center();
        drag_to(cx, "workshop-surface-right-drag", grab - point(px(400.), px(0.)));
        let floating = panel(cx);
        let edge = cx.debug_bounds("workshop-surface-inspector-resize-right").expect("edge").center();
        drag_to(cx, "workshop-surface-inspector-resize-right", edge + point(px(60.), px(0.)));
        assert_eq!((panel(cx).left(), panel(cx).size.width), (floating.left(), floating.size.width + px(60.)));
    }

    #[test]
    fn the_design_panel_resizes_sideways_in_test_and_design() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.run_until_parked();
        let panel = |cx: &mut VisualTestContext| cx.debug_bounds("workshop-surface-design-panel").expect("design");
        let edge = |cx: &mut VisualTestContext| {
            cx.debug_bounds("workshop-surface-design-resize-right").expect("edge").center()
        };
        let docked = panel(cx);
        assert!(
            cx.debug_bounds("workshop-surface-design-resize-left").is_none(),
            "none against the worksheet's side"
        );
        let from = edge(cx);
        drag_to(cx, "workshop-surface-design-resize-right", from + point(px(100.), px(0.)));
        let wide = panel(cx);
        assert_eq!((wide.left(), wide.size.width), (docked.left(), docked.size.width + px(100.)));

        // One panel, so Design keeps Test's width.
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert_eq!(panel(cx).size.width, wide.size.width);
        let from = edge(cx);
        drag_to(cx, "workshop-surface-design-resize-right", from - point(px(600.), px(0.)));
        assert_eq!(panel(cx).size.width, px(240.), "no narrower than its contents need");
    }

    /// The edge lies over the property rows, which are buttons.
    #[test]
    fn the_inspectors_edge_resizes_anywhere_down_its_length() {
        let mut app = TestAppContext::single();
        let (_, _, cx) = open(&mut app);
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.run_until_parked();
        let panel =
            |cx: &mut VisualTestContext| cx.debug_bounds("workshop-surface-inspector-panel").expect("inspector");
        let none = gpui::Modifiers::none();
        let mut y = panel(cx).top() + px(40.);
        let mut dead = Vec::new();
        let row =
            |cx: &mut VisualTestContext| cx.debug_bounds("lss-inspector-name-height").expect("a property row").top();
        while y < panel(cx).bottom() - px(20.) {
            let before = panel(cx);
            let from = point(before.left() + px(3.), y);
            // A press on the edge is the edge's alone: it opens no property row under it.
            let unopened = row(cx);
            cx.simulate_click(from, none);
            cx.run_until_parked();
            assert_eq!(row(cx), unopened, "a row opened at {y:?}");
            // Alternate, to stay within the panel's least width.
            let by = if before.size.width > px(360.) {
                px(40.)
            } else {
                px(-40.)
            };
            drag(cx, from, from + point(by, px(0.)));
            if panel(cx).size.width != before.size.width - by {
                dead.push(y);
            }
            y += px(11.);
        }
        assert_eq!(dead, Vec::<Pixels>::new(), "heights where the drag did nothing");
    }

    #[test]
    fn a_pressed_panel_comes_to_the_front_and_the_arrangement_is_every_pages() {
        let mut app = TestAppContext::single();
        let (workshop, _, cx) = open(&mut app);
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.run_until_parked();
        let bounds = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).expect(id);
        let center = bounds(cx, "workshop-surface-workspace").center();
        drag_to(cx, "workshop-surface-right-drag", center);
        let over = bounds(cx, "workshop-surface-right-drag").center();
        drag_to(cx, "workshop-surface-left-drag", over);
        let front = |cx: &mut VisualTestContext| cx.update(|_, cx| Layout::of(cx).floating().pop());
        assert_eq!(front(cx), Some(PanelId::Design), "the dropped panel is in front");
        let inspector = bounds(cx, "workshop-surface-inspector-panel");
        cx.simulate_click(point(inspector.right() - px(4.), inspector.bottom() - px(20.)), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(front(cx), Some(PanelId::Inspector), "pressing raises");

        let at = bounds(cx, "workshop-surface-inspector-panel").origin;
        workshop.update(cx, |v, cx| v.select("slider", cx));
        cx.run_until_parked();
        assert_eq!(bounds(cx, "workshop-surface-inspector-panel").origin, at);
    }

    #[gpui::test]
    fn zooming_scales_the_stage_checkbox_only() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        let inspected_height = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                let inspection = inspector.read(cx).inspection();
                let root = inspection.parts.iter().find(|p| p.part.name() == "root").expect("root");
                root.rows.iter().find(|r| r.property == "height").expect("height").explanation.value.clone()
            })
        };
        assert!(cx.debug_bounds("workshop-surface-zoom").is_some(), "the Control stage offers zoom");
        let actual = cx.debug_bounds("workshop-surface-control").expect("control").size;
        let actual_height = inspected_height(cx);

        side.update(cx, |side, cx| side.zoom_to(2.0, cx));
        cx.run_until_parked();
        let zoomed = cx.debug_bounds("workshop-surface-control").expect("control").size;
        assert!((zoomed.height - actual.height * 2.0).abs() <= px(1.), "{actual:?} → {zoomed:?}");
        assert!(zoomed.width > actual.width * 1.5, "the label grows too: {actual:?} → {zoomed:?}");
        assert_eq!(inspected_height(cx), actual_height, "the inspector shows actual-size values");

        side.update(cx, |side, cx| side.choose_mode("dark", cx));
        cx.run_until_parked();
        let dark = cx.debug_bounds("workshop-surface-control").expect("control").size;
        assert_eq!(dark.height, zoomed.height, "a mode change keeps the zoom");

        side.update(cx, |side, cx| side.zoom_to(14.0, cx));
        cx.run_until_parked();
        let most = cx.debug_bounds("workshop-surface-control").expect("control").size;
        assert!((most.height - actual.height * 10.0).abs() <= px(1.), "zoom stops at 10×: {most:?}");

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-zoom").is_none(), "the matrix is not zoomed");
    }

    /// A page that gives the control a size gets resize handles; dragging one keeps the top-left still.
    #[test]
    fn resize_handles_size_the_control_and_keep_its_top_left() {
        let mut app = TestAppContext::single();
        let (page, cx) = crate::workshop::tests_support::open_surface(&mut app, "tree-view");
        let side = cx.update(|_, cx| page.read(cx).side());
        for handle in
            ["workshop-surface-resize-width", "workshop-surface-resize-height", "workshop-surface-resize-both"]
        {
            assert!(cx.debug_bounds(handle).is_some(), "{handle}");
        }
        let before = cx.debug_bounds("workshop-surface-control").expect("control");
        side.update(cx, |side, cx| {
            side.start_resize(true, true, point(px(0.), px(0.)));
            side.drag_resize(point(px(40.), px(-20.)), cx);
        });
        cx.run_until_parked();
        let after = cx.debug_bounds("workshop-surface-control").expect("control");
        assert_eq!(after.size, size(before.size.width + px(40.), before.size.height - px(20.)));
        assert_eq!(after.origin, before.origin, "the top-left stays");
    }

    /// The Table and ListBox pages fill the size dragged to (#397): the table's fill column and frame,
    /// the list's width (its height is its rows').
    #[test]
    fn resizable_pages_fill_the_size_dragged_to() {
        for (id, probe, height) in [
            ("paging-table", "table-column-1", true),
            ("scrolling-table", "table-column-1", true),
            ("listbox", "workshop-sdk-listbox", false),
        ] {
            let mut app = TestAppContext::single();
            let (page, cx) = crate::workshop::tests_support::open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            let handle = if height {
                "workshop-surface-resize-both"
            } else {
                "workshop-surface-resize-width"
            };
            assert!(cx.debug_bounds(handle).is_some(), "{id}: {handle}");
            let before = cx.debug_bounds(probe).expect(probe);
            let frame = |cx: &mut gpui::VisualTestContext| {
                let control = cx.debug_bounds("workshop-surface-control").expect("control");
                cx.update(|window, _| {
                    let scale = window.scale_factor();
                    let inside = control.scale(scale);
                    window
                        .painted_quads()
                        .iter()
                        .filter(|quad| {
                            inside.contains(&quad.bounds.origin)
                                && quad.bounds.size.width >= inside.size.width - gpui::ScaledPixels(2.)
                        })
                        .map(|quad| quad.bounds.size.height.0 / scale)
                        .fold(0., f32::max)
                })
            };
            let frame_before = frame(cx);
            side.update(cx, |side, cx| {
                side.start_resize(true, height, point(px(0.), px(0.)));
                side.drag_resize(point(px(40.), px(30.)), cx);
            });
            cx.run_until_parked();
            let after = cx.debug_bounds(probe).expect(probe);
            assert_eq!(after.size.width, before.size.width + px(40.), "{id} fills the width");
            if height {
                assert!(
                    (frame(cx) - frame_before - 30.).abs() < 1.,
                    "{id} fills the height: {frame_before} -> {}",
                    frame(cx)
                );
            }
        }
    }

    /// At a fractional zoom the layout rounds the scaled size; the control's top-left (and the rulers
    /// measured from it) must not move by the rounding while it is resized.
    #[test]
    fn resizing_at_a_fractional_zoom_never_moves_the_top_left() {
        let mut app = TestAppContext::single();
        let (page, cx) = crate::workshop::tests_support::open_surface(&mut app, "tree-view");
        let side = cx.update(|_, cx| page.read(cx).side());
        side.update(cx, |side, cx| side.zoom_to(1.5, cx));
        cx.run_until_parked();
        let start = cx.debug_bounds("workshop-surface-control").expect("control").origin;
        side.update(cx, |side, _| side.start_resize(true, true, point(px(0.), px(0.))));
        for step in 1..12 {
            let moved = step as f32 * 0.75;
            side.update(cx, |side, cx| side.drag_resize(point(px(moved), px(moved)), cx));
            cx.run_until_parked();
            let origin = cx.debug_bounds("workshop-surface-control").expect("control").origin;
            assert_eq!(origin, start, "step {step}");
        }
    }

    #[test]
    fn choosing_a_mode_rebinds_the_control_matrix_inspector_and_stage() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        // The worksheet opens in the app's mode; this test starts from light.
        side.update(cx, |side, cx| side.choose_mode("light", cx));
        cx.run_until_parked();
        let (mode, light_stage) = cx.update(|_, cx| side.read(cx).mode_and_stage());
        assert_eq!(mode, "light");
        assert!(light_stage.is_some(), "the stage paints the mode's subtle surface");

        // The light/dark switch is in the toolbar; turning it on binds dark.
        let (toolbar, corner) = (
            cx.debug_bounds("workshop-surface-toolbar").expect("toolbar"),
            cx.debug_bounds("workshop-surface-modes").expect("light/dark switch"),
        );
        assert!(corner.left() >= toolbar.left() && corner.right() <= toolbar.right(), "in the toolbar");
        assert!(corner.top() >= toolbar.top() && corner.bottom() <= toolbar.bottom(), "{corner:?} {toolbar:?}");
        // Horizontal. Sizes come from the look, so they're checked as relationships, not pixels.
        assert!(corner.size.width > corner.size.height, "horizontal: {corner:?}");
        // Light: the thumb rests at the left, so the sun is in the empty right end.
        let sun = cx.debug_bounds("workshop-surface-mode-sun").expect("sun");
        assert!(sun.size.height > px(0.) && sun.left() >= corner.center().x && sun.right() <= corner.right());
        let switch = cx.update(|_, cx| side.read(cx).mode_switch.clone()).expect("switch");
        assert!(!cx.update(|_, cx| *switch.read(cx).data()), "light: off");
        cx.simulate_click(corner.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| side.read(cx).mode_and_stage()).0, "dark", "the switch binds dark");
        // Dark: the thumb rests at the right, so the moon is in the empty left end.
        let moon = cx.debug_bounds("workshop-surface-mode-moon").expect("moon");
        assert!(moon.size.height > px(0.) && moon.right() <= corner.center().x && moon.left() >= corner.left());
        side.update(cx, |side, cx| side.choose_mode("light", cx));
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| *switch.read(cx).data()), "the switch follows the mode");

        side.update(cx, |side, cx| side.choose_mode("dark", cx));
        side.update(cx, |side, cx| side.toggle_state("checked", cx));
        cx.run_until_parked();
        let (mode, dark_stage) = cx.update(|_, cx| side.read(cx).mode_and_stage());
        assert_eq!(mode, "dark");
        assert_ne!(dark_stage, light_stage, "the stage follows the mode");
        assert_eq!(cx.update(|_, cx| inspector.read(cx).mode()), "dark");

        // :checked indicator background is the dark palette's, as the SDK's dark theme resolves it.
        let expected = {
            let dark = xgpui_luma::style::dark_theme();
            let key = dark.key_named("checkbox", &[], &["checked"]).expect("key");
            dark.resolve(&key).part(xgpui_luma::style::lss::PartId::new("indicator")).background()
        };
        let inspected = cx.update(|_, cx| {
            let inspection = inspector.read(cx).inspection();
            let part = inspection.parts.iter().find(|p| p.part.name() == "indicator").expect("part");
            let row = part.rows.iter().find(|r| r.property == "background").expect("row");
            match &row.explanation.value {
                Some(xgpui_luma::style::lss::Value::Color(c)) => Some(*c),
                _ => None,
            }
        });
        assert_eq!(inspected, expected);
        let (_, used) = cx.update(|_, cx| inspector.read(cx).palette_lines_used());
        let palette =
            xgpui_luma::style::sources().into_iter().find(|s| s.name.ends_with("palette.lss")).expect("palette");
        let (shared, dark_block) = palette.text.split_once("mode dark {").expect("a mode dark block");
        let in_block = |text: &str, line: &String| text.lines().any(|l| l.trim() == line);
        assert!(
            used.iter().any(|l| in_block(dark_block, l) && !in_block(shared, l)),
            "a line only the mode dark block has is used: {used:?}"
        );

        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix").is_some(), "the matrix draws in dark");
    }

    #[test]
    fn property_rows_are_one_line_with_the_expression_on_expand() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        assert!(cx.debug_bounds("lss-inspector-list-header").is_none(), "no column header");
        let bounds = |id: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(id).expect(id);
        // Names start at the same place whatever their length; rule lines end at the same place.
        let gap = bounds("lss-inspector-name-gap", cx);
        for id in ["lss-inspector-name-label_baseline_shift", "lss-inspector-name-indicator_scale"] {
            assert_eq!(bounds(id, cx).left(), gap.left(), "{id} starts with the other names");
        }
        assert_eq!(bounds("lss-inspector-rule-height", cx).right(), bounds("lss-inspector-rule-gap", cx).right());
        // One line each; the value sits between the name and the rule line.
        let (value, rule) = (bounds("lss-inspector-value-height", cx), bounds("lss-inspector-rule-height", cx));
        assert!(value.right() <= rule.left() && value.left() > gap.left(), "name · value · rule");
        assert!(cx.debug_bounds("lss-inspector-rules-height").is_none(), "details hidden until opened");
        // Opening a row shows its rules (each with its expression) right under it.
        inspector.update(cx, |inspector, cx| inspector.expand("root", "height", cx));
        cx.run_until_parked();
        let (name, rules) = (bounds("lss-inspector-name-height", cx), bounds("lss-inspector-rules-height", cx));
        // Only the property's doc comment, if any, comes between.
        assert!(rules.top() - name.bottom() < px(40.), "right under the row: {name:?} {rules:?}");
        // A literal shows no expression; a token reference shows it; the base rule has no selector.
        let summary = |part: &str, property: &'static str, cx: &mut VisualTestContext| {
            cx.update(|_, cx| inspector.read(cx).row_summary(part, property)).expect("row rendered")
        };
        // Expected text from the SDK theme, so changing a shipped value doesn't break this.
        let shown = |property: &str, kind: xgpui_luma::style::lss::Kind| {
            let theme = xgpui_luma::style::default_theme();
            let resolved = theme.resolve(&theme.key_named("checkbox", &[], &[]).expect("key"));
            xgpui_luma::style::lss::display_value(resolved.root().value(property), kind)
        };
        use xgpui_luma::style::lss::Kind;
        assert_eq!(
            summary("root", "indicator_scale", cx),
            (shown("indicator_scale", Kind::Number), String::new(), None)
        );
        assert_eq!(summary("root", "height", cx), (shown("height", Kind::Length), "indicator_size + 6".into(), None));

        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.toggle_state("checked", cx));
        inspector.update(cx, |inspector, cx| inspector.select_part("indicator", cx));
        cx.run_until_parked();
        let (_, expression, selector) = summary("indicator", "background", cx);
        assert_eq!(expression, "palette.state.selected.background");
        assert_eq!(selector.as_deref(), Some(":checked"), "a state rule shows its selector");
    }

    #[test]
    fn the_pane_chrome_follows_the_app_light_and_dark() {
        let mut app = TestAppContext::single();
        let (workshop, pane, cx) = open(&mut app);
        for mode in [xgpui_luma::theme::ThemeMode::Dark, xgpui_luma::theme::ThemeMode::Light] {
            workshop.update(cx, |v, cx| v.sync_theme(mode, cx));
            cx.run_until_parked();
            assert_eq!(cx.update(|_, cx| pane.read(cx).look_mode()), mode);
        }
    }

    /// Test/Design, the panels and their toggles are the Control view's; the State matrix has none.
    #[test]
    fn the_state_matrix_has_no_work_mode_or_panels() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let control_only = [
            "workshop-surface-work-mode",
            "workshop-surface-left-panel",
            "workshop-surface-right-panel",
            "workshop-surface-design-panel",
            "workshop-surface-inspector-panel",
        ];
        let tabs = cx.debug_bounds("workshop-surface-view-tabs").expect("view tabs");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        for id in control_only {
            assert!(cx.debug_bounds(id).is_none(), "{id} in the matrix");
        }
        assert_eq!(cx.debug_bounds("workshop-surface-view-tabs"), Some(tabs), "the view tabs stay put");
        assert!(cx.debug_bounds("workshop-surface-matrix").is_some());
    }

    #[test]
    fn the_state_matrix_scrolls_to_its_far_corner() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        cx.simulate_resize(size(px(700.), px(420.)));
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        let view = cx.debug_bounds("workshop-surface-stage").expect("stage");
        let matrix = cx.debug_bounds("workshop-surface-matrix").expect("matrix");
        assert!(matrix.right() > view.right() || matrix.bottom() > view.bottom(), "too big to show: {matrix:?}");
        cx.simulate_event(gpui::ScrollEvent {
            position: view.center(),
            delta: gpui::ScrollDelta::Pixels(point(px(-5000.), px(0.))),
            ..Default::default()
        });
        cx.simulate_event(gpui::ScrollEvent {
            position: view.center(),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-5000.))),
            ..Default::default()
        });
        cx.run_until_parked();
        let end = cx.debug_bounds("workshop-surface-matrix").expect("matrix");
        assert_eq!(cx.debug_bounds("workshop-surface-grid"), Some(view), "the grid stays behind all of it");
        assert!(end.right() <= view.right() + px(1.), "the last column: {end:?} in {view:?}");
        assert!(end.bottom() <= view.bottom() + px(1.), "the last row: {end:?} in {view:?}");
    }

    /// A page opens with its worksheet in the app's light or dark, and follows the app from there.
    #[test]
    fn the_worksheet_starts_in_and_follows_the_app_light_and_dark() {
        use xgpui_luma::theme::ThemeMode;
        let mut app = TestAppContext::single();
        let (workshop, pane, cx) = open(&mut app);
        let stage_mode = |cx: &mut VisualTestContext, pane: &Entity<SurfacePage>| {
            cx.update(|_, cx| pane.read(cx).side.read(cx).mode_and_stage().0)
        };
        workshop.update(cx, |v, cx| v.sync_theme(ThemeMode::Dark, cx));
        assert_eq!(stage_mode(cx, &pane), "dark", "follows the app");

        // The toolbar's choice stays through a sync that doesn't change the app's mode.
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.choose_mode("light", cx));
        workshop.update(cx, |v, cx| v.sync_theme(ThemeMode::Dark, cx));
        assert_eq!(stage_mode(cx, &pane), "light");

        // A page opened while the app is dark starts dark.
        workshop.update(cx, |v, cx| v.select("slider", cx));
        let opened = cx.update(|_, cx| match workshop.read(cx).samples.get("slider") {
            Some(Sample::Surface(page)) => page.clone(),
            _ => panic!("slider page"),
        });
        assert_eq!(stage_mode(cx, &opened), "dark");
    }

    #[test]
    fn picked_parts_each_get_an_accordion_section() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let (side, inspector) = cx.update(|_, cx| (pane.read(cx).side(), pane.read(cx).inspector()));
        assert!(cx.debug_bounds("style-inspector-part-root").is_some(), "root is picked at first");
        assert!(cx.debug_bounds("style-inspector-part-indicator").is_none());

        // Working on the checked state: indicator and glyph together, one section each.
        side.update(cx, |side, cx| side.toggle_state("checked", cx));
        inspector.update(cx, |inspector, cx| inspector.pick_parts(&["indicator", "glyph"], cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("style-inspector-part-root").is_none(), "root unpicked");
        assert!(cx.debug_bounds("style-inspector-row-indicator-background").is_some());
        assert!(cx.debug_bounds("style-inspector-row-glyph-foreground").is_some());
    }

    #[test]
    fn toggling_parts_turns_each_on_without_turning_others_off() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        // No modifier keys: Right moves to the next part, Space toggles it, as a plain click does.
        let picker = cx.update(|_, cx| inspector.read(cx).part_picker_focus(cx));
        cx.update(|window, cx| picker.focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("right space right space");
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| inspector.read(cx).picked()), [0, 1, 2], "root, indicator and glyph");
        assert!(cx.debug_bounds("style-inspector-row-indicator-background").is_some());
        assert!(cx.debug_bounds("style-inspector-row-glyph-foreground").is_some());
        // Toggling a picked part turns just that one off.
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| inspector.read(cx).picked()), [0, 1], "glyph off, the others stay");
    }

    #[test]
    fn design_states_sit_in_the_design_panel_and_wrap() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        cx.simulate_resize(size(px(1400.), px(900.)));
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        let states = cx.debug_bounds("workshop-surface-states").expect("state picker");
        let panel = cx.debug_bounds("workshop-surface-design-panel").expect("panel");
        assert!(states.left() >= panel.left() && states.right() <= panel.right());
        let none = cx.debug_bounds("workshop-surface-interaction-none").unwrap();
        let hover = cx.debug_bounds("workshop-surface-interaction-hover").unwrap();
        assert_eq!(none.top(), hover.top(), "states run across: {none:?} {hover:?}");
        for id in ["none", "hover", "pressed", "disabled"] {
            let item = match id {
                "none" => cx.debug_bounds("workshop-surface-interaction-none"),
                "hover" => cx.debug_bounds("workshop-surface-interaction-hover"),
                "pressed" => cx.debug_bounds("workshop-surface-interaction-pressed"),
                _ => cx.debug_bounds("workshop-surface-interaction-disabled"),
            };
            if let Some(item) = item {
                assert!(item.left() >= panel.left() && item.right() <= panel.right(), "{id}: {item:?}");
            }
        }

        // A section folds away its content.
        let section = cx.debug_bounds("workshop-surface-section-states").expect("section header");
        cx.simulate_click(section.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-interaction-hover").is_none());
    }

    #[test]
    fn checkbox_pane_offers_template_states_and_builds_matrix_axes_from_the_states() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        // `focused` and `invalid`: set by the template, used by no rule; a checkbox can't be invalid.
        assert_eq!(
            cx.update(|_, cx| side.read(cx).template_only_states()),
            [("focused".to_string(), true), ("invalid".to_string(), false)]
        );
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-states").is_some(), "Design mode: the state picker");
        let invalid = cx.debug_bounds("workshop-surface-state-invalid").expect("invalid switch");
        let key_before = cx.update(|_, cx| side.read(cx).key);
        cx.simulate_click(invalid.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| side.read(cx).key), key_before, "the :invalid switch is disabled");
        let (columns, rows) = cx.update(|_, cx| side.read(cx).matrix_labels());
        // The exclusive group (hover < pressed < disabled) is one axis; the rest combine.
        assert_eq!(columns, ["—", ":hover", ":pressed", ":disabled"]);
        assert_eq!(
            rows,
            [
                "base",
                ":focused",
                ":checked",
                ":focused:checked",
                ":invalid",
                ":focused:invalid",
                ":checked:invalid",
                ":focused:checked:invalid"
            ]
        );
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix").is_some(), "matrix renders every cell");
    }

    #[test]
    fn checkbox_key_tracks_focus_and_the_inspector_notes_no_rule_uses_it() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let checkbox = cx.update(|_, cx| side.read(cx).checkbox());
        cx.update(|window, cx| checkbox.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| side.read(cx).state_on("focused")), "tracks :focused");
        let note = cx.update(|_, cx| pane.read(cx).inspector().read(cx).unused_states_note(cx));
        // Fluent isolates the argument, so compare without its marks.
        assert_eq!(note.map(|n| n.replace(['\u{2068}', '\u{2069}'], "")).as_deref(), Some("no rule uses :focused"));
        assert_eq!(winner_states(&pane, "indicator", "background", cx), "", "focus changes no value");
    }

    #[test]
    fn checkbox_key_follows_the_control_until_a_state_is_pinned() {
        let mut app = TestAppContext::single();
        let (workshop, pane, cx) = open(&mut app);
        assert_eq!(winner_states(&pane, "indicator", "background", cx), "");

        let checkbox = cx.update(|_, cx| pane.read(cx).side().read(cx).checkbox());
        cx.update(|window, cx| checkbox.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        assert!(cx.update(|_, cx| pane.read(cx).side().read(cx).state_on("checked")), "follows :checked");
        assert_eq!(winner_states(&pane, "indicator", "background", cx), ":checked");

        // Pinning :disabled stops following; unchecking the control no longer changes the key.
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.toggle_state("disabled", cx));
        cx.run_until_parked();
        assert_eq!(winner_states(&pane, "indicator", "background", cx), ":disabled");
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        assert!(cx.update(|_, cx| pane.read(cx).side().read(cx).state_on("checked")), "pinned key keeps :checked");

        // Retained across navigation.
        workshop.update(cx, |v, cx| v.select("pager", cx));
        workshop.update(cx, |v, cx| v.select("checkbox", cx));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| pane.read(cx).side().read(cx).state_on("disabled")), "retained");
    }

    #[gpui::test]
    fn a_pinned_state_draws_until_tracking_resumes() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        assert_eq!(cx.update(|_, cx| side.read(cx).pinned()), None, "tracking: drawn as it is");

        // Pinning :focused draws the focus ring without keyboard focus, and keeps drawing it while
        // focus is elsewhere.
        side.update(cx, |side, cx| side.toggle_state("focused", cx));
        cx.run_until_parked();
        let focused = StateSet::new(["focused"]);
        assert_eq!(cx.update(|_, cx| side.read(cx).pinned()), Some(focused.clone()));
        let checkbox = cx.update(|_, cx| side.read(cx).checkbox());
        cx.update(|window, cx| checkbox.read(cx).focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.blur(cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| side.read(cx).pinned()), Some(focused), "focus moving away keeps the pin");

        // More pinned states combine; zooming keeps them.
        side.update(cx, |side, cx| side.toggle_state("checked", cx));
        side.update(cx, |side, cx| side.zoom_to(2.0, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| side.read(cx).pinned()), Some(StateSet::new(["checked", "focused"])));

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| side.read(cx).pinned()), None, "tracking again: drawn as it is");
    }

    #[gpui::test]
    fn events_use_the_inspector_height_and_scroll_without_focus() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        let events = cx.update(|_, cx| pane.read(cx).side.read(cx).events.clone());
        inspector.update(cx, |inspector, cx| inspector.show_events(cx));
        cx.run_until_parked();
        let panel = cx.debug_bounds("workshop-surface-events").unwrap();
        assert_eq!(panel.bottom(), cx.debug_bounds("style-inspector").unwrap().bottom());
        let text = |cx: &mut VisualTestContext| cx.debug_bounds("lss-inspector-event-text").unwrap();
        let placeholder_height = text(cx).size.height;
        events.update(cx, |events, cx| events.append_line(&"Long event description ".repeat(30), cx));
        cx.run_until_parked();
        assert!(text(cx).size.height > placeholder_height, "long events wrap within the inspector");
        events.update(cx, |events, cx| {
            for n in 0..100 {
                events.append_line(&format!("Activate {n}"), cx);
            }
        });
        cx.run_until_parked();
        let tail = text(cx);
        assert!(tail.top() < panel.top() && tail.bottom() <= panel.bottom());
        cx.simulate_event(gpui::ScrollEvent {
            position: panel.center(),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(100.))),
            ..Default::default()
        });
        cx.run_until_parked();
        let reading = text(cx).top();
        assert!(reading > tail.top());
        events.update(cx, |events, cx| events.append_line("Another event", cx));
        cx.run_until_parked();
        assert_eq!(text(cx).top(), reading, "new events should not interrupt reading");
    }

    #[gpui::test]
    fn test_is_live_and_design_draws_picked_states() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let checkbox = cx.update(|_, cx| side.read(cx).checkbox());
        let control = || "workshop-surface-control";
        let logged = |cx: &mut VisualTestContext| cx.update(|_, cx| side.read(cx).events.read(cx).count());

        // Test: live. Clicking checks the checkbox, the key follows and the event is logged.
        assert_eq!(cx.update(|_, cx| side.read(cx).work_mode()), WorkMode::Test);
        assert!(cx.debug_bounds("workshop-surface-live").is_some());
        assert!(cx.debug_bounds("workshop-surface-states").is_none());
        let at = cx.debug_bounds(control()).expect("control").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.update(|_, cx| *checkbox.read(cx).data()), "clicked in Test");
        assert!(cx.update(|_, cx| side.read(cx).state_on("checked")));
        let in_test = logged(cx);
        assert!(in_test > 0, "events logged in Test");
        let text = cx.update(|_, cx| side.read(cx).events.read(cx).text(cx));
        assert!(text.starts_with("[1] 0.000s "), "the first event is at 0s: {text}");
        assert!(
            text.lines().all(|l| l.split(' ').nth(1).is_some_and(|t| t.ends_with('s'))),
            "every line is timed: {text}"
        );

        let log = "workshop-surface-events";
        assert!(cx.debug_bounds(log).is_none(), "Properties leaves the log hidden");
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        inspector.update(cx, |inspector, cx| inspector.show_events(cx));
        cx.run_until_parked();
        let bounds = cx.debug_bounds(log).expect("Events shows the log");
        assert!(cx.debug_bounds("style-inspector").unwrap().contains(&bounds.center()));
        assert!(cx.debug_bounds("lss-inspector-attributes").is_none());
        assert_eq!(cx.update(|_, cx| side.read(cx).events_text(cx)), text);

        // Design: the picker shows, the checkbox ignores input and the log pauses.
        let at = cx.debug_bounds("workshop-surface-work-mode").expect("the Design toggle").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-states").is_some());
        assert!(cx.debug_bounds("workshop-surface-live").is_none());
        // Reaching for the toggle takes the pointer off the checkbox, which Test still logs.
        let on_switching = logged(cx);
        let at = cx.debug_bounds(control()).expect("control").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.update(|_, cx| *checkbox.read(cx).data()), "Design: the click is ignored");
        assert_eq!(logged(cx), on_switching, "Design: no new events");

        // The interaction items are separate toggles: click to turn on, again to turn off; None clears them.
        let click = |cx: &mut gpui::VisualTestContext, id: &'static str| {
            let at = cx.debug_bounds(id).expect("an interaction item").center();
            cx.simulate_click(at, gpui::Modifiers::none());
            cx.run_until_parked();
        };
        let on = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| ["hover", "pressed"].map(|name| side.read(cx).state_on(name)))
        };
        // Design keeps the :hover the Test click left; start from none.
        click(cx, "workshop-surface-interaction-none");
        click(cx, "workshop-surface-interaction-hover");
        assert_eq!(on(cx), [true, false]);
        click(cx, "workshop-surface-interaction-pressed");
        assert_eq!(on(cx), [true, true]);
        click(cx, "workshop-surface-interaction-hover");
        assert_eq!(on(cx), [false, true]);
        click(cx, "workshop-surface-interaction-none");
        assert_eq!(on(cx), [false, false]);
        click(cx, "workshop-surface-interaction-none");
        assert_eq!(cx.update(|_, cx| side.read(cx).interaction_selection(cx)), ["none"], "None stays lit");
        click(cx, "workshop-surface-interaction-pressed");
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("pressed") && !pinned.has("hover") && pinned.has("checked"), "{pinned:?}");

        // Back to Test drops the picks: the key is the checkbox as it is, drawn live.
        let at = cx.debug_bounds("workshop-surface-work-mode").expect("the Design toggle").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| side.read(cx).pinned()), None);
        assert!(!cx.update(|_, cx| side.read(cx).state_on("pressed")), "picks dropped");
        assert!(cx.update(|_, cx| side.read(cx).state_on("checked")), "follows the checkbox again");
    }

    #[gpui::test]
    fn matrix_labels_take_the_stage_modes_text_colors() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        // Text and muted text sit well apart from the stage background: darker on the light stage,
        // lighter on the dark one.
        for (mode, light) in [("light", true), ("dark", false)] {
            side.update(cx, |side, cx| side.choose_mode(mode, cx));
            cx.run_until_parked();
            let (_, background) = cx.update(|_, cx| side.read(cx).mode_and_stage());
            let background = background.expect("stage background");
            let (strong, muted) = cx.update(|_, cx| side.read(cx).stage_text_colors()).expect("stage text");
            for (name, color) in [("text", strong), ("muted", muted)] {
                let gap = if light {
                    background.l - color.l
                } else {
                    color.l - background.l
                };
                assert!(gap > 0.3, "{mode} {name} reads on the stage: {color:?} on {background:?}");
            }
            assert!(
                (strong.l - background.l).abs() > (muted.l - background.l).abs(),
                "{mode}: text is stronger than muted"
            );
        }
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix").is_some(), "the matrix draws in dark");
    }

    #[gpui::test]
    fn the_matrix_fits_its_labels_in_tight_rows_and_columns() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        let cell = |r: usize, c: usize, cx: &mut VisualTestContext| {
            let name: &'static str = Box::leak(format!("workshop-surface-matrix-cell-{r}-{c}").into_boxed_str());
            cx.debug_bounds(name).unwrap_or_else(|| panic!("cell {r},{c}"))
        };
        // The longest row label ends before the first state column starts.
        let longest = cx.debug_bounds("workshop-surface-matrix-label-:focused:checked:invalid").expect("label");
        let first = cell(7, 0, cx);
        assert!(longest.right() <= first.left(), "label clear of the cells: {longest:?} vs {first:?}");
        // Row labels are right-aligned: a short one ends where the longest does.
        let base = cx.debug_bounds("workshop-surface-matrix-label-base").expect("base label");
        assert!((base.right() - longest.right()).abs() <= px(1.), "right-aligned: {base:?} vs {longest:?}");
        // Rows a checkbox tall plus a little room, with a 2px gap; columns a cell wide with a 12px gap.
        let (a, b, c) = (cell(0, 0, cx), cell(1, 0, cx), cell(0, 1, cx));
        let checkbox = cx.debug_bounds("workshop-surface-matrix-control-0-0").expect("a drawn checkbox").size;
        let row = (checkbox.height + px(MATRIX_CELL_ROOM_Y)).max(px(MATRIX_ROW_HEIGHT)) + px(MATRIX_GAP_Y);
        assert_eq!(b.top() - a.top(), row, "row stride");
        // The localized description is wider than the column headings. Only the cell room and gap
        // should separate adjacent checkboxes, regardless of the translation's width.
        let column = checkbox.width + px(MATRIX_CELL_ROOM_X + MATRIX_GAP_X);
        assert_eq!(c.left() - a.left(), column, "column stride");
    }

    #[gpui::test]
    fn the_box_model_switch_hides_and_shows_the_diagrams() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        let diagram = "style-inspector-box-root";
        assert!(cx.debug_bounds(diagram).is_none(), "off by default");
        // Clicking the switch turns the diagrams on, and again turns them off.
        let switch = cx.debug_bounds("lss-inspector-box-model").expect("Box model switch");
        cx.simulate_click(switch.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds(diagram).is_some(), "on: a diagram");
        cx.simulate_click(switch.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds(diagram).is_none(), "off: no diagram");
        // Off holds when grouped by kind (the diagram's place is the Layout section); on brings it back.
        inspector.update(cx, |inspector, cx| inspector.choose_grouping("kind", cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds(diagram).is_none(), "off by kind too");
        inspector.update(cx, |inspector, cx| inspector.show_box_models(true, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds(diagram).is_some(), "on again");
    }

    #[gpui::test]
    fn rows_not_set_by_a_state_now_are_dimmed() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        inspector.update(cx, |inspector, cx| inspector.pick_parts(&["root", "indicator"], cx));
        cx.run_until_parked();
        let alpha = |part: &str, property: &'static str, cx: &mut VisualTestContext| {
            cx.update(|_, cx| inspector.read(cx).row_text_alpha(part, property)).expect("rendered row")
        };
        let base = alpha("indicator", "background", cx);
        assert!((0.8..1.0).contains(&base), "base text should remain readable, got {base}");
        side.update(cx, |side, cx| side.toggle_state("checked", cx));
        cx.run_until_parked();
        assert_eq!(alpha("indicator", "background", cx), 1.0, ":checked sets it");
        assert_eq!(alpha("root", "indicator_scale", cx), base, "no state rule sets it");
    }

    #[gpui::test]
    fn an_open_row_stacks_its_rules_above_its_reads() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        inspector.update(cx, |inspector, cx| inspector.expand("root", "focus_border", cx));
        cx.run_until_parked();
        let bounds = |id: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(id).expect(id);
        let (rules, reads) =
            (bounds("lss-inspector-rules-focus_border", cx), bounds("lss-inspector-reads-focus_border", cx));
        assert!(reads.top() >= rules.bottom(), "Reads under Rules: {rules:?} {reads:?}");
        assert_eq!(rules.left(), reads.left(), "both start at the same indent");
        assert_eq!(rules.size.width, reads.size.width, "both full width");
        // The rule's head and its expression are two lines.
        assert!(rules.size.height >= px(40.), "heading, rule head and expression lines: {rules:?}");
    }

    #[gpui::test]
    fn open_part_sections_resize_without_pointer_movement() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let inspector = cx.update(|_, cx| pane.read(cx).inspector());
        let height =
            |cx: &mut VisualTestContext| cx.debug_bounds("accordion-item-root").expect("root section").size.height;
        // Hiding the box models shortens the open root section in the same redraw, not on the next
        // pointer event (the accordion applies its measured height after the frame).
        inspector.update(cx, |inspector, cx| inspector.show_box_models(true, cx));
        cx.run_until_parked();
        let before = height(cx);
        inspector.update(cx, |inspector, cx| inspector.show_box_models(false, cx));
        cx.run_until_parked();
        let shorter = height(cx);
        assert!(shorter < before - px(40.), "shrinks at once: {before:?} → {shorter:?}");
        // Grouping by kind (a heading per category) makes it taller, also at once.
        inspector.update(cx, |inspector, cx| inspector.choose_grouping("kind", cx));
        cx.run_until_parked();
        let taller = height(cx);
        assert!(taller > shorter + px(20.), "grows at once: {shorter:?} → {taller:?}");
    }

    /// Pages that draw their control in a box of their own zoom that box with its contents.
    #[test]
    fn fixed_size_pages_zoom_their_box() {
        let pages = [
            ("sidebar", "workshop-sidebar-viewport"),
            ("textfield", "workshop-sdk-textfield-compare"),
            ("card", "workshop-sdk-card"),
            ("card", "workshop-card-body"),
            ("callout", "workshop-sdk-callout"),
            ("dialog", "workshop-sdk-dialog"),
            ("slide-panel", "workshop-sdk-slide-panel"),
            ("slide-panel", "slide-panel-shell"),
        ];
        let mut wrong = Vec::new();
        // The headings stretch with their boxes; their heights show the text zoomed once.
        let text = [("dialog", "workshop-dialog-heading"), ("slide-panel", "workshop-slide-heading")];
        for (id, selector) in pages.into_iter().chain(text) {
            let mut app = TestAppContext::single();
            let (page, cx) = crate::workshop::tests_support::open_surface(&mut app, id);
            let side = cx.update(|_, cx| page.read(cx).side());
            side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
            cx.run_until_parked();
            let actual = cx.debug_bounds(selector).expect(selector).size;
            side.update(cx, |side, cx| side.zoom_to(2., cx));
            cx.run_until_parked();
            let zoomed = cx.debug_bounds(selector).expect(selector).size;
            // Text wraps to whole lines, so allow a few pixels.
            let doubled = |zoomed: Pixels, actual: Pixels| (zoomed - actual * 2.).abs() <= px(4.);
            let heading = selector.ends_with("heading");
            if (!heading && !doubled(zoomed.width, actual.width)) || !doubled(zoomed.height, actual.height) {
                wrong.push(format!("{selector}: {actual:?} → {zoomed:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Menus, lists and toolbars zoom every part, live and in Design mode.
    #[test]
    fn menu_list_and_toolbar_pages_double_at_twice_the_zoom() {
        let mut wrong = Vec::new();
        for id in ["floating-menu", "listbox", "toolbar"] {
            for design in [false, true] {
                let mut app = TestAppContext::single();
                let (page, cx) = crate::workshop::tests_support::open_surface(&mut app, id);
                let side = cx.update(|_, cx| page.read(cx).side());
                if design {
                    side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
                }
                cx.run_until_parked();
                let actual = cx.debug_bounds("workshop-surface-control").expect("control").size;
                side.update(cx, |side, cx| side.zoom_to(2., cx));
                cx.run_until_parked();
                let zoomed = cx.debug_bounds("workshop-surface-control").expect("control").size;
                // Text widths don't scale to the exact pixel.
                let doubled = |zoomed: Pixels, actual: Pixels| (zoomed - actual * 2.).abs() <= actual * 0.03;
                if !doubled(zoomed.width, actual.width) || !doubled(zoomed.height, actual.height) {
                    wrong.push(format!("{id} design={design}: {actual:?} → {zoomed:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn zoom_labels_drop_trailing_zeros() {
        assert_eq!(zoom_label(1.), "1×");
        assert_eq!(zoom_label(2.5), "2.5×");
        assert_eq!(zoom_label(1.648_72), "1.65×");
        assert_eq!(zoom_label(10.), "10×");
    }

    #[test]
    fn the_control_stage_zooms_with_ctrl_wheel_and_pinch_and_leaves_the_live_control_its_input() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let view = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                let side = side.read(cx);
                (side.zoom, side.pan, side.zoom_slider.read(cx).value())
            })
        };
        let stage = cx.debug_bounds("workshop-surface-stage").expect("stage");
        let center = stage.center();
        let close = |a: Pixels, b: f32| (f32::from(a) - b).abs() < 0.5;
        let control_center = |cx: &mut VisualTestContext| cx.debug_bounds("workshop-surface-control").unwrap().center();
        let same = |a: Point<Pixels>, b: Point<Pixels>| close(a.x, f32::from(b.x)) && close(a.y, f32::from(b.y));

        let wheel = |cx: &mut VisualTestContext, position: Point<Pixels>, modifiers: gpui::Modifiers| {
            cx.simulate_event(ScrollEvent {
                position,
                delta: gpui::ScrollDelta::Pixels(point(px(0.), px(100.))),
                modifiers,
                ..Default::default()
            });
            cx.run_until_parked();
        };
        let zoom_key = cx.update(|_, cx| gpui::Modifiers::secondary_key(cx));

        // In Test mode a plain wheel over the live checkbox is the checkbox's: no zoom, no pan; a press
        // on it is a click, not the start of a pan.
        let on_control = control_center(cx);
        wheel(cx, on_control, gpui::Modifiers::none());
        assert_eq!(view(cx), (1., Point::default(), 1.), "the wheel over the live control is the control's");
        cx.simulate_mouse_down(on_control, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(on_control + point(px(40.), px(0.)), MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(on_control + point(px(40.), px(0.)), MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(view(cx).1, Point::default(), "a drag from the live control doesn't pan");

        // A plain wheel on the empty stage pans like scrolling a page; Shift pans sideways.
        let off_control = center + point(px(120.), px(40.));
        wheel(cx, off_control, gpui::Modifiers::none());
        assert_eq!(view(cx).0, 1., "a plain wheel never zooms");
        assert!(close(view(cx).1.y, 100.) && close(view(cx).1.x, 0.), "wheel pans: {:?}", view(cx).1);
        wheel(cx, off_control, gpui::Modifiers::shift());
        assert!(close(view(cx).1.x, 100.) && close(view(cx).1.y, 100.), "Shift pans sideways: {:?}", view(cx).1);
        side.update(cx, |side, cx| side.reset_view(cx));
        cx.run_until_parked();

        // Ctrl+wheel (Cmd on macOS) zooms in about the checkbox's own center, wherever the pointer is
        // (over the control too): the checkbox stays put. The slider follows.
        let before = control_center(cx);
        wheel(cx, off_control, zoom_key);
        let (zoom, pan, slider) = view(cx);
        assert!((zoom - 0.5f32.exp()).abs() < 0.01, "Ctrl+wheel zooms in: {zoom}");
        assert_eq!(pan, Point::default(), "zoom never pans");
        assert!(same(control_center(cx), before), "the checkbox stays put: {before:?}");
        assert!(slider > 1.4, "the slider follows: {slider}");

        // A drag on the empty stage pans the checkbox with the pointer.
        let start = stage.origin + point(px(30.), stage.size.height - px(30.));
        cx.simulate_mouse_down(start, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(start + point(px(40.), px(-20.)), MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(start + point(px(40.), px(-20.)), MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        let (_, panned, _) = view(cx);
        assert!(close(panned.x, 40.) && close(panned.y, -20.), "drag pans: {panned:?}");

        // A pinch off to the side zooms the panned checkbox where it is.
        let before = control_center(cx);
        cx.simulate_event(PinchEvent { position: center - point(px(100.), px(0.)), delta: 0.5, ..Default::default() });
        cx.run_until_parked();
        let (pinched, pan, _) = view(cx);
        assert!((pinched - zoom * 1.5).abs() < 0.01, "pinch zooms: {pinched}");
        assert_eq!(pan, panned, "pinch never pans");
        assert!(same(control_center(cx), before), "the panned checkbox stays put: {before:?}");

        // A long drag can't take the checkbox off the stage: it stops with the checkbox's edge on the
        // stage's. The panels are closed, so the whole stage takes the pointer.
        for id in ["workshop-surface-right-close", "workshop-surface-left-close"] {
            let close_button = cx.debug_bounds(id).expect(id).center();
            cx.simulate_click(close_button, gpui::Modifiers::none());
            cx.run_until_parked();
        }
        let start = stage.origin + point(px(30.), stage.size.height - px(30.));
        let end = point(stage.right() - px(30.), start.y);
        cx.simulate_mouse_down(start, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(end, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(end, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        let control = cx.debug_bounds("workshop-surface-control").expect("control");
        assert!(control.right() <= stage.right() + px(0.5), "stays on the stage: {control:?} in {stage:?}");
        assert!(control.right() >= stage.right() - px(1.), "and reaches its edge: {control:?} in {stage:?}");

        // Back to actual size, recentered.
        side.update(cx, |side, cx| side.reset_view(cx));
        cx.run_until_parked();
        let (zoom, pan, slider) = view(cx);
        assert_eq!((zoom, pan, slider), (1., Point::default(), 1.), "back to actual size");

        // In Design mode the control ignores input, so a drag from it pans.
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.run_until_parked();
        let on_control = control_center(cx);
        cx.simulate_mouse_down(on_control, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(on_control + point(px(40.), px(0.)), MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(on_control + point(px(40.), px(0.)), MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(close(view(cx).1.x, 40.), "Design: a drag from the control pans: {:?}", view(cx).1);

        // The wheel never zooms the State matrix.
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        cx.simulate_event(ScrollEvent {
            position: center,
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(100.))),
            ..Default::default()
        });
        cx.run_until_parked();
        assert_eq!(view(cx).0, 1., "the matrix is not zoomed");
    }

    #[test]
    fn the_bounding_box_runs_dashed_lines_across_the_stage_with_outward_corners() {
        let stage = Bounds::new(point(px(0.), px(0.)), gpui::size(px(200.), px(100.)));
        let control = Bounds::new(point(px(80.), px(40.)), gpui::size(px(40.), px(20.)));
        let rects = bounding_box_rects(stage, control);
        let inside = |r: &Bounds<Pixels>| {
            r.left() >= stage.left() - px(BOX_CORNER_ARM)
                && r.right() <= stage.right() + px(BOX_CORNER_ARM)
                && r.top() >= stage.top() - px(BOX_CORNER_ARM)
                && r.bottom() <= stage.bottom() + px(BOX_CORNER_ARM)
        };
        assert!(rects.iter().all(inside), "everything is on the stage");
        // Dashes: vertical lines just outside the left and right edges, the stage's full height.
        let at_x = |x: f32| -> Vec<&Bounds<Pixels>> {
            rects.iter().filter(|r| r.left() == px(x) && r.size.width == px(BOX_LINE)).collect()
        };
        for x in [79., 120.] {
            let dashes = at_x(x);
            assert_eq!(dashes.first().map(|d| d.top()), Some(px(0.)), "from the stage's top at {x}");
            assert_eq!(dashes.last().map(|d| d.bottom()), Some(px(100.)), "to its bottom at {x}");
            assert!(dashes.iter().all(|d| d.size.height <= px(BOX_DASH)), "dashed at {x}");
        }
        // Horizontal lines just outside the top and bottom edges, the stage's full width.
        for y in [39., 60.] {
            let dashes: Vec<_> = rects.iter().filter(|r| r.top() == px(y) && r.size.height == px(BOX_LINE)).collect();
            assert_eq!(dashes.first().map(|d| d.left()), Some(px(0.)), "from the stage's left at {y}");
            assert_eq!(dashes.last().map(|d| d.right()), Some(px(200.)), "to its right at {y}");
        }
        // Corners: solid angles, thicker than the lines, with arms pointing away from the control. The
        // top-left one's horizontal arm ends at the left line and runs left; its vertical arm runs up.
        let corners: Vec<_> = rects.iter().filter(|r| r.size.width.max(r.size.height) == px(BOX_CORNER_ARM)).collect();
        assert_eq!(corners.len(), 8, "two arms at each of four corners");
        assert!(
            corners
                .iter()
                .any(|r| r.right() == px(80.) && r.left() == px(48.) && r.size.height == px(BOX_CORNER_THICKNESS))
        );
        assert!(
            corners
                .iter()
                .any(|r| r.bottom() == px(40.) && r.top() == px(8.) && r.size.width == px(BOX_CORNER_THICKNESS))
        );
        // The bottom-right one's arms run right and down from the right and bottom lines.
        assert!(corners.iter().any(|r| r.left() == px(120.) && r.right() == px(152.)));
        assert!(corners.iter().any(|r| r.top() == px(60.) && r.bottom() == px(92.)));
    }

    #[test]
    fn the_control_stage_measures_the_checkbox_for_its_bounding_box() {
        let mut app = TestAppContext::single();
        let (_, pane, cx) = open(&mut app);
        let side = cx.update(|_, cx| pane.read(cx).side());
        let control = cx.debug_bounds("workshop-surface-control").expect("control");
        let measured = cx.update(|_, cx| side.read(cx).control_bounds.get());
        assert_eq!(measured, Some(control), "the box follows the checkbox");
        side.update(cx, |side, cx| side.zoom_to(3., cx));
        cx.run_until_parked();
        let zoomed = cx.debug_bounds("workshop-surface-control").expect("control");
        assert_eq!(cx.update(|_, cx| side.read(cx).control_bounds.get()), Some(zoomed), "and its zoom");
    }
}

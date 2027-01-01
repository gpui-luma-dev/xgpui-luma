//! The Workshop's panels, layered over the worksheet as bwlab's are: each is a card that drags by its
//! header or grip, comes to the front when pressed, docks at either side (beside the other if both are
//! there) or floats where it is dropped, collapses to its header, and closes. The Inspector is always the
//! worksheet's full height, so it moves only sideways, and the side edges of either panel resize its width. The arrangement is the app's, so every control's page shows the same one.
//!
//! [`Layout`] is the arrangement as plain data. [`Panels`] is one page's panels: their header controls
//! (the app's SDK buttons and toggles), gestures and layers. The page, a [`PanelHost`], supplies each
//! panel's title and content.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, DragMoveEvent, Entity, Global, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, Size, WeakEntity, div, point, prelude::*, px,
};
use lucide_svg_static::Icon;
use xgpui_luma::controls::button::Button;
use xgpui_luma::controls::toggle::{self, Toggle, ToggleData};
use xgpui_luma::controls::tooltip::Tooltip;
use xgpui_luma::infra::ElementExt;
use xgpui_luma::infra::attachments::TooltipEntityExt;
use xgpui_luma::infra::icon::lucide_icon;
use xgpui_luma::prelude::HasPresenter;
use xgpui_luma_l10n::{L10nExt, Message};

use super::pane_type;
use crate::language::{self, Named, messages::*};
use crate::theme::{ColorVizLookExt, Look};

const DESIGN_WIDTH: f32 = 280.;
const INSPECTOR_WIDTH: f32 = 340.;
const MIN_DESIGN_WIDTH: f32 = 240.;
const MIN_INSPECTOR_WIDTH: f32 = 300.;
/// The space between a panel and the worksheet's edges, and between stacked panels.
pub(super) const PANEL_MARGIN: f32 = 10.;
pub(super) const PANEL_RADIUS: f32 = 8.;
const HEADER_HEIGHT: f32 = 30.;
/// A panel dropped with the pointer this close to a side docks there.
const DOCK_ZONE: f32 = 120.;
/// How far an arrow key on the grip moves a panel.
const NUDGE: f32 = 16.;
/// The width of the Inspector's draggable edges.
const RESIZE_EDGE: f32 = 5.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PanelId {
    Design,
    Inspector,
}

impl PanelId {
    pub(super) const ALL: [Self; 2] = [Self::Design, Self::Inspector];

    /// The part of element ids naming the panel, by the side it starts on.
    fn key(self) -> &'static str {
        match self {
            Self::Design => "left",
            Self::Inspector => "right",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Design => Self::Inspector,
            Self::Inspector => Self::Design,
        }
    }

    /// The Inspector is always the worksheet's full height, so it moves only sideways.
    fn full_height(self) -> bool {
        self == Self::Inspector
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    Docked(Side),
    /// The corner on the worksheet.
    Float(Point<Pixels>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PanelState {
    pub place: Place,
    pub collapsed: bool,
    pub hidden: bool,
}

impl PanelState {
    fn docked(side: Side) -> Self {
        Self { place: Place::Docked(side), collapsed: false, hidden: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Layout {
    design: PanelState,
    inspector: PanelState,
    /// The panel drawn over the other where floating panels overlap.
    front: PanelId,
    /// The panel nearest the edge where both are docked on one side.
    outer: PanelId,
    design_width: Pixels,
    inspector_width: Pixels,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            design: PanelState::docked(Side::Left),
            inspector: PanelState::docked(Side::Right),
            front: PanelId::Inspector,
            outer: PanelId::Design,
            design_width: px(DESIGN_WIDTH),
            inspector_width: px(INSPECTOR_WIDTH),
        }
    }
}

impl Global for Layout {}

impl Layout {
    pub(super) fn of(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    /// Edit the app's arrangement; pages observing it redraw only if it changed.
    pub(super) fn change(cx: &mut App, edit: impl FnOnce(&mut Self)) {
        let mut layout = Self::of(cx);
        let before = layout;
        edit(&mut layout);
        if layout != before {
            cx.set_global(layout);
        }
    }

    pub(super) fn panel(&self, id: PanelId) -> PanelState {
        match id {
            PanelId::Design => self.design,
            PanelId::Inspector => self.inspector,
        }
    }

    pub(super) fn panel_mut(&mut self, id: PanelId) -> &mut PanelState {
        match id {
            PanelId::Design => &mut self.design,
            PanelId::Inspector => &mut self.inspector,
        }
    }

    pub(super) fn width(&self, id: PanelId) -> Pixels {
        match id {
            PanelId::Design => self.design_width,
            PanelId::Inspector => self.inspector_width,
        }
    }

    /// Resize `id`, as far as `room` allows.
    pub(super) fn set_width(&mut self, id: PanelId, width: Pixels, room: Pixels) {
        let (held, least) = match id {
            PanelId::Design => (&mut self.design_width, MIN_DESIGN_WIDTH),
            PanelId::Inspector => (&mut self.inspector_width, MIN_INSPECTOR_WIDTH),
        };
        *held = width.min(room).max(px(least));
    }

    pub(super) fn raise(&mut self, id: PanelId) {
        self.front = id;
    }

    /// Float `id` with its corner `at`.
    pub(super) fn float(&mut self, id: PanelId, at: Point<Pixels>) {
        self.panel_mut(id).place = Place::Float(at);
        self.front = id;
    }

    /// Dock `id` at `side`, outside or inside the other if that one is there.
    pub(super) fn dock(&mut self, id: PanelId, side: Side, outer: bool) {
        self.panel_mut(id).place = Place::Docked(side);
        self.outer = if outer { id } else { id.other() };
    }

    /// The open panels docked at `side`, nearest the edge first.
    pub(super) fn column(&self, side: Side) -> Vec<PanelId> {
        let mut ids: Vec<_> = PanelId::ALL
            .into_iter()
            .filter(|&id| !self.panel(id).hidden && self.panel(id).place == Place::Docked(side))
            .collect();
        ids.sort_by_key(|&id| id != self.outer);
        ids
    }

    /// The open floating panels, back to front.
    pub(super) fn floating(&self) -> Vec<PanelId> {
        let mut ids: Vec<_> = PanelId::ALL
            .into_iter()
            .filter(|&id| !self.panel(id).hidden && matches!(self.panel(id).place, Place::Float(_)))
            .collect();
        ids.sort_by_key(|&id| id == self.front);
        ids
    }
}

/// What a header drag carries: which panel is moving.
struct PanelDrag(PanelId);

/// What dragging one of the Inspector's side edges carries.
struct PanelResize;

/// A ghost toggle in the look: no frame, an accent tint while selected. `changed` hears the user.
#[allow(clippy::too_many_arguments)]
fn ghost_toggle<M: 'static>(
    id: String,
    look: &Look,
    selected: bool,
    label: fn() -> Message<'static>,
    tinted: bool,
    content: impl Fn(bool, gpui::Hsla, &App) -> AnyElement + Send + Sync + 'static,
    changed: impl Fn(bool, &mut App) + 'static,
    cx: &mut Context<M>,
) -> Toggle {
    let tint = look.clone();
    let selector = id.clone();
    let template = look.ghost_button_template::<ToggleData>().with_modifier(move |root, model| {
        let colors = tint.colors();
        let fill = if model.state.pressed {
            colors.accent.opacity(0.28)
        } else if model.state.hovered {
            colors.accent.opacity(0.2)
        } else if model.data.selected && tinted {
            colors.accent.opacity(0.13)
        } else {
            gpui::transparent_black()
        };
        let selector = selector.clone();
        root.debug_selector(move || selector).bg(fill)
    });
    let colors_of = look.clone();
    toggle::new(id)
        .template(Arc::new(template))
        .compact()
        .with_data(selected)
        .aria_label(language::text(label))
        .content(move |face, cx| {
            let colors = colors_of.colors();
            let color = if face.data.selected && tinted {
                colors.accent
            } else {
                colors.muted
            };
            content(face.data.selected, color, cx)
        })
        .on_value_changed(cx, move |_, value, cx| {
            changed(value, cx);
            cx.notify();
        })
        .spawn(cx)
}

/// A top-row toggle that shows or hides one panel. The filled strip marks the side it starts on,
/// including in right-to-left locales.
fn panel_toggle<M: 'static>(id: PanelId, look: &Look, cx: &mut Context<M>) -> Toggle {
    let label: fn() -> Message<'static> = match id {
        PanelId::Design => msg_wsc_left_panel,
        PanelId::Inspector => msg_wsc_right_panel,
    };
    ghost_toggle(
        format!("workshop-surface-{}-panel", id.key()),
        look,
        !Layout::of(cx).panel(id).hidden,
        label,
        true,
        move |shown, color, _| {
            div()
                .relative()
                .w(px(19.))
                .h(px(15.))
                .rounded(px(3.))
                .border_1()
                .border_color(color)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .w(px(5.))
                        .map(|strip| match id {
                            PanelId::Design => strip.left_0(),
                            PanelId::Inspector => strip.right_0(),
                        })
                        .when(shown, |strip| strip.bg(color))
                        .when(!shown, |strip| {
                            strip.border_color(color).map(|strip| match id {
                                PanelId::Design => strip.border_r_1(),
                                PanelId::Inspector => strip.border_l_1(),
                            })
                        }),
                )
                .into_any_element()
        },
        move |shown, cx| Layout::change(cx, |layout| layout.panel_mut(id).hidden = !shown),
        cx,
    )
    .tooltip(Tooltip::new(label()).theme(look.tooltip_theme()), cx)
}

/// The header of a section inside the Design panel: its data is whether the section is open.
pub(super) fn section_toggle<M: 'static>(
    id: &'static str,
    label: fn() -> Message<'static>,
    look: &Look,
    cx: &mut Context<M>,
) -> Toggle {
    ghost_toggle(
        id.into(),
        look,
        true,
        label,
        false,
        move |open, color, cx| {
            let chevron = if open { Icon::ChevronDown } else { Icon::ChevronRight };
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(color)
                .font_weight(pane_type::LABEL_WEIGHT)
                .child(lucide_icon(chevron, color, 12.))
                .child(cx.tr_message(label()).to_uppercase())
                .into_any_element()
        },
        |_, _| {},
        cx,
    )
}

/// A page the panels float over.
pub(super) trait PanelHost: Sized + 'static {
    fn panels(&self) -> &Panels;
    fn panels_mut(&mut self) -> &mut Panels;
    fn look(&self) -> &Arc<Look>;
    fn panel_title(&self, id: PanelId) -> AnyElement;
    fn panel_content(&self, id: PanelId, cx: &App) -> AnyElement;
    /// What the panels keep clear of: the rulers along the top and left, and the toolbar's height.
    fn panel_surround(&self) -> (Pixels, Pixels);
}

/// One panel's controls on a page, and where the page last drew it.
struct PanelControls {
    id: PanelId,
    /// The top row's show/hide toggle.
    shown: Toggle,
    grip: Entity<Button>,
    collapse: Toggle,
    close: Entity<Button>,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl PanelControls {
    fn new<M: PanelHost>(id: PanelId, look: &Look, cx: &mut Context<M>) -> Self {
        let key = id.key();
        let state = Layout::of(cx).panel(id);
        let collapse = ghost_toggle(
            format!("workshop-surface-{key}-collapse"),
            look,
            state.collapsed,
            msg_wsc_panel_collapse,
            false,
            |collapsed, color, _| {
                let chevron = if collapsed { Icon::ChevronDown } else { Icon::ChevronUp };
                lucide_icon(chevron, color, 14.).into_any_element()
            },
            move |collapsed, cx| Layout::change(cx, |layout| layout.panel_mut(id).collapsed = collapsed),
            cx,
        )
        .tooltip(Tooltip::new(msg_wsc_panel_collapse()).theme(look.tooltip_theme()), cx);
        let close_id = format!("workshop-surface-{key}-close");
        let close = look
            .button(close_id.clone())
            .template(Arc::new(look.ghost_button_template::<()>()))
            .compact()
            .with_template_modifier(move |root, _| {
                let id = close_id.clone();
                root.debug_selector(move || id)
            })
            .content(|face, _| lucide_icon(Icon::X, face.foreground(), 14.))
            .on_activate(cx, move |_: &mut M, cx| {
                Layout::change(cx, |layout| layout.panel_mut(id).hidden = true);
            })
            .spawn(cx)
            .named(language::text(msg_wsc_panel_close), cx);
        let grip = grip(id, look, cx.weak_entity(), cx);
        let shown = panel_toggle(id, look, cx);
        Self { id, shown, grip, collapse, close, bounds: Rc::default() }
    }

    /// Show the arrangement's state on the toggles.
    fn sync(&self, layout: &Layout, cx: &mut App) {
        let state = layout.panel(self.id);
        for (toggle, on) in [(&self.shown, !state.hidden), (&self.collapse, state.collapsed)] {
            toggle.update(cx, |toggle, cx| toggle.set_data(on, cx));
        }
    }

    /// The header: the grip and title, which drag the panel, then collapse and close.
    fn header<M: PanelHost>(&self, title: impl IntoElement, look: &Look, cx: &mut Context<M>) -> AnyElement {
        let chrome = look.chrome();
        let id = self.id;
        let state = Layout::of(cx).panel(id);
        let selector = format!("workshop-surface-{}-header", id.key());
        let handle = format!("workshop-surface-{}-drag", id.key());
        div()
            .debug_selector(move || selector)
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(4.))
            .bg(chrome.panel_background)
            // The frame doesn't clip to its corners; the header rounds its own, inside the border. Alone
            // (collapsed) it is the whole panel: all four corners, and no line under it.
            .map(|header| {
                if state.collapsed {
                    header.rounded(px(PANEL_RADIUS - 1.))
                } else {
                    header.rounded_t(px(PANEL_RADIUS - 1.)).border_b_1().border_color(chrome.border)
                }
            })
            .child(self.grip.clone())
            .child(
                div()
                    .id(handle.clone())
                    .debug_selector(move || handle.clone())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .font_weight(pane_type::LABEL_WEIGHT)
                    .child(div().truncate().child(title))
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, _| {
                            this.panels_mut().press(id, event.position)
                        }),
                    )
                    .on_drag(PanelDrag(id), |_, _, _, cx| cx.new(|_| gpui::Empty)),
            )
            .child(self.collapse.clone())
            .child(self.close.clone())
            .into_any_element()
    }
}

/// The move handle: an SDK button that drags its panel and moves it with the arrow keys.
fn grip<M: PanelHost>(id: PanelId, look: &Look, host: WeakEntity<M>, cx: &mut Context<M>) -> Entity<Button> {
    let element = format!("workshop-surface-{}-grip", id.key());
    let selector = element.clone();
    let muted = look.chrome().muted_text;
    look.button(element)
        .template(Arc::new(look.ghost_button_template::<()>()))
        .compact()
        .content(move |_, _| lucide_icon(Icon::GripVertical, muted, 14.))
        .with_template_modifier(move |root, _| {
            let (press, nudge, selector) = (host.clone(), host.clone(), selector.clone());
            root.debug_selector(move || selector)
                .cursor_grab()
                // Capture: the button's own press handler stops the event from going further.
                .capture_any_mouse_down(move |event: &MouseDownEvent, _, cx| {
                    if event.button == MouseButton::Left {
                        let _ = press.update(cx, |host, _| host.panels_mut().press(id, event.position));
                    }
                })
                .on_key_down(move |event: &KeyDownEvent, _, cx| {
                    let by = match event.keystroke.key.as_str() {
                        "left" => point(px(-NUDGE), px(0.)),
                        "right" => point(px(NUDGE), px(0.)),
                        "up" => point(px(0.), px(-NUDGE)),
                        "down" => point(px(0.), px(NUDGE)),
                        _ => return,
                    };
                    let _ = nudge.update(cx, |host, cx| nudge_panel(host, id, by, cx));
                    cx.stop_propagation();
                })
                .on_drag(PanelDrag(id), |_, _, _, cx| cx.new(|_| gpui::Empty))
        })
        .spawn(cx)
        .named(language::text(msg_wsc_panel_move), cx)
}

/// A panel's side edge being dragged: which, and the pointer, width and left edge at the press.
#[derive(Clone, Copy)]
struct EdgeResize {
    id: PanelId,
    left_edge: bool,
    from: Pixels,
    width: Pixels,
    left: Pixels,
}

/// One page's panels.
pub(super) struct Panels {
    design: PanelControls,
    inspector: PanelControls,
    /// The panel being dragged and where the pointer is.
    drag: Option<(PanelId, Point<Pixels>)>,
    /// Where in the dragged panel it was pressed.
    grab: Point<Pixels>,
    resize: Option<EdgeResize>,
    /// The worksheet at the last paint, to keep a dragged panel on it.
    body: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Panels {
    pub(super) fn new<M: PanelHost>(look: &Look, cx: &mut Context<M>) -> Self {
        // The arrangement is the app's: another page may have changed it.
        cx.observe_global::<Layout>(|host: &mut M, cx| {
            host.panels().sync(cx);
            cx.notify();
        })
        .detach();
        Self {
            design: PanelControls::new(PanelId::Design, look, cx),
            inspector: PanelControls::new(PanelId::Inspector, look, cx),
            drag: None,
            grab: Point::default(),
            resize: None,
            body: Rc::default(),
        }
    }

    /// The top row's toggle that shows or hides `id`.
    pub(super) fn toggle(&self, id: PanelId) -> Toggle {
        self.controls(id).shown.clone()
    }

    fn controls(&self, id: PanelId) -> &PanelControls {
        match id {
            PanelId::Design => &self.design,
            PanelId::Inspector => &self.inspector,
        }
    }

    /// Show the app's arrangement on this page's toggles.
    fn sync(&self, cx: &mut App) {
        let layout = Layout::of(cx);
        self.design.sync(&layout, cx);
        self.inspector.sync(&layout, cx);
    }

    fn press(&mut self, id: PanelId, pointer: Point<Pixels>) {
        if let Some(bounds) = self.controls(id).bounds.get() {
            self.grab = pointer - bounds.origin;
        }
    }

    /// Where dropping the dragged panel now would dock it: the side, and whether nearer the edge than
    /// the other panel.
    fn dock_target(&self, id: PanelId, pointer: Point<Pixels>) -> Option<(Side, bool)> {
        let body = self.body.get()?;
        let side = if pointer.x < body.left() + px(DOCK_ZONE) {
            Side::Left
        } else if pointer.x > body.right() - px(DOCK_ZONE) {
            Side::Right
        } else {
            return None;
        };
        let outer = self.controls(id.other()).bounds.get().is_none_or(|bounds| match side {
            Side::Left => pointer.x < bounds.center().x,
            Side::Right => pointer.x > bounds.center().x,
        });
        Some((side, outer))
    }
}

/// `root`, the worksheet, hearing the panels' drags and measuring itself for them.
pub(super) fn panel_gestures<M: PanelHost>(root: gpui::Div, cx: &mut Context<M>) -> gpui::Div {
    let host = cx.entity();
    let body = cx.entity();
    root.on_drag_move(cx.listener(|host: &mut M, event: &DragMoveEvent<PanelResize>, _, cx| {
        drag_panel_edge(host, event.event.position, cx);
    }))
    .on_drag_move(cx.listener(|host: &mut M, event: &DragMoveEvent<PanelDrag>, _, cx| {
        let id = event.drag(cx).0;
        host.panels_mut().drag = Some((id, event.event.position));
        cx.notify();
    }))
    // Heard wherever the release lands: over a panel, the toolbar or off the worksheet.
    .child(
        gpui::canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        host.update(cx, |host, cx| drop_panel(host, event.position, cx));
                    }
                });
            },
        )
        .absolute(),
    )
    .on_prepaint(move |bounds, _, cx| body.read(cx).panels().body.set(Some(bounds)))
}

/// `at`, kept on a worksheet of `size` so that `id`'s header can be reached; `top` is where the full
/// height panel stays.
fn on_worksheet(id: PanelId, width: Pixels, at: Point<Pixels>, size: Size<Pixels>, top: Pixels) -> Point<Pixels> {
    let y = if id.full_height() {
        top
    } else {
        at.y.min(size.height - px(HEADER_HEIGHT)).max(px(0.))
    };
    point(at.x.min(size.width - width).max(px(0.)), y)
}

/// The space above the panels (and left of a left column), and under them for the toolbar.
fn insets<M: PanelHost>(host: &M) -> (Pixels, Pixels) {
    let (rulers, toolbar) = host.panel_surround();
    (px(PANEL_MARGIN) + rulers, px(2. * PANEL_MARGIN) + toolbar)
}

fn drop_panel<M: PanelHost>(host: &mut M, pointer: Point<Pixels>, cx: &mut Context<M>) {
    let (top, _) = insets(host);
    let panels = host.panels_mut();
    panels.resize = None;
    let (Some((id, _)), Some(body)) = (panels.drag.take(), panels.body.get()) else {
        return;
    };
    match panels.dock_target(id, pointer) {
        Some((side, outer)) => Layout::change(cx, |layout| layout.dock(id, side, outer)),
        None => {
            let width = Layout::of(cx).width(id);
            let at = on_worksheet(id, width, pointer - body.origin - panels.grab, body.size, top);
            Layout::change(cx, |layout| layout.float(id, at));
        }
    }
    cx.notify();
}

fn nudge_panel<M: PanelHost>(host: &mut M, id: PanelId, by: Point<Pixels>, cx: &mut Context<M>) {
    let panels = host.panels();
    let (Some(body), Some(panel)) = (panels.body.get(), panels.controls(id).bounds.get()) else {
        return;
    };
    if id.full_height() && by.x == px(0.) {
        return;
    }
    let width = Layout::of(cx).width(id);
    let at = on_worksheet(id, width, panel.origin - body.origin + by, body.size, insets(host).0);
    Layout::change(cx, |layout| layout.float(id, at));
}

/// A panel's card: its header, then its content unless collapsed. Pressing it brings it forward.
fn panel_card<M: PanelHost>(host: &M, id: PanelId, floating: bool, cx: &mut Context<M>) -> gpui::Div {
    let layout = Layout::of(cx);
    let collapsed = layout.panel(id).collapsed;
    let fills = id.full_height() && !collapsed;
    let controls = host.panels().controls(id);
    let header = controls.header(host.panel_title(id), host.look(), cx);
    let content = (!collapsed).then(|| host.panel_content(id, cx));
    let chrome = host.look().chrome();
    let measured = controls.bounds.clone();
    let selector = match id {
        PanelId::Design => "workshop-surface-design-panel",
        PanelId::Inspector => "workshop-surface-inspector-panel",
    };
    // The edges facing the worksheet: floating, both do.
    let place = layout.panel(id).place;
    let edges: Vec<_> = [(true, Side::Left), (false, Side::Right)]
        .into_iter()
        .filter(|&(_, side)| !collapsed && place != Place::Docked(side))
        .map(|(left_edge, _)| resize_edge(id, left_edge, cx))
        .collect();
    div()
        .debug_selector(move || selector.into())
        .relative()
        .occlude()
        .w(layout.width(id))
        .flex()
        .flex_col()
        .rounded(px(PANEL_RADIUS))
        // The inspector's backgrounds are square, so they stop short of the rounded corners.
        .when(fills, |card| card.pb(px(PANEL_RADIUS - 1.)))
        .border_1()
        .border_color(chrome.border)
        .bg(chrome.content_background)
        .overflow_hidden()
        .map(|card| if floating { card.shadow_2xl() } else { card.shadow_md() })
        .capture_any_mouse_down(cx.listener(move |_, _, _, cx| Layout::change(cx, |layout| layout.raise(id))))
        // Measured inside the border, so widened by it to the card.
        .on_prepaint(move |bounds, _, _| measured.set(Some(bounds.dilate(px(1.)))))
        .child(header)
        .children(content)
        .children(edges)
}

/// A strip down one side of a panel that drags its width.
fn resize_edge<M: PanelHost>(panel: PanelId, left_edge: bool, cx: &mut Context<M>) -> AnyElement {
    let id = match (panel, left_edge) {
        (PanelId::Design, true) => "workshop-surface-design-resize-left",
        (PanelId::Design, false) => "workshop-surface-design-resize-right",
        (PanelId::Inspector, true) => "workshop-surface-inspector-resize-left",
        (PanelId::Inspector, false) => "workshop-surface-inspector-resize-right",
    };
    div()
        .id(id)
        .debug_selector(move || id.into())
        .absolute()
        .top_0()
        .bottom_0()
        .map(|edge| if left_edge { edge.left_0() } else { edge.right_0() })
        .w(px(RESIZE_EDGE))
        // What lies under the edge may be a button; the press is the edge's alone.
        .occlude()
        .cursor_col_resize()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |host: &mut M, event: &MouseDownEvent, _, cx| {
                // Occluding the card too, the edge brings the panel forward itself.
                Layout::change(cx, |layout| layout.raise(panel));
                let panels = host.panels_mut();
                let (Some(body), Some(card)) = (panels.body.get(), panels.controls(panel).bounds.get()) else {
                    return;
                };
                panels.resize = Some(EdgeResize {
                    id: panel,
                    left_edge,
                    from: event.position.x,
                    width: Layout::of(cx).width(panel),
                    left: card.left() - body.left(),
                });
            }),
        )
        .on_drag(PanelResize, |_, _, _, cx| cx.new(|_| gpui::Empty))
        .into_any_element()
}

/// Follow a dragged panel edge; the other edge stays.
fn drag_panel_edge<M: PanelHost>(host: &mut M, pointer: Point<Pixels>, cx: &mut Context<M>) {
    let panels = host.panels();
    let (Some(resize), Some(body)) = (panels.resize, panels.body.get()) else {
        return;
    };
    let id = resize.id;
    let moved = pointer.x - resize.from;
    let right = resize.left + resize.width;
    // No wider than keeps the panel on the worksheet.
    let (room, wanted) = if resize.left_edge {
        (right, resize.width - moved)
    } else {
        (body.size.width - resize.left, resize.width + moved)
    };
    Layout::change(cx, |layout| {
        layout.set_width(id, wanted, room);
        if let Place::Float(at) = layout.panel(id).place
            && resize.left_edge
        {
            let left = right - layout.width(id);
            layout.panel_mut(id).place = Place::Float(point(left, at.y));
        }
    });
    cx.notify();
}

/// The panels over the worksheet, back to front: the docked columns, where a drag would dock, the
/// floating panels, then the one being dragged.
pub(super) fn panel_layers<M: PanelHost>(host: &M, cx: &mut Context<M>) -> Vec<AnyElement> {
    let panels = host.panels();
    let layout = Layout::of(cx);
    let dragged = panels.drag.map(|(id, _)| id);
    let (top, bottom) = insets(host);
    let column_of = |side: Side, past: Pixels| {
        div().absolute().top(top).bottom(bottom).map(|column| match side {
            Side::Left => column.left(top + past),
            Side::Right => column.right(px(PANEL_MARGIN) + past),
        })
    };
    let mut layers = Vec::new();
    for side in [Side::Left, Side::Right] {
        let members: Vec<_> = layout.column(side).into_iter().filter(|&id| Some(id) != dragged).collect();
        if members.is_empty() {
            continue;
        }
        let cards: Vec<_> = members
            .into_iter()
            .map(|id| {
                let fills = id.full_height() && !layout.panel(id).collapsed;
                let card = panel_card(host, id, false, cx).min_h_0().flex_none().max_h_full();
                card.when(fills, |card| card.h_full())
            })
            .collect();
        layers.push(
            column_of(side, px(0.))
                .flex()
                .items_start()
                .gap(px(PANEL_MARGIN))
                // Nearest the edge first, side by side.
                .map(|column| match side {
                    Side::Left => column.flex_row(),
                    Side::Right => column.flex_row_reverse(),
                })
                .children(cards)
                .into_any_element(),
        );
    }
    if let Some((id, pointer)) = panels.drag
        && let Some((side, outer)) = panels.dock_target(id, pointer)
    {
        let past = if !outer && layout.column(side).contains(&id.other()) {
            layout.width(id.other()) + px(PANEL_MARGIN)
        } else {
            px(0.)
        };
        let accent = host.look().colors().accent;
        layers.push(
            column_of(side, past)
                .debug_selector(|| "workshop-surface-dock-target".into())
                .w(layout.width(id))
                .rounded(px(PANEL_RADIUS))
                .border_2()
                .border_color(accent)
                .bg(accent.opacity(0.08))
                .into_any_element(),
        );
    }
    let Some(body) = panels.body.get() else {
        return layers;
    };
    let places =
        layout
            .floating()
            .into_iter()
            .filter(|&id| Some(id) != dragged)
            .filter_map(|id| match layout.panel(id).place {
                Place::Float(at) => Some((id, at)),
                Place::Docked(_) => None,
            });
    let moving = panels.drag.map(|(id, pointer)| (id, pointer - body.origin - panels.grab));
    for (id, at) in places.chain(moving).collect::<Vec<_>>() {
        let at = on_worksheet(id, layout.width(id), at, body.size, top);
        let below = if id.full_height() { bottom } else { px(PANEL_MARGIN) };
        let room = (body.size.height - at.y - below).max(px(HEADER_HEIGHT));
        let fills = id.full_height() && !layout.panel(id).collapsed;
        let card = panel_card(host, id, true, cx).absolute().left(at.x).top(at.y).max_h(room);
        layers.push(card.when(fills, |card| card.h(room)).into_any_element());
    }
    layers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docking_orders_and_floating_raises() {
        let mut layout = Layout::default();
        assert_eq!(layout.column(Side::Left), [PanelId::Design]);
        assert_eq!(layout.column(Side::Right), [PanelId::Inspector]);

        layout.dock(PanelId::Inspector, Side::Left, true);
        assert_eq!(layout.column(Side::Left), [PanelId::Inspector, PanelId::Design]);
        layout.dock(PanelId::Inspector, Side::Left, false);
        assert_eq!(layout.column(Side::Left), [PanelId::Design, PanelId::Inspector]);

        let at = point(px(40.), px(50.));
        layout.float(PanelId::Design, at);
        layout.float(PanelId::Inspector, at);
        assert_eq!(layout.floating(), [PanelId::Design, PanelId::Inspector]);
        layout.raise(PanelId::Design);
        assert_eq!(layout.floating(), [PanelId::Inspector, PanelId::Design]);

        layout.panel_mut(PanelId::Design).hidden = true;
        assert_eq!(layout.floating(), [PanelId::Inspector]);
    }
}

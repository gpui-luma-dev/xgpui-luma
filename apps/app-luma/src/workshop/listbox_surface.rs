//! The SDK listbox on the design surface page (issue #393). The SDK owns the listbox's state, input and
//! scrolling, and draws its surface and rows from `listbox.lss` (`ThemedListBoxTemplate`, #397); looks can supply
//! their own `ListBoxTemplate`. The page draws the SDK's, in the theme it binds. Design mode pins the picked
//! states on the surface and the first row; each State matrix cell draws a short list.

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AnyView, App, Context, Div, ElementId, Entity, SharedString, Stateful, Subscription, Window, div,
    prelude::*, px,
};
use xgpui_luma::controls::listbox::{
    ListBoxBuilder, ListBoxControl, ListBoxDragLook, ListBoxDragDrop, ListBoxDropProposal, ListBoxFlow, ListBoxInput,
    ListBoxItemState, ListBoxMotion, ListBoxRenderModel, ListBoxRowRenderModel, ListBoxSnapshot, ListBoxState,
    ListBoxTemplate, SelectionMode, StyledListBox, ThemedListBoxTemplate, ListBoxVirtualization,
};
use xgpui_luma::style::PartRead;
use xgpui_luma::style::lss::{PartId, Resolved, Theme};
use xgpui_luma::style::{StyleBinding, ThemeSource};

use super::surface_control::{OnSurfaceEvent, StateSet, SurfaceControl, SurfaceEvent};
use super::surface_page::ControlSide;
use crate::theme::Look;
use crate::lab_controls::{Choice, labels};
use super::choice_labels::{messages};
use super::selection_surface::quality_labels;
use xgpui_luma::prelude::Label;
use xgpui_luma::infra::label::ReadingDirection;
use xgpui_luma::infra::popup_placement::LayoutDirection;
use xgpui_luma_l10n::{L10nExt, Localizer};

struct Item {
    key: &'static str,
    label: Label,
}

fn items(descriptions: bool) -> ListBoxSnapshot<Item, &'static str> {
    let [high, standard, original, saver] = quality_labels(descriptions);
    ListBoxSnapshot::try_with_enabled(
        [
            Item { key: "high", label: high },
            Item { key: "automatic", label: Label::new(messages::msg_automatic()) },
            Item { key: "standard", label: standard },
            Item { key: "original", label: original },
            Item { key: "data-saver", label: saver },
        ],
        |item| item.key,
        |item| item.key != "original",
    )
    .expect("unique quality keys")
}

const WIDTH: f32 = 240.;
const ROW_GAP: f32 = 2.;
const CARD_WIDTH: f32 = 156.;
const CARD_HEIGHT: f32 = 92.;
const CARD_GAP: f32 = 6.;
/// The list's flow, `scale` times its actual size (the stage zoom).
fn flow_at(horizontal: bool, scale: f32) -> ListBoxFlow {
    if horizontal {
        ListBoxFlow::Horizontal {
            item_width: CARD_WIDTH * scale,
            item_height: CARD_HEIGHT * scale,
            gap: CARD_GAP * scale,
        }
    } else {
        ListBoxFlow::VerticalContent { viewport_height: 130. * scale, gap: ROW_GAP * scale }
    }
}

fn styled(theme: &Theme) -> StyledListBox {
    StyledListBox::new(StyleBinding::new("listbox", ThemeSource::Fixed(theme.clone())))
}

fn item_id(key: &&'static str) -> ElementId {
    (*key).into()
}

/// A row's chrome in fixed states, from its resolved style's `row` part: the pinned first row and the matrix
/// cells' rows.
fn fixed_row(resolved: Arc<Resolved>, id: impl Into<ElementId>) -> Stateful<Div> {
    let row = resolved.part(PartId::new("row"));
    let font_family = row.font_family_name();
    div()
        .id(id)
        .bg(row.color("background"))
        .text_color(row.color("foreground"))
        .text_size(px(row.font_size().unwrap_or(14.0)))
        .line_height(px(row.line_height().unwrap_or(20.0)))
        .font_weight(row.font_weight())
        .border(px(row.number("border_width")))
        .border_color(row.color("border"))
        .rounded(px(row.number("radius")))
        .px(px(row.number("padding_x")))
        .when(!font_family.is_empty(), |row| row.font_family(font_family))
}

/// A row's resolved style in picked states.
fn picked_row(styled: &StyledListBox, states: &StateSet) -> Arc<Resolved> {
    let state = ListBoxItemState { selected: states.has("selected"), active: true, enabled: !states.has("disabled") };
    styled.resolve_row(state, states.has("focused"), states.has("hover"), states.has("pressed"))
}

/// The SDK's listbox chrome (`ThemedListBoxTemplate`, from `listbox.lss`); in Design mode the picked states draw on
/// the surface and the first row.
struct PageTemplate {
    themed: ThemedListBoxTemplate,
    first: Option<ElementId>,
    pinned: Option<StateSet>,
    /// The stage zoom.
    scale: f32,
}

impl ListBoxTemplate for PageTemplate {
    fn render(&self, model: &ListBoxRenderModel, cx: &mut App) -> Stateful<Div> {
        // The SDK template's surface padding is fixed, so the page zooms it.
        let surface = self.themed.render(model, cx).p(px(4. * self.scale));
        let Some(states) = &self.pinned else {
            return surface;
        };
        let picked = self.themed.styled().resolve_surface(!states.has("disabled"), states.has("focused"));
        let picked = picked.root();
        surface.bg(picked.color("background")).border_color(picked.color("border"))
    }

    fn render_row(&self, model: &ListBoxRowRenderModel, cx: &mut App) -> Stateful<Div> {
        match &self.pinned {
            Some(states) if Some(&model.id) == self.first.as_ref() => {
                fixed_row(picked_row(self.themed.styled(), states), model.id.clone())
                    .w_full()
                    .when(!model.content_sized, |row| row.h_full())
            }
            _ => self.themed.render_row(model, cx),
        }
    }

    fn drag_look(&self) -> ListBoxDragLook {
        self.themed.drag_look()
    }

    fn motion_defaults(&self) -> ListBoxMotion {
        self.themed.motion_defaults()
    }
}

/// What the live listbox reports, as log lines.
struct ListBoxLine(String);

/// The live listbox: the SDK control and the page's template, in the theme last bound.
struct ListBoxHost {
    list: ListBoxControl<Self, Item, &'static str>,
    theme: Option<Theme>,
    pinned: Option<StateSet>,
    enabled: bool,
    horizontal: Rc<Cell<bool>>,
}

impl gpui::EventEmitter<ListBoxLine> for ListBoxHost {}

impl ListBoxHost {
    fn new(horizontal: Rc<Cell<bool>>, cx: &mut Context<Self>) -> Self {
        let state = ListBoxState::from_snapshot(items(true), SelectionMode::SingleRequired);
        let list = ListBoxControl::new_with_labels(state, Self::on_input, item_id, |item| item.label.clone(), cx)
            .drag_drop(ListBoxDragDrop::new(cx.entity_id(), Self::on_drop))
            .on_drag_drop(cx, |_, event, cx| cx.emit(ListBoxLine(format!("{event:?}"))));
        cx.observe_global::<Localizer>(|host, cx| {
            host.list.invalidate_measurements(None, cx);
        })
        .detach();
        Self { list, theme: None, pinned: None, enabled: true, horizontal }
    }

    fn order(&self) -> Vec<&'static str> {
        self.list.state.visible_items().map(|item| item.key).collect()
    }

    fn on_drop(&mut self, proposal: ListBoxDropProposal<&'static str>, _: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = proposal.validate() {
            proposal.rejected(error, cx);
            return;
        }
        let [key] = proposal.keys() else {
            proposal.rejected(cx.tr_message(crate::language::messages::msg_wss_reject_one_card()), cx);
            return;
        };
        let mut order = self.order();
        let index = |key| self.list.state.visible_index(key);
        let gap = proposal.before().map_or(Some(order.len()), index);
        let (Some(from), Some(gap)) = (index(key), gap) else {
            proposal.rejected(cx.tr_message(crate::language::messages::msg_wss_reject_card_hidden()), cx);
            return;
        };
        let to = gap - usize::from(from < gap);
        if from != to {
            order.remove(from);
            order.insert(to, *key);
            if let Err(error) = self.list.set_projection(order, cx) {
                proposal.rejected(error.to_string(), cx);
                return;
            }
        }
        proposal.committed(from != to, vec![*key], cx);
    }

    fn on_input(&mut self, input: ListBoxInput<&'static str>, _: &mut Window, cx: &mut Context<Self>) {
        if !self.enabled {
            return;
        }
        let update = self.list.apply(input, cx);
        for event in update.events {
            cx.emit(ListBoxLine(format!("{event:?}")));
        }
        cx.notify();
    }
}

impl Render for ListBoxHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = self.theme.clone() else {
            return div().into_any_element();
        };
        let template = PageTemplate {
            themed: ThemedListBoxTemplate::new(styled(&theme)),
            first: self.list.state.visible_items().next().map(|item| item_id(&item.key)),
            pinned: self.pinned.clone(),
            scale: theme.length_scale(),
        };
        let style = template.themed.styled();
        let horizontal = self.horizontal.get();
        let mut parts = self.list.render_parts();
        if !self.enabled || !horizontal {
            parts.drag_drop = None;
        }
        let scale = theme.length_scale();
        let flow = flow_at(horizontal, scale);
        let virtualization = if horizontal {
            ListBoxVirtualization::Uniform { overscan: 1 }
        } else {
            ListBoxVirtualization::Measured { estimated_height: 48. * scale, overscan: 1 }
        };
        let list =
            ListBoxBuilder::from_parts("workshop-sdk-listbox", parts, flow.layout((0., 0.)), |surface, item, _| {
                surface
                    .px(px(8. * scale))
                    .py(px(4. * scale))
                    .when(horizontal, |row| row.flex().items_center())
                    .children(item.label.as_ref().map(|label| style.label(label)))
            })
            .flow(flow, (0., 0.))
            .virtualization(virtualization)
            .aria_label(messages::msg_select_quality())
            .build(&template, window, cx);
        div().debug_selector(|| "workshop-sdk-listbox".into()).w_full().child(list).into_any_element()
    }
}

pub(super) struct ListBoxSurface {
    host: Entity<ListBoxHost>,
    content: Choice,
    orientation: Choice,
    horizontal: Rc<Cell<bool>>,
}

impl ListBoxSurface {
    pub(super) fn make(look: &Arc<Look>, cx: &mut Context<ControlSide>) -> Box<dyn SurfaceControl> {
        // The stage asks for its default width without an App context.
        let horizontal = Rc::new(Cell::new(false));
        let host = cx.new(|cx| ListBoxHost::new(horizontal.clone(), cx));
        let list = host.clone();
        let orientation = Choice::new(
            "listbox-orientation",
            crate::language::messages::msg_wss_orientation(),
            look,
            labels(&["Vertical", "Horizontal"]),
            0,
            cx,
            move |_, index, cx| {
                list.update(cx, |host, cx| {
                    host.horizontal.set(index == 1);
                    if let Some(key) = host.list.state.active_key().copied() {
                        host.list.scroll_to(key, cx);
                    }
                    cx.notify();
                });
                cx.notify();
            },
        );
        let list = host.clone();
        let content = Choice::new(
            "listbox-content",
            crate::language::messages::msg_wss_content(),
            look,
            labels(&["Label only", "Label + description"]),
            1,
            cx,
            move |_, index, cx| {
                list.update(cx, |host, cx| {
                    let update = host
                        .list
                        .state
                        .replace_snapshot_with_projection(items(index == 1), Some(host.order()))
                        .expect("label changes preserve quality keys");
                    host.list.handle_update(&update, cx);
                });
                cx.notify();
            },
        );
        super::group_surface::localize_options(
            &orientation,
            &[crate::language::messages::msg_wss_vertical, crate::language::messages::msg_wss_horizontal],
            cx,
        );
        super::group_surface::localize_options(
            &content,
            &[crate::language::messages::msg_wss_label_only, crate::language::messages::msg_wss_label_description],
            cx,
        );
        Box::new(Self { host, content, orientation, horizontal })
    }
}

impl SurfaceControl for ListBoxSurface {
    fn title(&self) -> &'static str {
        "List Box"
    }

    fn view(&self) -> AnyView {
        self.host.clone().into()
    }

    fn design_options(&self) -> Option<AnyElement> {
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(self.orientation.clone())
                .child(self.content.clone())
                .into_any_element(),
        )
    }

    /// Drag the stage width to exercise wrapping inside the measured viewport.
    fn stage_width(&self) -> Option<f32> {
        Some(if self.horizontal.get() { 380. } else { WIDTH })
    }

    fn bind(&self, theme: Theme, pinned: Option<&StateSet>, cx: &mut App) {
        self.host.update(cx, |host, cx| {
            host.theme = Some(theme);
            host.pinned = pinned.cloned();
            host.list.invalidate_measurements(None, cx);
        });
    }

    fn set_enabled(&self, enabled: bool, cx: &mut App) {
        self.host.update(cx, |host, cx| {
            host.enabled = enabled;
            cx.notify();
        });
    }

    fn template_states(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn subscribe(&self, cx: &mut Context<ControlSide>, on_event: OnSurfaceEvent) -> Subscription {
        cx.subscribe(&self.host, move |side: &mut ControlSide, _, line: &ListBoxLine, cx| {
            on_event(side, SurfaceEvent { line: line.0.clone(), state: None }, cx);
        })
    }

    /// A short list: the first row in the cell's states, the second at rest.
    fn cell(&self, theme: &Theme, id: SharedString, states: &StateSet, _: &mut Window, cx: &mut App) -> AnyElement {
        let styled = styled(theme);
        let surface = styled.resolve_surface(!states.has("disabled"), states.has("focused"));
        let surface = surface.root();
        let rest =
            styled.resolve_row(ListBoxItemState { selected: false, active: false, enabled: true }, false, false, false);
        let host = self.host.read(cx);
        let horizontal = self.horizontal.get();
        let rtl = ReadingDirection::of(cx) == LayoutDirection::RightToLeft;
        let items = host.list.state.visible_items().take(2);
        let row = |look, item: &Item| {
            fixed_row(look, ElementId::Name(format!("{id}-{}", item.key).into()))
                .px_2()
                .py_1()
                .when(horizontal, |row| row.flex().items_center().w(px(CARD_WIDTH)).h(px(CARD_HEIGHT)))
                .child(styled.label(&item.label.resolve(cx)))
        };
        div()
            .flex()
            .when(horizontal, |row| row.gap(px(CARD_GAP)).when(rtl, |row| row.flex_row_reverse()))
            .when(!horizontal, |row| row.w(px(180.)).flex_col().gap(px(ROW_GAP)))
            .p_1()
            .bg(surface.color("background"))
            .border(px(surface.number("border_width")))
            .border_color(surface.color("border"))
            .rounded(px(surface.number("radius")))
            .children(items.map(|item| {
                let look = if item.visible_index == 0 {
                    picked_row(&styled, states)
                } else {
                    rest.clone()
                };
                row(look, item.item)
            }))
            .into_any_element()
    }

    #[cfg(all(test, feature = "test-support"))]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workshop::surface_page::WorkMode;
    use crate::workshop::tests_support::open_surface;

    fn settle(cx: &mut gpui::VisualTestContext) {
        for _ in 0..10 {
            cx.run_until_parked();
            if cx.update(|window, app| window.simulate_next_frame(app)) == 0 {
                return;
            }
        }
        cx.run_until_parked();
    }

    #[test]
    fn listbox_remeasures_localized_rows_and_preserves_keyed_selection() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "listbox");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (host, content) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ListBoxSurface>().unwrap();
            (surface.host.clone(), surface.content.clone())
        });
        settle(cx);
        let first = cx.debug_bounds("workshop-sdk-listbox-item-0").unwrap();
        let second = cx.debug_bounds("workshop-sdk-listbox-item-1").unwrap();
        assert!(first.size.height > second.size.height);
        assert!(cx.debug_bounds("workshop-surface-design-options").is_none());
        cx.simulate_click(second.center(), Default::default());
        cx.simulate_keystrokes("end space");
        settle(cx);
        let check_last = |cx: &mut gpui::VisualTestContext| {
            let viewport = cx.debug_bounds("workshop-sdk-listbox-viewport").unwrap();
            let last = cx.debug_bounds("workshop-sdk-listbox-item-4").unwrap();
            assert!(
                last.top() >= viewport.top() && last.bottom() <= viewport.bottom() + px(0.5),
                "{last:?} {viewport:?}"
            );
            cx.update(|_, cx| {
                let state = &host.read(cx).list.state;
                assert_eq!(state.active_key(), Some(&"data-saver"));
                assert_eq!(state.selected_key(), Some(&"data-saver"));
            });
            last.size.height
        };
        check_last(cx);
        cx.update(|_, cx| crate::language::set_language(1, cx));
        settle(cx);
        let described = check_last(cx);
        cx.update(|_, cx| {
            let item = host.read(cx).list.state.snapshot().item(&"data-saver").unwrap();
            let label = item.label.resolve(cx);
            assert_eq!(label.title.as_ref(), "توفير البيانات");
            assert!(label.description.is_some());
        });
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        settle(cx);
        assert!(cx.debug_bounds("workshop-surface-design-options").is_some());
        for details in [false, true] {
            cx.update(|_, cx| content.select(usize::from(details), cx));
            settle(cx);
            assert_eq!(check_last(cx) == described, details);
        }
    }

    #[test]
    fn horizontal_listbox_mirrors_navigation_and_insertion_in_the_workspace() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "listbox");
        let side = cx.update(|_, cx| page.read(cx).side());
        let (host, orientation, content) = cx.update(|_, cx| {
            let surface = side.read(cx).control_as::<ListBoxSurface>().unwrap();
            (surface.host.clone(), surface.orientation.clone(), surface.content.clone())
        });
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| orientation.select(1, cx));
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Test, cx));
        settle(cx);
        let first = cx.debug_bounds("workshop-sdk-listbox-item-0").unwrap();
        cx.simulate_click(first.center(), Default::default());
        cx.simulate_keystrokes("right space");
        settle(cx);
        for rtl in [true, false] {
            cx.update(|_, cx| crate::language::set_language(usize::from(rtl), cx));
            settle(cx);
            let viewport = cx.debug_bounds("workshop-sdk-listbox-viewport").unwrap();
            let second = cx.debug_bounds("workshop-sdk-listbox-item-1").unwrap();
            assert!(
                second.left() >= viewport.left() - px(0.5) && second.right() <= viewport.right() + px(0.5),
                "{second:?} {viewport:?}"
            );
            assert!(cx.debug_bounds("workshop-sdk-listbox-item-4").is_none());
            cx.simulate_keystrokes(if rtl { "left space" } else { "right space" });
            settle(cx);
            cx.update(|_, cx| assert_eq!(host.read(cx).list.state.selected_key(), Some(&"standard")));
            cx.simulate_keystrokes("home");
            settle(cx);
            let first = cx.debug_bounds("workshop-sdk-listbox-item-0").unwrap();
            let sign = if rtl { -1. } else { 1. };
            let edge = if rtl { first.right() } else { first.left() };
            let point = |distance: f32| gpui::point(edge + px(sign * distance), first.center().y);
            // Move card two before card one in RTL, then card one after card two in LTR.
            let (source, target) = if rtl {
                (point(CARD_WIDTH + CARD_GAP + 24.), point(40.))
            } else {
                (point(40.), point(2. * CARD_WIDTH + CARD_GAP - 40.))
            };
            cx.simulate_mouse_down(source, gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_move(point(CARD_WIDTH), gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_move(target, gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_up(target, gpui::MouseButton::Left, Default::default());
            settle(cx);
            cx.update(|_, cx| {
                let expected = if rtl {
                    ["automatic", "high"]
                } else {
                    ["high", "automatic"]
                };
                assert_eq!(&host.read(cx).order()[..2], &expected, "{}", side.read(cx).events_text(cx));
                content.select(usize::from(!rtl), cx);
                assert_eq!(&host.read(cx).order()[..2], &expected);
            });
            if rtl {
                cx.simulate_click(first.center(), Default::default());
                cx.simulate_keystrokes("home left space");
                settle(cx);
            }
        }
        cx.simulate_keystrokes("end space");
        settle(cx);
        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        cx.update(|_, cx| orientation.select(0, cx));
        settle(cx);
        let viewport = cx.debug_bounds("workshop-sdk-listbox-viewport").unwrap();
        let last = cx.debug_bounds("workshop-sdk-listbox-item-4").unwrap();
        assert!(last.bottom() <= viewport.bottom() + px(0.5));
        cx.update(|_, cx| assert_eq!(host.read(cx).list.state.selected_key(), Some(&"data-saver")));
    }

    #[test]
    fn horizontal_drag_scrolls_to_unmounted_cards_and_drops_at_the_logical_end() {
        for rtl in [false, true] {
            let mut app = TestAppContext::single();
            let (page, cx) = open_surface(&mut app, "listbox");
            let side = cx.update(|_, cx| page.read(cx).side());
            let (host, orientation) = cx.update(|_, cx| {
                let surface = side.read(cx).control_as::<ListBoxSurface>().unwrap();
                (surface.host.clone(), surface.orientation.clone())
            });
            cx.simulate_hover_status_change(true);
            cx.update(|_, cx| {
                orientation.select(1, cx);
                crate::language::set_language(usize::from(rtl), cx);
                // Reach the end in the first auto-scroll frame, independent of test timing.
                host.read(cx).list.set_drag_auto_scroll_speed(60_000.);
            });
            settle(cx);
            let viewport = cx.debug_bounds("workshop-sdk-listbox-viewport").unwrap();
            let first = cx.debug_bounds("workshop-sdk-listbox-item-0").unwrap();
            assert!(cx.debug_bounds("workshop-sdk-listbox-item-4").is_none());
            let edge = if rtl {
                viewport.left() + px(4.)
            } else {
                viewport.right() - px(4.)
            };
            let target = gpui::point(edge, first.center().y);
            cx.simulate_mouse_down(first.center(), gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_move(viewport.center(), gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_move(target, gpui::MouseButton::Left, Default::default());
            settle(cx);
            let last = cx.debug_bounds("workshop-sdk-listbox-item-4").expect("drag mounts the final card");
            assert!(last.contains(&target));
            cx.simulate_mouse_up(target, gpui::MouseButton::Left, Default::default());
            settle(cx);
            cx.update(|_, cx| {
                assert_eq!(host.read(cx).order(), ["automatic", "standard", "original", "data-saver", "high"]);
                assert_eq!(host.read(cx).list.state.selected_key(), Some(&"high"));
            });
        }
    }

    #[test]
    fn the_listbox_page_selects_rows_and_pins_states() {
        let mut app = TestAppContext::single();
        let (page, cx) = open_surface(&mut app, "listbox");
        let side = cx.update(|_, cx| page.read(cx).side());
        assert!(cx.update(|_, cx| side.read(cx).control_as::<ListBoxSurface>().is_some()));
        let second = cx.debug_bounds("workshop-sdk-listbox-item-1").unwrap().center();
        cx.simulate_click(second, gpui::Modifiers::none());
        cx.run_until_parked();
        let text = cx.update(|_, cx| side.read(cx).events_text(cx));
        assert!(text.contains("SelectionChanged"), "{text}");

        side.update(cx, |side, cx| side.choose_work_mode(WorkMode::Design, cx));
        side.update(cx, |side, cx| side.choose_interaction("hover", cx));
        cx.run_until_parked();
        let pinned = cx.update(|_, cx| side.read(cx).pinned()).expect("Design draws picked states");
        assert!(pinned.has("hover"), "{pinned:?}");
        side.update(cx, |side, cx| side.show_matrix(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("workshop-surface-matrix-cell-0-0").is_some(), "the matrix draws lists");
    }
}

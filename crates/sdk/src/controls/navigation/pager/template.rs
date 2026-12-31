use crate::infra::template::RootModifiers;
use crate::infra::template::{ModifiedTemplate, RenderModel};
use std::sync::{Arc, OnceLock};

use gpui::{AnyElement, App, ClickEvent, Div, MouseDownEvent, SharedString, Stateful, Window, div, prelude::*, px};

use super::model::{PagerPageItem, PagerRenderModel, PagerStyle};
use super::theme::{PagerTheme, default_pager_theme};
use crate::style::PartRead;
use crate::style::lss::PartView;
use crate::controls::button_family::ButtonFamilyRole;
use crate::controls::button::{ButtonContentContext, ButtonRenderModel, ControlPresenter};
use crate::infra::icon::{IconSource, render_icon_source};
use crate::infra::popup_placement::{PopupSide, attached_popup};
use crate::theme::InteractionState;
use crate::infra::label::{IntegerFormatter, ReadingDirection};
use super::is_rtl;

pub type PagerOutsideMouseDownHandler = Arc<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + Send + Sync + 'static>;
pub type PagerClickHandler = Arc<dyn Fn(&ClickEvent, &mut Window, &mut App) + Send + Sync + 'static>;
pub type PagerPageClickHandler = Arc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App) + Send + Sync + 'static>;
pub type PagerPageSizeClickHandler = Arc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App) + Send + Sync + 'static>;

pub struct PagerTemplateHandlers {
    pub outside_mouse_down: PagerOutsideMouseDownHandler,
    pub toggle_page_size: PagerClickHandler,
    pub set_page: PagerPageClickHandler,
    pub set_page_size: PagerPageSizeClickHandler,
}

pub trait PagerTemplate: Send + Sync {
    fn render(
        &self,
        model: &PagerRenderModel<'_>,
        handlers: PagerTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement;
}

impl RenderModel for dyn PagerTemplate {
    type Model<'a> = PagerRenderModel<'a>;
}

pub struct ThemedPagerTemplate {
    theme: Arc<dyn PagerTheme>,
    modifiers: RootModifiers<dyn PagerTemplate>,
}

impl ThemedPagerTemplate {
    pub fn new(theme: Arc<dyn PagerTheme>) -> Self {
        Self { theme, modifiers: RootModifiers::default() }
    }

    pub fn with_modifier<F>(mut self, modifier: F) -> Self
    where
        F: Fn(Stateful<Div>, &PagerRenderModel<'_>) -> Stateful<Div> + Send + Sync + 'static,
    {
        self.modifiers.push(Box::new(modifier));
        self
    }
}

pub fn default_pager_template() -> Arc<dyn PagerTemplate> {
    static TEMPLATE: OnceLock<Arc<dyn PagerTemplate>> = OnceLock::new();

    TEMPLATE.get_or_init(|| Arc::new(ThemedPagerTemplate::new(default_pager_theme()))).clone()
}

pub(super) fn template_with_modifier<F>(template: Arc<dyn PagerTemplate>, modifier: F) -> Arc<dyn PagerTemplate>
where
    F: Fn(Stateful<Div>, &PagerRenderModel<'_>) -> Stateful<Div> + Send + Sync + 'static,
{
    Arc::new(ModifiedTemplate::new(template, Box::new(modifier)))
}

impl PagerTemplate for ModifiedTemplate<dyn PagerTemplate> {
    fn render(
        &self,
        model: &PagerRenderModel<'_>,
        handlers: PagerTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let root = div().id((model.id.clone(), 0usize));
        let root = root.child(self.base.render(model, handlers, window, cx));
        self.apply(root, model).into_any_element()
    }
}

impl PagerTemplate for ThemedPagerTemplate {
    fn render(
        &self,
        model: &PagerRenderModel<'_>,
        handlers: PagerTemplateHandlers,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let resolved = super::styled::resolve_pager(&self.theme.style(), model.enabled, model.style);
        let look = resolved.root();
        let rtl = is_rtl(cx);
        let root = div()
            .id(model.id.clone())
            .relative()
            .w_full()
            .flex()
            .items_center()
            .when(rtl, |row| row.flex_row_reverse())
            .justify_end()
            .gap(px(look.number("group_gap")))
            .py(px(look.number("padding_y")))
            .text_color(look.color("muted_text"))
            .text_size(px(look.typography(11., 16.).size))
            .line_height(px(look.typography(11., 16.).line_height))
            .children(render_info_slot(model, window, cx))
            .when(!model.page_size_options.is_empty() && model.template_parameters.page_size_label.is_some(), |root| {
                root.child(render_page_size_select(model, look, &handlers, cx))
            });
        let root = match model.style {
            PagerStyle::Minimal | PagerStyle::MinimalEdge => {
                root.children(render_page_indicator(model, look, cx)).child(render_nav_group(
                    model,
                    look,
                    &self.theme,
                    &handlers,
                    model.style == PagerStyle::MinimalEdge && model.show_first_last(),
                    window,
                    cx,
                ))
            }
            PagerStyle::Numeric => root.child(render_numeric_pager(model, look, &self.theme, &handlers, window, cx)),
        };
        let ring = crate::infra::focus_adorner::FocusAdorner { width: look.number("focus_width"), gap: 0. };
        let root = root.child(ring.overlay(
            look.color("focus_border"),
            model.focus_visible && model.enabled,
            look.number("radius"),
            true,
        ));

        self.modifiers.apply(root, model).into_any_element()
    }
}

pub fn numeric_page_items(current_page: usize, page_count: usize, slot_count: usize) -> Vec<PagerPageItem> {
    if page_count == 0 {
        return vec![PagerPageItem::Page(0)];
    }

    let slot_count = slot_count.max(5);
    if page_count <= slot_count {
        return (0..page_count).map(PagerPageItem::Page).collect();
    }

    let last = page_count - 1;
    let inner_slots = slot_count - 2;

    if current_page <= inner_slots.saturating_sub(2) {
        let mut items = vec![PagerPageItem::Page(0)];
        let end_run = inner_slots - 1;
        items.extend((1..=end_run).map(PagerPageItem::Page));
        items.push(PagerPageItem::Gap { target: end_run + 1 });
        items.push(PagerPageItem::Page(last));
        return items;
    }

    if current_page >= last.saturating_sub(inner_slots.saturating_sub(2)) {
        let start_run = last - (inner_slots - 1);
        let mut items = vec![PagerPageItem::Page(0), PagerPageItem::Gap { target: start_run - 1 }];
        items.extend((start_run..=last).map(PagerPageItem::Page));
        return items;
    }

    let middle_count = inner_slots - 2;
    let half = middle_count / 2;
    let start = current_page.saturating_sub(half);
    let end = start + middle_count - 1;

    let mut items = vec![PagerPageItem::Page(0), PagerPageItem::Gap { target: start - 1 }];
    items.extend((start..=end).map(PagerPageItem::Page));
    items.push(PagerPageItem::Gap { target: end + 1 });
    items.push(PagerPageItem::Page(last));
    items
}

fn render_numeric_pager(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    handlers: &PagerTemplateHandlers,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let rtl = is_rtl(cx);
    let items = numeric_page_items(model.current_page, model.page_count, model.numeric_slot_count());
    let mut row = div()
        .flex()
        .items_center()
        .when(rtl, |row| row.flex_row_reverse())
        .gap(px(look.number("gap")))
        .child(render_nav_group_leading(model, look, theme, handlers, model.show_first_last(), window, cx));
    for item in items {
        row = row.child(match item {
            PagerPageItem::Page(page) => render_page_button(model, look, theme, page, handlers, window, cx),
            PagerPageItem::Gap { target } => render_gap_button(model, look, theme, target, handlers, window, cx),
        });
    }
    row.child(render_nav_group_trailing(model, look, theme, handlers, model.show_first_last(), window, cx))
}

fn render_page_indicator(model: &PagerRenderModel<'_>, look: PartView<'_>, cx: &App) -> Option<Stateful<Div>> {
    let label = model.page_indicator(cx)?;
    Some(
        div()
            .id("page-indicator")
            .role(gpui::Role::Status)
            .aria_label(label.clone())
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(gpui::accesskit::Live::Polite))
            .flex_none()
            .text_color(look.color("foreground"))
            .font_weight(gpui::FontWeight::MEDIUM)
            .child(label),
    )
}

fn render_info_slot(model: &PagerRenderModel<'_>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    if let Some(info_slot) = model.info_slot {
        return Some(info_slot(model, window, cx));
    }

    model.info_text.map(|text| {
        div()
            .id("pager-info")
            .debug_selector(|| "pager-info".to_owned())
            .role(gpui::Role::Status)
            .aria_label(text.clone())
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(gpui::accesskit::Live::Polite))
            .flex_1()
            .min_w(px(0.))
            .flex()
            .when(is_rtl(cx), |slot| slot.justify_end())
            .truncate()
            .child(text.clone())
            .into_any_element()
    })
}

fn page_size_active_descendant(list: &mut gpui::accesskit::Node, active: Option<usize>) {
    if let Some(id) = active.and_then(|index| list.children().get(index)).copied() {
        list.set_active_descendant(id);
    }
}

fn page_size_trigger(label: Option<SharedString>) -> Stateful<Div> {
    div()
        .id("page-size-trigger")
        .debug_selector(|| "pager-size".to_owned())
        .role(gpui::Role::ComboBox)
        .when_some(label, |slot, label| slot.aria_label(label))
}

fn render_page_size_select(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    handlers: &PagerTemplateHandlers,
    cx: &App,
) -> Div {
    let direction = ReadingDirection::of(cx);
    let rtl = is_rtl(cx);
    let label = model.page_size_label(cx);
    let size = IntegerFormatter::format(model.page_size, cx);
    let trigger = div()
        .relative()
        .flex_none()
        .w(px(model.page_size_trigger_width()))
        .child(
            page_size_trigger(label.clone())
                .aria_expanded(model.page_size_open)
                .aria_value(size.clone())
                .when(!model.enabled, |slot| slot.a11y_synthetic_children(|tree| tree.parent_node().set_disabled()))
                .when(rtl, |slot| slot.flex_row_reverse())
                .w_full()
                .h(px(look.number("height")))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(look.number("gap")))
                .px(px(look.number("padding_x")))
                .rounded(px(look.number("radius")))
                .border(px(look.number("border_width")))
                .border_color(look.color("border"))
                .bg(look.color("background"))
                .text_color(look.color("foreground"))
                .text_size(px(look.typography(11.0, 16.0).size))
                .line_height(px(look.typography(11.0, 16.0).line_height))
                .when(model.enabled, |slot| slot.cursor_pointer())
                .child(size)
                .child(div().text_color(look.color("muted_text")).child(render_icon_source(
                    if model.page_size_open {
                        &model.icons.page_size_open
                    } else {
                        &model.icons.page_size_closed
                    },
                    look.color("muted_text"),
                    look.typography(11.0, 16.0).size,
                )))
                .when(model.enabled, |slot| {
                    slot.on_click({
                        let toggle_page_size = handlers.toggle_page_size.clone();
                        move |event, window, cx| toggle_page_size(event, window, cx)
                    })
                }),
        )
        .when(model.page_size_open, |slot| {
            // The deferred menu lies outside the trigger. Share its actual bounds with
            // the capture listener so a press on an option survives until click.
            let bounds = std::rc::Rc::new(std::cell::Cell::new(None::<gpui::Bounds<gpui::Pixels>>));
            let popup_bounds = bounds.clone();
            let outside = handlers.outside_mouse_down.clone();
            let slot = slot.on_mouse_down_out(move |event, window, cx| {
                if !bounds.get().is_some_and(|menu| menu.contains(&event.position)) {
                    outside(event, window, cx);
                }
            });
            // Deferred options have no focused ancestor. Expose the active option
            // on the list and announce its value without changing the committed size.
            let active = model.page_size_active;
            let menu = div()
                .id("page-sizes")
                .on_any_mouse_down(|_, window, _| window.prevent_default())
                .role(gpui::Role::ListBox)
                .a11y_synthetic_children(move |tree| page_size_active_descendant(tree.parent_node(), active))
                .when_some(label.clone(), |menu, label| menu.aria_label(label))
                .occlude()
                .flex()
                .flex_col()
                .gap(px(look.number("popup_gap")))
                .p(px(look.number("popup_padding")))
                .min_w(px(model.page_size_trigger_width()))
                .rounded(px(look.number("radius")))
                .border(px(look.number("border_width")))
                .border_color(look.color("border"))
                .bg(look.color("background"))
                .shadow(look.box_shadow())
                .children(model.page_size_options.iter().copied().enumerate().map(|(index, option)| {
                    let selected = option == model.page_size;
                    let value = IntegerFormatter::format(option, cx);
                    div()
                        .id(("page-size", index))
                        .debug_selector(move || format!("pager-size-{index}"))
                        .role(gpui::Role::ListBoxOption)
                        .aria_label(value.clone())
                        .aria_selected(selected)
                        .aria_position_in_set(index)
                        .aria_size_of_set(model.page_size_options.len())
                        .when(active == Some(index), |slot| {
                            slot.aria_value(value.clone()).a11y_synthetic_children(|tree| {
                                tree.parent_node().set_live(gpui::accesskit::Live::Polite)
                            })
                        })
                        .when(rtl, |slot| slot.flex().justify_end())
                        .when(!selected && model.page_size_active == Some(index), |slot| {
                            slot.bg(look.color("hover_background"))
                        })
                        .px(px(look.number("padding_x")))
                        .py(px(look.number("popup_item_padding_y")))
                        .rounded(px((look.number("radius") - look.number("popup_item_radius_inset")).max(0.0)))
                        .when(selected, |slot| {
                            slot.bg(look.color("selected_background")).text_color(look.color("selected_foreground"))
                        })
                        .when(!selected, |slot| slot.text_color(look.color("foreground")))
                        .text_size(px(look.typography(11.0, 16.0).size))
                        .line_height(px(look.typography(11.0, 16.0).line_height))
                        .when(model.enabled, |slot| slot.cursor_pointer())
                        .child(value)
                        .when(model.enabled, |slot| {
                            slot.on_click({
                                let set_page_size = handlers.set_page_size.clone();
                                move |event, window, cx| set_page_size(option, event, window, cx)
                            })
                        })
                }));
            let menu = div()
                .child(menu)
                .on_children_prepainted(move |children, _, _| popup_bounds.set(children.first().copied()));
            // Below the trigger, above it near the window bottom (#433).
            let window_margin = crate::theme::stylesheet::PopoverGeometry::sdk().window_margin;
            slot.child(
                gpui::deferred(
                    attached_popup(PopupSide::Below, menu)
                        .direction(direction)
                        .band(px(0.0), px(look.number("height")))
                        .gap(px(look.number("popup_offset_y")))
                        .window_margin(px(window_margin)),
                )
                .with_priority(1),
            )
        });
    div()
        .flex_none()
        .flex()
        .items_center()
        .when(rtl, |slot| slot.flex_row_reverse())
        .gap(px(look.number("page_size_label_gap")))
        .when_some(label, |slot, label| slot.child(div().flex_none().text_color(look.color("muted_text")).child(label)))
        .child(trigger)
}

fn render_nav_group(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    handlers: &PagerTemplateHandlers,
    include_edges: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(look.number("gap")))
        .when(is_rtl(cx), |row| row.flex_row_reverse())
        .child(render_nav_group_leading(model, look, theme, handlers, include_edges, window, cx))
        .child(render_nav_group_trailing(model, look, theme, handlers, include_edges, window, cx))
}

fn render_nav_group_leading(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    handlers: &PagerTemplateHandlers,
    include_edges: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let mut group = div()
        .flex()
        .when(is_rtl(cx), |row| row.flex_row_reverse())
        .items_center()
        .gap(px(look.number("gap")));
    if include_edges {
        group = group.child(render_nav_button(
            model,
            look,
            theme,
            NavButtonSpec {
                id_namespace: "nav-first",
                icon: model.icons.first.clone(),
                label: model.first_label(cx),
                label_position: NavLabelPosition::AfterIcon,
                target: 0,
                disabled: model.at_first(),
            },
            handlers,
            window,
            cx,
        ));
    }
    group.child(render_nav_button(
        model,
        look,
        theme,
        NavButtonSpec {
            id_namespace: "nav-prev",
            icon: model.icons.previous.clone(),
            label: model.previous_label(cx),
            label_position: NavLabelPosition::AfterIcon,
            target: model.current_page.saturating_sub(1),
            disabled: model.at_first(),
        },
        handlers,
        window,
        cx,
    ))
}

fn render_nav_group_trailing(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    handlers: &PagerTemplateHandlers,
    include_edges: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let last_page = model.page_count.saturating_sub(1);
    let mut group = div()
        .flex()
        .when(is_rtl(cx), |row| row.flex_row_reverse())
        .items_center()
        .gap(px(look.number("gap")))
        .child(render_nav_button(
            model,
            look,
            theme,
            NavButtonSpec {
                id_namespace: "nav-next",
                icon: model.icons.next.clone(),
                label: model.next_label(cx),
                label_position: NavLabelPosition::BeforeIcon,
                target: (model.current_page + 1).min(last_page),
                disabled: model.at_last(),
            },
            handlers,
            window,
            cx,
        ));
    if include_edges {
        group = group.child(render_nav_button(
            model,
            look,
            theme,
            NavButtonSpec {
                id_namespace: "nav-last",
                icon: model.icons.last.clone(),
                label: model.last_label(cx),
                label_position: NavLabelPosition::BeforeIcon,
                target: last_page,
                disabled: model.at_last(),
            },
            handlers,
            window,
            cx,
        ));
    }
    group
}

#[derive(Clone, Copy)]
enum NavLabelPosition {
    BeforeIcon,
    AfterIcon,
}

struct NavButtonSpec {
    id_namespace: &'static str,
    icon: IconSource,
    label: Option<SharedString>,
    label_position: NavLabelPosition,
    target: usize,
    disabled: bool,
}

struct PagerButtonLayout {
    min_width: f32,
    square: bool,
    inactive: bool,
}

fn render_nav_button(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    spec: NavButtonSpec,
    handlers: &PagerTemplateHandlers,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let has_label = model.template_parameters.show_navigation_labels && spec.label.is_some();
    let gap = look.number("gap");
    let icon_color = look.color("foreground");
    let icon_size = look.typography(11.0, 16.0).size;
    let icon = spec.icon;
    let label_position = spec.label_position;
    let label = spec.label.clone().filter(|_| has_label);
    let rtl = is_rtl(cx);
    let content: ControlPresenter<ButtonContentContext<()>> = Arc::new(move |_, _| {
        let icon_element = render_icon_source(&icon, icon_color, icon_size);
        let label_element = label.as_ref().map(|label| div().child(label.clone()).into_any_element());
        match (label_position, label_element) {
            (NavLabelPosition::BeforeIcon, Some(label_element)) => div()
                .flex()
                .when(rtl, |row| row.flex_row_reverse())
                .items_center()
                .gap(px(gap))
                .child(label_element)
                .child(icon_element)
                .into_any_element(),
            (NavLabelPosition::AfterIcon, Some(label_element)) => div()
                .flex()
                .when(rtl, |row| row.flex_row_reverse())
                .items_center()
                .gap(px(gap))
                .child(icon_element)
                .child(label_element)
                .into_any_element(),
            (_, None) => icon_element,
        }
    });

    let click = (model.enabled && !spec.disabled).then(|| {
        let set_page = handlers.set_page.clone();
        let target = spec.target;
        Arc::new(move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
            set_page(target, event, window, cx);
        }) as PagerClickHandler
    });

    render_pager_button(
        model,
        look,
        theme,
        PagerButtonSpec {
            id_namespace: spec.id_namespace,
            name: spec.label.unwrap_or_else(|| model.target_name(spec.target, cx)),
            identity: spec.target,
            role: if has_label {
                ButtonFamilyRole::Text
            } else {
                ButtonFamilyRole::Icon
            },
            content,
            interaction_disabled: spec.disabled,
            layout: PagerButtonLayout {
                min_width: look.number("button_min_width"),
                square: !has_label,
                inactive: false,
            },
        },
        click,
        window,
        cx,
    )
}

fn render_page_button(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    page: usize,
    handlers: &PagerTemplateHandlers,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let selected = page == model.current_page.min(model.page_count.saturating_sub(1));
    let label = IntegerFormatter::format(page + 1, cx);
    let content: ControlPresenter<ButtonContentContext<()>> =
        Arc::new(move |_, _| div().child(label.clone()).into_any_element());

    let click = (model.enabled && !selected).then(|| {
        let set_page = handlers.set_page.clone();
        Arc::new(move |event: &ClickEvent, window: &mut Window, cx: &mut App| set_page(page, event, window, cx))
            as PagerClickHandler
    });

    render_pager_button(
        model,
        look,
        theme,
        PagerButtonSpec {
            id_namespace: "page",
            name: model.target_name(page, cx),
            identity: page,
            role: ButtonFamilyRole::Toggle { selected },
            content,
            interaction_disabled: false,
            layout: PagerButtonLayout { min_width: look.number("button_min_width"), square: false, inactive: selected },
        },
        click,
        window,
        cx,
    )
}

fn render_gap_button(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    target: usize,
    handlers: &PagerTemplateHandlers,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let icon = model.icons.gap.clone();
    let color = look.color("muted_text");
    let size = look.number("gap_icon_size");
    let content: ControlPresenter<ButtonContentContext<()>> =
        Arc::new(move |_, _| crate::infra::icon::render_icon_source(&icon, color, size));

    let click = model.enabled.then(|| {
        let set_page = handlers.set_page.clone();
        Arc::new(move |event: &ClickEvent, window: &mut Window, cx: &mut App| set_page(target, event, window, cx))
            as PagerClickHandler
    });

    render_pager_button(
        model,
        look,
        theme,
        PagerButtonSpec {
            id_namespace: "gap",
            name: model.target_name(target, cx),
            identity: target,
            role: ButtonFamilyRole::Icon,
            content,
            interaction_disabled: false,
            layout: PagerButtonLayout { min_width: look.number("button_min_width"), square: false, inactive: false },
        },
        click,
        window,
        cx,
    )
}

struct PagerButtonSpec {
    name: SharedString,
    id_namespace: &'static str,
    identity: usize,
    role: ButtonFamilyRole,
    content: ControlPresenter<ButtonContentContext<()>>,
    interaction_disabled: bool,
    layout: PagerButtonLayout,
}

fn page_button_state(node: &mut gpui::accesskit::Node, disabled: bool, current: bool) {
    if current {
        node.set_aria_current(gpui::accesskit::AriaCurrent::Page);
    }
    if disabled {
        node.set_disabled();
    }
}

fn accessible_button(button: Stateful<Div>, name: SharedString, disabled: bool, current: bool) -> Stateful<Div> {
    button.role(gpui::Role::Button).aria_label(name).when(current || disabled, |button| {
        button.a11y_synthetic_children(move |tree| page_button_state(tree.parent_node(), disabled, current))
    })
}

fn render_pager_button(
    model: &PagerRenderModel<'_>,
    look: PartView<'_>,
    theme: &Arc<dyn PagerTheme>,
    spec: PagerButtonSpec,
    click: Option<PagerClickHandler>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let disabled = !model.enabled || spec.interaction_disabled;
    let id = SharedString::new_static(spec.id_namespace);
    let button_template = theme.button_template(look);
    let clickable = click.is_some() && !disabled;
    let button_model = ButtonRenderModel {
        id,
        data: (),
        content: spec.content,
        role: spec.role,
        state: InteractionState { disabled, ..InteractionState::default() },
        round: false,
        radius_override: std::cell::Cell::new(Some(look.number("radius"))),
        elevation: true,
        compact: false,
        ..Default::default()
    };

    let current = matches!(spec.role, ButtonFamilyRole::Toggle { selected: true }) && model.page_count > 0;
    let button = accessible_button(button_template.render(&button_model, window, cx), spec.name, disabled, current)
        .when(current && !model.page_size_open, |button| button.aria_active_descendant());
    #[cfg(any(test, feature = "test-support"))]
    let button = button.debug_selector(move || format!("pager-{}-{}", spec.id_namespace, spec.identity));
    let button = button.when_some(click.filter(|_| !disabled), |button, click| {
        button.on_click(move |event, window, cx| click(event, window, cx))
    });

    let mut slot = div().id((spec.id_namespace, spec.identity)).min_w(px(spec.layout.min_width)).child(button);
    if spec.layout.square {
        slot = slot.w(px(look.number("button_size")));
    }
    if spec.layout.inactive || disabled {
        slot = slot.cursor_default();
    } else if clickable {
        slot = slot.cursor_pointer();
    }

    slot.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{PagerPageItem, numeric_page_items};

    #[test]
    fn localized_part_names_follow_the_language_even_with_hidden_labels() {
        use super::*;
        use crate::controls::pager::{PagerBuilder, PagerIcons};
        use crate::prelude::UiText;
        use gpui::{Element, Role, accesskit::Node};

        struct Language(usize);
        impl gpui::Global for Language {}
        let text = |names: [&'static str; 2]| UiText::localized(move |cx| names[cx.global::<Language>().0].into());
        let builder = PagerBuilder::new("internal-id")
            .aria_label(text(["Pages", "Pages de résultats"]))
            .navigation(|nav| {
                nav.first(text(["First", "Première"]))
                    .previous(text(["Back", "Précédente"]))
                    .next(text(["Next", "Suivante"]))
                    .last(text(["Last", "Dernière"]))
                    .show_labels(false)
            })
            .page_size(|size| size.label(text(["Rows", "Lignes"])))
            .page_size(|size| size.options([10, 25]).value(25));
        let params = &builder.model.template_parameters;
        assert!(!params.show_navigation_labels);
        assert_eq!(builder.model.page_size, 25);
        assert_eq!(builder.model.page_size_options, [10, 25]);
        let id = SharedString::from("pager");
        let model = PagerRenderModel {
            id: &id,
            current_page: 0,
            page_count: 3,
            page_size: builder.model.page_size,
            page_size_options: &builder.model.page_size_options,
            page_size_open: false,
            page_size_active: None,
            focus_visible: false,
            enabled: true,
            style: super::PagerStyle::MinimalEdge,
            info_text: None,
            info_slot: None,
            template_parameters: params,
            icons: &PagerIcons::default(),
        };

        let check = |element: Stateful<Div>, role, expected| {
            assert_eq!(element.a11y_role(), Some(role));
            let mut node = Node::new(role);
            element.write_a11y_info(&mut node);
            assert_eq!(node.label(), Some(expected));
        };
        let app = gpui::TestAppContext::single();
        for (language, group, names, size) in [
            (0, "Pages", ["First", "Back", "Next", "Last"], "Rows"),
            (1, "Pages de résultats", ["Première", "Précédente", "Suivante", "Dernière"], "Lignes"),
        ] {
            app.update(|cx| {
                cx.set_global(Language(language));
                check(model.navigation_root(div().id("root"), cx), Role::Navigation, group);
                check(page_size_trigger(model.page_size_label(cx)), Role::ComboBox, size);
                let labels =
                    [model.first_label(cx), model.previous_label(cx), model.next_label(cx), model.last_label(cx)];
                for (label, expected) in labels.into_iter().zip(names) {
                    check(accessible_button(div().id("nav"), label.unwrap(), false, false), Role::Button, expected);
                }
                assert!(model.page_indicator(cx).is_none());
                assert_eq!(model.target_name(1, cx).as_ref(), "2");
            });
        }
    }

    #[test]
    fn accessible_buttons_keep_names_and_distinguish_disabled_from_current() {
        use gpui::{
            Element, Role,
            accesskit::{AriaCurrent, Node},
            div,
            prelude::*,
        };
        for (name, disabled, current) in [("التالي", false, false), ("السابق", true, false), ("الصفحة ٣", false, true)]
        {
            let button = super::accessible_button(div().id("internal-id"), name.into(), disabled, current);
            assert_eq!(button.a11y_role(), Some(Role::Button));
            let mut node = Node::new(Role::Button);
            button.write_a11y_info(&mut node);
            super::page_button_state(&mut node, disabled, current);
            assert_eq!(node.label(), Some(name));
            assert_eq!(node.is_disabled(), disabled);
            assert_eq!(node.aria_current(), current.then_some(AriaCurrent::Page));
        }
    }

    #[test]
    fn deferred_page_sizes_reference_the_actual_active_option() {
        use gpui::accesskit::{Node, NodeId, Role};
        for (active, expected) in [(None, None), (Some(1), Some(NodeId(42))), (Some(2), None)] {
            let mut list = Node::new(Role::ListBox);
            list.set_children(vec![NodeId(9), NodeId(42)]);
            super::page_size_active_descendant(&mut list, active);
            assert_eq!(list.active_descendant(), expected);
        }
    }

    #[test]
    fn numeric_items_expand_small_page_sets() {
        let items = numeric_page_items(2, 5, 7);
        assert_eq!(
            items,
            vec![
                PagerPageItem::Page(0),
                PagerPageItem::Page(1),
                PagerPageItem::Page(2),
                PagerPageItem::Page(3),
                PagerPageItem::Page(4),
            ]
        );
    }

    #[test]
    fn numeric_items_insert_gaps_around_middle_window() {
        let items = numeric_page_items(5, 12, 7);
        assert_eq!(
            items,
            vec![
                PagerPageItem::Page(0),
                PagerPageItem::Gap { target: 3 },
                PagerPageItem::Page(4),
                PagerPageItem::Page(5),
                PagerPageItem::Page(6),
                PagerPageItem::Gap { target: 7 },
                PagerPageItem::Page(11),
            ]
        );
    }

    #[test]
    fn numeric_items_fill_single_page_gaps_without_ellipsis() {
        let items = numeric_page_items(3, 8, 7);
        assert_eq!(
            items,
            vec![
                PagerPageItem::Page(0),
                PagerPageItem::Page(1),
                PagerPageItem::Page(2),
                PagerPageItem::Page(3),
                PagerPageItem::Page(4),
                PagerPageItem::Gap { target: 5 },
                PagerPageItem::Page(7),
            ]
        );
    }

    #[test]
    fn numeric_items_use_configured_fixed_slot_count() {
        let items = numeric_page_items(5, 20, 5);
        assert_eq!(
            items,
            vec![
                PagerPageItem::Page(0),
                PagerPageItem::Gap { target: 4 },
                PagerPageItem::Page(5),
                PagerPageItem::Gap { target: 6 },
                PagerPageItem::Page(19),
            ]
        );
    }

    #[test]
    fn numeric_items_keep_fixed_slot_count_near_end() {
        let items = numeric_page_items(11, 12, 7);
        assert_eq!(items.len(), 7);
        assert_eq!(
            items,
            vec![
                PagerPageItem::Page(0),
                PagerPageItem::Gap { target: 6 },
                PagerPageItem::Page(7),
                PagerPageItem::Page(8),
                PagerPageItem::Page(9),
                PagerPageItem::Page(10),
                PagerPageItem::Page(11),
            ]
        );
    }
}

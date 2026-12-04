//! Radix group shells and toggle items over the SDK selection/focus engine.
use xgpui_luma::style::PartRead;
use std::sync::Arc;
use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use xgpui_luma::controls::button::{ButtonRenderModel, ButtonTemplate};
use xgpui_luma::controls::toggle::ToggleData;
use xgpui_luma::controls::control_group::*;
use xgpui_luma::controls::button_family::ButtonFamilyRole;
use xgpui_luma::theme::{InteractionState, StandardBoxScale};
use crate::{ButtonVariant, Look, ScaleFamily, SemanticRole};

/// A control-group row face: the `.lss` ghost toggle at `size`.
fn item_look(
    look: &Look,
    selected: bool,
    state: InteractionState,
    size: crate::RadixSize,
    scale_factor: f32,
) -> std::sync::Arc<xgpui_luma::style::lss::Resolved> {
    let size = match size {
        crate::RadixSize::One => crate::ButtonSize::One,
        crate::RadixSize::Two => crate::ButtonSize::Two,
        crate::RadixSize::Three => crate::ButtonSize::Three,
    };
    crate::button::styled_button_template::<()>(look, ButtonVariant::Ghost, crate::Paint::accent(), size).resolve_face(
        ButtonFamilyRole::Toggle { selected },
        state,
        scale_factor,
    )
}

/// The Radix control-group frame drawn from `.lss` (`style/control_group.lss`); rows are the ghost toggle at
/// the look's size. Follows the look's later edits.
pub fn control_group_theme(look: &Look) -> Arc<dyn ControlGroupTheme> {
    let size = match look.size() {
        crate::RadixSize::One => crate::ButtonSize::One,
        crate::RadixSize::Two => crate::ButtonSize::Two,
        crate::RadixSize::Three => crate::ButtonSize::Three,
    };
    let metrics = look.clone();
    Arc::new(StyledControlGroupTheme::new(
        xgpui_luma::style::StyleBinding::new("control_group", crate::textfield::live_source(look)),
        crate::button::styled_button_template::<()>(look, ButtonVariant::Ghost, crate::Paint::accent(), size),
        Arc::new(move || metrics.metrics_for(metrics.size())),
    ))
}
/// SDK group shell. Pair with [`control_group_item_template`] for Radix item chrome.
pub fn control_group_template<T: ControlGroupItemLike + 'static>(look: &Look) -> ControlGroupTemplate<T> {
    control_group_template_with_theme(control_group_theme(look))
}
/// The joined icon group's shell: the look's `control_group.lss` `icon_group` variant.
fn icon_group_shell(look: &Look) -> StyledControlGroupTheme {
    StyledControlGroupTheme::new(
        xgpui_luma::style::StyleBinding::new("control_group", crate::textfield::live_source(look))
            .variant("icon_group"),
        crate::button::styled_button_template::<()>(
            look,
            ButtonVariant::Ghost,
            crate::Paint::accent(),
            crate::ButtonSize::Two,
        ),
        {
            let look = look.clone();
            Arc::new(move || look.metrics_for(look.size()))
        },
    )
}

/// Joined Radix toggle-group shell, composed through the SDK item-layout API. Its fill, edge and corners
/// are the look's `control_group.lss` (`variant icon_group`).
pub fn icon_group_template<T: ControlGroupItemLike + 'static>(look: &Look) -> ControlGroupTemplate<T> {
    let shell = icon_group_shell(look);
    let template = control_group_item_layout_template(move |items, model, _, _| {
        let style = shell.resolve_list_style(model.enabled);
        let frame = style.root();
        div()
            .relative()
            .flex()
            .items_center()
            .when(model.layout == ControlGroupLayout::Vertical, |shell| shell.flex_col())
            .rounded(px(frame.number("radius")))
            .bg(frame.color("background"))
            .border(px(frame.number("border_width")))
            .border_color(frame.color("border"))
            .children(items.into_elements().map(|item| div().flex_none().child(item)))
    });
    Arc::new(move |model, handlers, window, cx| template(model, handlers, window, cx).flex().items_start())
}

fn item_template<T: ControlGroupItemLike + 'static>(
    look: &Look,
    size: crate::RadixSize,
) -> ControlGroupItemElementTemplate<T> {
    let look = look.clone();
    Arc::new(move |item, custom, window, cx| {
        let scale = StandardBoxScale::compute(&look.metrics_for(size), window.scale_factor());
        let state = InteractionState { focused: item.state.focus_visible, ..item.state.interaction_state() };
        let face = item_look(&look, item.selected, state, size, window.scale_factor());
        let palette = face.root();
        let typography = palette.typography(14.0, 20.0);
        let foreground = palette.color("foreground");
        let height = palette.number("height");
        let content = match custom {
            Some(custom) => {
                let content_model = ControlGroupItemRenderModel {
                    group_id: item.group_id,
                    stylesheet: item.stylesheet,
                    layout: item.layout,
                    item: item.item,
                    index: item.index,
                    sibling_count: item.sibling_count,
                    selected: item.selected,
                    selection_progress: item.selection_progress,
                    active: item.active,
                    enabled: item.enabled,
                    state: item.state,
                    selection_mode: item.selection_mode,
                    foreground: Some(foreground),
                };
                custom(&content_model, window, cx)
            }
            None => div().child(item.item.label().clone()).into_any_element(),
        };
        let radius = scale.radius;
        div()
            .id((item.item.id().clone(), 0usize))
            .relative()
            .h(px(height))
            .min_h(px(height))
            .flex()
            .items_center()
            .justify_center()
            .px(px(palette.number("padding_x")))
            .rounded(px(radius))
            .bg(palette.color("background"))
            .text_color(foreground)
            .font_family(palette.font_family_name())
            .text_size(px(typography.size))
            .line_height(px(typography.line_height))
            .font_weight(typography.weight)
            .border_1()
            .border_color(palette.painted("border").unwrap_or_else(gpui::transparent_black))
            .when(!item.state.disabled, |row| row.cursor_pointer())
            .child(content)
            .child(xgpui_luma::infra::focus_adorner::FocusAdorner::new(look.metrics().focus).overlay(
                palette.color("focus_border"),
                item.state.focus_visible && !item.state.disabled,
                radius,
                true,
            ))
    })
}
/// Radix toggle row; SDK item-content overrides are retained inside this chrome.
pub fn control_group_item_template<T: ControlGroupItemLike + 'static>(
    look: &Look,
    size: crate::RadixSize,
) -> ControlGroupItemElementTemplate<T> {
    item_template(look, size)
}
/// Toggle items for an icon group, composed with the SDK toggle renderer.
/// Supply this through `ControlGroupBuilder::item_template`; content supplies only
/// text, icons, or both; the SDK renders adjoining rectangular toggle faces.
pub fn icon_group_item_template<T>(
    look: &Look,
    size: crate::RadixSize,
    content: impl Fn(&T) -> AnyElement + Send + Sync + 'static,
) -> ControlGroupItemTemplate<T>
where
    T: ControlGroupItemLike + Clone + Send + Sync + 'static,
{
    let size = match size {
        crate::RadixSize::One => crate::ButtonSize::One,
        crate::RadixSize::Two => crate::ButtonSize::Two,
        crate::RadixSize::Three => crate::ButtonSize::Three,
    };
    let look = look.clone();
    let content = Arc::new(content);
    make_control_group_item_template(move |item, window, cx| {
        let template = Arc::new(IconGroupToggleTemplate {
            look: look.clone(),
            size,
            first: item.index == 0,
            last: item.index + 1 == item.sibling_count,
            layout: item.layout,
        });
        let content = content.clone();
        animated_toggle_button_item_template(template, false, move |item| content(item))(item, window, cx)
    })
}

// Look-owned presentation adapter: the SDK still renders every toggle face,
// custom content, focus overlay, disabled state, and selection transition.
struct IconGroupToggleTemplate {
    look: Look,
    size: crate::ButtonSize,
    first: bool,
    last: bool,
    layout: ControlGroupLayout,
}

impl ButtonTemplate<ToggleData> for IconGroupToggleTemplate {
    fn render(
        &self,
        model: &ButtonRenderModel<ToggleData>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let template = crate::button::styled_button_template::<ToggleData>(
            &self.look,
            ButtonVariant::Solid,
            crate::Paint::accent(),
            self.size,
        )
        .variant("icon_group");
        let height = template.resolve_face(model.role, model.state, window.scale_factor()).root().number("height");
        let model = ButtonRenderModel {
            id: model.id.clone(),
            data: model.data,
            content: model.content.clone(),
            role: model.role,
            state: model.state,
            compact: true,
            elevation: false,
            round: false,
            radius_override: std::cell::Cell::new(Some(self.look.radii().medium)),
            ..Default::default()
        };
        let focus_color = self.look.resolve_role(SemanticRole::Focus).hsla();
        let first = self.first;
        let last = self.last;
        let radius = px(self.look.radii().medium);
        let separator = !last;
        let vertical = self.layout == ControlGroupLayout::Vertical;
        let border = self.look.resolve_step(ScaleFamily::Gray, 6).hsla();
        let focus = xgpui_luma::infra::focus_adorner::FocusAdorner::new(self.look.metrics().focus);
        let outset = px(focus.width);
        let focus_radius = radius + outset;
        let outline = focus
            .overlay(focus_color, model.state.focused && !model.state.disabled, 0.0, true)
            .top(-outset)
            .right(-outset)
            .bottom(-outset)
            .left(-outset)
            .when(first && !vertical, |ring| ring.rounded_tl(focus_radius).rounded_bl(focus_radius))
            .when(last && !vertical, |ring| ring.rounded_tr(focus_radius).rounded_br(focus_radius))
            .when(first && vertical, |ring| ring.rounded_tl(focus_radius).rounded_tr(focus_radius))
            .when(last && vertical, |ring| ring.rounded_bl(focus_radius).rounded_br(focus_radius));
        template
            .with_modifier(move |face, _| {
                face.border_0()
                    .rounded_none()
                    .min_w(px(height))
                    .when(first && !vertical, |face| face.rounded_tl(radius).rounded_bl(radius))
                    .when(last && !vertical, |face| face.rounded_tr(radius).rounded_br(radius))
                    .when(first && vertical, |face| face.rounded_tl(radius).rounded_tr(radius))
                    .when(last && vertical, |face| face.rounded_bl(radius).rounded_br(radius))
                    .when(separator && !vertical, |face| face.border_r_1().border_color(border))
                    .when(separator && vertical, |face| face.border_b_1().border_color(border))
            })
            .render(&model, window, cx)
            // Draw above neighboring faces without changing item or group bounds.
            .child(gpui::deferred(outline))
            .debug_selector(|| model.id.to_string())
    }
}

/// Themed SDK group builder, retaining selection, callbacks, and focus policies.
pub fn control_group_builder<T: ControlGroupItemLike + 'static>(
    look: &Look,
    id: impl Into<SharedString>,
    size: crate::RadixSize,
) -> ControlGroupBuilder<T> {
    ControlGroupBuilder::new(id)
        .stylesheet(&look.stylesheet_snapshot())
        .motion_defaults(look.motion_defaults().control_group)
        .template(control_group_template(look))
        .item_element_template(control_group_item_template(look, size))
}
/// Horizontal SDK icon-toolbar shell. Supply toggle items with
/// [`icon_group_item_template`] through the returned builder's `item_template`.
/// Item size belongs to that template, independently of the group shell.
pub fn icon_group_builder<T: ControlGroupItemLike + 'static>(
    look: &Look,
    id: impl Into<SharedString>,
) -> ControlGroupBuilder<T> {
    xgpui_luma::controls::icon_group::new(id)
        .horizontal()
        .template(icon_group_template(look))
        .stylesheet(&look.stylesheet_snapshot())
        .motion_defaults(look.motion_defaults().control_group)
}

/// Colors equal to rounding (`.lss` values pass through f32 HSL conversions).
#[cfg(test)]
pub(crate) fn assert_close(a: gpui::Hsla, b: gpui::Hsla) {
    let (x, y) = (a.to_rgb(), b.to_rgb());
    let near = [(x.r, y.r), (x.g, y.g), (x.b, y.b), (x.a, y.a)].iter().all(|(p, q)| (p - q).abs() < 2e-3);
    assert!(near, "{a:?} vs {b:?}");
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui::{Render, TestAppContext, Window, point};

    /// The icon group shell is a bordered surface from `control_group.lss` (`variant icon_group`): a 1px
    /// gray 6 edge and the medium corner, with no drop shadow.
    #[test]
    fn icon_group_shell_is_a_bordered_surface() {
        let look = Look::built_in();
        for mode in [xgpui_luma::theme::ThemeMode::Light, xgpui_luma::theme::ThemeMode::Dark] {
            look.set_mode(mode);
            let style = icon_group_shell(&look).resolve_list_style(true);
            let frame = style.root();
            assert_eq!((frame.number("border_width"), frame.number("radius")), (1.0, 4.0), "{mode:?}");
            assert_close(frame.color("border"), look.resolve_step(ScaleFamily::Gray, 6).hsla());
            assert_close(frame.color("background"), look.resolve_role(SemanticRole::Surface).hsla());
        }
    }

    struct Harness {
        group: ControlGroup<ControlGroupItem>,
        changes: usize,
    }
    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().size_full().child(self.group.clone())
        }
    }

    #[test]
    fn icon_groups_compose_sdk_toggles_with_custom_content_and_group_input() {
        for multiple in [false, true] {
            for size in [crate::RadixSize::One, crate::RadixSize::Two, crate::RadixSize::Three] {
                let mut app = TestAppContext::single();
                let (view, cx) = app.add_window_view(|window, cx| {
                    window.activate_window();
                    xgpui_luma::focus::bind_default_focus_keys(cx);
                    xgpui_luma::key_handling::bind_default_control_keys(cx);
                    let look = Look::built_in();
                    let template = icon_group_item_template(&look, size, |item: &ControlGroupItem| {
                        let selector = format!("glyph-{}", item.id());
                        div()
                            .id(item.id().clone())
                            .debug_selector(move || selector.clone())
                            .size(px(12.0))
                            .child(item.label().clone())
                            .into_any_element()
                    });
                    let mut builder = icon_group_builder(&look, "icons")
                        .items([
                            ControlGroupItem::new("a").label("A"),
                            ControlGroupItem::new("b").label("B"),
                            ControlGroupItem::new("c").label("C").enabled(false),
                        ])
                        .item_template(template)
                        .on_value_changed(cx, |owner: &mut Harness, _, _, _, _| owner.changes += 1);
                    if multiple {
                        builder = builder.multiple().independent_toggles(true);
                    }
                    Harness { group: builder.spawn(cx), changes: 0 }
                });
                cx.run_until_parked();
                let click = |cx: &mut gpui::VisualTestContext, selector: &'static str| {
                    let bounds = cx.debug_bounds(selector).expect("custom glyph rendered inside SDK toggle");
                    cx.simulate_click(bounds.center(), Default::default());
                    cx.run_until_parked();
                };
                click(cx, "glyph-a");
                click(cx, "glyph-b");
                click(cx, "glyph-c");
                cx.update(|_, app| {
                    let harness = view.read(app);
                    let selected = harness.group.read(app).selected_ids();
                    assert_eq!(selected, if multiple { vec!["a", "b"] } else { vec!["b"] });
                    assert_eq!(harness.changes, 2);
                });
                cx.simulate_keystrokes("right space");
                cx.run_until_parked();
                let group = cx.update(|_, app| view.read(app).group.clone());
                cx.update(|_, app| {
                    assert_eq!(group.read(app).active_id(), Some(&"a".into()), "keyboard skips disabled C");
                    assert_eq!(group.read(app).selected_ids().iter().any(|id| id == "a"), !multiple);
                    assert_eq!(view.read(app).changes, 3);
                });
                // The existing toggle renderer supplies a square face at the requested Radix size.
                cx.update(|window, _| {
                    let height = crate::button_box_for(
                        match size {
                            crate::RadixSize::One => crate::ButtonSize::One,
                            crate::RadixSize::Two => crate::ButtonSize::Two,
                            crate::RadixSize::Three => crate::ButtonSize::Three,
                        },
                        crate::Radius::Full,
                    )
                    .height;
                    assert!(window.painted_quads().iter().any(|quad| {
                        quad.bounds.size.width == px(height).scale(window.scale_factor())
                            && quad.bounds.size.height == px(height).scale(window.scale_factor())
                    }));
                });
                group.update(cx, |group, cx| group.set_enabled(false, cx));
                cx.run_until_parked();
                click(cx, "glyph-b");
                cx.simulate_keystrokes("space");
                cx.run_until_parked();
                cx.update(|_, app| assert_eq!(view.read(app).changes, 3));
            }
        }
    }

    #[test]
    fn joined_toggle_faces_support_text_and_icons_without_gaps() {
        for mode in [xgpui_luma::theme::ThemeMode::Light, xgpui_luma::theme::ThemeMode::Dark] {
            for vertical in [false, true] {
                for content_kind in 0..3 {
                    let look = Look::built_in();
                    look.set_mode(mode);
                    let mut app = TestAppContext::single();
                    let paint_look = look.clone();
                    let (_, cx) = app.add_window_view(|_, cx| {
                        let template = icon_group_item_template(
                            &paint_look,
                            crate::RadixSize::Two,
                            move |item: &ControlGroupItem| {
                                let selector = format!("content-{}", item.id());
                                div()
                                    .id(item.id().clone())
                                    .debug_selector(move || selector.clone())
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .when(content_kind != 1, |row| row.child(div().size(px(15.0))))
                                    .when(content_kind != 0, |row| row.child(item.label().clone()))
                                    .into_any_element()
                            },
                        );
                        let mut builder = icon_group_builder(&paint_look, "joined")
                            .items([
                                ControlGroupItem::new("a").label("Align left"),
                                ControlGroupItem::new("b").label("Center"),
                                ControlGroupItem::new("c").label("Align right"),
                            ])
                            .selected("b")
                            .item_template(template);
                        if vertical {
                            builder = builder.vertical();
                        }
                        Harness { group: builder.spawn(cx), changes: 0 }
                    });
                    cx.simulate_mouse_move(point(px(1000.0), px(1000.0)), None, Default::default());
                    cx.run_until_parked();
                    let a = cx.debug_bounds("joined-a").unwrap();
                    let b = cx.debug_bounds("joined-b").unwrap();
                    let c = cx.debug_bounds("joined-c").unwrap();
                    if vertical {
                        assert_eq!(a.bottom(), b.top());
                        assert_eq!(b.bottom(), c.top());
                    } else {
                        assert_eq!(a.right(), b.left());
                        assert_eq!(b.right(), c.left());
                    }
                    if content_kind != 0 {
                        assert!(a.size.width > a.size.height, "text items can grow beyond square icon targets");
                    }
                    let content = cx.debug_bounds("content-a").unwrap();
                    assert!(
                        content.left() >= a.left() && content.right() <= a.right(),
                        "custom content fits its toggle"
                    );
                    cx.update(|window, _| {
                        let quads = window.painted_quads();
                        let radius = px(look.radii().medium).scale(window.scale_factor());
                        let face = |bounds: gpui::Bounds<gpui::Pixels>| {
                            quads
                                .iter()
                                .find(|quad| {
                                    quad.bounds == bounds.scale(window.scale_factor())
                                        && quad.background.as_solid().is_some_and(|color| color.a > 0.0)
                                })
                                .expect("painted toggle face")
                        };
                        let first = face(a).corner_radii;
                        let middle = face(b).corner_radii;
                        let last = face(c).corner_radii;
                        assert_eq!(first.top_left, radius, "first face owns its outer radius");
                        assert_eq!(last.bottom_right, radius, "last face owns its outer radius");
                        assert_eq!(middle.top_left, px(0.0).scale(window.scale_factor()));
                        if vertical {
                            assert_eq!(first.bottom_left, px(0.0).scale(window.scale_factor()));
                        } else {
                            assert_eq!(first.top_right, px(0.0).scale(window.scale_factor()));
                        }
                        let divider = look.resolve_step(ScaleFamily::Gray, 6).hsla();
                        let mut separator_faces = Vec::new();
                        // Item faces only: the group's outer border may share the divider color.
                        let items = [a, b, c].map(|item| item.scale(window.scale_factor()));
                        for quad in quads.iter().filter(|quad| {
                            quad.border_color == divider
                                && items.contains(&quad.bounds)
                                && if vertical {
                                    quad.border_widths.bottom > px(0.0).scale(window.scale_factor())
                                } else {
                                    quad.border_widths.right > px(0.0).scale(window.scale_factor())
                                }
                        }) {
                            // GPUI splits border paint into clipped quads for each face.
                            if !separator_faces.contains(&quad.bounds) {
                                separator_faces.push(quad.bounds);
                            }
                        }
                        assert_eq!(separator_faces.len(), 2, "only adjacent items have separators");
                        let tint = look.resolve_step(ScaleFamily::Color, 3).hsla();
                        assert!(
                            quads.iter().any(|quad| quad.background.as_solid().is_some_and(|color| (color.h - tint.h)
                                .abs()
                                < 0.00001
                                && (color.s - tint.s).abs() < 0.00001
                                && (color.l - tint.l).abs() < 0.00001
                                && color.a == tint.a)),
                            "selection uses the Radix accent tint"
                        );
                    });
                }
            }
        }
    }

    #[test]
    fn focus_outlines_follow_first_middle_last_and_single_item_corners() {
        use gpui::Focusable;
        for vertical in [false, true] {
            for count in 1..=3 {
                for index in 0..count {
                    let look = Look::built_in();
                    let metrics = look.metrics();
                    let mut app = TestAppContext::single();
                    let (_, cx) = app.add_window_view(|window, cx| {
                        window.activate_window();
                        let id = ["a", "b", "c"][index];
                        let mut builder = icon_group_builder(&look, "position")
                            .items(["a", "b", "c"].into_iter().take(count).map(ControlGroupItem::new))
                            .active(id)
                            .selected(id)
                            .item_template(icon_group_item_template(
                                &look,
                                crate::RadixSize::Two,
                                |_: &ControlGroupItem| div().size(px(16.0)).into_any_element(),
                            ))
                            .with_template_modifier(|root, _| root.m(px(8.0)));
                        if vertical {
                            builder = builder.vertical();
                        }
                        let group = builder.spawn(cx);
                        group.read(cx).focus_handle(cx).focus(window, cx);
                        Harness { group, changes: 0 }
                    });
                    cx.run_until_parked();
                    let bounds = cx.debug_bounds(["position-a", "position-b", "position-c"][index]).unwrap();
                    cx.update(|window, _| {
                        let width = px(metrics.focus.width);
                        let outer = bounds.dilate(width).scale(window.scale_factor());
                        let radius = (px(crate::RadixRadii::DEFAULT.medium) + width).scale(window.scale_factor());
                        let zero = px(0.0).scale(window.scale_factor());
                        let first = index == 0;
                        let last = index + 1 == count;
                        let expected = gpui::Corners {
                            top_left: if first { radius } else { zero },
                            top_right: if if vertical { first } else { last } {
                                radius
                            } else {
                                zero
                            },
                            bottom_left: if if vertical { last } else { first } {
                                radius
                            } else {
                                zero
                            },
                            bottom_right: if last { radius } else { zero },
                        };
                        let color = look.resolve_role(SemanticRole::Focus).hsla();
                        let quads = window.painted_quads();
                        let rings: Vec<_> = quads.iter().filter(|quad| quad.border_color == color).collect();
                        assert!(!rings.is_empty(), "focused item has an outline");
                        for ring in rings {
                            assert_eq!(ring.bounds, outer, "outline sits outside only the focused face");
                            assert_eq!(
                                ring.corner_radii, expected,
                                "count={count}, index={index}, vertical={vertical}"
                            );
                        }
                    });
                }
            }
        }
    }

    #[test]
    fn selected_toggle_colors_match_soft_text_fields() {
        for mode in [xgpui_luma::theme::ThemeMode::Light, xgpui_luma::theme::ThemeMode::Dark] {
            let look = Look::built_in();
            look.set_mode(mode);
            for hovered in [false, true] {
                let toggle = crate::button::styled_button_template::<ToggleData>(
                    &look,
                    ButtonVariant::Solid,
                    crate::Paint::accent(),
                    crate::ButtonSize::Two,
                )
                .variant("icon_group")
                .resolve_face(
                    ButtonFamilyRole::Toggle { selected: true },
                    InteractionState { hovered, ..Default::default() },
                    1.0,
                );
                use xgpui_luma::style::PartRead;
                let field = crate::textfield::textfield_theme_with(&look, crate::TextFieldVariant::Soft)
                    .resolve(xgpui_luma::controls::textfield::TextFieldState { hovered, ..Default::default() }, true);
                crate::control_group::assert_close(toggle.root().color("background"), field.background);
                // The group draws the ring in the focus role, as the soft field does.
                crate::control_group::assert_close(look.resolve_role(SemanticRole::Focus).hsla(), field.focus_border);
            }
        }
    }
}

use super::super::rotation::FieldRotation;
use super::paint_vector::{has_non_zero_corner_radius, paint_corner_occluder, paint_domain_background, paint_domain_border};
use super::state::{ColorFieldRenderer, ColorFieldState, FieldThumbPosition};
use crate::color_slider::color_thumb::ColorThumb;
use crate::style::{ActiveTheme as _, ElementExt as _, StyledExt as _};
use gpui::{prelude::*, *};
use std::sync::Arc;
use xgpui_luma::style::PartRead;
use xgpui_luma::style::lss::{PartId, Resolved};
use xgpui_luma::theme::InteractionState;

#[derive(Clone)]
struct ColorFieldDrag(EntityId);

impl Render for ColorFieldDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl Render for ColorFieldState {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ColorField::new(&cx.entity())
    }
}

#[derive(IntoElement)]
pub struct ColorField {
    state: Entity<ColorFieldState>,
}

struct ColorFieldLayout {
    style: StyleRefinement,
    /// Whether the domain is an unturned rectangle (a turned one is drawn like any other polygon).
    is_rect: bool,
    is_circle: bool,
    rotation: FieldRotation,
    corner_radii: Corners<Pixels>,
    border_color: Hsla,
    border_width: Pixels,
    /// The field's opacity: below 1 while drawn disabled.
    opacity: f32,
    /// The field's `.lss` as resolved: the thumb's rings and shadow.
    lss: Arc<Resolved>,
    outside_color: Hsla,
    show_border: bool,
    renderer: ColorFieldRenderer,
    background_painter: Option<super::state::ColorFieldBackgroundPainter>,
    cached_image: Option<Arc<RenderImage>>,
    samples_per_axis: usize,
    thumb_size: Pixels,
    thumb_offset: Pixels,
    thumb_color: Hsla,
    thumb_painter: Option<crate::color_slider::color_thumb::ColorThumbPainter>,
    thumb_uv: (f32, f32),
    thumb_position: FieldThumbPosition,
    should_clip_rect_surface: bool,
    disabled: bool,
}

/// The field's edge in `style`: its color and width, or `None` when it draws none.
fn field_edge(style: &Resolved) -> Option<(Hsla, f32)> {
    let field = style.part(PartId::new("field"));
    let width = field.number("border_width");
    let color = field.painted("border")?;
    (width > 0.0).then_some((color, width))
}

impl ColorField {
    pub fn new(state: &Entity<ColorFieldState>) -> Self {
        Self { state: state.clone() }
    }

    fn compute_layout(state: &ColorFieldState, style: Arc<Resolved>, window: &Window, cx: &App) -> ColorFieldLayout {
        let domain = state.domain.as_ref();
        let model = state.model.as_ref();
        let edge = field_edge(&style);
        let thumb_size = state.drawn_thumb_size();
        // A builder's own corner radius wins over the `.lss` one; a radius is at most half the short side.
        let lss_radius = style.part(PartId::new("field")).number_opt("radius").map(px);
        let half_short = (state.bounds.size.width.min(state.bounds.size.height) / 2.0).max(px(0.0));
        let corner_radii = state.resolved_corner_radii(window, lss_radius);
        let corner_radii = Corners {
            top_left: corner_radii.top_left.min(half_short),
            top_right: corner_radii.top_right.min(half_short),
            bottom_left: corner_radii.bottom_left.min(half_short),
            bottom_right: corner_radii.bottom_right.min(half_short),
        };

        ColorFieldLayout {
            style: state.style.clone(),
            is_rect: domain.is_rect() && state.field_rotation().is_identity(),
            is_circle: domain.is_circle(),
            rotation: state.field_rotation(),
            corner_radii,
            border_color: edge.map(|(color, _)| color).unwrap_or(transparent_black()),
            border_width: px(edge.map(|(_, width)| width).unwrap_or(0.0)),
            opacity: style.part(PartId::new("field")).opacity(),
            lss: style,
            outside_color: cx.theme().background,
            show_border: state.show_border && edge.is_some(),
            renderer: state.renderer,
            background_painter: state.background_painter.clone(),
            cached_image: state.cached_image(),
            samples_per_axis: state.samples_per_axis,
            thumb_size: px(thumb_size),
            thumb_offset: px(-thumb_size * 0.5),
            thumb_color: model.thumb_color(&state.hsv),
            thumb_painter: state.thumb_painter.clone().map(|painter| {
                let hsv = state.hsv;
                Arc::new(move |bounds, window: &mut Window, cx: &mut App| painter(bounds, hsv, window, cx))
                    as crate::color_slider::color_thumb::ColorThumbPainter
            }),
            thumb_uv: state.thumb_uv(domain, model),
            thumb_position: state.thumb_position,
            should_clip_rect_surface: domain.is_rect()
                && state.field_rotation().is_identity()
                && state.thumb_position != FieldThumbPosition::EdgeToEdge,
            disabled: state.disabled,
        }
    }

    fn build_background_layer(
        layout: &ColorFieldLayout,
        domain: Arc<dyn super::super::domain::FieldDomain2D>,
        model: Arc<dyn super::super::model::ColorFieldModel2D>,
        hsv: crate::color_slider::color_spec::Hsv,
    ) -> AnyElement {
        if let Some(painter) = &layout.background_painter {
            let painter = painter.clone();
            let samples = layout.samples_per_axis;
            let border = layout.border_color;
            let border_width = layout.border_width.as_f32();
            let rotation = layout.rotation;
            let show_border = layout.show_border && !layout.is_rect && !layout.is_circle;
            return canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    if painter(bounds, hsv, window, cx).is_err() {
                        paint_domain_background(
                            window,
                            bounds,
                            domain.as_ref(),
                            model.as_ref(),
                            hsv,
                            samples,
                            rotation,
                        );
                    }
                    if show_border {
                        paint_domain_border(window, bounds, domain.as_ref(), border, border_width, rotation);
                    }
                },
            )
            .size_full()
            .into_any_element();
        }
        match layout.renderer {
            ColorFieldRenderer::Vector => canvas(move |_, _, _| (), {
                let domain = domain.clone();
                let model = model.clone();
                let border_color = layout.border_color;
                let border_width = layout.border_width.as_f32();
                let rotation = layout.rotation;
                let show_border = layout.show_border;
                let is_rect = layout.is_rect;
                let is_circle = layout.is_circle;
                let samples_per_axis = layout.samples_per_axis;
                move |bounds, _, window, _| {
                    paint_domain_background(
                        window,
                        bounds,
                        domain.as_ref(),
                        model.as_ref(),
                        hsv,
                        samples_per_axis,
                        rotation,
                    );
                    if show_border && !is_rect && !is_circle {
                        paint_domain_border(window, bounds, domain.as_ref(), border_color, border_width, rotation);
                    }
                }
            })
            .size_full()
            .into_any_element(),
            ColorFieldRenderer::RasterImage => {
                let cached_image = layout.cached_image.clone();
                let has_cached_image = cached_image.is_some();
                let border_color = layout.border_color;
                let border_width = layout.border_width.as_f32();
                let rotation = layout.rotation;
                let show_border = layout.show_border;
                let is_rect = layout.is_rect;
                let is_circle = layout.is_circle;

                div()
                    .size_full()
                    .relative()
                    .when_some(cached_image, |this, image| {
                        this.child(img(ImageSource::Render(image)).size_full().absolute().top_0().left_0())
                    })
                    // Intentionally no vector fallback here in raster mode.
                    // This avoids large first-frame quad bursts before image cache is ready.
                    .when(!has_cached_image, |this| this)
                    .when(show_border && !is_rect && !is_circle, |this| {
                        this.child(
                            canvas(move |_, _, _| (), {
                                let domain = domain.clone();
                                move |bounds, _, window, _| {
                                    paint_domain_border(
                                        window,
                                        bounds,
                                        domain.as_ref(),
                                        border_color,
                                        border_width,
                                        rotation,
                                    );
                                }
                            })
                            .absolute()
                            .inset_0()
                            .size_full(),
                        )
                    })
                    .into_any_element()
            }
        }
    }

    fn thumb_node(layout: &ColorFieldLayout) -> Div {
        div()
            .absolute()
            .left(relative(layout.thumb_uv.0.clamp(0.0, 1.0)))
            .top(relative(layout.thumb_uv.1.clamp(0.0, 1.0)))
            .ml(layout.thumb_offset)
            .mt(layout.thumb_offset)
            .size(layout.thumb_size)
            .rounded_full()
            .shadow(layout.lss.part(PartId::new("thumb")).box_shadow())
            .child(
                ColorThumb::new(layout.thumb_size)
                    .color(layout.thumb_color)
                    .active(false)
                    .ringed(&layout.lss)
                    .when_some(layout.thumb_painter.clone(), |thumb, painter| thumb.background_painter(painter)),
            )
    }

    fn with_global_mouse_watch(root: Stateful<Div>, state_entity: Entity<ColorFieldState>) -> Stateful<Div> {
        root.child(
            canvas(|bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal), {
                let state_entity = state_entity.clone();
                move |_bounds: Bounds<Pixels>, hitbox: Hitbox, window, cx| {
                    let pointer = window.mouse_position();
                    let hovered = hitbox.is_hovered(window);
                    let has_any_drag = cx.has_active_drag();

                    state_entity.update(cx, |state, _| {
                        let external_drag_active = has_any_drag && !state.is_interaction_active();
                        state.update_cursor_state(pointer, hovered, external_drag_active, window, &hitbox);
                    });

                    // Capture before popover/overlay bubble handlers can stop propagation.
                    // An active gesture continues outside this element's hitbox.
                    window.on_mouse_event({
                        let state_entity = state_entity.clone();
                        move |ev: &MouseMoveEvent, phase, window, cx| {
                            if !phase.capture() {
                                return;
                            }

                            state_entity.update(cx, |state, cx| {
                                if state.is_interaction_active() {
                                    state.handle_active_move(ev.position, window, cx);
                                    cx.stop_propagation();
                                }
                            });
                        }
                    });

                    // End interaction even when release occurs outside this element.
                    window.on_mouse_event({
                        let state_entity = state_entity.clone();
                        move |ev: &MouseUpEvent, phase, window, cx| {
                            if !phase.capture() || ev.button != MouseButton::Left {
                                return;
                            }
                            state_entity.update(cx, |state, cx| {
                                if state.is_interaction_active() {
                                    state.handle_pointer_release(ev.position, window, cx);
                                    cx.stop_propagation();
                                }
                            });
                        }
                    });
                }
            })
            .absolute()
            .inset_0(),
        )
    }

    fn with_interaction_handlers(
        root: Stateful<Div>,
        state_entity: Entity<ColorFieldState>,
        entity_id: EntityId,
        window: &mut Window,
    ) -> Stateful<Div> {
        root.on_mouse_down(
            MouseButton::Left,
            window.listener_for(
                &state_entity,
                |state: &mut ColorFieldState,
                 ev: &MouseDownEvent,
                 window: &mut Window,
                 cx: &mut Context<ColorFieldState>| {
                    if state.disabled || !state.contains_pointer(ev.position) {
                        return;
                    }
                    state.finish_keyboard_adjustment(cx);
                    if state.pointer_focus == xgpui_luma::interaction::PointerFocusPolicy::Focus {
                        state.focus_handle(cx).focus(window, cx);
                    }
                    state.begin_interaction(cx);
                    cx.stop_propagation();
                    state.update_from_mouse(ev.position, window, cx);
                    cx.notify();
                },
            ),
        )
        .on_mouse_up(
            MouseButton::Left,
            window.listener_for(
                &state_entity,
                |state: &mut ColorFieldState,
                 ev: &MouseUpEvent,
                 window: &mut Window,
                 cx: &mut Context<ColorFieldState>| {
                    state.handle_pointer_release(ev.position, window, cx);
                },
            ),
        )
        .on_hover(window.listener_for(
            &state_entity,
            |state: &mut ColorFieldState, hovered: &bool, _: &mut Window, cx: &mut Context<ColorFieldState>| {
                state.handle_hover(hovered, cx);
            },
        ))
        .on_mouse_move(window.listener_for(
            &state_entity,
            |state: &mut ColorFieldState, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<ColorFieldState>| {
                state.update_hover_inside_domain(ev.position, cx);
            },
        ))
        .on_drag(ColorFieldDrag(entity_id), |drag: &ColorFieldDrag, _, _, cx: &mut App| {
            cx.stop_propagation();
            cx.new(|_| drag.clone())
        })
        .on_drag_move(window.listener_for(
            &state_entity,
            move |state: &mut ColorFieldState,
                  ev: &DragMoveEvent<ColorFieldDrag>,
                  window: &mut Window,
                  cx: &mut Context<ColorFieldState>| {
                if !state.is_interaction_active() {
                    return;
                }
                if ev.drag(cx).0 != entity_id {
                    return;
                }
                state.update_from_mouse(ev.event.position, window, cx);
            },
        ))
    }

    fn with_prepaint(root: Stateful<Div>, state_entity: Entity<ColorFieldState>) -> Stateful<Div> {
        root.on_prepaint(move |bounds, _, cx| {
            state_entity.update(cx, |state, cx| {
                state.refresh_bounds_and_render_cache(bounds, cx);
            });
        })
    }
}

impl RenderOnce for ColorField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state_entity = self.state.clone();
        let entity_id = state_entity.entity_id();
        let (focus_handle, style) = state_entity.update(cx, |state, cx| {
            let focus = state.prepare_focus(window, cx);
            let live = InteractionState {
                hovered: state.hovered(),
                pressed: state.is_interaction_active(),
                focused: focus.is_focused(window),
                ..InteractionState::default()
            };
            let style = state.resolve_style(live);
            // A field with its own `.lss` takes its thumb size from it (input limits included).
            state.lss_thumb_size = state.style_binding.is_some().then(|| style.root().number("thumb_size").max(1.0));
            (focus, style)
        });
        let state = state_entity.read(cx);
        let domain = state.domain.clone();
        let model = state.model.clone();
        let hsv = state.hsv;
        let layout = Self::compute_layout(state, style, window, cx);
        let background_layer = Self::build_background_layer(&layout, domain.clone(), model.clone(), hsv);

        let root = div()
            .id(state.id.clone())
            .track_focus(&focus_handle)
            .on_key_down(window.listener_for(&state_entity, ColorFieldState::handle_key_down))
            .on_key_up(window.listener_for(&state_entity, ColorFieldState::handle_key_up))
            .size_full()
            .relative()
            .when(layout.disabled, |this| this.cursor_not_allowed())
            .when(layout.opacity < 1.0, |this| this.opacity(layout.opacity))
            .refine_style(&layout.style)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .when(layout.should_clip_rect_surface, |this| {
                        this.corner_radii(layout.corner_radii).overflow_hidden()
                    })
                    .child(background_layer),
            )
            .when(layout.show_border && layout.is_circle, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_full()
                        .border(layout.border_width)
                        .border_color(layout.border_color),
                )
            })
            .when(
                layout.is_rect
                    && has_non_zero_corner_radius(layout.corner_radii)
                    && layout.thumb_position == FieldThumbPosition::EdgeToEdge,
                |this| {
                    this.child(
                        canvas(
                            move |_, _, _| (),
                            move |bounds, _, window, _| {
                                paint_corner_occluder(window, bounds, layout.corner_radii, layout.outside_color)
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                },
            )
            .when(
                layout.show_border && layout.is_rect && layout.thumb_position == FieldThumbPosition::EdgeToEdge,
                |this| {
                    this.child(
                        div()
                            .absolute()
                            .size_full()
                            .corner_radii(layout.corner_radii)
                            .border(layout.border_width)
                            .border_color(layout.border_color),
                    )
                },
            )
            .when(layout.thumb_position != FieldThumbPosition::EdgeToEdge, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .when(layout.should_clip_rect_surface, |this| {
                            this.corner_radii(layout.corner_radii).overflow_hidden()
                        })
                        .child(Self::thumb_node(&layout)),
                )
            })
            .when(layout.thumb_position == FieldThumbPosition::EdgeToEdge, |this| {
                this.child(Self::thumb_node(&layout))
            })
            .when(
                layout.is_rect
                    && has_non_zero_corner_radius(layout.corner_radii)
                    && layout.thumb_position != FieldThumbPosition::EdgeToEdge,
                |this| {
                    this.child(
                        canvas(
                            move |_, _, _| (),
                            move |bounds, _, window, _| {
                                paint_corner_occluder(window, bounds, layout.corner_radii, layout.outside_color)
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                },
            )
            .when(
                layout.show_border && layout.is_rect && layout.thumb_position != FieldThumbPosition::EdgeToEdge,
                |this| {
                    this.child(
                        div()
                            .absolute()
                            .size_full()
                            .corner_radii(layout.corner_radii)
                            .border(layout.border_width)
                            .border_color(layout.border_color),
                    )
                },
            );

        let root = if layout.disabled {
            root
        } else {
            let root = Self::with_global_mouse_watch(root, state_entity.clone());
            Self::with_interaction_handlers(root, state_entity.clone(), entity_id, window)
        };
        Self::with_prepaint(root, state_entity)
    }
}

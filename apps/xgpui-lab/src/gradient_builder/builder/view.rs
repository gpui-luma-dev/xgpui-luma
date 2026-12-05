use crate::theme::ColorVizLookExt;
use super::*;

use gpui::{
    AnyElement, ClickEvent, Context, Corners, HitboxBehavior, ImageSource, MouseButton, MouseMoveEvent, MouseUpEvent,
    Render, Window, canvas, div, img, prelude::*, px, relative, size,
};
use xgpui_luma::infra::{ElementExt, StyledExt};

use xgpui_luma::theme::LumaTextStyle;
use xgpui_luma::hstack;
use crate::theme::TypographyExt;

use super::super::paint::paint_gradient_preview;
use super::mesh::{MESH_HANDLE_SIZE, fit_aspect_ratio, preview_panel_corner_radii};

pub(super) const INSPECTOR_WIDTH: f32 = 400.0;

pub(super) fn compact_slider_row(
    label: &'static str,
    slider: Entity<SliderControl>,
    value: String,
    style: LumaTextStyle,
    chrome: xgpui_luma::theme::LumaChrome,
) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(100.0))
                .flex_shrink_0()
                .typography_style(style)
                .text_color(chrome.muted_text)
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(slider))
        .child(
            div()
                .w(px(44.0))
                .flex_shrink_0()
                .text_right()
                .typography_style(style)
                .text_color(chrome.body_text)
                .child(value),
        )
}

impl GradientBuilder {
    pub(super) fn render_image_adjustments(&self) -> impl IntoElement {
        let chrome = self.look.chrome();
        let style = self.look.typography_scale(TextSize::Sm);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .bg(chrome.panel_background)
            .child(compact_slider_row(
                "Saturation",
                self.saturation_slider.clone(),
                format!("{:+.0}", self.image_adjustments.saturation),
                style,
                chrome,
            ))
            .child(compact_slider_row(
                "Vibrance",
                self.vibrance_slider.clone(),
                format!("{:+.0}", self.image_adjustments.vibrance),
                style,
                chrome,
            ))
    }
}

impl GradientBuilder {
    /// Mesh/Freeform canvas surface painted by a GPU or P3 path.
    ///
    /// `None` means the CPU raster (`preview_image_cache`) is shown instead.
    fn point_canvas_surface(&mut self, frame_size: Size<Pixels>, cx: &mut Context<Self>) -> Option<AnyElement> {
        match self.selected_tab {
            BuilderTab::Gradients => None,
            // The Shader brush draws when it can; otherwise Shader paint does.
            BuilderTab::Mesh => self.mesh_brush_surface(frame_size).or_else(|| self.mesh_shader_surface(frame_size)),
            BuilderTab::Freeform => self.freeform_surface(cx),
        }
    }

    /// Mesh shader (sRGB or P3) when enabled; `None` falls back to the CPU raster.
    fn mesh_shader_surface(&mut self, frame_size: Size<Pixels>) -> Option<AnyElement> {
        let mesh_p3_active = self.mesh_p3_active();
        if !(self.mesh_shader_enabled || mesh_p3_active) {
            return None;
        }
        Some(self.mesh_shader_cache.element(
            &encode_points(&self.render_points(), OutputSpace::wide(mesh_p3_active)),
            frame_size,
            // Painted by GPUI behind the mesh: always sRGB.
            encode(self.render_background(), OutputSpace::Srgb),
            self.mesh_controls_visible,
            mesh_p3_active,
        ))
    }
}

impl Render for GradientBuilder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        // Before any preview work: the raster output (and its cache key) depends on it.
        let wide = super::p3::available(window);
        if self.wide_output_available != wide {
            self.wide_output_available = wide;
            let _ = self.ensure_preview_image_cache(self.preview_size, cx);
        }
        // Mesh points have many writers; reconcile their list before children render.
        self.sync_point_list(cx);
        if self.angle_animation
            && self.selected_tab == BuilderTab::Gradients
            && self.gradient_type != GradientType::Radial
        {
            let elapsed = now.duration_since(self.angle_last_frame).as_secs_f32().min(0.1);
            self.rotation_deg = (self.rotation_deg + elapsed * self.angle_speed).rem_euclid(360.0);
            self.rotation_slider.update(cx, |slider, cx| slider.set_value(self.rotation_deg, cx));
            let _ = self.ensure_preview_image_cache(self.preview_size, cx);
            window.request_animation_frame();
        }
        self.angle_last_frame = now;
        let mesh_animating = self.mesh_palette_animation && self.selected_tab == BuilderTab::Mesh;
        if mesh_animating {
            let elapsed = now.duration_since(self.mesh_palette_last_frame).as_secs_f32().min(0.1);
            self.advance_mesh_palette(elapsed);
            if !self.mesh_p3_active() {
                let _ = self.ensure_preview_image_cache(self.preview_size, cx);
            }
            window.request_animation_frame();
        }
        self.mesh_palette_last_frame = now;
        if self.spread_animation && self.selected_tab == BuilderTab::Freeform {
            let elapsed = now.duration_since(self.spread_last_frame).as_secs_f32().min(0.1);
            self.spread_phase = (self.spread_phase + elapsed * std::f32::consts::TAU * self.spread_speed)
                .rem_euclid(std::f32::consts::TAU);
            self.spread_percent = super::freeform::animated_spread(self.spread_phase);
            self.spread_slider.update(cx, |slider, cx| slider.set_value(self.spread_percent, cx));
            self.preview_image_cache = None;
            let _ = self.ensure_preview_image_cache(self.preview_size, cx);
            window.request_animation_frame();
        }
        self.spread_last_frame = now;
        let chrome = self.look.chrome();
        let rotation_deg = self.rotation_deg;
        // Saturation/Vibrance are applied to the colors, so every renderer
        // (CPU, shaders, Display P3) shows them.
        let source_stops = self.render_stops(cx);
        self.sync_preview_strategy(source_stops.len());
        // GPUI paints and the sRGB shaders take sRGB-encoded stops.
        let stops = encode_stops(&source_stops, OutputSpace::Srgb);
        let card_bg = chrome.panel_background;
        let preview_corner_radii = preview_panel_corner_radii();
        let preview_surface_radii =
            Corners { top_left: px(0.0), top_right: px(0.0), bottom_left: px(0.0), bottom_right: px(0.0) };
        let p3_active = self.gradient_p3_active();
        if p3_active {
            self.active_preview_strategy = "Display P3 shader";
        }
        let p3_preview = p3_active.then(|| self.p3_cache.element(self.gradient_type, &source_stops, rotation_deg));
        let preview_uses_render_image = !p3_active && self.uses_render_preview(cx);
        let shader_preview =
            if !p3_active && self.selected_tab == BuilderTab::Gradients && self.preview_renderer.is_shader() {
                Some(self.linear_shader_cache.get(
                    self.preview_renderer,
                    self.gradient_type,
                    &stops,
                    rotation_deg,
                    self.preview_size,
                ))
            } else {
                None
            };
        let allow_native_two_stop = self.gradient_type == GradientType::Linear
            && stops.len() == 2
            && self.effective_preview_renderer() == PreviewRenderer::Quads;
        let preview_image = if preview_uses_render_image {
            self.cached_preview_image()
        } else {
            None
        };
        self.preview_metrics.sample(
            now,
            now.elapsed(),
            self.angle_animation
                && self.selected_tab == BuilderTab::Gradients
                && self.gradient_type != GradientType::Radial,
        );
        if self.selected_tab == BuilderTab::Gradients {
            self.record_engine_stats();
        }
        let performance_overlay = self.engine_overlay();
        let native_label = format!("Native GPUI · {}", self.native_strategy(stops.len()));
        let content = match self.selected_tab {
            BuilderTab::Gradients => {
                let preview_builder = cx.entity();
                let preview_container_builder = cx.entity();
                let frame_size = fit_aspect_ratio(self.mesh_preview_container_size, self.mesh_aspect_ratio_preset);
                let preview_surface = div()
                    .id("color-viz-gradient-preview")
                    .debug_selector(|| "gradient-preview".into())
                    .relative()
                    .w(frame_size.width)
                    .h(frame_size.height)
                    .rounded_lg()
                    .overflow_hidden()
                    .on_prepaint(move |bounds, window, cx| {
                        preview_builder.update(cx, |this, cx| {
                            if this.handle_preview_bounds(bounds, cx) {
                                window.refresh();
                            }
                        });
                    })
                    .when_some(preview_image, |this, image| {
                        this.child(img(ImageSource::Render(image)).size_full().absolute().top_0().left_0())
                    })
                    .when_some(p3_preview, |this, preview| this.child(preview))
                    .when_some(shader_preview, |this, material| this.child(super::linear_shader::element(material)))
                    .when(!p3_active && !preview_uses_render_image && !self.preview_renderer.is_shader(), |this| {
                        this.child({
                            let stops = stops.clone();
                            let gradient_type = self.gradient_type;
                            canvas(
                                move |_, _, _| {},
                                move |bounds, _, window, _cx| {
                                    paint_gradient_preview(
                                        gradient_type,
                                        window,
                                        bounds,
                                        &stops,
                                        rotation_deg,
                                        preview_surface_radii,
                                        allow_native_two_stop,
                                    );
                                },
                            )
                            .size_full()
                        })
                    })
                    // Compare: native GPUI draws the left half over the chosen renderer.
                    .when(self.linear.split(), |this| {
                        let native_stops = stops.clone();
                        let gradient_type = self.gradient_type;
                        let native_two_stop = gradient_type == GradientType::Linear && stops.len() == 2;
                        this.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .h_full()
                                .w(frame_size.width * 0.5)
                                .overflow_hidden()
                                .debug_selector(|| "gradient-native-half".into())
                                .child(
                                    div().w(frame_size.width).h(frame_size.height).child(
                                        canvas(
                                            move |_, _, _| {},
                                            move |bounds, _, window, _cx| {
                                                paint_gradient_preview(
                                                    gradient_type,
                                                    window,
                                                    bounds,
                                                    &native_stops,
                                                    rotation_deg,
                                                    preview_surface_radii,
                                                    native_two_stop,
                                                );
                                            },
                                        )
                                        .size_full(),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .h_full()
                                .left(frame_size.width * 0.5 - px(1.))
                                .w(px(2.))
                                .bg(chrome.panel_background),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(8.))
                                .left(px(8.))
                                .px_2()
                                .py_1()
                                .rounded(px(4.))
                                .bg(chrome.panel_background)
                                .text_color(chrome.body_text)
                                .text_size(px(11.))
                                .child(native_label),
                        )
                    })
                    .child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .right(px(8.))
                            .px_2()
                            .py_1()
                            .rounded(px(4.))
                            .bg(chrome.panel_background)
                            .text_color(chrome.body_text)
                            .text_size(px(11.))
                            .child(performance_overlay),
                    );
                let inset = px(super::linear_page::FRAME_INSET);
                let preview = div()
                    .absolute()
                    .top(-inset)
                    .bottom(-inset)
                    .left(-inset)
                    .right(-inset)
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_prepaint(move |bounds, window, cx| {
                        preview_container_builder.update(cx, |this, cx| {
                            if this.handle_mesh_preview_container_bounds(bounds, cx) {
                                window.refresh();
                            }
                        });
                    })
                    .child(preview_surface);
                let canvas =
                    div().relative().w_full().flex_1().debug_selector(|| "gradient-canvas".into()).child(preview);
                return self.render_linear_page(canvas.into_any_element(), cx);
            }
            BuilderTab::Mesh | BuilderTab::Freeform => {
                let preview_container_builder = cx.entity();
                let preview_frame_builder = cx.entity();
                let frame_size = fit_aspect_ratio(self.mesh_preview_container_size, self.mesh_aspect_ratio_preset);
                let handle_inset = px(MESH_HANDLE_SIZE * 0.5);
                let work_area_size =
                    size(frame_size.width + px(MESH_HANDLE_SIZE), frame_size.height + px(MESH_HANDLE_SIZE));
                let mesh_controls = div().child(self.render_inspector("color-viz-mesh-controls", card_bg));
                // Built before the metrics sample so GPU/P3 prep counts as CPU prep time.
                let canvas_surface = self.point_canvas_surface(frame_size, cx);
                let (metrics, animating) = if self.selected_tab == BuilderTab::Freeform {
                    (&mut self.freeform_metrics, self.spread_animation)
                } else {
                    (&mut self.mesh_metrics, mesh_animating)
                };
                metrics.sample(now, now.elapsed(), animating);
                let mesh_hud = format!(
                    "CPU prep  {:.2} ms\nUI FPS  {}",
                    metrics.cpu_ms,
                    metrics.fps.map(|fps| format!("{fps:.0}")).unwrap_or_else(|| "—".into())
                );
                let mesh_page = self.selected_tab == BuilderTab::Mesh;
                if mesh_page {
                    self.record_mesh_stats();
                }
                let mesh_hud = if mesh_page { self.mesh_overlay() } else { mesh_hud };
                // Compare: the CPU raster draws the left half over the chosen shader.
                let cpu_half = if mesh_page && self.mesh_page.split() {
                    self.mesh_compare_image()
                } else {
                    None
                };
                let preview_surface = div()
                    .id("color-viz-mesh-preview")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.deselect_freeform_point(cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_mesh_controls(cx);
                        }),
                    )
                    .relative()
                    .w(work_area_size.width)
                    .h(work_area_size.height)
                    .rounded(px(0.0))
                    .child(
                        div()
                            .absolute()
                            .left(handle_inset)
                            .top(handle_inset)
                            .w(frame_size.width)
                            .h(frame_size.height)
                            .overflow_hidden()
                            .when_some(
                                if canvas_surface.is_some() {
                                    None
                                } else {
                                    self.cached_preview_image()
                                },
                                |this, image| {
                                    this.child(img(ImageSource::Render(image)).size_full().absolute().top_0().left_0())
                                },
                            )
                            .when_some(canvas_surface, |this, surface| this.child(surface))
                            .when_some(cpu_half, |this, (image, raster_ms)| {
                                this.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .h_full()
                                        .w(frame_size.width * 0.5)
                                        .overflow_hidden()
                                        .debug_selector(|| "mesh-cpu-half".into())
                                        .child(
                                            img(ImageSource::Render(image))
                                                .absolute()
                                                .top_0()
                                                .left_0()
                                                .w(frame_size.width)
                                                .h(frame_size.height),
                                        ),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .h_full()
                                        .left(frame_size.width * 0.5 - px(1.))
                                        .w(px(2.))
                                        .bg(chrome.panel_background),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .bottom(px(8.))
                                        .left(px(8.))
                                        .px_2()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(chrome.panel_background)
                                        .text_color(chrome.body_text)
                                        .text_size(px(11.))
                                        .child(format!("CPU raster · Coons · raster {raster_ms:.1} ms")),
                                )
                            })
                            .child(
                                div()
                                    .absolute()
                                    .top(px(8.))
                                    .left(px(8.))
                                    .px_2()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(chrome.panel_background)
                                    .text_color(chrome.body_text)
                                    .text_size(px(11.))
                                    .child(mesh_hud),
                            )
                            .child(
                                canvas(|bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal), {
                                    let builder = cx.entity();
                                    move |bounds, _hitbox, window, cx| {
                                        preview_frame_builder.update(cx, |this, cx| {
                                            if this.mesh_preview_bounds != Some(bounds) {
                                                this.mesh_preview_bounds = Some(bounds);
                                                cx.notify();
                                            }
                                        });

                                        window.on_mouse_event({
                                            let builder = builder.clone();
                                            move |event: &MouseMoveEvent, phase, _window, cx| {
                                                if !phase.bubble() && !phase.capture() {
                                                    return;
                                                }
                                                builder.update(cx, |this, cx| {
                                                    this.handle_mesh_drag_move(event.position, cx);
                                                });
                                            }
                                        });

                                        window.on_mouse_event({
                                            let builder = builder.clone();
                                            move |_event: &MouseUpEvent, _phase, _window, cx| {
                                                builder.update(cx, |this, cx| {
                                                    this.finish_mesh_drag(cx);
                                                });
                                            }
                                        });
                                    }
                                })
                                .absolute()
                                .inset_0(),
                            ),
                    )
                    .when(self.points_visible(), |this| {
                        this.child(
                            div()
                                .absolute()
                                .left(handle_inset)
                                .top(handle_inset)
                                .w(frame_size.width)
                                .h(frame_size.height)
                                .children(self.points.iter().enumerate().map(|(point_index, point)| {
                                    render_mesh_handle(
                                        // On the Mesh page a point shows its own color.
                                        mesh_page.then(|| encode(point.color, OutputSpace::Srgb)),
                                        point_index,
                                        *point,
                                        self.selected_point == Some(point_index),
                                        cx.entity(),
                                    )
                                }))
                                .when_some(self.field_handle(frame_size, cx), |this, handle| this.child(handle)),
                        )
                    });
                let preview = div()
                    .relative()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .corner_radii(preview_corner_radii)
                    .p(px(12.0))
                    .on_prepaint(move |bounds, window, cx| {
                        preview_container_builder.update(cx, |this, cx| {
                            if this.handle_mesh_preview_container_bounds(bounds, cx) {
                                window.refresh();
                            }
                        });
                    })
                    .child(preview_surface)
                    // On the Mesh page Show points sits in the settings panel.
                    .when(!mesh_page, |preview| {
                        preview.child(
                            div()
                                .id("point-visibility-container")
                                .debug_selector(|| "point-visibility".into())
                                .absolute()
                                .top(px(8.0))
                                .right(px(8.0))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                                .child(self.visibility_button.clone()),
                        )
                    });
                if mesh_page {
                    let canvas = div()
                        .relative()
                        .w_full()
                        .h(px(super::mesh_page::CANVAS_HEIGHT))
                        .flex()
                        .debug_selector(|| "mesh-canvas".into())
                        .child(preview);
                    return self.render_mesh_page(canvas.into_any_element(), cx);
                }

                hstack! {
                    gap=0;
                    mesh_controls,
                    div().w(px(1.0)).flex_shrink_0().bg(chrome.border),
                    preview,
                }
                .items_stretch()
                .w_full()
                .flex_1()
                .min_h_0()
                .into_any_element()
            }
        };

        let shell = div()
            .id("color-viz-gradient-shell")
            .w_full()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .py(px(6.0))
                    .bg(card_bg)
                    .child(div().h(px(32.0)).flex().items_center().text_size(px(13.)).child("Gradients"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().text_size(px(11.0)).text_color(chrome.muted_text).child("Untitled gradient"))
                            .child(self.export_button()),
                    ),
            )
            .child(div().h(px(1.0)).w_full().flex_shrink_0().bg(chrome.border))
            .child(content)
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .h(px(28.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_t_1()
                    .border_color(chrome.border)
                    .bg(chrome.panel_background)
                    .text_size(px(10.0))
                    .text_color(chrome.muted_text)
                    .child(self.export_status.clone().unwrap_or_else(|| {
                        format!(
                            "{} {}",
                            if self.selected_tab == BuilderTab::Gradients {
                                stops.len()
                            } else {
                                self.points.len()
                            },
                            if self.selected_tab == BuilderTab::Gradients {
                                "stops"
                            } else {
                                "points"
                            }
                        )
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_3()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_center()
                            .child(self.renderer_note().unwrap_or_default()),
                    )
                    .child(format!(
                        "{:.0} × {:.0}  ·  {}",
                        self.preview_size.width.as_f32(),
                        self.preview_size.height.as_f32(),
                        self.output_status()
                    )),
            );

        div()
            .id("color-viz-gradient-builder")
            .size_full()
            .min_h_0()
            .flex()
            .items_stretch()
            .justify_start()
            .child(shell)
            .into_any_element()
    }
}

fn render_mesh_handle(
    fill: Option<gpui::Hsla>,
    point_index: usize,
    point: ControlPoint,
    selected: bool,
    builder: Entity<GradientBuilder>,
) -> impl IntoElement {
    let border = if selected {
        gpui::hsla(0.0, 0.0, 1.0, 1.0)
    } else {
        gpui::hsla(0.0, 0.0, 1.0, 0.6)
    };
    let drag_builder = builder.clone();
    let release_builder = builder.clone();

    div()
        .id(format!("color-viz-mesh-handle-{point_index}"))
        .absolute()
        .left(relative(point.u))
        .top(relative(point.v))
        .ml(px(-MESH_HANDLE_SIZE * 0.5))
        .mt(px(-MESH_HANDLE_SIZE * 0.5))
        .size(px(MESH_HANDLE_SIZE))
        .rounded(px(999.0))
        .flex()
        .items_center()
        .justify_center()
        .map(|handle| match fill {
            // A dot in the point's own color on a white ring; the 44 px hit area stays invisible.
            Some(color) => handle.child(
                div()
                    .size(px(if selected { 20.0 } else { 16.0 }))
                    .rounded(px(999.0))
                    .bg(color)
                    .border_2()
                    .when(selected, |dot| dot.border_3())
                    .border_color(gpui::hsla(0.0, 0.0, 1.0, 1.0)),
            ),
            None => handle
                .bg(gpui::hsla(0.0, 0.0, 0.0, if selected { 0.18 } else { 0.06 }))
                .border_1()
                .when(selected, |this| this.border_2())
                .border_color(border)
                .text_color(gpui::hsla(0.0, 0.0, 1.0, 1.0))
                .flex_col()
                .gap(px(3.0))
                .text_size(px(10.0))
                .child(div().size(px(6.0)).rounded(px(999.0)).bg(gpui::hsla(0.0, 0.0, 1.0, 1.0)))
                .child((point_index + 1).to_string()),
        })
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            drag_builder.update(cx, |this, cx| {
                this.begin_mesh_drag(point_index, cx);
            });
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            release_builder.update(cx, |this, cx| {
                this.finish_mesh_drag(cx);
            });
        })
        .on_click(move |event: &ClickEvent, _, cx| {
            if event.is_keyboard() {
                return;
            }
            cx.stop_propagation();
            builder.update(cx, |this, cx| {
                this.selected_point = Some(point_index);
                this.sync_point_spread(cx);
                this.mesh_color_target = MeshColorTarget::Point(point_index);
                cx.notify();
            });
        })
}

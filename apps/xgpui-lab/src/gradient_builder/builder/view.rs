use crate::theme::ColorVizLookExt;
use super::*;

use gpui::{
    AnyElement, ClickEvent, Context, Corners, HitboxBehavior, ImageSource, MouseButton, MouseMoveEvent, MouseUpEvent,
    Render, Window, canvas, div, img, prelude::*, px, relative, size,
};
use xgpui_luma::infra::{ElementExt, StyledExt};

use xgpui_luma::theme::LumaTextStyle;
use crate::theme::TypographyExt;

use super::super::paint::paint_gradient_preview;
use super::mesh::{MESH_HANDLE_SIZE, fit_aspect_ratio, preview_panel_corner_radii};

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
                .child(crate::language::display(label)),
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
    /// Mesh/Freeform canvas surface painted by a GPU or P3 path.
    ///
    /// `None` means the CPU raster (`preview_image_cache`) is shown instead.
    fn point_canvas_surface(&mut self, frame_size: Size<Pixels>, cx: &mut Context<Self>) -> Option<AnyElement> {
        match self.selected_tab {
            BuilderTab::Gradients => None,
            BuilderTab::Mesh if !self.mesh_shader_enabled && self.mesh_p3_active() => {
                self.cached_preview_image().map(|image| self.raster_p3_cache.element(image))
            }
            // The Shader brush draws when it can; otherwise Shader paint does.
            BuilderTab::Mesh => self.mesh_brush_surface(frame_size).or_else(|| self.mesh_shader_surface(frame_size)),
            // The Shader brush draws when chosen; otherwise the field renderers do.
            BuilderTab::Freeform => self.freeform_brush_surface().or_else(|| self.freeform_surface(cx)),
        }
    }

    /// Mesh shader (sRGB or P3) when enabled; `None` falls back to the CPU raster.
    fn mesh_shader_surface(&mut self, frame_size: Size<Pixels>) -> Option<AnyElement> {
        let mesh_p3_active = self.mesh_p3_active();
        if !self.mesh_shader_enabled {
            return None;
        }
        Some(self.mesh_shader_cache.element(
            &encode_points(&self.render_points(), OutputSpace::wide(mesh_p3_active)),
            frame_size,
            // Painted by GPUI behind the mesh: always sRGB.
            encode(self.render_background(), OutputSpace::Srgb),
            self.mesh_guides(),
            mesh_p3_active,
        ))
    }
}

impl Render for GradientBuilder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        // The raster output (and its cache key) depends on the display.
        let wide = match self.selected_tab {
            BuilderTab::Mesh | BuilderTab::Freeform => MeshOutput::available(&window.color_status()),
            BuilderTab::Gradients => super::p3::available(window),
        };
        let mut refresh_image = self.wide_output_available != wide;
        self.wide_output_available = wide;
        // Size shader projections and CPU images before the first frame of a preview or resize.
        // Keep the editor's measured container and aspect setting intact under the overlay.
        let frame = if self.preview_open() {
            let available = crate::gradient_builder::preview::preview_size(window.viewport_size());
            if self.selected_tab == BuilderTab::Freeform {
                self.mesh_aspect_ratio_preset.fit_within(available)
            } else {
                available
            }
        } else {
            fit_aspect_ratio(self.mesh_preview_container_size, self.mesh_aspect_ratio_preset)
        };
        if self.preview_size != frame
            || (self.selected_tab != BuilderTab::Gradients
                && self.preview_image_cache.is_none()
                && self.uses_render_preview(cx))
        {
            self.preview_size = frame;
            refresh_image = true;
        }
        if self.selected_tab != BuilderTab::Gradients {
            self.sync_point_editor(window, cx);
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
            refresh_image = true;
            window.request_animation_frame();
        }
        if self.selected_tab == BuilderTab::Freeform && self.freeform_page.playback.running() {
            self.freeform_page.playback.tick(now);
            self.preview_image_cache = None;
            refresh_image = true;
            window.request_animation_frame();
        }
        if refresh_image {
            let _ = self.ensure_preview_image_cache(self.preview_size, cx);
        }
        self.angle_last_frame = now;
        let mesh_animating = self.mesh_palette_animation && self.selected_tab == BuilderTab::Mesh;
        if mesh_animating {
            let elapsed = now.duration_since(self.mesh_palette_last_frame).as_secs_f32().min(0.1);
            self.advance_mesh_palette(elapsed);
            let _ = self.ensure_preview_image_cache(self.preview_size, cx);
            window.request_animation_frame();
        }
        self.mesh_palette_last_frame = now;
        let chrome = self.look.chrome();
        let rotation_deg = self.rotation_deg;
        // Saturation/Vibrance are applied to the colors, so every renderer
        // (CPU, shaders, Display P3) shows them.
        let source_stops = self.render_stops(cx);
        self.sync_preview_strategy(source_stops.len());
        // GPUI paints and the sRGB shaders take sRGB-encoded stops.
        let stops = encode_stops(&source_stops, OutputSpace::Srgb);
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
        // Unsupported brush configurations show a notice in the editor. In Preview,
        // draw the gradient with the native path instead of enlarging that notice.
        let shader_preview = shader_preview.filter(|material| !self.linear.preview || material.is_ok());
        let native_preview = !p3_active && !preview_uses_render_image && shader_preview.is_none();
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

        let native_label = format!("Native GPUI · {}", self.native_strategy(stops.len()));
        match self.selected_tab {
            BuilderTab::Gradients => {
                let preview_container_builder = cx.entity();
                let frame_size = self.preview_size;
                let preview_surface = div()
                    .id("color-viz-gradient-preview")
                    .debug_selector(|| "gradient-preview".into())
                    .relative()
                    .w(frame_size.width)
                    .h(frame_size.height)
                    .rounded_lg()
                    .overflow_hidden()
                    .when_some(preview_image, |this, image| {
                        this.child(img(ImageSource::Render(image)).size_full().absolute().top_0().left_0())
                    })
                    .when_some(p3_preview, |this, preview| this.child(preview))
                    .when_some(shader_preview, |this, material| this.child(super::linear_shader::element(material)))
                    .when(native_preview, |this| {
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
                    });
                if self.linear.preview {
                    let surface = div()
                        .size_full()
                        .child(preview_surface)
                        .when(self.gradient_type != GradientType::Radial, |stage| {
                            self.angle_player.bar(self.angle_animation, "Animate angle").editor().attach(stage)
                        });
                    let overlay = self.linear.preview_controls.overlay(surface, &self.look, window, cx);
                    return self.render_linear_page(overlay, window, cx);
                }
                // Compare: native GPUI draws the left half over the chosen renderer.
                let preview_surface = preview_surface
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
                                .child(crate::language::display(native_label)),
                        )
                    })
                    .when(self.linear.split(), |surface| {
                        surface.child(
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
                                .child(crate::language::display(self.linear.engine.label())),
                        )
                    });
                let preview_surface = self.angle_gesture(preview_surface, cx);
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
                return self.render_linear_page(canvas.into_any_element(), window, cx);
            }
            BuilderTab::Mesh | BuilderTab::Freeform => {
                let preview_container_builder = cx.entity();
                let preview_frame_builder = cx.entity();
                let frame_size = self.preview_size;
                let handle_inset = px(MESH_HANDLE_SIZE * 0.5);
                let work_area_size =
                    size(frame_size.width + px(MESH_HANDLE_SIZE), frame_size.height + px(MESH_HANDLE_SIZE));
                // Built before the metrics sample so GPU/P3 prep counts as CPU prep time.
                let canvas_surface = self.point_canvas_surface(frame_size, cx);
                let (metrics, animating) = if self.selected_tab == BuilderTab::Freeform {
                    (&mut self.freeform_metrics, self.freeform_page.playback.running())
                } else {
                    (&mut self.mesh_metrics, mesh_animating)
                };
                metrics.sample(now, now.elapsed(), animating);
                let mesh_page = self.selected_tab == BuilderTab::Mesh;
                if mesh_page {
                    self.record_mesh_stats();
                } else {
                    self.record_freeform_stats();
                }
                let artwork = div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .when_some(
                        if canvas_surface.is_none() {
                            self.cached_preview_image()
                        } else {
                            None
                        },
                        |surface, image| {
                            surface.child(img(ImageSource::Render(image)).absolute().inset_0().size_full())
                        },
                    )
                    .children(canvas_surface);
                if self.point_editor().preview {
                    let artwork = artwork.debug_selector(move || {
                        if mesh_page {
                            "mesh-preview-artwork".into()
                        } else {
                            "freeform-preview-artwork".into()
                        }
                    });
                    let bar = if mesh_page {
                        self.palette_player.bar(self.mesh_palette_animation, "Animate palette")
                    } else {
                        let playback = &self.freeform_page.playback;
                        playback.player.bar(playback.running(), "Animate field")
                    };
                    let artwork = bar.stop().editor().attach(artwork);
                    let overlay = self
                        .point_editor()
                        .preview_controls
                        .overlay_in_frame(artwork, frame_size, &self.look, window, cx);
                    return if mesh_page {
                        self.render_mesh_page(overlay, window, cx)
                    } else {
                        self.render_freeform_page(overlay, window, cx)
                    };
                }
                // Compare: the CPU raster draws the left half over the chosen renderer.
                let (cpu_half, half_selector, half_label) = if mesh_page {
                    (
                        self.mesh_page.split().then(|| self.mesh_compare_image()).flatten(),
                        "mesh-cpu-half",
                        "CPU raster · Coons",
                    )
                } else {
                    (
                        self.freeform_page.split().then(|| self.freeform_compare_image()).flatten(),
                        "field-cpu-half",
                        "CPU raster",
                    )
                };
                let preview_surface = div()
                    .id("color-viz-mesh-preview")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.dismiss_point_popup(cx);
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
                            .child(artwork)
                            .when_some(cpu_half, |this, (image, raster_ms)| {
                                this.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .h_full()
                                        .w(frame_size.width * 0.5)
                                        .overflow_hidden()
                                        .debug_selector(move || half_selector.into())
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
                                        .child(crate::language::display(format!(
                                            "{half_label} · raster {raster_ms:.1} ms"
                                        ))),
                                )
                            })
                            .when_some(self.point_picker(window, cx), |surface, picker| surface.child(picker))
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
                    .when(self.points_visible() && !self.freeform_page.playback.running(), |this| {
                        this.child(
                            div()
                                .absolute()
                                .left(handle_inset)
                                .top(handle_inset)
                                .w(frame_size.width)
                                .h(frame_size.height)
                                .children(self.points.iter().enumerate().map(|(point_index, point)| {
                                    render_mesh_handle(
                                        // A point shows its own color.
                                        Some(encode(point.color, OutputSpace::Srgb)),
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
                    .child(preview_surface);
                let selector = if mesh_page { "mesh-canvas" } else { "field-canvas" };
                let canvas = div()
                    .relative()
                    .size_full()
                    .flex()
                    .debug_selector(move || selector.into())
                    .child(preview)
                    .into_any_element();
                if mesh_page {
                    self.render_mesh_page(canvas, window, cx)
                } else {
                    self.render_freeform_page(canvas, window, cx)
                }
            }
        }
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
        .debug_selector(move || format!("mesh-handle-{point_index}"))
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
        .on_mouse_down(MouseButton::Left, move |event, _, cx| {
            cx.stop_propagation();
            drag_builder.update(cx, |this, cx| {
                this.point_editor_mut().press = Some(event.position);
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
                if this.point_editor_mut().press.take().is_some() {
                    this.edit_point(point_index, cx);
                }
            });
        })
}

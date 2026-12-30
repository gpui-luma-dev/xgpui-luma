//! Controls shared by the gradient workshops.
use super::*;
use crate::{color_stop::swatch_name, language::ui, theme::ColorVizLookExt};
use gpui::{ImageSource, img, Anchor, Div, Window, anchored, deferred, div, point, prelude::*, relative};
use xgpui_luma::{
    infra::{ElementExt, icon::lucide_icon},
    prelude::HasPresenter,
};
use crate::gradient_builder::preview::GradientPreview;
use xgpui_luma_color::{ColorSwatchButtonTemplate, ColorSwatchData};

pub(super) fn benchmarks(
    id: &'static str,
    look: &Look,
    cx: &mut Context<GradientBuilder>,
    button: fn(&GradientBuilder) -> &Entity<Button<bool>>,
) -> Entity<Button<bool>> {
    let benchmarks = radix::Button::new(id)
        .look(look)
        .ghost()
        .gray()
        .typed(false)
        .with_template_modifier(move |row, _| row.debug_selector(move || id.into()))
        .content(|face, _| {
            let icon = if face.data {
                LucideIcon::ChevronDown
            } else {
                LucideIcon::ChevronRight
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(lucide_icon(icon, face.foreground(), 14.))
                .child(crate::language::display("Renderer benchmarks"))
        })
        .on_activate(cx, move |lab, cx| {
            button(lab).update(cx, |b, cx| b.set_data(!*b.data(), cx));
            cx.notify();
        })
        .spawn(cx);
    benchmarks.update(cx, |b, cx| b.set_aria_label(Some(ui("Renderer benchmarks")), cx));
    benchmarks
}

pub(super) fn swatches(
    prefix: &'static str,
    count: usize,
    cx: &mut Context<GradientBuilder>,
    select: fn(&mut GradientBuilder, usize, &mut Context<GradientBuilder>),
) -> Vec<Entity<Button<ColorSwatchData>>> {
    (0..count)
        .map(|index| {
            Button::new(format!("{prefix}-{index}"))
                .typed(ColorSwatchData {
                    color: ColorValue::srgb(0., 0., 0., 1.),
                    size: 22.,
                    radius: 11.,
                    open: false,
                    checkerboard: true,
                })
                .template(Arc::new(ColorSwatchButtonTemplate))
                .with_template_modifier(move |row, _| row.debug_selector(move || format!("{prefix}-{index}")))
                .on_activate(cx, move |lab, cx| select(lab, index, cx))
                .spawn(cx)
        })
        .collect()
}

pub(super) fn swatch(
    look: &Look,
    button: &Entity<Button<ColorSwatchData>>,
    color: ColorValue,
    open: bool,
    cx: &mut Context<GradientBuilder>,
) -> Div {
    let data = button.read(cx).data();
    if color != data.color || open != data.open {
        button.update(cx, |b, cx| {
            b.set_data(ColorSwatchData { color, open, ..b.data().clone() }, cx);
            b.set_aria_label(Some(swatch_name(color)), cx);
        });
    }
    div()
        .border_1()
        .p(px(2.))
        .rounded_full()
        .border_color(if open {
            look.chrome().title_text
        } else {
            gpui::transparent_black()
        })
        .child(button.clone())
}

pub(super) enum EditorAnchor {
    Inspect(Bounds<Pixels>),
    Stop(f32),
    Point(f32, f32),
}

impl GradientBuilder {
    /// Keep the trigger reachable, including when the inspector needs to scroll.
    pub(super) fn editor_panel(&self, editor: Div, at: EditorAnchor, window: &Window, cx: &mut Context<Self>) -> Div {
        let size = window.viewport_size();
        let width = px(390.).min(size.width - px(24.));
        let trigger = match at {
            EditorAnchor::Inspect(bounds) => Some(bounds),
            _ => None,
        };
        let below = trigger.map_or(size.height, |b| size.height - b.bottom() - px(22.));
        let left = below < px(320.) && trigger.is_some_and(|b| b.left() >= width + px(22.));
        let right = below < px(320.) && trigger.is_some_and(|b| size.width - b.right() >= width + px(22.));
        let mut max_height = if trigger.is_none() || left || right {
            size.height - px(24.)
        } else {
            below.max(px(120.))
        };
        let chrome = self.look.chrome();
        let panel = div()
            .id("gradient-editor")
            .when(self.selected_tab != BuilderTab::Gradients, |panel| {
                panel.track_focus(&self.point_editor().editor_focus).capture_key_down(cx.listener(
                    |lab, event: &gpui::KeyDownEvent, _, cx| {
                        if event.keystroke.key == "escape" {
                            lab.dismiss_point_popup(cx);
                            cx.stop_propagation();
                        }
                    },
                ))
            })
            .occlude()
            .on_mouse_down_out(cx.listener(move |lab, event: &gpui::MouseDownEvent, window, cx| {
                if trigger.is_some_and(|bounds| bounds.contains(&event.position)) {
                    return;
                }
                match lab.selected_tab {
                    BuilderTab::Mesh | BuilderTab::Freeform => lab.dismiss_point_popup(cx),
                    _ => lab.release_stop_editor(window, cx),
                }
            }))
            .w(width)
            .when(trigger.is_some(), |panel| {
                let name = match self.selected_tab {
                    BuilderTab::Mesh => "mesh-inspector",
                    BuilderTab::Freeform => "freeform-inspector",
                    BuilderTab::Gradients => "linear-inspector",
                };
                panel.debug_selector(move || name.into())
            })
            .rounded_lg()
            .shadow_lg()
            .border_1()
            .border_color(chrome.border)
            .bg(chrome.content_background);
        let (origin, anchor, offset) = if let EditorAnchor::Point(u, v) = at {
            let mut left = u > 0.5;
            let mut x_offset = px(0.);
            let mut y_offset = px(-144.);
            let mut above = false;
            // Keep both the point and its stretch handle available for dragging.
            if self.selected_tab == BuilderTab::Freeform
                && let Some(i) = self.selected_point
                && let Some(bounds) = self.mesh_preview_bounds
            {
                let x = bounds.left() + bounds.size.width * u;
                let y = bounds.top() + bounds.size.height * v;
                let end = freeform::handles::endpoint(self.points[i], self.point_transforms[i]);
                let dx = bounds.size.width * (end[0] - u);
                let dy = bounds.size.height * (end[1] - v);
                let room = width + px(36.);
                let fits_left = x + dx.min(px(0.)) >= room;
                let fits_right = size.width - x - dx.max(px(0.)) >= room;
                if fits_left || fits_right {
                    left = fits_left && (!fits_right || dx > px(0.));
                    x_offset = if left { dx.min(px(0.)) } else { dx.max(px(0.)) };
                } else {
                    let top = y + dy.min(px(0.));
                    let bottom = size.height - y - dy.max(px(0.));
                    above = top > bottom;
                    y_offset = if above {
                        dy.min(px(0.)) - px(24.)
                    } else {
                        dy.max(px(0.)) + px(24.)
                    };
                    max_height = (top.max(bottom) - px(36.)).max(px(120.)).min(max_height);
                }
            }
            let anchor = match (above, left) {
                (true, true) => Anchor::BottomRight,
                (true, false) => Anchor::BottomLeft,
                (false, true) => Anchor::TopRight,
                (false, false) => Anchor::TopLeft,
            };
            (
                div().absolute().left(relative(u)).top(relative(v)),
                anchor,
                point(x_offset + px(if left { -24. } else { 24. }), y_offset),
            )
        } else if let EditorAnchor::Stop(position) = at {
            (
                div().absolute().top_0().left(relative(position)),
                Anchor::BottomLeft,
                point(-width * position, px(-10.)),
            )
        } else if left {
            (div().absolute().top_0().left_0(), Anchor::TopRight, point(px(-10.), px(0.)))
        } else if right {
            (div().absolute().top_0().left(relative(1.)), Anchor::TopLeft, point(px(10.), px(0.)))
        } else {
            (div().absolute().top(relative(1.)).right_0(), Anchor::TopRight, point(px(0.), px(10.)))
        };
        let panel = panel.child(crate::screen::popup_scroll(
            "gradient-editor-scroll",
            &self.look,
            max_height - px(2.),
            div().w_full().p_4().child(editor),
        ));
        let popup = anchored().anchor(anchor).offset(offset).snap_to_window_with_margin(px(12.)).child(panel);
        origin.child(deferred(popup).with_priority(1))
    }
}

pub(super) fn thumbnail(
    (prefix, i): (&str, usize),
    label: &str,
    thumbnail: Option<Arc<RenderImage>>,
    look: &Look,
    cx: &mut Context<GradientBuilder>,
    recall: fn(&mut GradientBuilder, usize, &mut Context<GradientBuilder>),
) -> Entity<Button> {
    let id = format!("{prefix}-variation-{i}");
    let button = radix::Button::new(id.clone())
        .look(look)
        .content_only()
        .with_template_modifier(move |row, _| {
            row.relative()
                .w(px(90.))
                .h(px(54.))
                .p_0()
                .debug_selector({
                    let id = id.clone();
                    move || id.clone()
                })
                .when_some(thumbnail.clone(), |row, image| {
                    row.child(img(ImageSource::Render(image)).absolute().inset_0().size_full().rounded_md())
                })
        })
        .on_activate(cx, move |lab, cx| recall(lab, i, cx))
        .spawn(cx)
        .tooltip(Tooltip::new(ui(label.to_owned())), cx);
    button.update(cx, |b, cx| b.set_aria_label(Some(ui(label.to_owned())), cx));
    button
}

pub(super) fn variation_strip<'a>(
    look: &Look,
    active: Option<usize>,
    buttons: impl Iterator<Item = &'a Entity<Button>>,
    save: &Entity<Button>,
    undo: Option<&Entity<Button>>,
    cx: &mut Context<GradientBuilder>,
) -> Div {
    use crate::screen::{control_row, text, TextRole};
    if save.read(cx).is_enabled() != active.is_none() {
        save.update(cx, |b, cx| b.set_enabled(active.is_none(), cx));
    }
    let title = control_row()
        .justify_between()
        .child(text(look, TextRole::Name, "Variations"))
        .when_some(undo, |row, undo| row.child(undo.clone()));
    let thumbs = buttons.enumerate().map(|(i, button)| {
        div()
            .p(px(3.))
            .border_1()
            .rounded_lg()
            .border_color(if active == Some(i) {
                look.chrome().title_text
            } else {
                gpui::transparent_black()
            })
            .child(button.clone())
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(title)
        .child(control_row().gap_2().children(thumbs).child(save.clone()))
}

/// The active point list supplies the same picker to the canvas and inspector.
pub(super) struct PointEditor {
    pub(super) preview: bool,
    pub(super) preview_controls: GradientPreview<GradientBuilder>,
    inspect: Entity<Button>,
    inspect_bounds: Bounds<Pixels>,
    inspecting: bool,
    editor_focus: gpui::FocusHandle,
    focus_editor: bool,
    /// A press remains a click until it crosses the drag threshold.
    pub(super) press: Option<gpui::Point<Pixels>>,
    swatches: Vec<Entity<Button<ColorSwatchData>>>,
}

impl PointEditor {
    pub(super) fn new(
        preview_id: &'static str,
        inspect_id: &'static str,
        swatch_prefix: &'static str,
        look: &Look,
        cx: &mut Context<GradientBuilder>,
    ) -> Self {
        let preview_controls = GradientPreview::new(preview_id, look, cx, |lab, open, cx| {
            lab.dismiss_point_popup(cx);
            lab.point_editor_mut().preview = open;
            // The CPU image may contain guides even at the same dimensions.
            lab.preview_image_cache = None;
        });
        let inspect = radix::Button::new(inspect_id)
            .look(look)
            .outline()
            .lab_label("Inspect")
            .with_template_modifier(move |row, _| row.debug_selector(move || inspect_id.into()))
            .on_activate(cx, |lab, cx| {
                let open = !lab.point_editor().inspecting;
                lab.dismiss_point_popup(cx);
                lab.point_editor_mut().inspecting = open;
                lab.point_editor_mut().focus_editor = open;
                cx.notify();
            })
            .spawn(cx);
        Self {
            preview: false,
            preview_controls,
            inspect,
            inspect_bounds: Bounds::default(),
            inspecting: false,
            editor_focus: cx.focus_handle(),
            focus_editor: false,
            press: None,
            swatches: swatches(swatch_prefix, mesh_stops::FREEFORM_MAX_POINTS, cx, GradientBuilder::edit_point),
        }
    }
}

impl GradientBuilder {
    pub(super) fn point_editor(&self) -> &PointEditor {
        if self.selected_tab == BuilderTab::Freeform {
            &self.freeform_page.editor
        } else {
            &self.mesh_page.editor
        }
    }
    pub(super) fn point_editor_mut(&mut self) -> &mut PointEditor {
        if self.selected_tab == BuilderTab::Freeform {
            &mut self.freeform_page.editor
        } else {
            &mut self.mesh_page.editor
        }
    }

    pub(super) fn dismiss_point_popup(&mut self, cx: &mut Context<Self>) {
        self.point_editor_mut().inspecting = false;
        self.point_editor_mut().focus_editor = false;
        self.release_point_editor(cx);
        cx.notify();
    }

    pub(super) fn edit_point(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.mesh_palette_animation || index >= self.points.len() {
            return;
        }
        self.point_editor_mut().inspecting = false;
        self.point_editor_mut().focus_editor = true;
        self.selected_point = Some(index);
        self.mesh_color_target = MeshColorTarget::Point(index);
        self.sync_point_spread(cx);
        self.open_point_editor(index, cx);
        cx.notify();
    }

    // Resolve focus before building the canvas so it cannot retain a dismissed picker.
    pub(super) fn sync_point_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opening = std::mem::take(&mut self.point_editor_mut().focus_editor);
        if self.point_editor().inspecting || self.active_point_list().read(cx).held_editor().is_some() {
            if opening {
                window.focus(&self.point_editor().editor_focus, cx);
            } else if !self.point_editor().inspecting && !self.point_editor().editor_focus.contains_focused(window, cx)
            {
                self.dismiss_point_popup(cx);
            }
        }
    }

    pub(super) fn point_picker(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.point_editor().inspecting || self.active_mesh_drag.is_some() || self.active_field_drag.is_some() {
            return None;
        }
        let editor = self.active_point_list().read(cx).held_editor()?;
        let point = self.points.get(self.selected_point?)?;
        let name = if self.selected_tab == BuilderTab::Mesh {
            "mesh-point-picker"
        } else {
            "freeform-point-picker"
        };
        let row = div().w_full().debug_selector(move || name.into()).child(editor);
        Some(self.editor_panel(row, EditorAnchor::Point(point.u, point.v), window, cx))
    }

    pub(super) fn point_inspect_button(
        &self,
        contents: fn(&Self) -> Div,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let owner = cx.entity();
        let editor = self.point_editor();
        div()
            .relative()
            .on_prepaint(move |bounds, _, cx| owner.update(cx, |lab, _| lab.point_editor_mut().inspect_bounds = bounds))
            .child(editor.inspect.clone())
            .when(editor.inspecting, |button| {
                button.child(self.editor_panel(
                    contents(self),
                    EditorAnchor::Inspect(editor.inspect_bounds),
                    window,
                    cx,
                ))
            })
    }

    pub(super) fn point_swatches(&self, cx: &mut Context<Self>) -> Div {
        crate::screen::control_row().gap_1().children(
            self.points.iter().zip(&self.point_editor().swatches).enumerate().map(|(i, (point, button))| {
                swatch(&self.look, button, point.color, self.selected_point == Some(i), cx)
            }),
        )
    }
}

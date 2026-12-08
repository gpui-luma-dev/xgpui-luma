use super::*;
use gpui::{AnyElement, Corners, CustomGeometry, ImageSource, IntoElement, canvas, div, img, prelude::*};
use xgpui_shader::{BlendMode, Brush, MeshGradient, Noise, painted};

use super::super::paint::PaintPoint;

type Guides = (Vec<PaintPoint>, Size<Pixels>, Option<Arc<RenderImage>>);

#[derive(Default)]
pub(super) struct Cache {
    paint: Option<Arc<MeshGradient>>,
    #[cfg(target_os = "macos")]
    wide: Option<(Arc<MeshGradient>, Arc<super::mesh_p3::Paint>)>,
    #[cfg(target_os = "macos")]
    pipeline: Arc<super::mesh_p3::Pipeline>,
    guides: Option<Guides>,
    /// The Hermite brush for a grid and grain strength; editing points specializes a new program.
    brush: Option<(xgpui_shader::MeshGrid, f32, Brush)>,
}
impl Cache {
    /// `points` are encoded for the output: Display P3 when `wide`, else sRGB
    /// (`mesh_p3` re-presents the producer's encoded output as P3).
    pub(super) fn element(
        &mut self,
        points: &[PaintPoint],
        extent: Size<Pixels>,
        background: gpui::Hsla,
        guides: bool,
        wide: bool,
    ) -> AnyElement {
        let result = super::super::paint::shader_mesh_grid(points).and_then(|grid| {
            if self.paint.as_ref().is_none_or(|p| p.grid() != &grid) {
                let next = match &self.paint {
                    Some(old) => old.with_grid(grid),
                    None => MeshGradient::new(grid, 32),
                }?;
                self.paint = Some(Arc::new(next));
            }
            Ok(self.paint.as_ref().unwrap().clone())
        });
        let paint = match result {
            Ok(paint) => paint,
            Err(error) => return div().p_3().child(error.to_string()).into_any_element(),
        };
        let content: Arc<dyn gpui::CustomContent> = paint.clone();
        #[cfg(target_os = "macos")]
        let content: Arc<dyn gpui::CustomContent> = if wide {
            if self.wide.as_ref().is_none_or(|(old, _)| !Arc::ptr_eq(old, &paint)) {
                self.wide =
                    Some((paint.clone(), Arc::new(super::mesh_p3::Paint::new(paint.clone(), self.pipeline.clone()))));
            }
            self.wide.as_ref().unwrap().1.clone()
        } else {
            content
        };
        #[cfg(not(target_os = "macos"))]
        let _ = wide;
        let guide_image = self.guide_image(points, extent, guides);
        div()
            .size_full()
            .relative()
            .bg(background)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        window.paint_custom(
                            CustomGeometry::RoundedRect { bounds, corner_radii: Corners::default() },
                            content.clone(),
                        );
                    },
                )
                .size_full(),
            )
            .when_some(guide_image, |this, image| {
                this.child(img(ImageSource::Render(image)).absolute().inset_0().size_full())
            })
            .into_any_element()
    }

    /// The editing guides, rasterized once per point set and size.
    fn guide_image(&mut self, points: &[PaintPoint], extent: Size<Pixels>, guides: bool) -> Option<Arc<RenderImage>> {
        if !guides {
            return None;
        }
        if self.guides.as_ref().is_none_or(|(old, size, _)| old != points || *size != extent) {
            self.guides = Some((points.to_vec(), extent, super::super::paint::rasterize_mesh_guides(extent, points)));
        }
        self.guides.as_ref().and_then(|(_, _, image)| image.clone())
    }

    /// The mesh as xgpui-shader's Hermite brush: one main pass, optional blue-noise grain.
    /// `Err` names why the brush can't draw this mesh (larger than 3 × 3, folded or
    /// severely bent patches, transparent colors), so the caller can fall back.
    pub(super) fn brush_element(
        &mut self,
        points: &[PaintPoint],
        extent: Size<Pixels>,
        background: gpui::Hsla,
        guides: bool,
        grain: f32,
    ) -> Result<AnyElement, String> {
        let grid = super::super::paint::brush_mesh_grid(points).map_err(|error| error.to_string())?;
        if self.brush.as_ref().is_none_or(|(old, old_grain, _)| *old != grid || *old_grain != grain) {
            let brush = Brush::from_mesh_grid(&grid).map_err(|error| error.to_string())?;
            let brush = if grain > 0. {
                brush.with_noise(Noise::dither(grain), BlendMode::Overlay).map_err(|error| error.to_string())?
            } else {
                brush
            };
            self.brush = Some((grid, grain, brush));
        }
        let brush = self.brush.as_ref().map(|(_, _, brush)| brush.clone()).expect("built above");
        let guide_image = self.guide_image(points, extent, guides);
        Ok(div()
            .size_full()
            .relative()
            .bg(background)
            .child(painted().absolute().inset_0().size_full().bg_brush(brush))
            .when_some(guide_image, |this, image| {
                this.child(img(ImageSource::Render(image)).absolute().inset_0().size_full())
            })
            .into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mesh_adapter_preserves_points_and_cache_reuses_unchanged_paint() {
        let points = super::super::super::encode::encode_points(
            &default_mesh_points(MeshGridPreset::SampleThreeByFour),
            super::super::super::encode::OutputSpace::Srgb,
        );
        let mut shuffled = points.clone();
        shuffled.reverse();
        let grid = super::super::super::paint::shader_mesh_grid(&shuffled).unwrap();
        let (rows, cols) = super::super::super::paint::mesh_dimensions(&points).unwrap();
        assert_eq!((grid.height(), grid.width()), (rows as u32, cols as u32));
        for (index, p) in grid.points().iter().enumerate() {
            let original =
                points.iter().find(|p| p.row as usize == index / cols && p.col as usize == index % cols).unwrap();
            assert_eq!(p.position, [original.u, original.v]);
            let c = original.color.to_rgb();
            assert_eq!(p.color, [c.r, c.g, c.b]);
        }
        let mut cache = Cache::default();
        let extent = size(px(200.), px(150.));
        let _ = cache.element(&points, extent, gpui::black(), true, false);
        let first = cache.paint.as_ref().unwrap().clone();
        let _ = cache.element(&points, extent, gpui::white(), false, false);
        assert!(Arc::ptr_eq(&first, cache.paint.as_ref().unwrap()));
        let mut changed = points;
        changed[0].u += 0.01;
        let _ = cache.element(&changed, extent, gpui::white(), false, false);
        assert!(!Arc::ptr_eq(&first, cache.paint.as_ref().unwrap()));
        changed[0].color.a = 0.5;
        assert!(super::super::super::paint::shader_mesh_grid(&changed).is_err());
    }
    #[cfg(feature = "test-support")]
    #[test]
    fn mesh_renderer_switch_preserves_editing_state_and_freeform_cpu_path() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.handle_top_tabs_event(&TabsEvent::Activate { item_id: "mesh".into(), label: "Mesh".into() }, cx);
        });
        let selector = view.update(cx, |view, _| view.mesh_renderer_selector.clone());
        let points = view.update(cx, |view, _| view.points.clone());
        for id in ["shader", "cpu", "shader"] {
            selector
                .update(cx, |_, cx| cx.emit(SelectorEvent::SelectionChanged { item_id: id.into(), label: id.into() }));
            cx.run_until_parked();
            view.update(cx, |view, cx| {
                assert_eq!(view.points, points);
                assert_eq!(view.mesh_shader_enabled, id == "shader");
                assert_eq!(view.uses_render_preview(cx), id == "cpu");
            });
        }
        view.update(cx, |view, cx| {
            view.handle_top_tabs_event(
                &TabsEvent::Activate { item_id: "freeform".into(), label: "Freeform".into() },
                cx,
            );
            assert!(view.uses_render_preview(cx));
        });
    }
}

#[cfg(test)]
mod brush_grid_tests {
    use super::*;
    use super::super::super::encode::{OutputSpace, encode_points};
    use super::super::super::paint::{brush_mesh_grid, shader_mesh_grid};

    /// The brush rejects the builder's shortened 0.7 tangents, so it gets full-length ones,
    /// while Shader paint keeps the CPU raster's curves.
    #[test]
    fn brush_takes_full_tangents_and_accepts_regular_grids() {
        for (preset, spacing) in [(MeshGridPreset::TwoByTwo, 1.0), (MeshGridPreset::ThreeByThree, 0.5)] {
            let points = encode_points(&default_mesh_points(preset), OutputSpace::Srgb);
            let brush = brush_mesh_grid(&points).unwrap();
            let paint = shader_mesh_grid(&points).unwrap();
            assert!(brush.points().iter().all(|p| (p.u_tangent[0] - spacing).abs() < 1e-5), "{preset:?}");
            assert!(paint.points().iter().all(|p| (p.u_tangent[0] - spacing * 0.7).abs() < 1e-5), "{preset:?}");
            assert!(Brush::from_mesh_grid(&brush).is_ok(), "{preset:?}");
            assert!(Brush::from_mesh_grid(&paint).is_err(), "{preset:?}: the shortened grid is what the brush rejects");
        }
    }
}

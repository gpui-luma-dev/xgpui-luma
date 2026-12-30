//! Present Mesh and Freeform CPU rasters encoded in Display P3 through the native compositor.
use super::*;
use gpui::{AnyElement, IntoElement, div, prelude::*};
#[derive(Default)]
pub(super) struct Cache {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    cached: Option<(Arc<RenderImage>, Arc<super::mesh_p3::Paint>)>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pipeline: Arc<super::mesh_p3::Pipeline>,
}
#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn straight_bgra(image: &RenderImage) -> anyhow::Result<Vec<u8>> {
    let mut bytes = image.as_bytes(0).ok_or_else(|| anyhow::anyhow!("Gradient pixels unavailable"))?.to_vec();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        for channel in &mut pixel[..3] {
            *channel = (*channel as u32 * 255 + alpha / 2).checked_div(alpha).unwrap_or(0).min(255) as u8;
        }
    }
    Ok(bytes)
}
#[cfg(any(target_os = "macos", target_os = "windows"))]
#[derive(Debug)]
struct Source {
    size: Size<gpui::DevicePixels>,
    bytes: Vec<u8>,
}
#[cfg(target_os = "macos")]
mod metal {
    use super::*;
    use anyhow::Context as _;
    use gpui::{CustomContent, DevicePixels};
    use gpui_apple::{
        custom_draw::{MetalCustomContext, MetalCustomOutput},
        metal::*,
    };
    impl CustomContent for Source {
        fn prepare(
            &self,
            backend: &dyn std::any::Any,
            _: Size<DevicePixels>,
        ) -> anyhow::Result<Box<dyn std::any::Any>> {
            let ctx = backend.downcast_ref::<MetalCustomContext>().context("P3 raster requires native Metal")?;
            let descriptor = TextureDescriptor::new();
            unsafe {
                descriptor.setWidth(self.size.width.0 as usize);
                descriptor.setHeight(self.size.height.0 as usize);
            }
            descriptor.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            descriptor.setUsage(MTLTextureUsage::ShaderRead);
            descriptor.setStorageMode(MTLStorageMode::Shared);
            let texture =
                ctx.device.newTextureWithDescriptor(&descriptor).context("Gradient source allocation failed")?;
            // Validated RenderImage dimensions and tightly packed BGRA bytes.
            unsafe {
                texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                    MTLRegion {
                        origin: MTLOrigin { x: 0, y: 0, z: 0 },
                        size: MTLSize {
                            width: self.size.width.0 as usize,
                            height: self.size.height.0 as usize,
                            depth: 1,
                        },
                    },
                    0,
                    std::ptr::NonNull::new(self.bytes.as_ptr() as *mut std::ffi::c_void)
                        .context("Empty gradient source")?,
                    self.size.width.0 as usize * 4,
                );
            }
            Ok(Box::new(MetalCustomOutput { texture, commands: Vec::new() }))
        }
    }
}
#[cfg(target_os = "windows")]
impl gpui::CustomContent for Source {
    fn prepare(
        &self,
        backend: &dyn std::any::Any,
        _: Size<gpui::DevicePixels>,
    ) -> anyhow::Result<Box<dyn std::any::Any>> {
        use anyhow::Context as _;
        let ctx = backend
            .downcast_ref::<gpui_windows::custom_draw::Dx11CustomContext>()
            .context("P3 raster requires Direct3D 11")?;
        let output = ctx.create_output(self.size)?;
        let pitch = self.size.width.0 as u32 * 4;
        anyhow::ensure!(self.bytes.len() == pitch as usize * self.size.height.0 as usize, "Invalid BGRA raster size");
        ctx.record(|commands| {
            // create_output validates the dimensions. The checked, tightly packed
            // BGRA bytes stay alive until UpdateSubresource has copied them.
            unsafe { commands.UpdateSubresource(output.texture(), 0, None, self.bytes.as_ptr().cast(), pitch, 0) };
            Ok(())
        })?;
        Ok(Box::new(output))
    }
}

impl Cache {
    pub(super) fn element(&mut self, image: Arc<RenderImage>) -> AnyElement {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            use gpui::canvas;
            if self.cached.as_ref().is_none_or(|(old, _)| !Arc::ptr_eq(old, &image)) {
                let bytes = match straight_bgra(&image) {
                    Ok(bytes) => bytes,
                    Err(error) => return div().p_3().child(error.to_string()).into_any_element(),
                };
                let source = Arc::new(Source { size: image.size(0), bytes });
                self.cached = Some((image, Arc::new(super::mesh_p3::Paint::new(source, self.pipeline.clone()))));
            }
            let paint = self.cached.as_ref().unwrap().1.clone();
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    super::super::fit_texture::paint_gradient(bounds, paint, OutputSpace::DisplayP3, window);
                },
            )
            .size_full()
            .into_any_element()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = image;
            div().child(crate::language::display("sRGB (wide gamut unavailable)")).into_any_element()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upload_unassociates_alpha_and_preserves_bgra_order() {
        let image = RenderImage::new(smallvec::smallvec![image::Frame::new(
            image::RgbaImage::from_raw(3, 1, vec![32, 64, 96, 128, 0, 0, 0, 0, 10, 20, 30, 255]).unwrap()
        )]);
        assert_eq!(straight_bgra(&image).unwrap(), vec![64, 128, 191, 128, 0, 0, 0, 0, 10, 20, 30, 255]);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod native_tests {
    use super::*;
    use gpui::CustomContent;
    use gpui_apple::{
        custom_draw::{MetalCustomContext, MetalWideSdrOutput},
        metal::*,
    };
    #[test]
    #[ignore = "requires a native Metal device"]
    fn native_freeform_p3_upload_and_scaled_preparation() {
        objc2::rc::autoreleasepool(|_| {
            let device = MTLCreateSystemDefaultDevice().expect("Metal device");
            let queue = device.newCommandQueue().expect("Metal queue");
            let ctx = MetalCustomContext::new(device, queue);
            let image = Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
                image::RgbaImage::from_raw(2, 1, vec![0, 0, 255, 255, 32, 64, 96, 128]).unwrap()
            )]));
            let mut cache = Cache::default();
            let _ = cache.element(image.clone());
            let first = cache.cached.as_ref().unwrap().1.clone();
            let _ = cache.element(image);
            assert!(Arc::ptr_eq(&first, &cache.cached.as_ref().unwrap().1));
            let size = gpui::size(gpui::DevicePixels(64), gpui::DevicePixels(32));
            assert!(first.prepare(&ctx, size).unwrap().is::<MetalWideSdrOutput>());
            assert!(first.prepare(&ctx, size).unwrap().is::<MetalWideSdrOutput>());
        });
    }
}

#[cfg(all(test, feature = "test-support"))]
mod control_tests {
    use super::*;
    #[test]
    fn freeform_p3_keeps_adjustments_and_field_transforms() {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| xgpui_luma::init(cx).unwrap());
        let (view, cx) = app.add_window_view(|_, cx| GradientBuilder::new(crate::theme::default_look(), cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.handle_top_tabs_event(
                &TabsEvent::Activate { item_id: "freeform".into(), label: "Freeform".into() },
                cx,
            );
            view.point_transforms[0] = [70., 0.5];
            view.image_adjustments.saturation = 50.;
            view.image_adjustments.vibrance = -30.;
            view.freeform_p3 = true;
            view.wide_output_available = true;
            // Adjustments now apply to colors, so P3 keeps them.
            assert!(!view.image_adjustments.is_neutral());
            assert_eq!(view.point_transforms[0], [70., 0.5]);
            let adjusted = view.render_points();
            assert_ne!(adjusted[0].color, view.points[0].color);
            assert_eq!((adjusted[0].u, adjusted[0].v), (view.points[0].u, view.points[0].v));
        });
    }
}

#[cfg(all(test, target_os = "windows"))]
#[test]
fn dx11_freeform_and_lattice_match_linear_p3_reference() {
    use super::super::fit_texture::draw_dx11;
    let mut renderer = gpui_windows::Dx11HeadlessRenderer::new().unwrap();
    renderer.set_color_mode(gpui::WindowColorMode::WideGamutSdr).unwrap();
    // The raster scales up from a single BGRA texel. Both producers must
    // decode the same non-primary color before the compositor sees it.
    let image = Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
        image::RgbaImage::from_raw(1, 1, vec![32, 64, 192, 255]).unwrap()
    )]));
    let mut cache = Cache::default();
    let _ = cache.element(image);
    let raster = cache.cached.unwrap().1;
    let encoded = [192., 64., 32.].map(|c| c / 255.);
    let [r, g, b] = encoded.map(|c: f32| ((c + 0.055) / 1.055).powf(2.4));
    let grid = xgpui_shader::MeshGrid::regular(2, 2, vec![encoded; 4]).unwrap();
    let mesh = MeshOutput::default()
        .present(Arc::new(xgpui_shader::MeshGradient::new(grid, 8).unwrap()), OutputSpace::DisplayP3);
    let reference = Arc::new(xgpui_gamut::WideColor::linear_p3([r, g, b, 1.]).unwrap());
    let small = size(px(32.), px(16.));
    let expected = draw_dx11(&mut renderer, reference, small, OutputSpace::DisplayP3);
    assert!(expected[0] > 128);
    // 4096 × 2160 fits BGRA8 but exceeds the wide output budget.
    for extent in [small, small, size(px(4096.), px(2160.))] {
        for source in [mesh.clone(), raster.clone()] {
            let actual = draw_dx11(&mut renderer, source, extent, OutputSpace::DisplayP3);
            assert!(actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2), "{actual:?} vs {expected:?}");
        }
    }
}

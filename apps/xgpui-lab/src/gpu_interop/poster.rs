//! Static CPU previews. Opening a page must not create an interop device.
use super::{Kind, workbench::oracle};
use gpui::RenderImage;
use std::sync::Arc;
use tiny_skia::{Paint, PathBuilder, Pixmap, Transform};

pub(super) fn preview(kind: Kind) -> Option<Arc<RenderImage>> {
    let mut paint = Paint::default();
    let pixels = match kind {
        Kind::Waves => {
            let mut pixels = Pixmap::new(320, 320)?;
            for (i, pixel) in pixels.data_mut().chunks_exact_mut(4).enumerate() {
                let (x, y) = ((i % 320) as f32 / 320., (i / 320) as f32 / 320.);
                let hue = ((x * 9.).sin() + (y * 7.).sin() + ((x + y) * 5.).sin()) * 0.25;
                let [r, g, b] = [0., 0.33, 0.67]
                    .map(|offset| (127.5 * (1. + (std::f32::consts::TAU * (hue + offset)).cos())) as u8);
                pixel.copy_from_slice(&[b, g, r, 255]);
            }
            pixels
        }
        Kind::Boids => {
            let mut pixels = Pixmap::new(1600, 800)?;
            pixels.fill(tiny_skia::Color::BLACK);
            let mut flock = PathBuilder::new();
            // A repeatable field of small groups following the same flow.
            for i in 0..1500 {
                let t = i as f32;
                let x = (t * 0.618034).fract() * 1600.;
                let y = (t * 0.414214).fract() * 800. + 44. * (x * 0.012 + (t * 0.414214).fract() * 14.).sin();
                let (dy, dx) = (1.6 * (x * 0.009 + y * 0.012).cos() + 0.3 * t.sin()).sin_cos();
                flock.move_to(x + 6. * dx, y + 6. * dy);
                flock.line_to(x - 3. * dx - 2.5 * dy, y - 3. * dy + 2.5 * dx);
                flock.line_to(x - 3. * dx + 2.5 * dy, y - 3. * dy - 2.5 * dx);
                flock.close();
            }
            paint.set_color_rgba8(255, 255, 255, 255);
            pixels.fill_path(&flock.finish()?, &paint, Default::default(), Transform::identity(), None);
            pixels
        }
        Kind::Workbench => {
            let mut pixels = Pixmap::new(oracle::WIDTH, oracle::HEIGHT)?;
            for (i, pixel) in pixels.data_mut().chunks_exact_mut(4).enumerate() {
                let [r, g, b] =
                    oracle::base(i as u32 % oracle::WIDTH, i as u32 / oracle::WIDTH).map(|v| (v.sqrt() * 255.) as u8);
                pixel.copy_from_slice(&[b, g, r, 255]);
            }
            let stroke = tiny_skia::Stroke { width: 20., line_cap: tiny_skia::LineCap::Round, ..Default::default() };
            // RenderImage consumes BGRA bytes.
            for (section, [b, g, r]) in [[55, 140, 255], [90, 235, 40], [255, 110, 60]].into_iter().enumerate() {
                let mut path = PathBuilder::new();
                for step in 0..=240 {
                    let t = (section * 240 + step) as f32 * 0.01;
                    let x = 320. + 268.8 * (1.3 * t).sin();
                    let y = 320. + 256. * (2.1 * t).cos();
                    if step == 0 {
                        path.move_to(x, y);
                    } else {
                        path.line_to(x, y);
                    }
                }
                paint.set_color_rgba8(b, g, r, 210);
                pixels.stroke_path(&path.finish()?, &paint, &stroke, Transform::identity(), None);
            }
            pixels
        }
    };
    let image = image::RgbaImage::from_raw(pixels.width(), pixels.height(), pixels.take())?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(image)])))
}

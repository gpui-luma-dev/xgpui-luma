//! A bounded variant of paint-lab's 96-tile check. Each row exercises one rendering path.
use super::*;
use anyhow::{Result, ensure};
use std::time::Instant;

struct Grid(Arc<MediaImage>);

impl Render for Grid {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut grid = div().size_full().bg(black());
        for row in 0..8 {
            for col in 0..12 {
                let cell =
                    div().absolute().left(px(80. * col as f32 + 4.)).top(px(80. * row as f32 + 4.)).size(px(72.));
                let tile = painted().size_full().rounded(px(18.)).bg(white()).corner_smoothing(0.6);
                grid = grid.child(match row {
                    0 => cell.rounded(px(18.)).bg(white()),
                    1 => cell.child(tile.corner_smoothing(0.)),
                    2 => cell.child(tile),
                    3 => cell.child(tile.corner_smoothing(1.)),
                    4 => cell.child(tile.border(px(20.)).border_color(black())),
                    5 => cell.child(tile.border_2().border_dashed().border_color(black())),
                    6 => cell.child(tile.bg_paint(self.0.clone())),
                    // Limit backdrop captures to a single tile. Its neighbors alternate smoothing.
                    _ if col == 0 => cell.child(tile.backdrop_blur(BackdropBlur::new(px(4.)).unwrap())),
                    _ if col % 2 == 0 => cell.child(tile),
                    _ => cell.child(tile.corner_smoothing(1.)),
                });
            }
        }
        grid
    }
}

// At different screen positions the same antialiased edge can round to adjacent
// 8-bit RGB values. Keep alpha exact and use the same threshold for distinct shapes.
fn same_coverage(a: &image::RgbaImage, b: &image::RgbaImage) -> bool {
    a.dimensions() == b.dimensions()
        && a.pixels()
            .zip(b.pixels())
            .all(|(a, b)| a[3] == b[3] && (0..3).all(|channel| a[channel].abs_diff(b[channel]) <= 1))
}

#[::core::prelude::v1::test]
fn native_corner_grid_preserves_coverage_and_reuses_the_photo() -> Result<()> {
    let start = Instant::now();
    let (_file, mut job) = start_photo()?;
    let photo = loop {
        if let Some(image) = job.try_take() {
            break Arc::new(image);
        }
        ensure!(matches!(job.status(), LoadStatus::Ready | LoadStatus::Loading), "photo: {:?}", job.status());
        ensure!(start.elapsed() < Duration::from_secs(30), "photo decode timeout");
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut cx = HeadlessAppContext::with_platform(
        Arc::new(NoopTextSystem::new()),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let handle = cx.open_window(size(px(960.), px(640.)), |_, cx| cx.new(|_| Grid(photo.clone())))?;
    cx.simulate_window_scale_factor_change(handle.into(), 1.);
    loop {
        cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))?;
        cx.capture_screenshot(handle.into())?;
        match photo.upload_status() {
            UploadStatus::Ready => break,
            UploadStatus::Failed(error) => anyhow::bail!(error),
            _ => {
                ensure!(start.elapsed() < Duration::from_secs(30), "photo upload timeout");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    let record = Instant::now();
    cx.update_window(handle.into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    let recording = record.elapsed();
    let submit = Instant::now();
    let shot = cx.capture_screenshot(handle.into())?;
    eprintln!("96 corners: recording {recording:?}, submission and readback {:?}", submit.elapsed());
    assert_eq!(photo.upload_count(), 1);
    for col in 0..12 {
        let x = col * 80;
        let tile = |row: u32| image::imageops::crop_imm(&shot, x, row * 80, 80, 80).to_image();
        let circular = tile(0);
        assert!(tile(1) == circular, "zero smoothing changed column {col}");
        let smooth = tile(2);
        let full = tile(3);
        assert!(
            !same_coverage(&smooth, &circular) && !same_coverage(&smooth, &full),
            "smoothing levels collapsed in column {col}"
        );
        if col == 0 {
            assert!(tile(7) == circular, "backdrop corners must stay circular");
        } else {
            let expected = if col % 2 == 0 { &smooth } else { &full };
            assert!(same_coverage(&tile(7), expected), "mixed smoothing in column {col}");
        }
        let red = |row: u32, dx, dy| shot.get_pixel(x + dx, row * 80 + dy).0[0];
        assert!(red(4, 40, 22) < 10 && red(4, 40, 26) > 245, "thick border");
        let dark = (23..57).filter(|&i| red(5, i, 4) < 50).count();
        assert!((10..=24).contains(&dark), "missing dash transitions");
        assert!(red(6, 4, 4) < 10 && (24..56).any(|i| red(6, i, 40) > 20), "masked photo");
    }
    Ok(())
}

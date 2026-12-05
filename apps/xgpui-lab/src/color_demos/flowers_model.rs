//! The Flowers model: WebKit's ProPhoto RGB photograph through xgpui's named ProPhoto pipeline.
//! JPEG channels are decoded raw (the `image` crate applies no color management) and interpreted
//! explicitly as ROMM RGB; storage is bounded linear Display P3 or Rec.2020, so this is never full
//! ProPhoto output. Adapted from `xgpui-ext-lab`'s color lab (`chromaticity/flowers.rs`).
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, ensure};
use gpui::{Bounds, Pixels, Point, point, size};
use xgpui_color::{EncodedRgb, GamutMapping, RgbSpace};
use xgpui_media::{
    ImageJob, MediaLimits, MediaLoader,
    pipeline::{AlphaMode, ImageColor, ImagePrimaries, PixelColor, TransferFunction},
};

const PROPHOTO_JPEG: &[u8] = include_bytes!("../../assets/color-labs/flowers/Flowers-ProPhoto.jpg");
const SRGB_JPEG: &[u8] = include_bytes!("../../assets/color-labs/flowers/Flowers-sRGB.jpg");
const OOG_JPEG: &[u8] = include_bytes!("../../assets/color-labs/flowers/Flowers-oog.jpg");
pub(super) const WIDTH: u32 = 1200;
pub(super) const HEIGHT: u32 = 795;
pub(super) const STORAGE: [ImagePrimaries; 2] = [ImagePrimaries::DisplayP3, ImagePrimaries::Rec2020];
pub(super) const MAPPING: [GamutMapping; 2] = [GamutMapping::Clip, GamutMapping::ReduceChroma];
/// The first inspected pixel: a red petal outside Display P3 but inside Rec.2020, right of the
/// default wipe, so the inspector starts on a mapped ProPhoto color.
pub(super) const DEFAULT_SELECTION: (u32, u32) = (703, 250);
/// Containment tolerance: absorbs binary64 rounding at the cube faces only.
const TOLERANCE: f64 = 1e-9;

/// Loader slots: the sRGB reference, the four ProPhoto storage × mapping variants, WebKit's
/// out-of-sRGB picture and our two overlays (one per storage).
pub(super) const SRGB: usize = 0;
pub(super) const PROPHOTO: usize = 1;
pub(super) const OOG: usize = 5;
pub(super) const OVERLAY: usize = 6;
pub(super) const SLOTS: usize = 8;

/// The loader slot of the ProPhoto variant for a storage and mapping index.
pub(super) fn prophoto_slot(storage: usize, mapping: usize) -> usize {
    PROPHOTO + storage * MAPPING.len() + mapping
}

/// Raw 8-bit channels exactly as stored in the JPEG.
pub(super) struct Decoded {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) codes: Vec<[u8; 3]>,
}

fn decode(bytes: &[u8]) -> Result<Decoded> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)?.to_rgb8();
    Ok(Decoded { width: image.width(), height: image.height(), codes: image.pixels().map(|p| p.0).collect() })
}

/// How much of the photograph leaves each gamut before any mapping.
pub(super) struct Analysis {
    pub(super) pixels: usize,
    /// Pixels outside sRGB, Display P3 and Rec.2020.
    pub(super) outside: [usize; 3],
}

/// Linear ROMM values for every 8-bit code.
fn romm_linear() -> [f64; 256] {
    std::array::from_fn(|code| {
        EncodedRgb::new(RgbSpace::ProPhotoRgb, [code as f64 / 255.; 3])
            .and_then(EncodedRgb::decode)
            .map(|c| c.components()[0])
            .unwrap_or(0.)
    })
}

fn mul(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}

pub(super) fn inside(v: [f64; 3]) -> bool {
    v.iter().all(|c| (-TOLERANCE..=1. + TOLERANCE).contains(c))
}

fn analyze(source: &Decoded) -> Analysis {
    let linear = romm_linear();
    let matrices = [RgbSpace::Srgb, RgbSpace::DisplayP3, RgbSpace::Rec2020]
        .map(|space| RgbSpace::ProPhotoRgb.linear_to_linear_matrix(space));
    let mut outside = [0; 3];
    for codes in &source.codes {
        let v = codes.map(|c| linear[c as usize]);
        for (count, matrix) in outside.iter_mut().zip(matrices) {
            *count += usize::from(!inside(mul(matrix, v)));
        }
    }
    Analysis { pixels: source.codes.len(), outside }
}

/// Our pre-mapping overlay: a dimmed luminance photograph, cyan where the source leaves sRGB but
/// fits storage, magenta where it leaves storage too and is mapped.
fn overlay(source: &Decoded, storage: ImagePrimaries) -> Vec<[f32; 4]> {
    let linear = romm_linear();
    let to_srgb = RgbSpace::ProPhotoRgb.linear_to_linear_matrix(RgbSpace::Srgb);
    let to_storage = RgbSpace::ProPhotoRgb.linear_to_linear_matrix(space(storage));
    let y = RgbSpace::ProPhotoRgb.linear_to_xyz_matrix()[1];
    source
        .codes
        .iter()
        .map(|codes| {
            let v = codes.map(|c| linear[c as usize]);
            if !inside(mul(to_storage, v)) {
                [1., 0., 1., 1.]
            } else if !inside(mul(to_srgb, v)) {
                [0., 1., 1., 1.]
            } else {
                let luminance = (y[0] * v[0] + y[1] * v[1] + y[2] * v[2]).clamp(0., 1.);
                let gray = (0.25 + 0.5 * luminance.powf(1. / 2.2)) as f32;
                [gray, gray, gray, 1.]
            }
        })
        .collect()
}

fn space(storage: ImagePrimaries) -> RgbSpace {
    if storage == ImagePrimaries::Rec2020 {
        RgbSpace::Rec2020
    } else {
        RgbSpace::DisplayP3
    }
}

fn encoded(source: &Decoded) -> Vec<[f32; 4]> {
    source
        .codes
        .iter()
        .map(|c| [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.))
        .map(|[r, g, b]| [r, g, b, 1.])
        .collect()
}

/// How far the photo zooms in.
pub(super) const MAX_ZOOM: f32 = 16.;

/// Keep the view's center, as fractions of the image, where the zoomed image still covers the
/// view.
pub(super) fn clamp_center(zoom: f32, (x, y): (f32, f32)) -> (f32, f32) {
    let half = 0.5 / zoom;
    (x.clamp(half, 1. - half), y.clamp(half, 1. - half))
}

/// The image rectangle for a zoom factor with `center` (fractions of the image) in the middle of
/// the view.
pub(super) fn placement(view: Bounds<Pixels>, zoom: f32, center: (f32, f32)) -> Bounds<Pixels> {
    let size = size(view.size.width * zoom, view.size.height * zoom);
    let (x, y) = clamp_center(zoom, center);
    let origin = point(view.size.width / 2. - size.width * x, view.size.height / 2. - size.height * y);
    Bounds::new(view.origin + origin, size)
}

/// The image fraction under a window position.
pub(super) fn fraction_at(view: Bounds<Pixels>, zoom: f32, center: (f32, f32), at: Point<Pixels>) -> (f32, f32) {
    let image = placement(view, zoom, center);
    (
        f32::from(at.x - image.origin.x) / f32::from(image.size.width),
        f32::from(at.y - image.origin.y) / f32::from(image.size.height),
    )
}

/// Zoom to `zoom` keeping the image point under `at` where it is; returns the zoom and center.
pub(super) fn zoom_at(
    view: Bounds<Pixels>,
    from: (f32, (f32, f32)),
    zoom: f32,
    at: Point<Pixels>,
) -> (f32, (f32, f32)) {
    let zoom = zoom.clamp(1., MAX_ZOOM);
    let (fx, fy) = fraction_at(view, from.0, from.1, at);
    // The point under the cursor stays put: center = fraction - offset from the view center.
    let dx = f32::from(at.x - view.center().x) / (f32::from(view.size.width) * zoom);
    let dy = f32::from(at.y - view.center().y) / (f32::from(view.size.height) * zoom);
    (zoom, clamp_center(zoom, (fx - dx, fy - dy)))
}

/// The decoded sources, the analysis and the loader jobs for every slot.
pub(super) struct Prepared {
    pub(super) source: Decoded,
    pub(super) reference: Decoded,
    pub(super) analysis: Analysis,
    pub(super) jobs: Vec<ImageJob>,
}

/// Decode, analyze and start loading every slot. Runs off the main thread; `cancelled` stops it.
pub(super) fn prepare(cancelled: &AtomicBool) -> Result<Prepared> {
    let stop = || -> Result<()> {
        ensure!(!cancelled.load(Ordering::Relaxed), "Flowers preparation cancelled");
        Ok(())
    };
    let source = decode(PROPHOTO_JPEG)?;
    ensure!((source.width, source.height) == (WIDTH, HEIGHT), "unexpected Flowers size");
    let reference = decode(SRGB_JPEG)?;
    ensure!((reference.width, reference.height) == (WIDTH, HEIGHT), "unexpected Flowers sRGB size");
    let oog = decode(OOG_JPEG)?;
    stop()?;
    let analysis = analyze(&source);
    stop()?;
    // Each admitted job reserves `max_image_bytes`; size it to the largest payload (WebKit's
    // 1644 × 1088 picture) so every slot fits.
    let largest = xgpui_media::pipeline::rgba16f_payload_bytes(oog.width, oog.height)?;
    let loader = MediaLoader::new(MediaLimits {
        max_jobs: SLOTS,
        max_image_bytes: largest,
        max_resident_bytes: largest * SLOTS,
        ..Default::default()
    })?;
    let srgb = || PixelColor::from(ImageColor::SRGB);
    let mut jobs = Vec::with_capacity(SLOTS);
    jobs.push(loader.load_pixel_buffer(
        WIDTH,
        HEIGHT,
        encoded(&reference),
        srgb(),
        ImagePrimaries::DisplayP3,
        GamutMapping::Clip,
    )?);
    let prophoto = encoded(&source);
    for storage in STORAGE {
        for mapping in MAPPING {
            stop()?;
            jobs.push(loader.load_pixel_buffer(
                WIDTH,
                HEIGHT,
                prophoto.clone(),
                ImageColor::PROPHOTO_RGB.into(),
                storage,
                mapping,
            )?);
        }
    }
    // WebKit's picture embeds a display profile from a screen capture: a reference only, shown as
    // encoded sRGB.
    jobs.push(loader.load_pixel_buffer(
        oog.width,
        oog.height,
        encoded(&oog),
        srgb(),
        ImagePrimaries::DisplayP3,
        GamutMapping::Clip,
    )?);
    for storage in STORAGE {
        stop()?;
        jobs.push(loader.load_pixel_buffer(
            WIDTH,
            HEIGHT,
            overlay(&source, storage),
            srgb(),
            ImagePrimaries::DisplayP3,
            GamutMapping::Clip,
        )?);
    }
    Ok(Prepared { source, reference, analysis, jobs })
}

/// One source pixel through the same named pipeline, for the inspector.
pub(super) struct Inspect {
    pub(super) codes: [u8; 3],
    pub(super) reference: [u8; 3],
    pub(super) linear: [f64; 3],
    pub(super) xyz: [f64; 3],
    /// Destination linear values before mapping: sRGB, Display P3, Rec.2020.
    pub(super) before: [[f64; 3]; 3],
    /// Associated values written to the selected storage.
    pub(super) stored: [f64; 4],
}

pub(super) fn inspect(
    source: &Decoded,
    reference: &Decoded,
    (x, y): (u32, u32),
    storage: ImagePrimaries,
    mapping: GamutMapping,
) -> Result<Inspect> {
    let index = (y * source.width + x) as usize;
    let codes = source.codes[index];
    let encoded = codes.map(|c| f64::from(c) / 255.);
    let linear = EncodedRgb::new(RgbSpace::ProPhotoRgb, encoded)?.decode()?;
    let before = [RgbSpace::Srgb, RgbSpace::DisplayP3, RgbSpace::Rec2020]
        .map(|space| linear.convert(space).map(|c| c.components()));
    let canonical =
        ImageColor { alpha: AlphaMode::Premultiplied, primaries: storage, transfer: TransferFunction::Linear };
    let stored = ImageColor::PROPHOTO_RGB
        .decode([encoded[0], encoded[1], encoded[2], 1.], storage)?
        .output(canonical, mapping)?;
    Ok(Inspect {
        codes,
        reference: reference.codes[index],
        linear: linear.components(),
        xyz: linear.to_xyz()?.components(),
        before: [before[0]?, before[1]?, before[2]?],
        stored,
    })
}

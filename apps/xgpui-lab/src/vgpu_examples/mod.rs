//! vgpu examples ported to the Lab: Instanced Rendering (with an optimized path) and Batch Rendering.
//!
//! Both are 3D scenes drawn by an independent wgpu engine on a worker thread into a shared
//! `EngineSurface`, which the page paints beside ordinary controls. The scenes differ only in
//! their geometry and draw calls (`instanced.rs`, `batch.rs`); the device, depth buffer, camera
//! math, pacing and lifecycle live here.
//!
//! Lifecycle: the worker starts in `enter` and is dropped in `leave`, so nothing renders while a
//! page is hidden. Dropping the command sender stops the thread, which releases its buffers.
use crate::language::LabLabel as _;
use crate::lab_controls::{Choice, labels};
use crate::screen::{ComparePane, Hero, LabCard, LabScreen};
use lucide_svg_static::Icon;
use xgpui_luma::{controls::switch::Switch};
use xgpui_luma_look_radix::{self as radix, Badge, BadgeVariant};
use anyhow::{Context as _, Result};
use futures::{
    StreamExt as _,
    channel::mpsc::{UnboundedSender, unbounded},
};
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc, Mutex, mpsc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
use xgpui_gpu_interop::{AcquireError, EngineSurface, SurfaceDesc, SurfaceFormat, WgpuSurfaceTarget, wgpu};
use xgpui_luma_look_radix::Look;

mod batch;
mod fast;
mod instanced;

#[cfg(target_os = "macos")]
const BACKEND: (wgpu::Backends, &str) = (wgpu::Backends::METAL, "Metal");
#[cfg(target_os = "linux")]
const BACKEND: (wgpu::Backends, &str) = (wgpu::Backends::VULKAN, "Vulkan");
#[cfg(target_os = "windows")]
const BACKEND: (wgpu::Backends, &str) = (wgpu::Backends::DX12, "D3D12");

/// Until the page reports its size.
const INITIAL_SIZE: (u32, u32) = (1920, 1200);
const MAX_WIDTH: u32 = 3840;
const MIN_WIDTH: u32 = 320;
const MAX_HEIGHT: u32 = 2400;
const MIN_HEIGHT: u32 = 200;
/// Layout pixels the page needs above and below the stage, so the stage plus the caption and
/// controls fill one screen. The stage never gets shorter than the minimum.
const STAGE_RESERVED: f32 = 420.;
/// The standard stage: this many layout pixels wide at 16:10, centered. It only grows when the
/// user chooses Fill window.
const STANDARD_STAGE_WIDTH: f32 = 960.;
const STANDARD_ASPECT: f32 = 1.6;
const MIN_STAGE_HEIGHT: f32 = 480.;
/// A resize is applied once the requested size has been stable this long.
const RESIZE_SETTLE: Duration = Duration::from_millis(150);
/// MSAA sample count for pages that do not offer a choice.
const DEFAULT_SAMPLES: u32 = 4;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const CLEAR: [f64; 4] = [0.008, 0.014, 0.035, 1.];
const LIGHT: [f32; 3] = [-0.45, -0.75, -0.35];
/// Frames are paced to the display rather than free-running: the compositor shows the newest
/// frame, so extra frames only keep the GPU busy at the expense of the UI that shares it. Used
/// until the window reports its display's refresh interval.
const DEFAULT_INTERVAL: Duration = Duration::from_micros(16_667);

/// The color path of the presented surface. The same color numbers are written either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// 8-bit sRGB.
    Srgb,
    /// Linear Display P3 in float16: the colors are read as Display P3, so they are more
    /// saturated than the sRGB reading on a wide-gamut display.
    P3,
}
impl Mode {
    fn surface_format(self) -> SurfaceFormat {
        match self {
            Self::Srgb => SurfaceFormat::Bgra8Srgb,
            Self::P3 => SurfaceFormat::Rgba16FloatLinearP3,
        }
    }
    fn badge(self) -> &'static str {
        match self {
            Self::Srgb => "sRGB",
            Self::P3 => "Display P3",
        }
    }
    fn surface(self) -> &'static str {
        match self {
            Self::Srgb => "Bgra8, sRGB",
            Self::P3 => "Rgba16Float, linear P3",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Srgb => "sRGB, 8-bit",
            Self::P3 => "Display P3, linear float16",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Instanced,
    Batch,
}
impl Kind {
    fn for_page(page: &str) -> Self {
        if page == "Batch Rendering" {
            Self::Batch
        } else {
            Self::Instanced
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Instanced => "Instanced Rendering",
            Self::Batch => "Batch Rendering",
        }
    }
    fn lede(self) -> &'static str {
        match self {
            Self::Instanced => {
                "Explore one cube mesh and one instance stream drawing every cube in a single call, each tumbling from its own seed."
            }
            Self::Batch => {
                "Explore four primitive ranges packed in one vertex buffer and drawn from a single render bundle."
            }
        }
    }
    fn scene_subtitle(self, optimized: bool) -> &'static str {
        match (self, optimized) {
            (Self::Instanced, false) => "One mesh · one instance stream",
            (Self::Instanced, true) => "Procedural instances · GPU rotations",
            (Self::Batch, _) => "Four ranges · one bundle",
        }
    }
    fn source(self) -> &'static str {
        match self {
            Self::Instanced => "https://vgpu.sh/examples/instanced-rendering",
            Self::Batch => "https://vgpu.sh/examples/batch-rendering",
        }
    }
    /// The scene's initial option value (see `Scene::set_option`).
    fn option(self, side_index: usize) -> u32 {
        match self {
            Self::Instanced => instanced::SIDES[side_index],
            Self::Batch => 0,
        }
    }
    fn build(self, core: &Core, option: u32, optimized: bool) -> Result<Box<dyn Scene>> {
        Ok(match self {
            Self::Instanced if optimized => Box::new(fast::InstancedFast::new(core, option)?),
            Self::Instanced => Box::new(instanced::Instanced::new(core, option)?),
            Self::Batch => Box::new(batch::Batch::new(core)?),
        })
    }
}

/// What a scene provides to the shared engine.
trait Scene {
    /// Work before the render pass (a compute pass, say). `timestamps` is `Some` when this frame
    /// measures GPU time; return `true` if the scene wrote them.
    fn prepare(
        &mut self,
        _core: &Core,
        _encoder: &mut wgpu::CommandEncoder,
        _time: f32,
        _timestamps: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        false
    }
    /// Write this frame's uniforms and record its draws into `pass`.
    fn record(&mut self, core: &Core, pass: &mut wgpu::RenderPass<'_>, time: f32);
    /// Change the scene's one option (the instance side length for Instanced).
    fn set_option(&mut self, _core: &Core, _value: u32) {}
    /// Live scene facts as (label, value), read as "{value} {label}".
    fn facts(&self) -> Vec<(&'static str, String)>;
}

type Mat4 = [[f32; 4]; 4]; // column-major

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / n, v[1] / n, v[2] / n]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [[0.; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            out[c][r] = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    out
}

/// The examples' camera: `fov` 42°, looking at the origin from `eye`.
/// `scale` > 1 widens the field of view in proportion, so a larger surface shows the same picture
/// at the same pixel size with more around it, instead of enlarging it.
fn view_projection(eye: [f32; 3], far: f32, aspect: f32, scale: f32) -> Mat4 {
    let near = 0.1_f32;
    let f = normalize([-eye[0], -eye[1], -eye[2]]);
    let s = normalize(cross(f, [0., 1., 0.]));
    let u = cross(s, f);
    let view = [
        [s[0], u[0], -f[0], 0.],
        [s[1], u[1], -f[1], 0.],
        [s[2], u[2], -f[2], 0.],
        [-dot(s, eye), -dot(u, eye), dot(f, eye), 1.],
    ];
    let fy = 1. / ((42_f32.to_radians() / 2.).tan() * scale);
    let mut projection = [[0.; 4]; 4];
    projection[0][0] = fy / aspect;
    projection[1][1] = fy;
    projection[2][2] = far / (near - far);
    projection[2][3] = -1.;
    projection[3][2] = near * far / (near - far);
    mul(&projection, &view)
}

/// The hash the instanced scenes derive each cube's color and seed from.
fn cell_hash(x: u32, y: u32, z: u32) -> u32 {
    let h = (x + 11).wrapping_mul(73856093) ^ (y + 17).wrapping_mul(19349663) ^ (z + 23).wrapping_mul(83492791);
    h ^ (h >> 13)
}

/// The camera always frames the whole scene: a sphere of `bound` around the origin, with a margin.
/// The eye moves straight back, never closer, until the sphere fits both the vertical and the
/// horizontal field of view with `FIT_MARGIN` to spare, so nothing touches the edge of the
/// rendering as the cubes tumble. The far plane scales with it.
fn framed(core: &Core, eye: [f32; 3], far: f32, bound: f32) -> ([f32; 3], f32) {
    fit_eye(eye, far, bound, core.frame_aspect())
}

/// How much larger than the bounding sphere the view is, so the scene never touches the edge.
const FIT_MARGIN: f32 = 1.12;

fn fit_eye(eye: [f32; 3], far: f32, bound: f32, aspect: f32) -> ([f32; 3], f32) {
    let distance = (eye[0] * eye[0] + eye[1] * eye[1] + eye[2] * eye[2]).sqrt();
    let half_vertical = 42_f32.to_radians() / 2.;
    let half_horizontal = (half_vertical.tan() * aspect).atan();
    let needed = bound * FIT_MARGIN / half_vertical.min(half_horizontal).sin();
    let scale = (needed / distance).max(1.);
    ([eye[0] * scale, eye[1] * scale, eye[2] * scale], far * scale)
}

/// Shared by every example's render shader, which declares `uniforms.decode`.
/// 0: write as is; 1: pre-decode for a hardware sRGB-encoding target; 2: sRGB transfer to linear,
/// which is what the linear Display P3 float surface holds. Either way the same color numbers are
/// shown, so P3 reads them as Display P3 and the result is more saturated than sRGB.
const OUTPUT_WGSL: &str = r#"
fn to_output(c: vec3f) -> vec3f {
  if (uniforms.decode > 1.5) {
    return gamut_decode(c, 0u);
  }
  if (uniforms.decode > 0.5) {
    return pow(c, vec3f(2.2));
  }
  return c;
}
"#;

/// A render shader with the color math and `to_output` it calls.
fn render_shader(shader: &str) -> String {
    format!("{}{OUTPUT_WGSL}{shader}", xgpui_color::WGSL_COLOR_MATH)
}

/// The sRGB transfer of `to_output` mode 2, on the CPU (`xgpui-color`).
fn srgb_to_linear(rgb: [f64; 3]) -> [f64; 3] {
    let encoded = xgpui_color::EncodedRgb::new(xgpui_color::RgbSpace::Srgb, rgb);
    encoded.and_then(xgpui_color::EncodedRgb::decode).map_or(rgb, |linear| linear.components())
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

/// Steps of one measurement. The queries are resolved only once the GPU has finished the frame: resolving in
/// the frame's own command buffer reads the previous frame's end-of-pass stamp on Metal.
const IDLE: u8 = 0;
const SUBMITTED: u8 = 1;
const WRITTEN: u8 = 2;
const MAPPING: u8 = 3;
const MAPPED: u8 = 4;

/// GPU time of the last measured frame, from timestamp queries: slots 0/1 bracket the render pass
/// and 2/3 an optional compute pass. One measurement is in flight at a time.
struct Timing {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    /// Nanoseconds per timestamp tick.
    period: f32,
    /// [`IDLE`], [`SUBMITTED`], [`WRITTEN`], [`MAPPING`] or [`MAPPED`].
    state: Arc<AtomicU8>,
    compute: bool,
    gpu_ms: Option<f32>,
}
impl Timing {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let buffer = |label, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 32,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("vgpu-timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: 4,
            }),
            resolve: buffer(
                "vgpu-timestamps-resolve",
                wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            ),
            readback: buffer("vgpu-timestamps-readback", wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
            period: queue.get_timestamp_period(),
            state: Arc::new(AtomicU8::new(IDLE)),
            compute: false,
            gpu_ms: None,
        }
    }

    fn idle(&self) -> bool {
        self.state.load(Ordering::Acquire) == IDLE
    }

    /// Read a finished measurement, if there is one.
    fn collect(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if !self.idle() {
            let _ = device.poll(wgpu::PollType::Poll);
        }
        if self.state.load(Ordering::Acquire) == WRITTEN {
            self.read(device, queue);
        }
        if self.state.load(Ordering::Acquire) != MAPPED {
            return;
        }
        let mut ticks = [0u64; 4];
        {
            let Ok(view) = self.readback.slice(..).get_mapped_range() else {
                self.readback.unmap();
                self.state.store(IDLE, Ordering::Release);
                return;
            };
            for (tick, bytes) in ticks.iter_mut().zip(view.chunks_exact(8)) {
                *tick = u64::from_ne_bytes(bytes.try_into().expect("eight bytes"));
            }
        }
        self.readback.unmap();
        let render = ticks[1].saturating_sub(ticks[0]);
        let compute = if self.compute {
            ticks[3].saturating_sub(ticks[2])
        } else {
            0
        };
        self.gpu_ms = Some((render + compute) as f32 * self.period / 1e6);
        self.state.store(IDLE, Ordering::Release);
    }

    /// Call after a measured frame is submitted; `compute` says whether its compute pass was stamped.
    fn submitted(&mut self, queue: &wgpu::Queue, compute: bool) {
        self.compute = compute;
        self.state.store(SUBMITTED, Ordering::Release);
        let state = self.state.clone();
        queue.on_submitted_work_done(move || state.store(WRITTEN, Ordering::Release));
    }

    /// Resolve the finished frame's queries and start mapping the result.
    fn read(&self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&self.set, 0..4, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, 32);
        queue.submit([encoder.finish()]);
        self.state.store(MAPPING, Ordering::Release);
        let state = self.state.clone();
        self.readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            state.store(if result.is_ok() { MAPPED } else { IDLE }, Ordering::Release);
        });
    }
}

/// The device, queue, surface target and depth buffer every scene draws with.
struct Core {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: WgpuSurfaceTarget,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    /// Height in pixels of the standard 16:10 frame the scene is fitted to, or `None` to fit the
    /// scene to the whole surface (Fit to workspace). With a standard frame the picture keeps that
    /// frame's pixel size however large the surface is.
    standard: Option<u32>,
    depth: wgpu::TextureView,
    /// Multisampled color, resolved into the presented slot each frame; `None` renders straight
    /// into the slot (1 sample).
    msaa: Option<wgpu::TextureView>,
    samples: u32,
    mode: Mode,
    /// GPU timing, where the adapter supports timestamp queries.
    timing: Option<Timing>,
    /// Shader output transfer: 0 as is, 1 pre-decode for an sRGB-encoding target, 2 sRGB to linear
    /// (the P3 surface holds linear values).
    decode: f32,
    clock: crate::lab_controls::playback::PlaybackClock,
}
impl Core {
    fn new(mode: Mode, samples: u32) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: BACKEND.0,
            // Debug builds would otherwise enable the D3D12/Vulkan validation layers, which slow
            // every submit and make the demo look rougher than it is.
            flags: wgpu::InstanceFlags::empty(),
            backend_options: wgpu::BackendOptions::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            display: None,
        });
        let adapter = gpui::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .with_context(|| format!("no wgpu {} adapter", BACKEND.1))?;
        // The Linux device comes from the surface target, which does not take extra features.
        #[cfg(target_os = "linux")]
        let (device, queue, timestamps) = {
            let (device, queue) = WgpuSurfaceTarget::request_device(&adapter)?;
            (device, queue, false)
        };
        #[cfg(not(target_os = "linux"))]
        let (device, queue, timestamps) = {
            let timestamps = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
            let (device, queue) = gpui::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("vgpu-examples"),
                required_features: WgpuSurfaceTarget::required_features()
                    | if timestamps {
                        wgpu::Features::TIMESTAMP_QUERY
                    } else {
                        wgpu::Features::empty()
                    },
                ..Default::default()
            }))?;
            (device, queue, timestamps)
        };
        let target = Self::target(&device, &queue, INITIAL_SIZE, mode)?;
        let format = target.format();
        let (depth, msaa) = Self::attachments(&device, format, INITIAL_SIZE, samples);
        let timing = timestamps.then(|| Timing::new(&device, &queue));
        Ok(Self {
            device,
            queue,
            target,
            format,
            size: INITIAL_SIZE,
            standard: Some(INITIAL_SIZE.1),
            depth,
            msaa,
            samples,
            mode,
            timing,
            decode: match mode {
                Mode::P3 => 2.,
                Mode::Srgb if format.is_srgb() => 1.,
                Mode::Srgb => 0.,
            },
            clock: crate::lab_controls::playback::PlaybackClock::new(),
        })
    }

    fn target(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (width, height): (u32, u32),
        mode: Mode,
    ) -> Result<WgpuSurfaceTarget> {
        WgpuSurfaceTarget::new(SurfaceDesc { width, height, slots: 3, format: mode.surface_format() }, device, queue)
    }

    fn attachments(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
        samples: u32,
    ) -> (wgpu::TextureView, Option<wgpu::TextureView>) {
        let make = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        (make("vgpu-depth", DEPTH_FORMAT), (samples > 1).then(|| make("vgpu-msaa", format)))
    }

    /// Present at a new pixel size: a new surface (the caller re-subscribes to it) and new
    /// attachments. The old surface is dropped with the old target.
    fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        self.target = Self::target(&self.device, &self.queue, size, self.mode)?;
        (self.depth, self.msaa) = Self::attachments(&self.device, self.format, size, self.samples);
        self.size = size;
        Ok(())
    }

    /// Width over height of the presented surface, which the camera's projection follows.
    /// The aspect ratio the scene is fitted to: the standard frame's, or the whole surface's.
    fn frame_aspect(&self) -> f32 {
        if self.standard.is_some() {
            STANDARD_ASPECT
        } else {
            self.aspect()
        }
    }

    /// How much the field of view is widened so the standard frame keeps its pixel size.
    fn view_scale(&self) -> f32 {
        self.standard.map_or(1., |height| (self.size.1 as f32 / height as f32).max(1.))
    }

    fn aspect(&self) -> f32 {
        self.size.0 as f32 / self.size.1 as f32
    }

    /// GPU time of the last measured frame, in milliseconds.
    fn gpu_ms(&self) -> Option<f32> {
        self.timing.as_ref().and_then(|timing| timing.gpu_ms)
    }

    /// Render and present one frame of `scene`; `false` when every slot is in use.
    fn frame(&mut self, scene: &mut dyn Scene) -> Result<bool> {
        if let Some(timing) = &mut self.timing {
            timing.collect(&self.device, &self.queue);
        }
        let slot = match self.target.surface().acquire() {
            Ok(slot) => slot,
            Err(AcquireError::WouldBlock) => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        let view = self.target.texture(&slot)?.create_view(&Default::default());
        let time = self.clock.seconds();
        let measure = self.timing.as_ref().is_some_and(Timing::idle);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let compute = {
            let core: &Core = &*self;
            let stamps = core.timing.as_ref().filter(|_| measure).map(|timing| wgpu::ComputePassTimestampWrites {
                query_set: &timing.set,
                beginning_of_pass_write_index: Some(2),
                end_of_pass_write_index: Some(3),
            });
            scene.prepare(core, &mut encoder, time, stamps)
        };
        {
            let render_stamps =
                self.timing.as_ref().filter(|_| measure).map(|timing| wgpu::RenderPassTimestampWrites {
                    query_set: &timing.set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vgpu-scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.msaa.as_ref().unwrap_or(&view),
                    depth_slice: None,
                    resolve_target: self.msaa.as_ref().map(|_| &view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear({
                            // The clear color goes through the same transfer as the shaders.
                            let srgb = [CLEAR[0], CLEAR[1], CLEAR[2]];
                            let [r, g, b] = match self.mode {
                                Mode::P3 => srgb_to_linear(srgb),
                                Mode::Srgb => srgb,
                            };
                            wgpu::Color { r, g, b, a: CLEAR[3] }
                        }),
                        // With MSAA only the resolved image is kept.
                        store: if self.msaa.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: render_stamps,
                ..Default::default()
            });
            scene.record(&*self, &mut pass, time);
        }
        self.target.present(slot, [encoder.finish()])?;
        if measure && let Some(timing) = &mut self.timing {
            timing.submitted(&self.queue, compute);
        }
        Ok(true)
    }
}

/// One shader, its pipeline and the uniform block both scenes share:
/// `viewProjection: mat4x4f, light: vec3f, time: f32, decode: f32, side: f32`.
struct Pipe {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}
impl Pipe {
    fn new(core: &Core, label: &str, shader: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]) -> Self {
        Self::with_extra(core, label, shader, buffers, &[], &[], None)
    }

    /// `new` plus extra bindings (group 0, binding 1 and up) and optional face culling.
    fn with_extra(
        core: &Core,
        label: &str,
        shader: &str,
        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
        extra_layout: &[wgpu::BindGroupLayoutEntry],
        extra_bindings: &[wgpu::BindGroupEntry<'_>],
        cull_mode: Option<wgpu::Face>,
    ) -> Self {
        let device = &core.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(render_shader(shader).into()),
        });
        let mut layout_entries = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }];
        layout_entries.extend_from_slice(extra_layout);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &layout_entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(core.format.into())],
            }),
            primitive: wgpu::PrimitiveState { cull_mode, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: core.samples, mask: !0, alpha_to_coverage_enabled: false },
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: 96,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut bindings = vec![wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }];
        bindings.extend_from_slice(extra_bindings);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &layout,
            entries: &bindings,
        });
        Self { pipeline, uniforms, bind_group }
    }

    /// `side` is the grid side length the optimized instanced path derives its cells from.
    fn write(&self, core: &Core, view_projection: &Mat4, time: f32, side: f32) {
        let mut values: Vec<f32> = view_projection.iter().flatten().copied().collect();
        values.extend([LIGHT[0], LIGHT[1], LIGHT[2], time, core.decode, side, 0., 0.]);
        core.queue.write_buffer(&self.uniforms, 0, &bytes(&values));
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        self.uniforms.destroy();
    }
}

#[derive(Clone, Default)]
struct Snapshot {
    surface: Option<EngineSurface>,
    /// The scene's facts as (label, value).
    facts: Vec<(&'static str, String)>,
    size: (u32, u32),
    samples: u32,
    fps: f32,
    /// GPU time of the last measured frame, where timestamp queries are supported.
    gpu_ms: Option<f32>,
    /// The display's refresh rate the engine is paced to.
    hz: f32,
    error: Option<String>,
}

enum Command {
    Pause(bool),
    Option(u32),
    /// The workspace's size in device pixels, and the height of the standard frame inside it
    /// (`None`: fit the scene to the whole workspace).
    Size((u32, u32), Option<u32>),
    /// The window's display refresh interval.
    Interval(Duration),
}

/// Everything the worker needs to build its engine and scene.
#[derive(Clone, Copy)]
struct Setup {
    paused: bool,
    kind: Kind,
    option: u32,
    mode: Mode,
    optimized: bool,
    samples: u32,
}

/// Owns the worker. Dropping it disconnects the command channel, which ends the thread and drops
/// the engine (and its GPU buffers) off the UI thread.
struct Runtime {
    commands: mpsc::Sender<Command>,
    shared: Arc<Mutex<Snapshot>>,
}
impl Runtime {
    fn start(setup: Setup) -> Result<(Self, futures::channel::mpsc::UnboundedReceiver<()>)> {
        let (commands, receiver) = mpsc::channel();
        let (wake, updates) = unbounded();
        let shared = Arc::new(Mutex::new(Snapshot::default()));
        let output = shared.clone();
        std::thread::Builder::new().name("lab-vgpu-examples".into()).spawn(move || {
            if let Err(error) = run(setup, receiver, &output, &wake) {
                output.lock().unwrap_or_else(|e| e.into_inner()).error = Some(format!("{error:#}"));
                let _ = wake.unbounded_send(());
            }
        })?;
        Ok((Self { commands, shared }, updates))
    }
    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
    fn snapshot(&self) -> Snapshot {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn run(
    setup: Setup,
    commands: mpsc::Receiver<Command>,
    output: &Mutex<Snapshot>,
    wake: &UnboundedSender<()>,
) -> Result<()> {
    let mut core = Core::new(setup.mode, setup.samples)?;
    core.clock.set_paused(setup.paused);
    let mut redraw = true;
    let mut scene = setup.kind.build(&core, setup.option, setup.optimized)?;
    let notify = wake.clone();
    core.target.surface().on_present(move || {
        let _ = notify.unbounded_send(());
    });
    let (mut window_start, mut window_presents) = (Instant::now(), core.target.surface().stats().presents);
    let mut fps = 0.;
    let mut next_frame = Instant::now();
    let mut interval = DEFAULT_INTERVAL;
    let mut pending_size: Option<((u32, u32), Option<u32>, Instant)> = None;
    loop {
        // A held scene sleeps until an edit, resize, resume or disconnect.
        let mut pending = if core.clock.paused() && !redraw && pending_size.is_none() {
            let Ok(command) = commands.recv() else { return Ok(()) };
            next_frame = Instant::now();
            Some(command)
        } else {
            None
        };
        loop {
            match pending.take().map_or_else(|| commands.try_recv(), Ok) {
                Ok(Command::Pause(paused)) => core.clock.set_paused(paused),
                Ok(Command::Option(value)) => {
                    scene.set_option(&core, value);
                    redraw = true;
                }
                Ok(Command::Size(size, standard)) => {
                    pending_size =
                        ((size, standard) != (core.size, core.standard)).then(|| (size, standard, Instant::now()));
                }
                Ok(Command::Interval(next)) => interval = next,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            }
        }
        if let Some((size, standard, since)) = pending_size
            && since.elapsed() >= RESIZE_SETTLE
        {
            pending_size = None;
            redraw = true;
            // The size and the standard frame change together, so the picture never jumps.
            core.standard = standard;
            if size != core.size {
                core.resize(size)?;
                let notify = wake.clone();
                core.target.surface().on_present(move || {
                    let _ = notify.unbounded_send(());
                });
                window_presents = core.target.surface().stats().presents;
            }
        }
        if !core.clock.paused() || redraw {
            redraw = !core.frame(scene.as_mut())?;
            if redraw {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        next_frame += interval;
        let now = Instant::now();
        if next_frame > now {
            std::thread::sleep(next_frame - now);
        } else {
            next_frame = now;
        }
        let elapsed = window_start.elapsed();
        if elapsed >= Duration::from_millis(500) {
            let presents = core.target.surface().stats().presents;
            fps = (presents - window_presents) as f32 / elapsed.as_secs_f32();
            (window_start, window_presents) = (Instant::now(), presents);
        }
        let mut snapshot = output.lock().unwrap_or_else(|e| e.into_inner());
        snapshot.surface = Some(core.target.surface().clone());
        snapshot.facts = scene.facts();
        snapshot.size = core.size;
        snapshot.samples = core.samples;
        snapshot.fps = fps;
        snapshot.gpu_ms = core.gpu_ms();
        snapshot.hz = 1. / interval.as_secs_f32();
        snapshot.error = core.target.surface().unsupported().map(|u| u.reason().to_owned());
    }
}

/// The surface size for a stage of `width` × `height` device pixels: multiples of 8 so a drag
/// does not rebuild at every pixel, within bounds. The surface follows the stage's own aspect
/// ratio, and the camera's projection follows the surface.
fn stage_pixels((width, height): (u32, u32)) -> (u32, u32) {
    let round = |value: u32| (value + 4) / 8 * 8;
    (round(width).clamp(MIN_WIDTH, MAX_WIDTH), round(height).clamp(MIN_HEIGHT, MAX_HEIGHT))
}

fn group_digits(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub struct Page {
    paused: bool,
    transport: crate::lab_controls::playback::Player,
    look: Arc<Look>,
    kind: Kind,
    count: Choice,
    colors: Choice,
    rendering: Choice,
    /// Fit the rendering to the whole workspace instead of the standard size (off by default).
    fit_switch: Switch,
    fill: bool,
    msaa: Choice,
    /// MSAA samples for the Instanced page; Batch always uses `DEFAULT_SAMPLES`.
    samples: u32,
    side_index: usize,
    mode: Mode,
    optimized: bool,
    runtime: Option<Runtime>,
    updates: Option<Task<()>>,
    interval: Option<Duration>,
    /// The stage's device-pixel size as last painted, and the size last sent to the worker.
    stage_size: Rc<Cell<(u32, u32)>>,
    sent_size: Option<((u32, u32), Option<u32>)>,
    error: Option<String>,
}
impl Page {
    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let count = Choice::new(
            "instanced-count",
            "Instances",
            &look,
            labels(&["50³ (125k)", "100³ (1M — stress test)"]),
            0,
            cx,
            |this: &mut Self, i, cx| {
                this.side_index = i;
                if let Some(runtime) = &this.runtime {
                    runtime.send(Command::Option(instanced::SIDES[i]));
                }
                cx.notify();
            },
        );
        let colors = Choice::new(
            "vgpu-color",
            "Color",
            &look,
            labels(&["sRGB", "Display P3"]),
            0,
            cx,
            |this: &mut Self, i, cx| {
                this.mode = if i == 1 { Mode::P3 } else { Mode::Srgb };
                // The surface format and every pipeline depend on the mode: restart the engine.
                if this.runtime.is_some() {
                    this.stop();
                    this.start(cx);
                }
                cx.notify();
            },
        );
        let fit_switch = radix::Switch::new("vgpu-fit-workspace")
            .look(&look)
            .lab_label("Fit to workspace")
            .checked(false)
            .on_value_changed(cx, |this: &mut Self, fit, cx| {
                // The next frame tells the engine, which keeps running.
                this.fill = fit;
                cx.notify();
            })
            .spawn(cx);
        let rendering = Choice::new(
            "vgpu-rendering",
            "Rendering",
            &look,
            labels(&["Reference", "Optimized"]),
            0,
            cx,
            |this: &mut Self, i, cx| {
                this.optimized = i == 1;
                // The two paths are different scenes: restart the engine with the chosen one.
                if this.runtime.is_some() {
                    this.stop();
                    this.start(cx);
                }
                cx.notify();
            },
        );
        let msaa = Choice::new("vgpu-msaa", "MSAA", &look, labels(&["Off", "4×"]), 1, cx, |this: &mut Self, i, cx| {
            this.samples = if i == 1 { 4 } else { 1 };
            // Every pipeline and attachment depends on the sample count: restart the engine.
            if this.runtime.is_some() {
                this.stop();
                this.start(cx);
            }
            cx.notify();
        });
        Self {
            transport: crate::lab_controls::playback::Player::new("vgpu-play", &look, cx, |page: &mut Self, cx| {
                page.paused = !page.paused;
                if let Some(runtime) = &page.runtime {
                    runtime.send(Command::Pause(page.paused));
                }
                cx.notify();
            })
            .action("vgpu-restart", "Restart", lucide_svg_static::Icon::RotateCcw, cx, |page, cx| {
                page.paused = false;
                page.stop();
                page.start(cx);
                cx.notify();
            }),
            look,
            paused: false,
            kind: Kind::Instanced,
            count,
            colors,
            rendering,
            fit_switch,
            fill: false,
            msaa,
            samples: DEFAULT_SAMPLES,
            optimized: false,
            side_index: 0,
            mode: Mode::Srgb,
            runtime: None,
            updates: None,
            interval: None,
            stage_size: Rc::new(Cell::new((0, 0))),
            sent_size: None,
            error: None,
        }
    }
    fn start(&mut self, cx: &mut Context<Self>) {
        if self.runtime.is_some() {
            return;
        }
        match Runtime::start(Setup {
            paused: self.paused,
            kind: self.kind,
            option: self.kind.option(self.side_index),
            mode: self.mode,
            optimized: self.optimized,
            samples: if self.kind == Kind::Instanced {
                self.samples
            } else {
                DEFAULT_SAMPLES
            },
        }) {
            Ok((runtime, mut updates)) => {
                self.error = None;
                self.runtime = Some(runtime);
                self.updates = Some(cx.spawn(async move |this, cx| {
                    while updates.next().await.is_some() {
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    }
                }));
            }
            Err(error) => self.error = Some(format!("{error:#}")),
        }
    }
    fn stop(&mut self) {
        self.interval = None;
        self.sent_size = None;
        self.updates = None;
        self.runtime = None;
    }
}
impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Follow the display this window is on, including when it moves to another monitor.
        let interval = window.refresh_interval(cx);
        if let (Some(interval), Some(runtime)) = (interval, &self.runtime)
            && self.interval != Some(interval)
        {
            runtime.send(Command::Interval(interval));
            self.interval = Some(interval);
        }
        // The rendering covers the whole workspace, at the workspace's pixels. Unless Fit to
        // workspace is on, the picture keeps the standard 16:10 frame's size inside it.
        let wanted = self.stage_size.get();
        if wanted.0 > 0 && wanted.1 > 0 {
            let standard = (!self.fill).then(|| {
                let width = (STANDARD_STAGE_WIDTH * window.scale_factor())
                    .min(wanted.0 as f32)
                    .min(wanted.1 as f32 * STANDARD_ASPECT);
                (width / STANDARD_ASPECT).round() as u32
            });
            let target = (stage_pixels(wanted), standard);
            if self.sent_size != Some(target)
                && let Some(runtime) = &self.runtime
            {
                runtime.send(Command::Size(target.0, target.1));
                self.sent_size = Some(target);
            }
        }
        // The workspace is the panel the rendering lives in. It grows with the window in both
        // directions, but never below what the standard rendering needs.
        let workspace_height = (f32::from(window.viewport_size().height) - STAGE_RESERVED)
            .max(MIN_STAGE_HEIGHT)
            .max(STANDARD_STAGE_WIDTH / STANDARD_ASPECT);
        let stage_size = self.stage_size.clone();
        let snapshot = self.runtime.as_ref().map(Runtime::snapshot).unwrap_or_default();
        let error = self.error.clone().or(snapshot.error.clone());
        let surface = snapshot.surface.clone();
        let stage = canvas(
            move |bounds, window, _| {
                let scale = window.scale_factor();
                stage_size.set((
                    (f32::from(bounds.size.width) * scale).round() as u32,
                    (f32::from(bounds.size.height) * scale).round() as u32,
                ));
                bounds
            },
            move |bounds, fitted, window, _| {
                if let Some(content) = surface.as_ref().and_then(EngineSurface::content) {
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        window.paint_custom(
                            CustomGeometry::RoundedRect { bounds: fitted, corner_radii: Corners::all(px(6.)) },
                            content,
                        );
                    });
                }
            },
        );
        // The black workspace always fills the panel; what the switch changes is the picture inside
        // it (see `Core::standard`).
        let stage = div().w_full().h(px(workspace_height)).child(stage.size_full());

        let starting = snapshot.facts.is_empty();
        let samples = if snapshot.samples > 1 {
            format!("{}×", snapshot.samples)
        } else {
            "Off".to_string()
        };
        let size = format!("{}×{}", snapshot.size.0, snapshot.size.1);
        let mut caption: Vec<String> = snapshot.facts.iter().map(|(label, value)| format!("{value} {label}")).collect();
        if starting {
            caption.push("Starting the GPU engine…".into());
        } else {
            caption.extend([
                format!("{size} px"),
                if snapshot.samples > 1 {
                    format!("{samples} MSAA")
                } else {
                    "MSAA off".to_string()
                },
                if self.paused {
                    "Paused".into()
                } else {
                    format!("{:.0} frames/s", snapshot.fps)
                },
            ]);
            if let Some(ms) = snapshot.gpu_ms {
                caption.push(format!("GPU {ms:.2} ms"));
            }
        }
        let gpu = snapshot.gpu_ms.map_or("—".to_string(), |ms| format!("{ms:.2} ms"));
        let optimized = self.optimized && self.kind == Kind::Instanced;
        let window_mode = format!("{:?}", window.color_status().effective());
        let badge = Badge::new(&self.look, self.mode.badge()).variant(match self.mode {
            Mode::P3 => BadgeVariant::Soft,
            Mode::Srgb => BadgeVariant::Outline,
        });
        let id = match self.kind {
            Kind::Instanced => "instanced-rendering",
            Kind::Batch => "batch-rendering",
        };
        let kind = self.kind;
        let mut note = String::from(
            "The black workspace fills the panel, and the camera always frames the whole scene with a margin, so no corner is cropped. The scene keeps the size of the standard 16:10 frame however large the window gets; Fit to workspace, off by default, scales it up to fill the whole workspace instead. Color reads the same numbers as sRGB or as Display P3, so P3 looks more saturated on a wide-gamut display. Changing it restarts the engine, because the surface format and every pipeline depend on it.",
        );
        if kind == Kind::Instanced {
            note.push_str(
                " MSAA Off renders straight into the presented frame; at native resolution this scene spends several times the rest of the frame on 4× multisampled depth and color, so the optimized path gains most with it off. Rendering switches between a literal port of the vgpu example and an optimized path that draws the same image with procedural instances, rotations computed once per cube on the GPU, an indexed mesh and back-face culling. GPU time is measured with timestamp queries where the adapter supports them, and the display pacing still caps the frame rate, so compare GPU time rather than frames per second.",
            );
        }
        LabScreen::new(id, self.look.clone())
            .full_width(true)
            .crumb("xgpui-gpu-interop", kind.title())
            .title(kind.title())
            .lede(kind.lede())
            .hero(Hero::stage(ComparePane::new(kind.title(), stage).subtitle(kind.scene_subtitle(optimized)).badge(badge)))
            .player(self.transport.bar(!self.paused && error.is_none(),"Resume").enabled(error.is_none()))
            .caption(caption.join(" · "))
            .notice(error)
            .control(self.colors.clone())
            .control(self.fit_switch.clone())
            .when(kind == Kind::Instanced, |screen| screen.control(self.rendering.clone()).control(self.msaa.clone()).control(self.count.clone()))
            .cards([
                LabCard::new("Scene")
                    .icon(Icon::Boxes)
                    .subtitle(kind.scene_subtitle(optimized))
                    .values(snapshot.facts.iter().map(|(label, value)| (*label, value.clone()))),
                LabCard::new("Color")
                    .icon(Icon::Palette)
                    .subtitle(self.mode.label())
                    .values([("surface", self.mode.surface().to_string()), ("window", window_mode)]),
                LabCard::new("Resolution")
                    .icon(Icon::Monitor)
                    .subtitle("Native device pixels")
                    .values([("size", size), ("MSAA", samples)]),
                LabCard::new("Frame pacing")
                    .icon(Icon::Gauge)
                    .subtitle("Paced to the display")
                    .values([
                        ("presented", format!("{:.0} frames/s", snapshot.fps)),
                        ("display", format!("{:.0} Hz", snapshot.hz)),
                        ("GPU time", gpu),
                    ]),
            ])
            .note(note)
            .credits(format!(
                "Based on the vgpu example {}. The engine runs on its own thread with an independent wgpu device; frames/s counts frames the engine presented, not confirmed displayed frames.",
                kind.source()
            ))
    }
}

impl crate::mini_app::MiniApp for Page {
    fn enter(&mut self, page: &'static str, cx: &mut Context<Self>) {
        let kind = Kind::for_page(page);
        if kind != self.kind {
            // Switching examples replaces the worker; the old engine is dropped with it.
            self.stop();
            self.kind = kind;
        }
        self.start(cx);
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.transport.leave(cx);
        self.paused = false;
        self.stop();
    }

    /// Display P3 needs the window in wide-gamut mode; the shell applies it while this page asks.
    fn presentation(&self, _cx: &App) -> crate::mini_app::Presentation {
        match self.mode {
            Mode::P3 => crate::mini_app::Presentation::WIDE_GAMUT,
            Mode::Srgb => crate::mini_app::Presentation::default(),
        }
    }

    fn ready_for_capture(&self, _cx: &App) -> bool {
        self.error.is_some()
            || self.runtime.as_ref().is_some_and(|runtime| {
                let snapshot = runtime.snapshot();
                snapshot.error.is_some() || snapshot.surface.is_some_and(|s| s.stats().presents > 0)
            })
    }
}

pub(crate) const APP: crate::mini_app::Definition = crate::mini_app::Definition {
    id: crate::mini_app::Workspace::new("vgpu-examples"),
    label: "vgpu Examples",
    group: crate::mini_app::Group::Lab,
    pages: &[("Instanced Rendering", "Instanced Rendering"), ("Batch Rendering", "Batch Rendering")],
    warm: None,
    mount: |services, cx| {
        use gpui::AppContext as _;
        Box::new(cx.new(|cx| Page::new(services.look.clone(), cx)))
    },
};

#[cfg(test)]
mod shader_tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn render_shaders_compile_with_shared_color_math() {
        let fast = format!("{}{}", fast::COMMON, fast::RENDER);
        for (name, shader) in [("batch", batch::SHADER), ("instanced", instanced::SHADER), ("fast", fast.as_str())] {
            let module = naga::front::wgsl::parse_str(&render_shader(shader))
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(shader)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        }
    }

    #[::core::prelude::v1::test]
    fn clear_color_decode_matches_srgb_transfer() {
        let [r, g, b] = srgb_to_linear([0.04045, 0.5, 1.0]);
        assert!((r - 0.04045 / 12.92).abs() < 1e-12);
        assert!((g - ((0.5_f64 + 0.055) / 1.055).powf(2.4)).abs() < 1e-12);
        assert!((b - 1.0).abs() < 1e-12);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds each path, renders real frames on the GPU (no window) and checks that wgpu accepts
    /// every pipeline and that GPU timing, where supported, produces a number.
    #[::core::prelude::v1::test]
    #[ignore = "requires a compatible GPU, no GUI or window"]
    fn every_scene_path_renders_frames_and_reports_gpu_time() {
        for (kind, optimized) in [(Kind::Instanced, false), (Kind::Instanced, true), (Kind::Batch, false)] {
            for (mode, samples) in [(Mode::Srgb, 4), (Mode::P3, 4), (Mode::Srgb, 1), (Mode::P3, 1)] {
                let mut core = Core::new(mode, samples).unwrap();
                let mut scene = kind.build(&core, kind.option(0), optimized).unwrap();
                for _ in 0..40 {
                    core.frame(scene.as_mut()).unwrap();
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(
                    core.target.surface().stats().presents > 0,
                    "{kind:?} optimized={optimized} {mode:?} samples={samples}"
                );
                assert!(core.target.surface().unsupported().is_none());
                if core.timing.is_some() {
                    let ms = core.gpu_ms().expect("a timing measurement completed");
                    assert!(ms > 0., "{kind:?} optimized={optimized} {mode:?} samples={samples}: {ms}");
                    eprintln!("{kind:?} optimized={optimized} {mode:?} samples={samples}: GPU {ms:.2} ms");
                }
            }
        }
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    /// The camera moves straight back until the bounding sphere, with a margin, is inside the
    /// narrower field of view, never closer, and scales the far plane with it.
    /// A view scale widens the field of view so a point keeps its pixel position (relative to the
    /// surface's center, in pixels) when the surface grows by the same factor.
    #[::core::prelude::v1::test]
    fn view_scale_keeps_the_picture_at_the_same_pixel_size() {
        let (eye, far) = ([30., 10., 20.], 400.);
        let project = |scale: f32, point: [f32; 3]| {
            let vp = view_projection(eye, far, 1.6, scale);
            let clip: Vec<f32> =
                (0..4).map(|row| (0..3).map(|c| vp[c][row] * point[c]).sum::<f32>() + vp[3][row]).collect();
            (clip[0] / clip[3], clip[1] / clip[3])
        };
        let point = [2., 1., -3.];
        let (x1, y1) = project(1., point);
        let (x2, y2) = project(2., point);
        // Twice the surface, twice the field of view: the NDC position halves, the pixel one is equal.
        assert!((x1 - 2. * x2).abs() < 1e-4 && (y1 - 2. * y2).abs() < 1e-4);
    }

    #[::core::prelude::v1::test]
    fn fit_eye_frames_the_bounding_sphere_without_moving_closer() {
        let eye = [30., 10., 20.];
        let length = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let half_vertical = 21_f32;
        let narrow_horizontal = (half_vertical.to_radians().tan() * 0.5).atan().to_degrees();
        for (aspect, narrow) in [(1.6_f32, half_vertical), (2.4, half_vertical), (0.5, narrow_horizontal)] {
            let bound = 20.;
            let (fitted, far) = fit_eye(eye, 100., bound, aspect);
            // The sphere's angular radius from the fitted eye equals the narrow half-angle.
            let seen = (bound / length(fitted)).asin().to_degrees();
            let expected = (narrow.to_radians().sin() / FIT_MARGIN).asin().to_degrees();
            assert!((seen - expected).abs() < 0.01, "aspect {aspect}: {seen} vs {expected}");
            let scale = length(fitted) / length(eye);
            assert!(scale > 1.);
            assert!((far / 100. - scale).abs() < 1e-4);
            // Same direction as the original eye.
            assert!((0..3).all(|i| (fitted[i] - eye[i] * scale).abs() < 1e-3));
        }
        // A camera already far enough away is left alone.
        assert_eq!(fit_eye([300., 100., 200.], 400., 20., 1.6), ([300., 100., 200.], 400.));
    }
}

//! Batch Rendering: four primitive ranges in one vertex buffer, recorded once as a render bundle.
//!
//! Ported from the vgpu example https://vgpu.sh/examples/batch-rendering: 16³ shapes (cubes,
//! pyramids, octahedra and icosahedra, chosen by `(x + 2y + 3z) % 4`) are packed into one vertex
//! buffer as four contiguous ranges, each drawn by its own draw call. The draws are recorded into a
//! render bundle once; per frame only the camera uniform changes.
use super::{Core, DEPTH_FORMAT, Pipe, Scene, bytes, cross, framed, group_digits, normalize, view_projection};
use anyhow::Result;
use xgpui_gpu_interop::wgpu;

const SHADER: &str = r#"
struct Uniforms {
  viewProjection: mat4x4f,
  light: vec3f,
  time: f32,
  decode: f32,
};
@group(0) @binding(0) var<uniform> uniforms: Uniforms;
struct VertexIn {
  @location(0) position: vec3f,
  @location(1) normal: vec3f,
  @location(2) color: vec3f,
};
struct VertexOut {
  @builtin(position) position: vec4f,
  @location(0) normal: vec3f,
  @location(1) color: vec3f,
  @location(2) world: vec3f,
};
@vertex fn vs_main(input: VertexIn) -> VertexOut {
  var out: VertexOut;
  out.position = uniforms.viewProjection * vec4f(input.position, 1.0);
  out.normal = input.normal;
  out.color = input.color;
  out.world = input.position;
  return out;
}
// 0: write as is; 1: pre-decode for a hardware sRGB-encoding target; 2: sRGB transfer to linear,
// which is what the linear Display P3 float surface holds. Either way the same color numbers are
// shown, so P3 reads them as Display P3 and the result is more saturated than sRGB.
fn to_output(c: vec3f) -> vec3f {
  if (uniforms.decode > 1.5) {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3f(2.4));
    return select(hi, lo, c <= vec3f(0.04045));
  }
  if (uniforms.decode > 0.5) {
    return pow(c, vec3f(2.2));
  }
  return c;
}

@fragment fn fs_main(input: VertexOut) -> @location(0) vec4f {
  let normal = normalize(input.normal);
  let diffuse = max(dot(normal, normalize(-uniforms.light)), 0.0);
  let rim = pow(1.0 - abs(normal.z), 2.2);
  let lit = input.color * (0.22 + diffuse * 0.82) + vec3f(0.14, 0.25, 0.42) * rim;
  let fog = smoothstep(18.0, 34.0, length(input.world));
  let shown = mix(lit, vec3f(0.008, 0.014, 0.035), fog * 0.5);
  return vec4f(to_output(shown), 1.0);
}
"#;

type Vec3 = [f32; 3];
const GRID: i32 = 16;
/// Radius of a sphere around the origin that holds every shape.
const BOUND: f32 = 7.5 * 1.7321 + 0.5;
const KINDS: [&str; 4] = ["cubes", "pyramids", "octahedra", "icosahedra"];

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn indexed_shape(vertices: &[f32], indices: &[usize]) -> Vec<Vec3> {
    let points: Vec<Vec3> = vertices.chunks(3).map(|p| [p[0], p[1], p[2]]).collect();
    indices.iter().map(|&i| points[i]).collect()
}
fn cube() -> Vec<Vec3> {
    indexed_shape(
        &[
            -1., -1., -1., 1., -1., -1., 1., 1., -1., -1., 1., -1., -1., -1., 1., 1., -1., 1., 1., 1., 1., -1., 1., 1.,
        ],
        &[
            4, 5, 6, 4, 6, 7, 1, 0, 3, 1, 3, 2, 5, 1, 2, 5, 2, 6, 0, 4, 7, 0, 7, 3, 7, 6, 2, 7, 2, 3, 0, 1, 5, 0, 5, 4,
        ],
    )
}
fn pyramid() -> Vec<Vec3> {
    indexed_shape(
        &[-1., -1., -1., 1., -1., -1., 1., -1., 1., -1., -1., 1., 0., 1.35, 0.],
        &[0, 3, 2, 0, 2, 1, 0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4],
    )
}
fn octahedron() -> Vec<Vec3> {
    indexed_shape(
        &[0., 1.3, 0., 0., -1.3, 0., 1., 0., 0., 0., 0., 1., -1., 0., 0., 0., 0., -1.],
        &[0, 2, 3, 0, 3, 4, 0, 4, 5, 0, 5, 2, 1, 3, 2, 1, 4, 3, 1, 5, 4, 1, 2, 5],
    )
}
fn icosahedron() -> Vec<Vec3> {
    let p = (1. + 5_f32.sqrt()) / 2.;
    let vertices: [Vec3; 12] = [
        [-1., p, 0.],
        [1., p, 0.],
        [-1., -p, 0.],
        [1., -p, 0.],
        [0., -1., p],
        [0., 1., p],
        [0., -1., -p],
        [0., 1., -p],
        [p, 0., -1.],
        [p, 0., 1.],
        [-p, 0., -1.],
        [-p, 0., 1.],
    ];
    let faces = [
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8, 3, 9, 4, 3,
        4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
    ];
    faces.iter().map(|&i| vertices[i]).collect()
}

/// Rotate about Y by `y`, then X by `x`, and scale to the example's 0.34.
fn transform(p: Vec3, y: f32, x: f32) -> Vec3 {
    let (cy, sy, cx, sx, scale) = (y.cos(), y.sin(), x.cos(), x.sin(), 0.34);
    let px = p[0] * cy + p[2] * sy;
    let pz = -p[0] * sy + p[2] * cy;
    [px * scale, (p[1] * cx - pz * sx) * scale, (p[1] * sx + pz * cx) * scale]
}

/// Append `triangles` at `center` as (position, face normal, color) vertices.
fn append(out: &mut Vec<f32>, triangles: &[Vec3], center: Vec3, color: Vec3, seed: f32) {
    let angle = (seed - 0.5) * 0.7;
    let tilt = (seed * 1.7 - 0.5) * 0.38;
    for t in triangles.chunks(3) {
        let a = transform(t[0], angle, tilt);
        let b = transform(t[1], angle, tilt);
        let c = transform(t[2], angle, tilt);
        let normal = normalize(cross(sub(b, a), sub(c, a)));
        for p in [a, b, c] {
            out.extend([p[0] + center[0], p[1] + center[1], p[2] + center[2]]);
            out.extend(normal);
            out.extend(color);
        }
    }
}

/// Four groups of vertices (nine floats each), one per primitive kind.
fn packed_geometry() -> [Vec<f32>; 4] {
    let mut groups: [Vec<f32>; 4] = Default::default();
    let shapes = [cube(), pyramid(), octahedron(), icosahedron()];
    let center = 7.5;
    for z in 0..GRID {
        for y in 0..GRID {
            for x in 0..GRID {
                let kind = ((x + 2 * y + 3 * z) % 4) as usize;
                let hash = ((x + 3).wrapping_mul(73856093)
                    ^ (y + 5).wrapping_mul(19349663)
                    ^ (z + 7).wrapping_mul(83492791)) as u32;
                let hue = (hash % 997) as f32 / 997.;
                let color = if hue < 0.34 {
                    [0.08, 0.78, 1.]
                } else if hue < 0.67 {
                    [1., 0.12, 0.76]
                } else {
                    [1., 0.72, 0.08]
                };
                append(
                    &mut groups[kind],
                    &shapes[kind],
                    [x as f32 - center, y as f32 - center, z as f32 - center],
                    color,
                    hash as f32 / u32::MAX as f32,
                );
            }
        }
    }
    groups
}

pub(super) struct Batch {
    pipe: Pipe,
    buffer: wgpu::Buffer,
    bundle: wgpu::RenderBundle,
    /// Vertex count of each range, in `KINDS` order.
    ranges: [u32; 4],
}
impl Batch {
    pub(super) fn new(core: &Core) -> Result<Self> {
        let groups = packed_geometry();
        let ranges = groups.each_ref().map(|g| (g.len() / 9) as u32);
        let packed: Vec<f32> = groups.iter().flatten().copied().collect();
        let data = bytes(&packed);
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];
        let pipe = Pipe::new(
            core,
            "batch-primitives",
            SHADER,
            &[Some(wgpu::VertexBufferLayout {
                array_stride: 36,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        );
        let buffer = core.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("batch-packed-primitives"),
            size: data.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        core.queue.write_buffer(&buffer, 0, &data);
        // Recorded once: the pipeline, bindings and the four range draws never change.
        let mut encoder = core.device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
            label: Some("batch-rendering-primitives"),
            color_formats: &[Some(core.format)],
            depth_stencil: Some(wgpu::RenderBundleDepthStencil {
                format: DEPTH_FORMAT,
                depth_read_only: false,
                stencil_read_only: false,
            }),
            sample_count: core.samples,
            multiview: None,
        });
        encoder.set_pipeline(&pipe.pipeline);
        encoder.set_bind_group(0, &pipe.bind_group, &[]);
        encoder.set_vertex_buffer(0, buffer.slice(..));
        let mut first = 0;
        for count in ranges {
            encoder.draw(first..first + count, 0..1);
            first += count;
        }
        let bundle = encoder.finish(&wgpu::RenderBundleDescriptor { label: Some("batch-rendering-primitives") });
        Ok(Self { pipe, buffer, bundle, ranges })
    }
}
impl Scene for Batch {
    fn record(&mut self, core: &Core, pass: &mut wgpu::RenderPass<'_>, time: f32) {
        let angle = time * 0.06 + 0.55;
        let (eye, far) = framed(core, [angle.cos() * 24.8, 15.4, angle.sin() * 24.8], 100., BOUND);
        self.pipe.write(core, &view_projection(eye, far, core.aspect(), core.view_scale()), time, 0.);
        pass.execute_bundles([&self.bundle]);
    }

    fn facts(&self) -> Vec<(&'static str, String)> {
        let vertices: u32 = self.ranges.iter().sum();
        vec![
            ("shapes", group_digits((GRID * GRID * GRID) as u32)),
            ("ranges", KINDS.len().to_string()),
            ("vertices", group_digits(vertices)),
            ("render bundle", "1".into()),
        ]
    }
}
impl Drop for Batch {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn four_ranges_hold_every_shape_with_unit_normals() {
        let groups = packed_geometry();
        let per_shape = [cube().len(), pyramid().len(), octahedron().len(), icosahedron().len()];
        assert_eq!(per_shape, [36, 18, 24, 60]);
        let shapes: Vec<usize> = (0..4)
            .map(|kind| {
                (0..GRID)
                    .flat_map(|z| (0..GRID).flat_map(move |y| (0..GRID).map(move |x| (x, y, z))))
                    .filter(|&(x, y, z)| ((x + 2 * y + 3 * z) % 4) as usize == kind)
                    .count()
            })
            .collect();
        assert_eq!(shapes.iter().sum::<usize>(), 4096);
        for (kind, group) in groups.iter().enumerate() {
            assert_eq!(group.len(), shapes[kind] * per_shape[kind] * 9, "{}", KINDS[kind]);
            for vertex in group.chunks(9) {
                let n = (vertex[3] * vertex[3] + vertex[4] * vertex[4] + vertex[5] * vertex[5]).sqrt();
                assert!((n - 1.).abs() < 1e-3, "{} normal length {n}", KINDS[kind]);
            }
        }
    }
}

//! Optimized Instanced Rendering: the same image as `instanced.rs` with the redundant work removed.
//!
//! What changed against the reference path, and why it is cheaper:
//! - **Procedural instances.** Position, color and seed come from `instance_index` and the same
//!   hash the reference uses, so there is no instance buffer to build, upload or fetch (28 MB at
//!   100³).
//! - **One rotation per cube, not per vertex.** A compute pass writes each instance's rotation
//!   matrix once per frame (two axis-angle rotations with `sin`/`cos`); the vertex shader only
//!   reads it. The reference redoes that math for every vertex of every cube.
//! - **Indexed mesh.** 24 vertices and 36 indices instead of 36 vertices, so the vertex cache
//!   shades each corner once per face.
//! - **Back-face culling.** The reference draws both sides of every triangle.
//!
//! Not done yet (each changes what is drawn or needs more machinery): frustum and occlusion
//! culling with indirect draws, and point impostors for sub-pixel cubes.
use super::{Core, Pipe, Scene, bytes, framed, group_digits, view_projection};
use anyhow::Result;
use xgpui_gpu_interop::wgpu;

const COMMON: &str = r#"
struct Uniforms {
  viewProjection: mat4x4f,
  light: vec3f,
  time: f32,
  decode: f32,
  side: f32,
};
@group(0) @binding(0) var<uniform> uniforms: Uniforms;

// Must match `cell_hash` in Rust so the cells look exactly like the reference path.
fn cell_hash(x: u32, y: u32, z: u32) -> u32 {
  var h = (x + 11u) * 73856093u ^ (y + 17u) * 19349663u ^ (z + 23u) * 83492791u;
  h = h ^ (h >> 13u);
  return h;
}
fn cell_seed(h: u32) -> f32 {
  return f32(h) / 4294967295.0;
}
fn cell_of(i: u32) -> vec3u {
  let n = u32(uniforms.side);
  return vec3u(i % n, (i / n) % n, i / (n * n));
}
fn rotate(v: vec3f, axis: vec3f, angle: f32) -> vec3f {
  let a = normalize(axis);
  return v * cos(angle) + cross(a, v) * sin(angle) + a * dot(a, v) * (1.0 - cos(angle));
}
"#;

const COMPUTE: &str = r#"
@group(0) @binding(1) var<storage, read_write> rotations: array<vec4f>;

fn tumble(v: vec3f, seed: f32) -> vec3f {
  let axisA = vec3f(0.35 + fract(seed * 1.7), 0.6, 0.25 + fract(seed * 2.3));
  let axisB = vec3f(0.2, 0.4 + fract(seed * 3.1), 0.8);
  let angle = uniforms.time * (0.35 + fract(seed * 4.7) * 0.65) + seed * 6.283;
  return rotate(rotate(v, axisA, angle), axisB, angle * 0.37);
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3u) {
  let n = u32(uniforms.side);
  let i = id.x;
  if (i >= n * n * n) {
    return;
  }
  let cell = cell_of(i);
  let seed = cell_seed(cell_hash(cell.x, cell.y, cell.z));
  rotations[i * 3u] = vec4f(tumble(vec3f(1.0, 0.0, 0.0), seed), 0.0);
  rotations[i * 3u + 1u] = vec4f(tumble(vec3f(0.0, 1.0, 0.0), seed), 0.0);
  rotations[i * 3u + 2u] = vec4f(tumble(vec3f(0.0, 0.0, 1.0), seed), 0.0);
}
"#;

const RENDER: &str = r#"
@group(0) @binding(1) var<storage, read> rotations: array<vec4f>;

struct VertexIn {
  @location(0) local_position: vec3f,
  @location(1) local_normal: vec3f,
  @builtin(instance_index) index: u32,
};
struct VertexOut {
  @builtin(position) position: vec4f,
  @location(0) normal: vec3f,
  @location(1) color: vec3f,
  @location(2) world: vec3f,
};

@vertex
fn vs_main(input: VertexIn) -> VertexOut {
  let cell = cell_of(input.index);
  let h = cell_hash(cell.x, cell.y, cell.z);
  let hue = f32(h % 1024u) / 1024.0;
  var color = vec3f(1.0, 0.55 + hue * 0.32, 0.08);
  if (hue < 0.34) {
    color = vec3f(0.08, 0.7 + hue * 0.6, 1.0);
  } else if (hue < 0.67) {
    color = vec3f(1.0, 0.12, 0.68 + hue * 0.25);
  }
  let center = (uniforms.side - 1.0) * 0.5;
  let origin = (vec3f(cell) - vec3f(center)) * 0.64;
  let c0 = rotations[input.index * 3u].xyz;
  let c1 = rotations[input.index * 3u + 1u].xyz;
  let c2 = rotations[input.index * 3u + 2u].xyz;
  let p = input.local_position;
  let n = input.local_normal;
  let world = origin + c0 * p.x + c1 * p.y + c2 * p.z;
  var out: VertexOut;
  out.position = uniforms.viewProjection * vec4f(world, 1.0);
  out.normal = c0 * n.x + c1 * n.y + c2 * n.z;
  out.color = color;
  out.world = world;
  return out;
}

// 0: write as is; 1: pre-decode for a hardware sRGB-encoding target; 2: sRGB transfer to linear.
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

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4f {
  let normal = normalize(input.normal);
  let diffuse = max(dot(normal, normalize(-uniforms.light)), 0.0);
  let rim = pow(1.0 - abs(normal.z), 2.2);
  let lit = input.color * (0.22 + diffuse * 0.82) + vec3f(0.14, 0.25, 0.42) * rim;
  let fog = smoothstep(24.0, 52.0, length(input.world));
  let shown = mix(lit, vec3f(0.008, 0.014, 0.035), fog * 0.55);
  return vec4f(to_output(shown), 1.0);
}
"#;

/// The most instances either option offers; the rotation buffer is sized for it once.
const MAX_INSTANCES: u64 = 100 * 100 * 100;
const ROTATION_BYTES: u64 = 48; // three vec4f per instance

/// A cube of half-extent 0.18: 24 vertices of (position, normal) and 36 indices.
pub(super) fn cube_indexed() -> (Vec<f32>, Vec<u16>) {
    // Each row is a face normal followed by its four winding-ordered corners.
    const FACES: [[f32; 15]; 6] = [
        [1., 0., 0., 1., -1., -1., 1., 1., -1., 1., 1., 1., 1., -1., 1.],
        [-1., 0., 0., -1., -1., 1., -1., 1., 1., -1., 1., -1., -1., -1., -1.],
        [0., 1., 0., -1., 1., -1., -1., 1., 1., 1., 1., 1., 1., 1., -1.],
        [0., -1., 0., -1., -1., 1., -1., -1., -1., 1., -1., -1., 1., -1., 1.],
        [0., 0., 1., -1., -1., 1., 1., -1., 1., 1., 1., 1., -1., 1., 1.],
        [0., 0., -1., 1., -1., -1., -1., -1., -1., -1., 1., -1., 1., 1., -1.],
    ];
    let (mut vertices, mut indices) = (Vec::with_capacity(24 * 6), Vec::with_capacity(36));
    for (face, rows) in FACES.iter().enumerate() {
        for corner in 0..4 {
            let at = 3 + corner * 3;
            vertices.extend([rows[at] * 0.18, rows[at + 1] * 0.18, rows[at + 2] * 0.18, rows[0], rows[1], rows[2]]);
        }
        let base = face as u16 * 4;
        // The reference's triangle order: corners (0, 1, 2) and (0, 2, 3).
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (vertices, indices)
}

pub(super) struct InstancedFast {
    pipe: Pipe,
    compute: wgpu::ComputePipeline,
    compute_group: wgpu::BindGroup,
    rotations: wgpu::Buffer,
    mesh: wgpu::Buffer,
    indices: wgpu::Buffer,
    side: u32,
}
impl InstancedFast {
    pub(super) fn new(core: &Core, side: u32) -> Result<Self> {
        let device = &core.device;
        let rotations = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cube-rotations"),
            size: MAX_INSTANCES * ROTATION_BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let pipe = Pipe::with_extra(
            core,
            "instanced-fast",
            &format!("{COMMON}{RENDER}"),
            &[Some(wgpu::VertexBufferLayout {
                array_stride: 24,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })],
            &[wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
            &[wgpu::BindGroupEntry { binding: 1, resource: rotations.as_entire_binding() }],
            Some(wgpu::Face::Back),
        );

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cube-rotations"),
            source: wgpu::ShaderSource::Wgsl(format!("{COMMON}{COMPUTE}").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cube-rotations"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cube-rotations"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let compute = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cube-rotations"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let compute_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cube-rotations"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: pipe.uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: rotations.as_entire_binding() },
            ],
        });

        let (vertices, indices) = cube_indexed();
        let mesh_data = bytes(&vertices);
        let mesh = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cube-mesh"),
            size: mesh_data.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        core.queue.write_buffer(&mesh, 0, &mesh_data);
        let index_data: Vec<u8> = indices.iter().flat_map(|i| i.to_ne_bytes()).collect();
        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cube-indices"),
            size: index_data.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        core.queue.write_buffer(&index_buffer, 0, &index_data);
        Ok(Self { pipe, compute, compute_group, rotations, mesh, indices: index_buffer, side })
    }

    fn count(&self) -> u32 {
        self.side.pow(3)
    }
}
impl Scene for InstancedFast {
    fn prepare(
        &mut self,
        core: &Core,
        encoder: &mut wgpu::CommandEncoder,
        time: f32,
        timestamps: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        let extent = self.side as f32 * 0.64;
        let radius = extent * 1.55;
        let angle = time * 0.06 + 0.55;
        let bound = extent * 0.866 + 0.31;
        let (eye, far) = framed(core, [angle.cos() * radius, radius * 0.62, angle.sin() * radius], radius * 4., bound);
        self.pipe
            .write(core, &view_projection(eye, far, core.aspect(), core.view_scale()), time, self.side as f32);
        let measured = timestamps.is_some();
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cube-rotations"),
            timestamp_writes: timestamps,
        });
        pass.set_pipeline(&self.compute);
        pass.set_bind_group(0, &self.compute_group, &[]);
        pass.dispatch_workgroups(self.count().div_ceil(64), 1, 1);
        measured
    }

    fn record(&mut self, _core: &Core, pass: &mut wgpu::RenderPass<'_>, _time: f32) {
        pass.set_pipeline(&self.pipe.pipeline);
        pass.set_bind_group(0, &self.pipe.bind_group, &[]);
        pass.set_vertex_buffer(0, self.mesh.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..36, 0, 0..self.count());
    }

    /// Only the count changes: the rotation buffer is already sized for the largest option.
    fn set_option(&mut self, _core: &Core, side: u32) {
        self.side = side;
    }

    fn facts(&self) -> Vec<(&'static str, String)> {
        vec![("instances", group_digits(self.count())), ("draw call", "1".into()), ("path", "optimized".into())]
    }
}
impl Drop for InstancedFast {
    fn drop(&mut self) {
        self.rotations.destroy();
        self.mesh.destroy();
        self.indices.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vgpu_examples::{cell_hash, cross, dot};

    #[::core::prelude::v1::test]
    fn indexed_cube_matches_the_reference_triangles_and_faces_outward_counter_clockwise() {
        let (vertices, indices) = cube_indexed();
        assert_eq!((vertices.len(), indices.len()), (24 * 6, 36));
        let at = |i: u16| {
            let v = &vertices[i as usize * 6..i as usize * 6 + 6];
            ([v[0], v[1], v[2]], [v[3], v[4], v[5]])
        };
        for triangle in indices.chunks(3) {
            let [(a, normal), (b, _), (c, _)] = [at(triangle[0]), at(triangle[1]), at(triangle[2])];
            let edge = |p: [f32; 3], q: [f32; 3]| [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
            // Counter-clockwise seen from outside, which is what `Face::Back` culling assumes.
            assert!(dot(cross(edge(a, b), edge(a, c)), normal) > 0., "{triangle:?}");
        }
        // Same corner set as the reference's 36-vertex cube, in the same order.
        let reference = crate::vgpu_examples::instanced::cube_vertices();
        let expanded: Vec<f32> =
            indices.iter().flat_map(|&i| vertices[i as usize * 6..i as usize * 6 + 6].to_vec()).collect();
        assert_eq!(expanded, reference);
    }

    #[::core::prelude::v1::test]
    fn cell_hash_is_deterministic_and_matches_the_reference_instances() {
        let data = crate::vgpu_examples::instanced::make_instances(3);
        for (i, instance) in data.chunks(7).enumerate() {
            let (x, y, z) = (i as u32 % 3, (i as u32 / 3) % 3, i as u32 / 9);
            let seed = cell_hash(x, y, z) as f32 / u32::MAX as f32;
            assert_eq!(instance[6], seed, "cell {x},{y},{z}");
        }
    }
}

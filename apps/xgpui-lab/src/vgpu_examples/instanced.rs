//! Instanced Rendering: one cube mesh and one per-instance stream draw 125,000 (or 1,000,000)
//! independently animated cubes in a single draw call.
//!
//! Ported from the vgpu example https://vgpu.sh/examples/instanced-rendering: the cube geometry,
//! the instance layout (position, color, seed), the hashed instance colors, the vertex-shader
//! tumble, the orbiting camera and the 50³ / 100³ choice follow that example.
use super::{Core, Pipe, Scene, bytes, cell_hash, framed, group_digits, view_projection};
use anyhow::Result;
use xgpui_gpu_interop::wgpu;

/// Cubes per side; the page offers 50³ and 100³.
pub(super) const SIDES: [u32; 2] = [50, 100];

const SHADER: &str = r#"
struct Uniforms {
  viewProjection: mat4x4f,
  light: vec3f,
  time: f32,
  decode: f32,
};
@group(0) @binding(0) var<uniform> uniforms: Uniforms;

struct VertexIn {
  @location(0) local_position: vec3f,
  @location(1) local_normal: vec3f,
  @location(2) i_position: vec3f,
  @location(3) i_color: vec3f,
  @location(4) i_seed: f32,
};
struct VertexOut {
  @builtin(position) position: vec4f,
  @location(0) normal: vec3f,
  @location(1) color: vec3f,
  @location(2) world: vec3f,
};

fn rotate(v: vec3f, axis: vec3f, angle: f32) -> vec3f {
  let a = normalize(axis);
  return v * cos(angle) + cross(a, v) * sin(angle) + a * dot(a, v) * (1.0 - cos(angle));
}

@vertex
fn vs_main(input: VertexIn) -> VertexOut {
  let axisA = vec3f(0.35 + fract(input.i_seed * 1.7), 0.6, 0.25 + fract(input.i_seed * 2.3));
  let axisB = vec3f(0.2, 0.4 + fract(input.i_seed * 3.1), 0.8);
  let angle = uniforms.time * (0.35 + fract(input.i_seed * 4.7) * 0.65) + input.i_seed * 6.283;
  let local = rotate(rotate(input.local_position, axisA, angle), axisB, angle * 0.37);
  let normal = rotate(rotate(input.local_normal, axisA, angle), axisB, angle * 0.37);
  let world = input.i_position + local;
  var out: VertexOut;
  out.position = uniforms.viewProjection * vec4f(world, 1.0);
  out.normal = normal;
  out.color = input.i_color;
  out.world = world;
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

/// `n³` instances of (position xyz, color rgb, seed), seven floats each.
pub(super) fn make_instances(n: u32) -> Vec<f32> {
    let mut data = Vec::with_capacity((n as usize).pow(3) * 7);
    let center = (n - 1) as f32 * 0.5;
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let h = cell_hash(x, y, z);
                let hue = (h % 1024) as f32 / 1024.;
                let color = if hue < 0.34 {
                    [0.08, 0.7 + hue * 0.6, 1.]
                } else if hue < 0.67 {
                    [1., 0.12, 0.68 + hue * 0.25]
                } else {
                    [1., 0.55 + hue * 0.32, 0.08]
                };
                data.extend([
                    (x as f32 - center) * 0.64,
                    (y as f32 - center) * 0.64,
                    (z as f32 - center) * 0.64,
                    color[0],
                    color[1],
                    color[2],
                    h as f32 / u32::MAX as f32,
                ]);
            }
        }
    }
    data
}

/// 36 vertices of (position, normal) for a cube of half-extent 0.18.
pub(super) fn cube_vertices() -> Vec<f32> {
    // Each row is a face normal followed by its four winding-ordered corners.
    const FACES: [[f32; 15]; 6] = [
        [1., 0., 0., 1., -1., -1., 1., 1., -1., 1., 1., 1., 1., -1., 1.],
        [-1., 0., 0., -1., -1., 1., -1., 1., 1., -1., 1., -1., -1., -1., -1.],
        [0., 1., 0., -1., 1., -1., -1., 1., 1., 1., 1., 1., 1., 1., -1.],
        [0., -1., 0., -1., -1., 1., -1., -1., -1., 1., -1., -1., 1., -1., 1.],
        [0., 0., 1., -1., -1., 1., 1., -1., 1., 1., 1., 1., -1., 1., 1.],
        [0., 0., -1., 1., -1., -1., -1., -1., -1., -1., 1., -1., 1., 1., -1.],
    ];
    let mut out = Vec::with_capacity(36 * 6);
    for face in FACES {
        for i in [3, 6, 9, 3, 9, 12] {
            out.extend([face[i] * 0.18, face[i + 1] * 0.18, face[i + 2] * 0.18, face[0], face[1], face[2]]);
        }
    }
    out
}

fn instance_buffer(core: &Core, side: u32) -> wgpu::Buffer {
    let data = bytes(&make_instances(side));
    let buffer = core.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cube-instances"),
        size: data.len() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    core.queue.write_buffer(&buffer, 0, &data);
    buffer
}

pub(super) struct Instanced {
    pipe: Pipe,
    mesh: wgpu::Buffer,
    instances: wgpu::Buffer,
    instance_count: u32,
    extent: f32,
}
impl Instanced {
    pub(super) fn new(core: &Core, side: u32) -> Result<Self> {
        let mesh_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let instance_attributes = wgpu::vertex_attr_array![2 => Float32x3, 3 => Float32x3, 4 => Float32];
        let pipe = Pipe::new(
            core,
            "instanced-cubes",
            SHADER,
            &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &mesh_attributes,
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: 28,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &instance_attributes,
                }),
            ],
        );
        let mesh_data = bytes(&cube_vertices());
        let mesh = core.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cube-mesh"),
            size: mesh_data.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        core.queue.write_buffer(&mesh, 0, &mesh_data);
        Ok(Self {
            pipe,
            mesh,
            instances: instance_buffer(core, side),
            instance_count: side.pow(3),
            extent: side as f32 * 0.64,
        })
    }
}
impl Scene for Instanced {
    fn record(&mut self, core: &Core, pass: &mut wgpu::RenderPass<'_>, time: f32) {
        let radius = self.extent * 1.55;
        let angle = time * 0.06 + 0.55;
        let bound = self.extent * 0.866 + 0.31;
        let (eye, far) = framed(core, [angle.cos() * radius, radius * 0.62, angle.sin() * radius], radius * 4., bound);
        self.pipe.write(core, &view_projection(eye, far, core.aspect(), core.view_scale()), time, 0.);
        pass.set_pipeline(&self.pipe.pipeline);
        pass.set_bind_group(0, &self.pipe.bind_group, &[]);
        pass.set_vertex_buffer(0, self.mesh.slice(..));
        pass.set_vertex_buffer(1, self.instances.slice(..));
        pass.draw(0..36, 0..self.instance_count);
    }

    /// Replace the instance stream with `side³` cubes; the old buffer is destroyed.
    fn set_option(&mut self, core: &Core, side: u32) {
        let buffer = instance_buffer(core, side);
        std::mem::replace(&mut self.instances, buffer).destroy();
        self.instance_count = side.pow(3);
        self.extent = side as f32 * 0.64;
    }

    fn facts(&self) -> Vec<(&'static str, String)> {
        vec![
            ("instances", group_digits(self.instance_count)),
            ("draw call", "1".into()),
            ("path", "reference".into()),
        ]
    }
}
impl Drop for Instanced {
    fn drop(&mut self) {
        self.instances.destroy();
        self.mesh.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn geometry_and_camera_match_the_example() {
        assert_eq!(cube_vertices().len(), 36 * 6);
        for (side, count) in [(2, 8), (5, 125)] {
            let data = make_instances(side);
            assert_eq!(data.len(), count * 7);
            assert!(data.chunks(7).all(|i| (0.0..=1.0).contains(&i[6])));
        }
        // The origin is in front of the orbiting camera, at the centre of the view.
        let radius = 32. * 1.55;
        let vp =
            view_projection([radius * 0.55_f32.cos(), radius * 0.62, radius * 0.55_f32.sin()], radius * 4., 1.6, 1.);
        let clip: Vec<f32> = (0..4).map(|r| vp[3][r]).collect();
        assert!(clip[3] > 0. && (0. ..=1.).contains(&(clip[2] / clip[3])));
        assert!((clip[0] / clip[3]).abs() < 1e-3 && (clip[1] / clip[3]).abs() < 1e-3);
        assert_eq!(group_digits(1_000_000), "1,000,000");
    }
}

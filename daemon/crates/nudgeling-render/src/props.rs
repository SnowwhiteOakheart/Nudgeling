//! Small shapes beside the figure.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use nudgeling_figure::rig::{GLOWS, Prop, PropMesh, PropShape};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{Buffer, BufferUsages, Device, Queue, RenderPass, RenderPipeline};

use crate::buffer::Cached;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    /// Linear, with alpha; the color of the prop is multiplied with it.
    tint: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Instance {
    transform: [[f32; 4]; 4],
    color: [f32; 4],
}

#[derive(Debug, Default)]
struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

#[derive(Debug)]
struct Draw {
    /// In the buffers of the tubes and meshes, not in those of the fixed shapes.
    tube: bool,
    indices: Range<u32>,
    blended: bool,
    depth: f32,
    instance: Instance,
}

impl Draw {
    /// Whether both can go in one draw.
    fn is_alike(&self, other: &Self) -> bool {
        let shape = |d: &Self| (d.blended, d.tube, d.indices.clone());
        shape(self) == shape(other)
    }
}

#[derive(Debug)]
pub(crate) struct Props {
    vertices: Buffer,
    indices: Buffer,
    half_disc: Range<u32>,
    cushion: Range<u32>,
    sphere: Range<u32>,
    cylinder: Range<u32>,
    cube: Range<u32>,
    /// Its shape is made by the shader.
    soft: Range<u32>,
    tube_vertices: Cached,
    tube_indices: Cached,
    instances: Cached,
    /// Opaque ones first, then the others from back to front.
    draws: Vec<Draw>,
}

impl Props {
    pub fn new(device: &Device) -> Self {
        let mut mesh = Mesh::default();
        let sphere = mesh.add(|m| m.sphere(false));
        let half_disc = mesh.add(Mesh::half_disc);
        let cushion = mesh.add(|m| m.sphere(true));
        let cylinder = mesh.add(Mesh::cylinder);
        let cube = mesh.add(Mesh::cube);
        let soft = mesh.add(Mesh::square);
        let buffer = |contents, usage| {
            device.create_buffer_init(&BufferInitDescriptor {
                label: Some("shapes"),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(bytemuck::cast_slice(&mesh.vertices), BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&mesh.indices), BufferUsages::INDEX),
            sphere,
            half_disc,
            cushion,
            cylinder,
            cube,
            soft,
            tube_vertices: Cached::new(device, "tubes", BufferUsages::VERTEX, 0),
            tube_indices: Cached::new(device, "tubes", BufferUsages::INDEX, 0),
            instances: Cached::new(device, "props", BufferUsages::VERTEX, 0),
            draws: Vec::new(),
        }
    }

    pub fn set(&mut self, device: &Device, queue: &Queue, props: &[Prop], eye: Vec3) {
        self.draws.clear();
        let mut tubes = Mesh::default();
        // The same thing many times over is there once, like the discs of a board.
        let mut copied: HashMap<*const PropMesh, Range<u32>> = HashMap::new();
        for p in props.iter().filter(|p| p.color[3] > 0.0) {
            let mut transform = Mat4::from(p.transform);
            let (tube, indices, centre) = match &p.shape {
                PropShape::HalfDisc => (false, self.half_disc.clone(), transform.w_axis.truncate()),
                PropShape::Cushion => (false, self.cushion.clone(), transform.w_axis.truncate()),
                PropShape::Sphere => (false, self.sphere.clone(), transform.w_axis.truncate()),
                PropShape::Cylinder => (false, self.cylinder.clone(), transform.w_axis.truncate()),
                PropShape::Cube => (false, self.cube.clone(), transform.w_axis.truncate()),
                PropShape::Soft => (false, self.soft.clone(), transform.w_axis.truncate()),
                PropShape::Mesh(mesh) => {
                    let centre = transform.w_axis.truncate();
                    let indices = copied
                        .entry(Arc::as_ptr(mesh))
                        .or_insert_with(|| tubes.add(|m| m.copy(mesh)));
                    (true, indices.clone(), centre)
                }
                PropShape::Tube { points, radius } => {
                    transform = Mat4::IDENTITY;
                    let centre = points.get(points.len() / 2).copied().unwrap_or_default();
                    (true, tubes.add(|m| m.tube(points, *radius)), centre)
                }
            };
            if indices.is_empty() {
                continue;
            }
            let [r, g, b, a] = p.color;
            let is_soft = matches!(p.shape, PropShape::Soft);
            self.draws.push(Draw {
                tube,
                indices,
                blended: is_soft || a < 0.999,
                depth: centre.distance_squared(eye),
                instance: Instance {
                    transform: transform.to_cols_array_2d(),
                    // Below zero: soft, see the shader.
                    color: [
                        linear(r),
                        linear(g),
                        linear(b),
                        match (is_soft, a > 1.0) {
                            (true, _) => -a.min(1.0),
                            (false, true) => GLOWS,
                            (false, false) => a,
                        },
                    ],
                },
            });
        }
        // Only the others need their order; equal shapes go together in one draw.
        self.draws.sort_by(|a, b| {
            let shape = |d: &Draw| (d.tube, d.indices.start);
            a.blended.cmp(&b.blended).then_with(|| {
                if a.blended {
                    b.depth.total_cmp(&a.depth)
                } else {
                    shape(a).cmp(&shape(b))
                }
            })
        });
        let instances: Vec<Instance> = self.draws.iter().map(|d| d.instance).collect();
        self.instances
            .write(device, queue, bytemuck::cast_slice(&instances));
        self.tube_vertices
            .write(device, queue, bytemuck::cast_slice(&tubes.vertices));
        self.tube_indices
            .write(device, queue, bytemuck::cast_slice(&tubes.indices));
    }

    pub fn is_empty(&self) -> bool {
        self.draws.is_empty()
    }

    /// Either the opaque ones or the others.
    pub fn draw(&self, pass: &mut RenderPass<'_>, pipeline: &RenderPipeline, blended: bool) {
        if !self.draws.iter().any(|d| d.blended == blended) {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(1, self.instances.buffer.slice(..));
        let mut from = 0;
        for same in self.draws.chunk_by(Draw::is_alike) {
            let (d, instances) = (&same[0], from..from + same.len() as u32);
            from = instances.end;
            if d.blended != blended {
                continue;
            }
            let (vertices, indices) = if d.tube {
                (&self.tube_vertices.buffer, &self.tube_indices.buffer)
            } else {
                (&self.vertices, &self.indices)
            };
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(d.indices.clone(), 0, instances);
        }
    }
}

fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c.max(0.0) / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Unit circle; the angle grows from X to Z.
#[allow(clippy::cast_precision_loss)]
fn circle(i: u32, of: u32) -> Vec3 {
    let a = TAU * i as f32 / of as f32;
    Vec3::new(a.cos(), 0.0, a.sin())
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
impl Mesh {
    fn add(&mut self, build: impl FnOnce(&mut Self)) -> Range<u32> {
        let start = self.indices.len() as u32;
        build(self);
        start..self.indices.len() as u32
    }

    fn push(&mut self, position: Vec3, normal: Vec3) -> u32 {
        self.push_tinted(position, normal, [1.0; 4])
    }

    fn push_tinted(&mut self, position: Vec3, normal: Vec3, tint: [f32; 4]) -> u32 {
        self.vertices.push(Vertex {
            position: position.to_array(),
            normal: normal.to_array(),
            tint,
        });
        self.vertices.len() as u32 - 1
    }

    /// Triangles from a file; those with wrong numbers are left out.
    fn copy(&mut self, mesh: &PropMesh) {
        let first = self.vertices.len() as u32;
        for (i, (position, normal)) in mesh.positions.iter().zip(&mesh.normals).enumerate() {
            let [r, g, b] = mesh.colors.get(i).map_or([1.0; 3], |c| c.map(linear));
            let a = mesh.alphas.get(i).copied().unwrap_or(1.0);
            self.push_tinted(*position, *normal, [r, g, b, a]);
        }
        let count = self.vertices.len() as u32 - first;
        for t in mesh.indices.as_chunks::<3>().0 {
            if t.iter().all(|i| *i < count) {
                self.indices.extend(t.map(|i| first + i));
            }
        }
    }

    /// Joins two rings of `n + 1` vertices; seen from outside `upper` lies above.
    fn join(&mut self, lower: u32, upper: u32, n: u32) {
        for i in 0..n {
            let [a, b, c, d] = [lower + i, lower + i + 1, upper + i, upper + i + 1];
            self.indices.extend([a, c, b, b, c, d]);
        }
    }

    fn sphere(&mut self, cushion: bool) {
        const N: u32 = 24;
        const RINGS: u32 = 12;
        let first = self.vertices.len() as u32;
        for r in 0..=RINGS {
            let a = PI * (r as f32 / RINGS as f32 - 0.5);
            for i in 0..=N {
                let n = circle(i, N) * a.cos() + Vec3::Y * a.sin();
                if cushion {
                    // Project onto x^4 + y^4 + z^4 = 1, use its gradient for shading.
                    let square = n * n;
                    self.push(n * (0.5 / square.length().sqrt()), (square * n).normalize());
                } else {
                    self.push(n * 0.5, n);
                }
            }
        }
        for r in 0..RINGS {
            self.join(first + r * (N + 1), first + (r + 1) * (N + 1), N);
        }
    }

    fn half_disc(&mut self) {
        let arc: Vec<_> = (0..=40)
            .map(|i| {
                let angle = PI * (i as f32 / 40. - 0.5);
                Vec3::new(angle.cos(), angle.sin(), 0.) * 0.5
            })
            .collect();
        self.lid(&arc, Vec3::Z);
    }

    fn cylinder(&mut self) {
        const N: u32 = 24;
        let first = self.vertices.len() as u32;
        for y in [-0.5, 0.5] {
            for i in 0..=N {
                let n = circle(i, N);
                self.push(n * 0.5 + Vec3::Y * y, n);
            }
        }
        self.join(first, first + N + 1, N);
        for y in [-0.5_f32, 0.5] {
            let ring: Vec<Vec3> = (0..N).map(|i| circle(i, N) * 0.5 + Vec3::Y * y).collect();
            self.lid(&ring, Vec3::Y * y.signum());
        }
    }

    /// Closes a ring that `circle` made; `normal` points out.
    fn lid(&mut self, ring: &[Vec3], normal: Vec3) {
        let centre = ring.iter().sum::<Vec3>() / ring.len() as f32;
        let middle = self.push(centre, normal);
        let first = self.vertices.len() as u32;
        for p in ring {
            self.push(*p, normal);
        }
        let n = ring.len() as u32;
        let around = (ring[0] - centre).cross(ring[1] - centre).dot(normal) > 0.0;
        for i in 0..n {
            let (a, b) = (first + i, first + (i + 1) % n);
            self.indices.extend(if around {
                [middle, a, b]
            } else {
                [middle, b, a]
            });
        }
    }

    /// Faces +z.
    fn square(&mut self) {
        let [a, b, c, d] = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
            .map(|(x, y)| self.push(Vec3::new(x, y, 0.0), Vec3::Z));
        self.indices.extend([a, b, c, a, c, d]);
    }

    fn cube(&mut self) {
        for (n, u) in [
            (Vec3::X, Vec3::Y),
            (Vec3::NEG_X, Vec3::Y),
            (Vec3::Y, Vec3::Z),
            (Vec3::NEG_Y, Vec3::Z),
            (Vec3::Z, Vec3::X),
            (Vec3::NEG_Z, Vec3::X),
        ] {
            let v = n.cross(u);
            let [a, b, c, d] =
                [-u - v, u - v, u + v, v - u].map(|corner| self.push((n + corner) * 0.5, n));
            self.indices.extend([a, b, c, a, c, d]);
        }
    }

    /// A round tube along the points, with closed ends.
    fn tube(&mut self, points: &[Vec3], radius: f32) {
        const N: u32 = 8;
        let mut path: Vec<Vec3> = points.iter().copied().filter(|p| p.is_finite()).collect();
        path.dedup_by(|a, b| a.distance_squared(*b) < 1e-10);
        if path.len() < 2 || radius <= 0.0 {
            return;
        }
        let last = path.len() - 1;
        let along =
            |i: usize| (path[(i + 1).min(last)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Y);
        // The side is carried along, so that the tube does not twist.
        let mut side = along(0).any_orthonormal_vector();
        let mut before = None;
        for (i, at) in path.iter().enumerate() {
            let t = along(i);
            side = (side - t * side.dot(t)).normalize_or(t.any_orthonormal_vector());
            let other = side.cross(t);
            let out = |k: u32| {
                let c = circle(k % N, N);
                side * c.x + other * c.z
            };
            let ring = self.vertices.len() as u32;
            for k in 0..=N {
                self.push(*at + out(k) * radius, out(k));
            }
            if let Some(before) = before {
                self.join(before, ring, N);
            }
            before = Some(ring);
            if i == 0 || i == last {
                let edge: Vec<Vec3> = (0..N).map(|k| *at + out(k) * radius).collect();
                self.lid(&edge, if i == 0 { -t } else { t });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle must face to where its normals point.
    fn check(build: impl FnOnce(&mut Mesh)) {
        let mut m = Mesh::default();
        build(&mut m);
        assert!(!m.indices.is_empty());
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| m.vertices[i as usize]);
            let [p, q, r] = [a, b, c].map(|v| Vec3::from(v.position));
            let face = (q - p).cross(r - p);
            let normal = Vec3::from(a.normal) + Vec3::from(b.normal) + Vec3::from(c.normal);
            assert!(
                face.length() < 1e-6 || face.dot(normal) > 0.0,
                "inside out: {p} {q} {r}"
            );
        }
    }

    #[test]
    fn shapes_are_not_inside_out() {
        check(|m| m.sphere(false));
        check(|m| m.sphere(true));
        check(Mesh::half_disc);
        check(Mesh::cylinder);
        check(Mesh::cube);
        check(Mesh::square);
        check(|m| {
            m.tube(
                &[Vec3::ZERO, Vec3::Y, Vec3::Y, Vec3::new(1.0, 1.5, 0.2)],
                0.1,
            )
        });
    }

    #[test]
    fn copies_only_whole_triangles() {
        let mut m = Mesh::default();
        m.copy(&PropMesh {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Z],
            normals: vec![Vec3::Y; 3],
            indices: vec![0, 2, 1, 0, 1, 9],
            ..PropMesh::default()
        });
        assert_eq!(m.indices, [0, 2, 1]);
    }

    #[test]
    fn a_tube_without_length_is_nothing() {
        let mut m = Mesh::default();
        m.tube(&[Vec3::X, Vec3::X], 0.1);
        m.tube(&[], 0.1);
        assert!(m.indices.is_empty());
    }
}

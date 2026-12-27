//! A figure on the graphics card.

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Mat4, Vec3, Vec4};
use nudgeling_figure::Model;
use nudgeling_figure::model::{
    Alpha, Map, Material, MaterialState, MeshInstance, Morph, OutlineMode, Primitive,
};
use nudgeling_figure::rig::{Blush, Pose};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindingResource, Buffer, BufferBinding,
    BufferUsages, Device, Queue, RenderPass,
};

use crate::buffer::Cached;
use crate::holes::Holes;
use crate::pipelines::{PICTURES, Pipelines, Variant};
use crate::textures::{Textures, Use};

/// The part of a vertex that morphs change.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct Moved {
    position: [f32; 3],
    normal: [f32; 3],
}

const MOVED: usize = size_of::<Moved>();

/// The rest of it.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Fixed {
    uv: [f32; 2],
    color: [u8; 4],
    joints: [u16; 4],
    weights: [u16; 4],
}

/// `Material` in `figure.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct Surface {
    base: [f32; 4],
    emissive: [f32; 4],
    shade: [f32; 4],
    matcap: [f32; 4],
    rim: [f32; 4],
    outline: [f32; 4],
    toon: [f32; 4],
    surface: [f32; 4],
    kind: [u32; 4],
    /// Two rows per picture, in the order of [`Map`].
    uv: [[f32; 4]; Map::COUNT * 2],
    motion: [f32; 4],
    /// Three rows from the world to the cheeks, then how far they are apart
    /// and how red they are.
    blush: [[f32; 4]; 4],
}

/// The materials on the card, and what they are made of.
#[derive(Debug)]
struct Surfaces {
    materials: Vec<Material>,
    now: Vec<Surface>,
    buffer: Buffer,
    /// Bytes from one to the next.
    step: usize,
    groups: Vec<BindGroup>,
}

/// What a run of matrices belongs to.
#[derive(Debug)]
enum Slots {
    Skin(Vec<(usize, Mat4)>),
    /// A mesh without a skin moves with its node.
    Node(usize),
}

/// A primitive with morph targets.
#[derive(Debug)]
struct Face {
    instance: usize,
    /// First vertex of all that any morph moves, in the shared buffer.
    first: usize,
    rest: Vec<Moved>,
    morphs: Vec<Morph>,
    /// Weights that the buffer holds at the moment.
    weights: Vec<f32>,
}

/// One call to draw.
#[derive(Debug)]
struct Draw {
    /// Primitive of the model.
    primitive: usize,
    pipeline: usize,
    material: usize,
    first_index: u32,
    end_index: u32,
}

/// A primitive or a part of it that is drawn the same way.
#[derive(Debug)]
struct Part {
    order: usize,
    material: usize,
    alpha: Alpha,
    range: std::ops::Range<u32>,
}

#[derive(Debug)]
pub(crate) struct Figure {
    moved: Buffer,
    fixed: Buffer,
    indices: Buffer,
    surfaces: Surfaces,
    matrices: Cached,
    joints: BindGroup,
    /// The matrices as in the file, in model space, and those of what it left
    /// somewhere.
    rest: Vec<Mat4>,
    left_matrices: Cached,
    left_joints: BindGroup,
    /// Per primitive: does not belong to that. Empty: nothing does.
    not_left: Vec<bool>,
    slots: Vec<Slots>,
    nodes: usize,
    rest_weights: Vec<Vec<f32>>,
    faces: Vec<Face>,
    /// Per primitive: not in the look the file starts with.
    rest_hidden: Vec<bool>,
    hidden: Vec<bool>,
    /// Surfaces that hide what is behind them, then their outlines.
    solid: Vec<Draw>,
    /// From back to front, with their outlines.
    blended: Vec<Draw>,
}

/// Vertices and indices of all primitives in one buffer each.
#[derive(Debug, Default)]
struct Geometry {
    moved: Vec<Moved>,
    fixed: Vec<Fixed>,
    indices: Vec<u32>,
    faces: Vec<Face>,
}

impl Figure {
    /// `None` if there is nothing to draw.
    pub fn new(
        device: &Device,
        queue: &Queue,
        pipelines: &Pipelines,
        model: &Model,
    ) -> Option<Self> {
        let (slots, starts) = slots(model);
        let rest = model.rest_globals();
        let mut geometry = Geometry::default();
        let mut holes = Holes::new(model);
        let mut parts = Vec::new();
        for (order, p) in model.primitives.iter().enumerate() {
            let (Some(instance), Some(material)) = (
                model.instances.get(p.instance),
                model.materials.get(p.material),
            ) else {
                continue;
            };
            let (start, count) = starts[p.instance];
            // A mirrored node turns its triangles inside out.
            let mirrored = instance.skin.is_none()
                && rest
                    .get(instance.node)
                    .is_some_and(|m| m.matrix3.determinant() < 0.0);
            let range = geometry.add(p, start, count, mirrored);
            let fixed = &geometry.fixed;
            let own = &mut geometry.indices[range.start as usize..range.end as usize];
            let changes = model.holes_change(p.material);
            let whole = holes.split(p, material, changes, own, |i| fixed[i as usize].uv.into());
            #[allow(clippy::cast_possible_truncation)]
            let middle = range.start + whole as u32;
            for (alpha, range) in [
                (Alpha::Opaque, range.start..middle),
                (material.alpha, middle..range.end),
            ] {
                if !range.is_empty() {
                    parts.push(Part {
                        order,
                        material: p.material,
                        alpha,
                        range,
                    });
                }
            }
        }
        if parts.is_empty() {
            return None;
        }

        // Transparent ones that write depth come first, as MToon has it.
        parts.sort_by_key(|p| {
            let m = &model.materials[p.material];
            match p.alpha {
                Alpha::Opaque => (0, false, 0, p.order),
                Alpha::Mask => (1, false, 0, p.order),
                Alpha::Blend => (2, !m.depth_write, m.queue_offset, p.order),
            }
        });
        let (mut solid, mut hulls, mut blended) = (Vec::new(), Vec::new(), Vec::new());
        for part in &parts {
            let m = &model.materials[part.material];
            let draw = |outline| Draw {
                primitive: part.order,
                pipeline: Variant {
                    outline,
                    alpha: part.alpha,
                    double_sided: m.double_sided,
                    depth_write: m.depth_write,
                }
                .index(),
                material: part.material,
                first_index: part.range.start,
                end_index: part.range.end,
            };
            let blend = m.alpha == Alpha::Blend;
            (if blend { &mut blended } else { &mut solid }).push(draw(false));
            if m.toon
                .as_ref()
                .is_some_and(|t| t.outline != OutlineMode::None && t.outline_width > 0.0)
            {
                (if blend { &mut blended } else { &mut hulls }).push(draw(true));
            }
        }
        solid.append(&mut hulls);

        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_init(&BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let count: usize = slots.iter().map(Slots::len).sum();
        let joints = || {
            let matrices = Cached::new(
                device,
                "joints",
                BufferUsages::STORAGE,
                count * size_of::<Mat4>(),
            );
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: Some("joints"),
                layout: &pipelines.joints,
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: matrices.buffer.as_entire_binding(),
                }],
            });
            (matrices, group)
        };
        let ((matrices, joints), (left_matrices, left_joints)) = (joints(), joints());
        Some(Self {
            moved: buffer(
                "moved",
                bytemuck::cast_slice(&geometry.moved),
                BufferUsages::VERTEX | BufferUsages::COPY_DST,
            ),
            fixed: buffer(
                "fixed",
                bytemuck::cast_slice(&geometry.fixed),
                BufferUsages::VERTEX,
            ),
            indices: buffer(
                "indices",
                bytemuck::cast_slice(&geometry.indices),
                BufferUsages::INDEX,
            ),
            surfaces: Surfaces::new(device, queue, pipelines, model),
            matrices,
            joints,
            rest: in_model(&slots, &rest),
            left_matrices,
            left_joints,
            not_left: Vec::new(),
            slots,
            nodes: model.nodes.len(),
            rest_weights: model
                .instances
                .iter()
                .map(|i| i.morph_weights.clone())
                .collect(),
            faces: geometry.faces,
            hidden: Vec::new(),
            rest_hidden: model.primitives.iter().map(|p| !p.is_in(0)).collect(),
            solid,
            blended,
        })
    }

    /// Takes over the pose. `false` if it does not belong to this figure.
    pub fn set(&mut self, device: &Device, queue: &Queue, pose: &Pose) -> bool {
        if pose.globals.len() != self.nodes {
            return false;
        }
        let placed = |root: Affine3A, matrices: &[Mat4]| -> Vec<Mat4> {
            let root = Mat4::from(root);
            matrices.iter().map(|m| root * *m).collect()
        };
        let matrices = placed(pose.root, &in_model(&self.slots, &pose.globals));
        self.matrices
            .write(device, queue, bytemuck::cast_slice(&matrices));
        self.not_left.clear();
        if let Some(left) = &pose.left {
            let matrices = placed(left.root, &self.rest);
            self.left_matrices
                .write(device, queue, bytemuck::cast_slice(&matrices));
            self.not_left.resize(self.rest_hidden.len(), true);
            for primitive in &left.primitives {
                if let Some(is_not) = self.not_left.get_mut(*primitive) {
                    *is_not = false;
                }
            }
        }

        self.surfaces.follow(queue, &pose.materials, pose.blush);
        self.hidden.clone_from(if pose.hidden.is_empty() {
            &self.rest_hidden
        } else {
            &pose.hidden
        });

        for face in &mut self.faces {
            let wanted = pose
                .morphs
                .get(face.instance)
                .unwrap_or(&self.rest_weights[face.instance]);
            if let Some(vertices) = face.follow(wanted) {
                queue.write_buffer(
                    &self.moved,
                    (face.first * MOVED) as u64,
                    bytemuck::cast_slice(&vertices),
                );
            }
        }
        true
    }

    pub fn draw_solid(&self, pass: &mut RenderPass<'_>, pipelines: &Pipelines, is_covered: bool) {
        self.draw(
            pass,
            (pipelines, is_covered),
            &self.solid,
            &self.joints,
            &self.hidden,
        );
        if !self.not_left.is_empty() {
            let (joints, hidden) = (&self.left_joints, &self.not_left);
            self.draw(pass, (pipelines, is_covered), &self.solid, joints, hidden);
        }
    }

    pub fn draw_blended(&self, pass: &mut RenderPass<'_>, pipelines: &Pipelines, is_covered: bool) {
        if !self.not_left.is_empty() {
            let (joints, hidden) = (&self.left_joints, &self.not_left);
            self.draw(pass, (pipelines, is_covered), &self.blended, joints, hidden);
        }
        self.draw(
            pass,
            (pipelines, is_covered),
            &self.blended,
            &self.joints,
            &self.hidden,
        );
    }

    fn draw(
        &self,
        pass: &mut RenderPass<'_>,
        (pipelines, is_covered): (&Pipelines, bool),
        draws: &[Draw],
        joints: &BindGroup,
        hidden: &[bool],
    ) {
        if draws.is_empty() {
            return;
        }
        pass.set_bind_group(2, joints, &[]);
        pass.set_vertex_buffer(0, self.moved.slice(..));
        pass.set_vertex_buffer(1, self.fixed.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let (mut pipeline, mut material) = (usize::MAX, usize::MAX);
        let is_hidden = |d: &&Draw| hidden.get(d.primitive).copied().unwrap_or_default();
        for d in draws.iter().filter(|d| !is_hidden(d)) {
            if d.pipeline != pipeline {
                pipeline = d.pipeline;
                pass.set_pipeline(pipelines.figure(pipeline, is_covered));
            }
            if d.material != material {
                material = d.material;
                pass.set_bind_group(1, &self.surfaces.groups[material], &[]);
            }
            pass.draw_indexed(d.first_index..d.end_index, 0, 0..1);
        }
    }
}

impl Slots {
    fn len(&self) -> usize {
        match self {
            Self::Skin(joints) => joints.len(),
            Self::Node(_) => 1,
        }
    }
}

/// From the vertices of every slot to model space.
fn in_model(slots: &[Slots], globals: &[Affine3A]) -> Vec<Mat4> {
    let mut matrices = Vec::with_capacity(slots.iter().map(Slots::len).sum());
    for slot in slots {
        match slot {
            Slots::Skin(joints) => {
                let all = joints.iter();
                matrices.extend(all.map(|(node, bind)| Mat4::from(globals[*node]) * *bind));
            }
            Slots::Node(node) => matrices.push(Mat4::from(globals[*node])),
        }
    }
    matrices
}

/// The matrices the figure needs, and per instance the first one and their number.
fn slots(model: &Model) -> (Vec<Slots>, Vec<(usize, usize)>) {
    let mut slots = Vec::new();
    let mut next = 0;
    let mut add = |s: Slots| {
        let start = (next, s.len());
        next += s.len();
        slots.push(s);
        start
    };
    let node = |n: usize| n.min(model.nodes.len().saturating_sub(1));
    let skins: Vec<(usize, usize)> = model
        .skins
        .iter()
        .map(|s| {
            add(Slots::Skin(
                s.joints
                    .iter()
                    .zip(&s.inverse_binds)
                    .map(|(j, b)| (node(*j), *b))
                    .collect(),
            ))
        })
        .collect();
    let starts = model
        .instances
        .iter()
        .map(|i| match i.skin.and_then(|s| skins.get(s)) {
            Some(start) if start.1 > 0 => *start,
            _ => add(Slots::Node(node(i.node))),
        })
        .collect();
    (slots, starts)
}

/// A vertex that has no place yet.
const UNUSED: u32 = u32::MAX;

impl Geometry {
    /// Where a vertex of the primitive lies; adds it if it is new.
    #[allow(clippy::cast_possible_truncation)]
    fn place(
        &mut self,
        p: &Primitive,
        old: usize,
        place: &mut [u32],
        first_slot: usize,
        slots: usize,
    ) -> u32 {
        if place[old] == UNUSED {
            place[old] = self.moved.len() as u32;
            self.moved.push(Moved {
                position: p.positions[old].to_array(),
                normal: p.normals.get(old).copied().unwrap_or(Vec3::Y).to_array(),
            });
            self.fixed.push(fixed(p, old, first_slot, slots));
        }
        place[old]
    }

    /// Adds a primitive, without the vertices none of its triangles uses
    /// (often all primitives of a mesh share one large list). Returns its indices.
    #[allow(clippy::cast_possible_truncation)]
    fn add(
        &mut self,
        p: &Primitive,
        first_slot: usize,
        slots: usize,
        mirrored: bool,
    ) -> std::ops::Range<u32> {
        let base = self.moved.len();
        let start = self.indices.len() as u32;
        let mut place = vec![UNUSED; p.positions.len()];
        // Those that a face moves come first: they are sent to the card again
        // and again, the others between them would only go along.
        let mut is_moving = vec![false; p.positions.len()];
        for v in p.morphs.iter().flat_map(|m| &m.vertices) {
            if let Some(is_moving) = is_moving.get_mut(*v as usize) {
                *is_moving = true;
            }
        }
        let triangles = || {
            let all = p.indices.as_chunks::<3>().0.iter();
            all.filter(|t| t.iter().all(|i| (*i as usize) < p.positions.len()))
        };
        for old in triangles().flatten().map(|i| *i as usize) {
            if is_moving[old] {
                self.place(p, old, &mut place, first_slot, slots);
            }
        }
        for triangle in triangles() {
            let mut corners =
                triangle.map(|old| self.place(p, old as usize, &mut place, first_slot, slots));
            if mirrored {
                corners.swap(1, 2);
            }
            self.indices.extend(corners);
        }

        let morphs: Vec<Morph> = p.morphs.iter().map(|m| used(m, &place)).collect();
        let touched = morphs
            .iter()
            .flat_map(|m| m.vertices.iter().map(|v| *v as usize));
        if let Some((first, last)) = touched.fold(None, |r: Option<(usize, usize)>, v| {
            Some(r.map_or((v, v), |(a, b)| (a.min(v), b.max(v))))
        }) {
            debug_assert!(first >= base);
            let relative = |mut m: Morph| {
                m.vertices.iter_mut().for_each(|v| *v -= first as u32);
                m
            };
            self.faces.push(Face {
                instance: p.instance,
                first,
                rest: self.moved[first..=last].to_vec(),
                weights: vec![0.0; morphs.len()],
                morphs: morphs.into_iter().map(relative).collect(),
            });
        }
        start..self.indices.len() as u32
    }
}

/// The part of a morph that moves vertices in use, with their new places.
fn used(m: &Morph, place: &[u32]) -> Morph {
    let mut out = Morph::default();
    for (i, v) in m.vertices.iter().enumerate() {
        let (Some(place), Some(position)) = (
            place.get(*v as usize).filter(|p| **p != u32::MAX),
            m.positions.get(i),
        ) else {
            continue;
        };
        out.vertices.push(*place);
        out.positions.push(*position);
        out.normals
            .push(m.normals.get(i).copied().unwrap_or_default());
    }
    out
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn fixed(p: &Primitive, i: usize, first_slot: usize, slots: usize) -> Fixed {
    let bytes = |c: Vec4| {
        c.to_array()
            .map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
    };
    let slot =
        |j: u16| (first_slot + usize::from(j).min(slots - 1)).min(usize::from(u16::MAX)) as u16;
    let (joints, weights) = match (p.joints.get(i), p.weights.get(i)) {
        (Some(j), Some(w)) => (
            j.map(slot),
            w.to_array()
                .map(|v| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16),
        ),
        _ => ([slot(0); 4], [u16::MAX, 0, 0, 0]),
    };
    Fixed {
        uv: p.uvs.get(i).copied().unwrap_or_default().to_array(),
        color: p.colors.get(i).map_or([255; 4], |c| bytes(*c)),
        joints,
        weights,
    }
}

impl Face {
    /// New vertices if a weight changed that moves something here.
    fn follow(&mut self, wanted: &[f32]) -> Option<Vec<Moved>> {
        let mut changed = false;
        for (i, now) in self.weights.iter_mut().enumerate() {
            let to = wanted
                .get(i)
                .copied()
                .filter(|w| w.is_finite())
                .unwrap_or(0.0);
            // Differences nobody sees are not worth an upload, except the way back to rest.
            if !self.morphs[i].vertices.is_empty()
                && ((to - *now).abs() > 1e-4 || (to == 0.0 && *now != 0.0))
            {
                *now = to;
                changed = true;
            }
        }
        if !changed {
            return None;
        }
        let mut out = self.rest.clone();
        for (morph, weight) in self
            .morphs
            .iter()
            .zip(&self.weights)
            .filter(|(_, w)| **w != 0.0)
        {
            for ((v, position), normal) in morph
                .vertices
                .iter()
                .zip(&morph.positions)
                .zip(&morph.normals)
            {
                let at = &mut out[*v as usize];
                at.position = (Vec3::from(at.position) + *position * *weight).to_array();
                at.normal = (Vec3::from(at.normal) + *normal * *weight).to_array();
            }
        }
        Some(out)
    }
}

impl Surfaces {
    fn new(device: &Device, queue: &Queue, pipelines: &Pipelines, model: &Model) -> Self {
        let now: Vec<Surface> = model
            .materials
            .iter()
            .map(|m| surface(m, &m.at_rest()))
            .collect();
        let step = size_of::<Surface>()
            .next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize);
        let mut data = vec![0; step * now.len()];
        for (slot, surface) in data.chunks_exact_mut(step).zip(&now) {
            slot[..size_of::<Surface>()].copy_from_slice(bytemuck::bytes_of(surface));
        }
        let buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("materials"),
            contents: &data,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });
        Self {
            groups: groups(device, queue, pipelines, model, &buffer, step),
            materials: model.materials.clone(),
            now,
            buffer,
            step,
        }
    }

    /// Uploads the materials that look different now. Without a state they
    /// are as in the file.
    fn follow(&mut self, queue: &Queue, states: &[MaterialState], blush: Option<Blush>) {
        for (i, (m, now)) in self.materials.iter().zip(&mut self.now).enumerate() {
            let mut wanted = match states.get(i) {
                Some(state) => surface(m, state),
                None => surface(m, &m.at_rest()),
            };
            if let Some(blush) = blush.filter(|b| b.material == i && b.strength > 0.0) {
                wanted.blush = red_cheeks(&blush);
            }
            if wanted != *now {
                *now = wanted;
                queue.write_buffer(
                    &self.buffer,
                    (i * self.step) as u64,
                    bytemuck::bytes_of(now),
                );
            }
        }
    }
}

fn groups(
    device: &Device,
    queue: &Queue,
    pipelines: &Pipelines,
    model: &Model,
    buffer: &Buffer,
    step: usize,
) -> Vec<BindGroup> {
    let mut textures = Textures::new(device, queue, &model.textures);
    let mut group = |i: usize, m: &Material| {
        let toon = m.toon.as_ref();
        let usage = |multiplied: u32| {
            if multiplied == 1 {
                Use::Cutout
            } else {
                Use::Color
            }
        };
        let [.., base, shade] = surface(m, &m.at_rest()).kind;
        let maps: [_; Map::COUNT] = [
            textures.get(m.base_texture, usage(base)),
            textures.get(toon.and_then(|t| t.shade_texture), usage(shade)),
            textures.get(m.emissive_texture, Use::Color),
            textures.get(m.normal_texture, Use::Data),
            textures.get(toon.and_then(|t| t.rim_texture), Use::Color),
            textures.get(m.uv_animation.and_then(|a| a.mask), Use::Data),
            textures.get(toon.and_then(|t| t.outline_texture), Use::Data),
        ];
        // The only one that does not lie on the surface.
        let matcap = textures.get(toon.and_then(|t| t.matcap_texture), Use::Color);
        let mut entries = vec![BindGroupEntry {
            binding: 0,
            resource: BindingResource::Buffer(BufferBinding {
                buffer,
                offset: (i * step) as u64,
                size: std::num::NonZeroU64::new(size_of::<Surface>() as u64),
            }),
        }];
        for (binding, (view, sampler)) in (1..).zip(maps.iter().chain([&matcap])) {
            entries.push(BindGroupEntry {
                binding,
                resource: BindingResource::TextureView(view),
            });
            entries.push(BindGroupEntry {
                binding: binding + PICTURES,
                resource: BindingResource::Sampler(sampler),
            });
        }
        device.create_bind_group(&BindGroupDescriptor {
            label: Some(&m.name),
            layout: &pipelines.material,
            entries: &entries,
        })
    };
    model
        .materials
        .iter()
        .enumerate()
        .map(|(i, m)| group(i, m))
        .collect()
}

fn red_cheeks(blush: &Blush) -> [[f32; 4]; 4] {
    let rows = Mat4::from(blush.into).transpose();
    [
        rows.x_axis.to_array(),
        rows.y_axis.to_array(),
        rows.z_axis.to_array(),
        [blush.apart, blush.strength, 0.0, 0.0],
    ]
}

fn surface(m: &Material, state: &MaterialState) -> Surface {
    let t = m.toon.clone().unwrap_or_default();
    let holes = m.alpha != Alpha::Opaque;
    // With a picture of its own the alpha of the shade means nothing.
    let shade_holes = holes && t.shade_texture == m.base_texture;
    let [base, emissive, shade, matcap, rim, outline] = state.colors;
    let with = |color: Vec4, w: f32| color.truncate().extend(w).to_array();
    let mut uv = [[0.0; 4]; Map::COUNT * 2];
    for (rows, place) in uv.as_chunks_mut::<2>().0.iter_mut().zip(&m.uv) {
        *rows = place
            .shifted(&state.shift)
            .rows()
            .map(|r| r.extend(0.0).to_array());
    }
    Surface {
        uv,
        // Without an animation there is no need to look at the mask.
        motion: m.uv_animation.map_or([0.0; 4], |a| {
            let channel = if a.mask_in_red { 2.0 } else { 1.0 };
            [state.scroll.x, state.scroll.y, state.turn, channel]
        }),
        blush: [[0.0; 4]; 4],
        base: base.to_array(),
        emissive: with(emissive, m.alpha_cutoff),
        shade: with(shade, t.shading_shift),
        matcap: with(matcap, t.shading_toony),
        rim: with(rim, t.rim_power),
        outline: with(outline, t.outline_width),
        toon: [
            t.gi_equalization,
            t.rim_lift,
            t.rim_lighting_mix,
            t.outline_lighting_mix,
        ],
        surface: [
            m.roughness,
            m.metallic,
            if m.normal_texture.is_some() {
                m.normal_scale
            } else {
                0.0
            },
            0.0,
        ],
        kind: [
            if m.toon.is_some() {
                1
            } else if m.unlit {
                2
            } else {
                0
            },
            match t.outline {
                OutlineMode::None => 0,
                OutlineMode::World => 1,
                OutlineMode::Screen => 2,
            },
            u32::from(holes),
            u32::from(shade_holes),
        ],
    }
}

/// The figure as it lies in its file.
pub(crate) fn rest_pose(model: &Model) -> Pose {
    Pose {
        root: glam::Affine3A::IDENTITY,
        globals: model.rest_globals(),
        morphs: model
            .instances
            .iter()
            .map(|i: &MeshInstance| i.morph_weights.clone())
            .collect(),
        materials: Vec::new(),
        hidden: Vec::new(),
        left: None,
        blush: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Primitive {
        Primitive {
            positions: (0..6_u8).map(|i| Vec3::splat(f32::from(i))).collect(),
            normals: vec![Vec3::Z; 6],
            indices: vec![5, 3, 1, 1, 3, 9],
            morphs: vec![
                Morph {
                    vertices: vec![0, 3],
                    positions: vec![Vec3::X; 2],
                    normals: vec![Vec3::ZERO; 2],
                },
                Morph {
                    vertices: vec![0],
                    positions: vec![Vec3::X],
                    normals: vec![Vec3::ZERO],
                },
            ],
            ..Primitive::default()
        }
    }

    #[test]
    fn only_used_vertices_are_uploaded() {
        let mut g = Geometry::default();
        g.add(&square(), 0, 1, false);
        let range = g.add(&square(), 0, 1, true);
        assert_eq!(range, 3..6, "the broken triangle is left out");
        assert_eq!(g.moved.len(), 6);
        assert_eq!(g.indices, [1, 0, 2, 4, 5, 3], "mirrored the second time");
    }

    #[test]
    fn a_morph_is_applied_only_when_it_changes_something() {
        let mut g = Geometry::default();
        g.add(&square(), 0, 1, false);
        let face = &mut g.faces[0];
        assert_eq!((face.first, face.rest.len()), (0, 1));
        assert!(face.follow(&[0.0, 0.0]).is_none());
        assert!(face.follow(&[0.0, 1.0]).is_none(), "moves no vertex in use");
        let moved = face.follow(&[0.5]).expect("changed");
        assert_eq!(moved[0].position, [3.5, 3.0, 3.0]);
        assert!(face.follow(&[0.5]).is_none());
        assert_eq!(face.follow(&[]).expect("back"), face.rest);
    }
}

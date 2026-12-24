//! What a figure file holds, the same for GLB, VRM 0.x and VRM 1.0.

use std::collections::BTreeMap;

use glam::{Affine3A, Mat4, Quat, Vec2, Vec3, Vec4};

use crate::bones::HumanBone;

/// Index into [`Model::nodes`].
pub type NodeId = usize;

#[derive(Debug, Clone, Default)]
pub struct Model {
    /// Parents always come before their children.
    pub nodes: Vec<Node>,
    pub skins: Vec<Skin>,
    /// One per node with a mesh; each has its own morph weights.
    pub instances: Vec<MeshInstance>,
    pub primitives: Vec<Primitive>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub humanoid: BTreeMap<HumanBone, NodeId>,
    /// Named faces (VRM: `happy`, `blink`, `aa`, ...; lower-case VRM 1.0 names, custom ones as they are).
    pub expressions: BTreeMap<String, Vec<MorphBind>>,
    pub springs: Vec<SpringChain>,
    pub collider_groups: Vec<Vec<Collider>>,
    pub constraints: Vec<Constraint>,
    /// Turns the figure so that it faces +Z (VRM 0.x faces -Z). Already part
    /// of the root nodes' `rest`; only for reference.
    pub turned: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: String,
    pub parent: Option<NodeId>,
    pub rest: Trs,
}

/// Local transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trs {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Trs {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl Trs {
    #[must_use]
    pub fn affine(&self) -> Affine3A {
        Affine3A::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Skin {
    pub joints: Vec<NodeId>,
    pub inverse_binds: Vec<Mat4>,
}

#[derive(Debug, Clone, Default)]
pub struct MeshInstance {
    pub node: NodeId,
    /// `None`: moves with its node as a whole.
    pub skin: Option<usize>,
    /// Names of the morph targets, `""` if the file has none.
    pub morph_names: Vec<String>,
    /// Weights at rest.
    pub morph_weights: Vec<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Primitive {
    pub instance: usize,
    pub material: usize,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    /// Vertex colors (linear); empty = white.
    pub colors: Vec<Vec4>,
    /// Indices into the joints of the skin; empty without a skin.
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<Vec4>,
    pub indices: Vec<u32>,
    /// One per morph target of the instance.
    pub morphs: Vec<Morph>,
}

/// Only the vertices that move.
#[derive(Debug, Clone, Default)]
pub struct Morph {
    pub vertices: Vec<u32>,
    pub positions: Vec<Vec3>,
    /// Same length as `positions` (zero if the file has none).
    pub normals: Vec<Vec3>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alpha {
    #[default]
    Opaque,
    Mask,
    Blend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutlineMode {
    #[default]
    None,
    /// `outline_width` in meters.
    World,
    /// `outline_width` as share of the picture's height.
    Screen,
}

/// How a surface is drawn. Colors are linear.
#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    pub base_color: Vec4,
    pub base_texture: Option<usize>,
    pub alpha: Alpha,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    /// Transparent surfaces that write depth all the same (`MToon`).
    pub depth_write: bool,
    /// Drawing order among transparent surfaces, small first.
    pub queue_offset: i32,
    pub emissive: Vec3,
    pub emissive_texture: Option<usize>,
    pub normal_texture: Option<usize>,
    pub normal_scale: f32,
    pub roughness: f32,
    pub metallic: f32,
    /// `None` = drawn as an ordinary (PBR) surface.
    pub toon: Option<Toon>,
    /// Shows its color as it is, without light.
    pub unlit: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_color: Vec4::ONE,
            base_texture: None,
            alpha: Alpha::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            depth_write: true,
            queue_offset: 0,
            emissive: Vec3::ZERO,
            emissive_texture: None,
            normal_texture: None,
            normal_scale: 1.0,
            roughness: 1.0,
            metallic: 0.0,
            toon: None,
            unlit: false,
        }
    }
}

/// `MToon` 1.0; VRM 0.x materials are converted to it.
#[derive(Debug, Clone)]
pub struct Toon {
    pub shade_color: Vec3,
    pub shade_texture: Option<usize>,
    /// -1..1: moves the border between light and shade.
    pub shading_shift: f32,
    /// 0..1: 1 = hard border.
    pub shading_toony: f32,
    /// 0..1: how much indirect light evens out.
    pub gi_equalization: f32,
    pub matcap: Vec3,
    pub matcap_texture: Option<usize>,
    pub rim_color: Vec3,
    pub rim_texture: Option<usize>,
    pub rim_power: f32,
    pub rim_lift: f32,
    /// 0..1: how much the light changes the rim.
    pub rim_lighting_mix: f32,
    pub outline: OutlineMode,
    pub outline_width: f32,
    /// Green channel scales the width.
    pub outline_texture: Option<usize>,
    pub outline_color: Vec3,
    pub outline_lighting_mix: f32,
}

impl Default for Toon {
    fn default() -> Self {
        Self {
            shade_color: Vec3::ONE,
            shade_texture: None,
            shading_shift: 0.0,
            shading_toony: 0.9,
            gi_equalization: 0.9,
            matcap: Vec3::ZERO,
            matcap_texture: None,
            rim_color: Vec3::ZERO,
            rim_texture: None,
            rim_power: 5.0,
            rim_lift: 0.0,
            rim_lighting_mix: 1.0,
            outline: OutlineMode::None,
            outline_width: 0.0,
            outline_texture: None,
            outline_color: Vec3::ZERO,
            outline_lighting_mix: 1.0,
        }
    }
}

/// RGBA, 8 bits. Whether it is sRGB depends on its use (colors are, normals
/// and the outline's width are not).
#[derive(Debug, Clone, Default)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub repeat: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphBind {
    pub instance: usize,
    pub morph: usize,
    /// 0..1
    pub weight: f32,
}

/// Bones that swing: hair, skirt, ears.
#[derive(Debug, Clone, Default)]
pub struct SpringChain {
    pub name: String,
    /// From the root to the tip.
    pub joints: Vec<SpringJoint>,
    /// Indices into [`Model::collider_groups`].
    pub collider_groups: Vec<usize>,
    /// The last joint swings too, with an end 7 cm further on (VRM 0.x, plain
    /// GLB). Otherwise it is only the end of the one before.
    pub open_end: bool,
    /// Movement is measured relative to this node.
    pub center: Option<NodeId>,
}

#[derive(Debug, Clone, Copy)]
pub struct SpringJoint {
    pub node: NodeId,
    pub hit_radius: f32,
    pub stiffness: f32,
    pub gravity_power: f32,
    pub gravity_dir: Vec3,
    pub drag: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Collider {
    pub node: NodeId,
    pub offset: Vec3,
    pub radius: f32,
    /// Other end of a capsule; `None` = sphere.
    pub tail: Option<Vec3>,
}

/// `VRMC_node_constraint`: a bone that follows another one.
#[derive(Debug, Clone, Copy)]
pub struct Constraint {
    pub node: NodeId,
    pub source: NodeId,
    pub weight: f32,
    pub kind: ConstraintKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConstraintKind {
    /// Takes over the turn around this local axis.
    Roll(Vec3),
    /// Points this local axis at the source.
    Aim(Vec3),
    Rotation,
}

impl Model {
    #[must_use]
    pub fn bone(&self, bone: HumanBone) -> Option<NodeId> {
        self.humanoid.get(&bone).copied()
    }

    /// Transforms of all nodes at rest, in model space.
    #[must_use]
    pub fn rest_globals(&self) -> Vec<Affine3A> {
        let locals: Vec<Trs> = self.nodes.iter().map(|n| n.rest).collect();
        self.globals(&locals)
    }

    /// Transforms of all nodes in model space for these local ones.
    #[must_use]
    pub fn globals(&self, locals: &[Trs]) -> Vec<Affine3A> {
        let mut out: Vec<Affine3A> = Vec::with_capacity(self.nodes.len());
        for (node, local) in self.nodes.iter().zip(locals) {
            let own = local.affine();
            out.push(node.parent.map_or(own, |p| out[p] * own));
        }
        out
    }
}

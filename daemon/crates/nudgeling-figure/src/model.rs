//! What a figure file holds, the same for GLB, VRM 0.x and VRM 1.0.

use std::collections::BTreeMap;

use glam::{Affine3A, Mat4, Quat, Vec2, Vec3, Vec4};

use crate::bones::HumanBone;
use crate::clip::NodeMotion;

/// Index into [`Model::nodes`].
pub type NodeId = usize;

#[derive(Debug, Clone, Default)]
pub struct Model {
    /// What the file calls the figure (VRM only); may be empty.
    pub name: String,
    /// Parents always come before their children.
    pub nodes: Vec<Node>,
    pub skins: Vec<Skin>,
    /// One per node with a mesh; each has its own morph weights.
    pub instances: Vec<MeshInstance>,
    pub primitives: Vec<Primitive>,
    pub materials: Vec<Material>,
    /// Names of the variants of its materials, see [`Primitive::looks`].
    pub looks: Vec<String>,
    pub textures: Vec<Texture>,
    pub humanoid: BTreeMap<HumanBone, NodeId>,
    /// Named faces (VRM: `happy`, `blink`, `aa`, ...; lower-case VRM 1.0 names, custom ones as they are).
    pub expressions: BTreeMap<String, Expression>,
    /// What the file says about the eyes (VRM only).
    pub look: Option<LookAt>,
    pub springs: Vec<SpringChain>,
    pub collider_groups: Vec<Vec<Collider>>,
    pub constraints: Vec<Constraint>,
    /// Clips of the file that move wings.
    pub motions: Vec<NodeMotion>,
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
    /// In which looks it is there: 0 is the one the file starts with, the
    /// others are those of [`Model::looks`], from 1. Empty: in all.
    pub looks: Vec<usize>,
}

impl Material {
    /// Nothing of it is ever drawn.
    #[must_use]
    pub fn is_unseen(&self) -> bool {
        self.alpha == Alpha::Mask && self.base_color.w < self.alpha_cutoff
    }
}

impl Primitive {
    /// Whether it is there in this look.
    #[must_use]
    pub fn is_in(&self, look: usize) -> bool {
        self.looks.is_empty() || self.looks.contains(&look)
    }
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
    /// Where each picture lies on the surface, by [`Map`].
    pub uv: [UvTransform; Map::COUNT],
    pub uv_animation: Option<UvAnimation>,
}

/// The pictures of a material that lie on its surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Map {
    Base,
    Shade,
    Emissive,
    Normal,
    Rim,
    /// Mask of the [`UvAnimation`].
    Motion,
    /// Width of the outline.
    Outline,
}

impl Map {
    pub const COUNT: usize = 7;
}

/// Moves a picture on its surface (`KHR_texture_transform`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UvTransform {
    pub offset: Vec2,
    /// Radians, counter-clockwise with V pointing down.
    pub rotation: f32,
    pub scale: Vec2,
}

impl Default for UvTransform {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            rotation: 0.0,
            scale: Vec2::ONE,
        }
    }
}

impl UvTransform {
    /// First scaled, then turned around the origin, then moved. Each row
    /// times `(u, v, 1)` is one coordinate.
    #[must_use]
    pub fn rows(&self) -> [Vec3; 2] {
        let (sin, cos) = self.rotation.sin_cos();
        [
            Vec3::new(cos * self.scale.x, sin * self.scale.y, self.offset.x),
            Vec3::new(-sin * self.scale.x, cos * self.scale.y, self.offset.y),
        ]
    }

    #[must_use]
    pub fn apply(&self, uv: Vec2) -> Vec2 {
        let [u, v] = self.rows();
        Vec2::new(u.dot(uv.extend(1.0)), v.dot(uv.extend(1.0)))
    }

    /// With what expressions do to it.
    #[must_use]
    pub fn shifted(&self, by: &UvShift) -> Self {
        let rest = 1.0 - by.share;
        Self {
            offset: self.offset * rest + by.offset,
            rotation: self.rotation,
            scale: self.scale * rest + by.scale,
        }
    }
}

/// The places expressions want a picture to be, each times its weight.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UvShift {
    /// Sum of the weights.
    pub share: f32,
    pub offset: Vec2,
    pub scale: Vec2,
}

/// Pictures that move all the time (`MToon`), before their [`UvTransform`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UvAnimation {
    /// Per second.
    pub scroll: Vec2,
    /// Radians per second around the middle, counter-clockwise with V pointing down.
    pub rotation: f32,
    /// Texture that says where how much of it is seen.
    pub mask: Option<usize>,
    /// The mask is in the red channel (VRM 0.x) and not in the blue one.
    pub mask_in_red: bool,
}

/// What faces and time change about a material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialState {
    /// By [`ColorSlot`], linear.
    pub colors: [Vec4; ColorSlot::COUNT],
    pub shift: UvShift,
    /// How far the [`UvAnimation`] has come.
    pub scroll: Vec2,
    pub turn: f32,
}

/// The colors of a material that expressions can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSlot {
    Base,
    Emissive,
    Shade,
    Matcap,
    Rim,
    Outline,
}

impl ColorSlot {
    pub const COUNT: usize = 6;
}

impl Material {
    /// Without any face, at the start of its animation.
    #[must_use]
    pub fn at_rest(&self) -> MaterialState {
        let toon = |color: fn(&Toon) -> Vec3| self.toon.as_ref().map_or(Vec3::ZERO, color);
        MaterialState {
            colors: [
                self.base_color,
                self.emissive.extend(1.0),
                toon(|t| t.shade_color).extend(1.0),
                toon(|t| t.matcap).extend(1.0),
                toon(|t| t.rim_color).extend(1.0),
                toon(|t| t.outline_color).extend(1.0),
            ],
            shift: UvShift::default(),
            scroll: Vec2::ZERO,
            turn: 0.0,
        }
    }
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
            uv: [UvTransform::default(); Map::COUNT],
            uv_animation: None,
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

/// A face of the figure and what belongs to it.
#[derive(Debug, Clone, Default)]
pub struct Expression {
    pub morphs: Vec<MorphBind>,
    pub colors: Vec<ColorBind>,
    pub uvs: Vec<UvBind>,
    /// Is seen completely or not at all.
    pub is_binary: bool,
    /// What it does to blinking, to the gaze and to the mouth.
    pub blink: Override,
    pub look: Override,
    pub mouth: Override,
}

impl Expression {
    /// Changes nothing that could be seen.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.morphs.is_empty() && self.colors.is_empty() && self.uvs.is_empty()
    }
}

impl From<Vec<MorphBind>> for Expression {
    fn from(morphs: Vec<MorphBind>) -> Self {
        Self {
            morphs,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Override {
    #[default]
    None,
    /// Switches it off as soon as the expression is seen.
    Block,
    /// Takes away as much as the expression is seen.
    Blend,
}

/// The color a material has with the whole expression.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorBind {
    pub material: usize,
    pub slot: ColorSlot,
    /// Linear. Alpha counts for [`ColorSlot::Base`] only.
    pub target: Vec4,
}

/// Where the pictures of a material lie with the whole expression.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UvBind {
    pub material: usize,
    pub offset: Vec2,
    pub scale: Vec2,
}

/// How the eyes of a VRM figure follow a target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookAt {
    pub kind: LookKind,
    /// The point between the eyes, seen from the head bone.
    pub offset: Vec3,
    /// Towards the nose.
    pub inner: RangeMap,
    /// Away from the nose; for [`LookKind::Expression`] both directions.
    pub outer: RangeMap,
    pub down: RangeMap,
    pub up: RangeMap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LookKind {
    /// Turns the bones of the eyes; the maps give degrees.
    #[default]
    Bone,
    /// `lookUp`, `lookDown`, `lookLeft` and `lookRight`; the maps give weights.
    Expression,
}

/// Angle to the target -> what the eyes do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeMap {
    /// Degrees; the eyes do not go further beyond.
    pub input_max: f32,
    pub output: f32,
}

impl RangeMap {
    /// For an angle in degrees, whatever its sign.
    #[must_use]
    pub fn map(&self, degrees: f32) -> f32 {
        let most = self.input_max.max(0.001);
        degrees.abs().min(most) / most * self.output
    }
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
    /// Whether faces or time change where a material has holes.
    #[must_use]
    pub fn holes_change(&self, material: usize) -> bool {
        self.materials
            .get(material)
            .is_some_and(|m| m.uv_animation.is_some())
            || self.expressions.values().any(|e| {
                e.uvs.iter().any(|b| b.material == material)
                    || e.colors
                        .iter()
                        .any(|b| b.material == material && b.slot == ColorSlot::Base)
            })
    }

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

#[cfg(test)]
mod tests {
    use super::{RangeMap, UvTransform};
    use glam::Vec2;

    #[test]
    fn pictures_are_scaled_turned_and_moved_in_this_order() {
        let quarter = UvTransform {
            rotation: std::f32::consts::FRAC_PI_2,
            ..UvTransform::default()
        };
        // V points down, so counter-clockwise from the right is up.
        assert!(quarter.apply(Vec2::X).abs_diff_eq(Vec2::NEG_Y, 1e-6));
        let all = UvTransform {
            offset: Vec2::new(10.0, 20.0),
            scale: Vec2::new(2.0, 3.0),
            ..quarter
        };
        assert!(
            all.apply(Vec2::ONE)
                .abs_diff_eq(Vec2::new(13.0, 18.0), 1e-5)
        );
    }

    #[test]
    fn eyes_stop_at_the_end_of_their_range() {
        let range = RangeMap {
            input_max: 90.0,
            output: 12.0,
        };
        assert_eq!(
            [0.0, -45.0, 90.0, 170.0].map(|d| range.map(d)),
            [0.0, 6.0, 12.0, 12.0]
        );
        let step = RangeMap {
            input_max: 0.0,
            output: 1.0,
        };
        assert_eq!([0.0, 1.0].map(|d| step.map(d)), [0.0, 1.0]);
    }
}

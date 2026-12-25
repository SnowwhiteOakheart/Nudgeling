//! The outer form of a figure as a few points around every bone: what hangs on
//! the bone (a feather, a strand of hair, a piece of the skirt) is roughly the
//! convex hull of its points. Cheap enough to follow every pose.

use glam::{Affine3A, Vec3};

use crate::bones::HumanBone;
use crate::model::{Model, NodeId, Primitive};
use crate::skeleton::Skeleton;

/// Extreme points are looked for along these directions, both ways.
const DIRECTIONS: [Vec3; 9] = [
    Vec3::X,
    Vec3::Y,
    Vec3::Z,
    Vec3::new(1.0, 1.0, 0.0),
    Vec3::new(1.0, -1.0, 0.0),
    Vec3::new(1.0, 0.0, 1.0),
    Vec3::new(1.0, 0.0, -1.0),
    Vec3::new(0.0, 1.0, 1.0),
    Vec3::new(0.0, 1.0, -1.0),
];
/// Every how manieth corner of the meshes counts.
const STRIDE: usize = 2;
/// What hangs on these bones and below counts as one piece.
const WHOLE: [HumanBone; 4] = [
    HumanBone::LeftHand,
    HumanBone::RightHand,
    HumanBone::LeftFoot,
    HumanBone::RightFoot,
];

#[derive(Debug, Clone)]
pub(crate) struct BodyShape {
    /// Points in the space of a bone.
    pieces: Vec<(NodeId, Vec<Vec3>)>,
}

impl BodyShape {
    /// `hidden`: primitives that are not there, see [`crate::rig::Pose::hidden`].
    pub(crate) fn new(model: &Model, skeleton: &Skeleton, hidden: &[bool]) -> Self {
        let whole = WHOLE.map(|b| skeleton.bone(b));
        let piece_of = |node: NodeId| {
            whole
                .into_iter()
                .flatten()
                .find(|top| skeleton.is_within(node, *top))
                .unwrap_or(node)
        };
        let mut extremes: Vec<Option<Extremes>> = vec![None; skeleton.len()];
        for (place, primitive) in model.primitives.iter().enumerate() {
            if hidden.get(place).copied().unwrap_or(!primitive.is_in(0)) {
                continue;
            }
            let mesh = &model.instances[primitive.instance];
            // Joint (or the node itself) -> piece, and the way into its space.
            let into = |node: NodeId, bind: Affine3A| {
                let piece = piece_of(node);
                (
                    piece,
                    skeleton.rest_globals[piece].inverse() * skeleton.rest_globals[node] * bind,
                )
            };
            let joints: Vec<(NodeId, Affine3A)> =
                match mesh.skin.filter(|_| !primitive.joints.is_empty()) {
                    Some(skin) => {
                        let skin = &model.skins[skin];
                        let binds = skin.inverse_binds.iter().map(|m| Affine3A::from_mat4(*m));
                        skin.joints
                            .iter()
                            .zip(binds)
                            .map(|(node, bind)| into(*node, bind))
                            .collect()
                    }
                    None => vec![into(mesh.node, Affine3A::IDENTITY)],
                };
            for i in (0..primitive.positions.len()).step_by(STRIDE) {
                let Some((piece, to_piece)) = joints.get(strongest(primitive, i)) else {
                    continue;
                };
                let at = to_piece.transform_point3(primitive.positions[i]);
                extremes[*piece]
                    .get_or_insert_with(|| Extremes::new(at))
                    .add(at);
            }
        }
        let pieces = extremes
            .into_iter()
            .enumerate()
            .filter_map(|(node, e)| Some((node, e?.points())))
            .collect();
        Self { pieces }
    }

    /// The pieces as posed; `root`: from model space to the world.
    pub(crate) fn posed(&self, globals: &[Affine3A], root: &Affine3A) -> Vec<Vec<Vec3>> {
        self.pieces
            .iter()
            .map(|(node, points)| {
                let to_world = *root * globals[*node];
                points
                    .iter()
                    .map(|p| to_world.transform_point3(*p))
                    .collect()
            })
            .collect()
    }
}

/// Index of the joint that moves this corner most.
fn strongest(primitive: &Primitive, corner: usize) -> usize {
    let (Some(joints), Some(weights)) =
        (primitive.joints.get(corner), primitive.weights.get(corner))
    else {
        return 0;
    };
    usize::from(joints[weights.max_position()])
}

#[derive(Debug, Clone)]
struct Extremes([(f32, Vec3); DIRECTIONS.len() * 2]);

impl Extremes {
    fn new(at: Vec3) -> Self {
        Self([(f32::NEG_INFINITY, at); DIRECTIONS.len() * 2])
    }

    fn add(&mut self, at: Vec3) {
        for (i, direction) in DIRECTIONS.into_iter().enumerate() {
            let along = at.dot(direction);
            for (slot, value) in [(i * 2, along), (i * 2 + 1, -along)] {
                if value > self.0[slot].0 {
                    self.0[slot] = (value, at);
                }
            }
        }
    }

    fn points(&self) -> Vec<Vec3> {
        let mut out: Vec<Vec3> = Vec::new();
        for (_, at) in self.0 {
            if !out.contains(&at) {
                out.push(at);
            }
        }
        out
    }
}

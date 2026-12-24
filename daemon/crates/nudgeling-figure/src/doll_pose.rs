//! Connects a [`Ragdoll`] with the bones: reads its points from them and turns
//! them so that they follow the points. Everything here is in model space.

use glam::{Affine3A, Quat, Vec2, Vec3};

use crate::bones::HumanBone as B;
use crate::model::NodeId;
use crate::ragdoll::{Joint, Points, Ragdoll, frame_of};
use crate::skeleton::{Skeleton, arc};

const JOINT_BONES: [B; 12] = [
    B::Hips,
    B::Chest,
    B::Neck,
    B::Head,
    B::LeftUpperArm,
    B::RightUpperArm,
    B::LeftUpperLeg,
    B::RightUpperLeg,
    B::LeftHand,
    B::RightHand,
    B::LeftFoot,
    B::RightFoot,
];
/// Bones between the points that keep their rest pose.
const STIFF_BONES: [B; 21] = [
    B::Spine,
    B::Chest,
    B::UpperChest,
    B::Neck,
    B::Head,
    B::LeftShoulder,
    B::RightShoulder,
    B::LeftUpperArm,
    B::RightUpperArm,
    B::LeftLowerArm,
    B::RightLowerArm,
    B::LeftHand,
    B::RightHand,
    B::LeftUpperLeg,
    B::RightUpperLeg,
    B::LeftLowerLeg,
    B::RightLowerLeg,
    B::LeftFoot,
    B::RightFoot,
    B::LeftToes,
    B::RightToes,
];
/// Top of the head above the head bone (share of the body height).
const HEAD_TOP: f32 = 0.09;

/// What the bones need to know of a ragdoll (world space).
#[derive(Debug, Clone)]
pub(crate) struct DollPose {
    pos: Points,
    /// Right, left.
    elbows: [Vec3; 2],
    knees: [Vec3; 2],
}

impl DollPose {
    pub(crate) fn of(doll: &Ragdoll) -> Self {
        Self {
            pos: doll.pos,
            elbows: [doll.elbow(false), doll.elbow(true)],
            knees: [doll.knee(false), doll.knee(true)],
        }
    }
}

/// Points of the body; `rest` = standing in its rest pose, otherwise as posed.
/// `None` if the figure lacks one of the bones.
pub(crate) fn points(skeleton: &Skeleton, rest: bool, height: f32) -> Option<Points> {
    let mut out = [Vec3::ZERO; 12];
    for (point, bone) in out.iter_mut().zip(JOINT_BONES) {
        let node = skeleton.bone(bone)?;
        *point = if rest {
            skeleton.rest_at(node)
        } else {
            skeleton.at(node)
        };
    }
    let (neck, head) = (out[Joint::Neck.index()], &mut out[Joint::HeadTop.index()]);
    *head += (*head - neck).normalize_or(Vec3::Y) * HEAD_TOP * height;
    Some(out)
}

/// Rest length of upper and lower part of an arm or leg.
pub(crate) fn lengths(skeleton: &Skeleton, limb: [B; 3]) -> Option<Vec2> {
    let [a, b, c] = limb.map(|b| skeleton.bone(b).map(|n| skeleton.rest_at(n)));
    let (a, b, c) = (a?, b?, c?);
    Some(Vec2::new(a.distance(b), b.distance(c)))
}

/// Blends the bones from their present pose to that of `doll` by `weight`.
pub(crate) fn apply(
    skeleton: &mut Skeleton,
    doll: &DollPose,
    to_model: &Affine3A,
    rest: &Points,
    weight: f32,
) {
    let (Some(hips), Some(head)) = (skeleton.bone(B::Hips), skeleton.bone(B::Head)) else {
        return;
    };
    let hips_before = skeleton.locals[hips];
    let mut before = [None::<(NodeId, Quat)>; STIFF_BONES.len()];
    for (slot, bone) in before.iter_mut().zip(STIFF_BONES) {
        if let Some(node) = skeleton.bone(bone) {
            *slot = Some((node, skeleton.locals[node].rotation));
            skeleton.locals[node].rotation = skeleton.rest[node].rotation;
        }
    }
    let at = doll.pos.map(|p| to_model.transform_point3(p));
    let turn = Quat::from_mat3(&(frame_of(&at) * frame_of(rest).transpose())).normalize();
    skeleton.update();
    skeleton.set_turn(hips, turn * skeleton.rest_turns[hips]);
    skeleton.move_to(hips, at[Joint::Hips.index()]);
    let upright = turn * (rest[Joint::HeadTop.index()] - skeleton.rest_at(head));
    let head_to = at[Joint::HeadTop.index()] - skeleton.at(head);
    skeleton.rotate(head, bend(upright, head_to));
    let limbs = [
        (
            [B::RightUpperArm, B::RightLowerArm, B::RightHand],
            doll.elbows[0],
            Joint::RHand,
        ),
        (
            [B::LeftUpperArm, B::LeftLowerArm, B::LeftHand],
            doll.elbows[1],
            Joint::LHand,
        ),
        (
            [B::RightUpperLeg, B::RightLowerLeg, B::RightFoot],
            doll.knees[0],
            Joint::RFoot,
        ),
        (
            [B::LeftUpperLeg, B::LeftLowerLeg, B::LeftFoot],
            doll.knees[1],
            Joint::LFoot,
        ),
    ];
    for (bones, middle, tip) in limbs {
        if let [Some(a), Some(b), Some(c)] = bones.map(|b| skeleton.bone(b)) {
            aim(skeleton, a, b, to_model.transform_point3(middle));
            aim(skeleton, b, c, at[tip.index()]);
        }
    }
    if weight >= 1.0 {
        return;
    }
    for (node, rotation) in before.into_iter().flatten() {
        let local = &mut skeleton.locals[node].rotation;
        *local = rotation.slerp(*local, weight);
    }
    let local = &mut skeleton.locals[hips];
    local.translation = hips_before.translation.lerp(local.translation, weight);
    local.rotation = hips_before.rotation.slerp(local.rotation, weight);
    skeleton.update();
}

fn aim(skeleton: &mut Skeleton, bone: NodeId, child: NodeId, target: Vec3) {
    let from = skeleton.at(bone);
    let by = bend(skeleton.at(child) - from, target - from);
    skeleton.rotate(bone, by);
}

/// Shortest turn; exactly backwards it stays in the plane of the screen.
fn bend(from: Vec3, to: Vec3) -> Quat {
    if from.normalize_or_zero().dot(to.normalize_or_zero()) < -0.99999 {
        Quat::from_rotation_z(std::f32::consts::PI)
    } else {
        arc(from, to)
    }
}

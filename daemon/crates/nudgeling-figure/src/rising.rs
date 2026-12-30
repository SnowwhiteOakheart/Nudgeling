//! The way from lying down to sitting up, and back: every bone turns from where
//! it was in the world to where it belongs. So the legs stay on the ground
//! while the trunk comes up, whatever side the body lay on.

use glam::{Affine3A, Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::{lerp, smoothstep};
use crate::ik::{LEGS, solve_limb};
use crate::model::NodeId;
use crate::skeleton::Skeleton;

/// Seconds it takes.
pub(crate) const RISES_S: f32 = 1.0;
/// What must not sink into the ground on the way.
const LOW: [B; 7] = [
    B::Hips,
    B::LeftLowerLeg,
    B::RightLowerLeg,
    B::LeftFoot,
    B::RightFoot,
    B::LeftToes,
    B::RightToes,
];

/// The pose it comes from, seen from the ground below it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Rising {
    turns: Vec<(NodeId, Quat)>,
    /// As low as it may be now.
    floor: f32,
    /// Where its hips faced, from the ground.
    faced: Vec3,
    root: Affine3A,
    /// In its model space.
    hips: Vec3,
    /// Knees and ankles from the hips, right and left.
    legs: [Option<(Vec3, Vec3)>; 2],
    lowest: f32,
    /// When the legs move, as shares of the time.
    steps: (f32, f32),
    age: f32,
}

impl Rising {
    /// From the pose as it is now. `root`: from model space to the ground.
    pub(crate) fn begin(&mut self, skeleton: &Skeleton, root: &Affine3A, is_up: bool) {
        let Some(hips) = skeleton.bone(B::Hips) else {
            return;
        };
        let turned = Quat::from_mat3a(&root.matrix3).normalize();
        self.turns.clear();
        self.turns.extend(
            (B::ALL.iter())
                .filter_map(|bone| skeleton.bone(*bone))
                .map(|node| (node, turned * skeleton.turn(node))),
        );
        // Parents first.
        self.turns.sort_by_key(|(node, _)| depth(skeleton, *node));
        self.root = *root;
        self.hips = skeleton.at(hips);
        self.legs = legs(skeleton, root);
        self.lowest = lowest(skeleton, root);
        let ahead = turned * skeleton.turn(hips) * skeleton.rest_turns[hips].inverse() * Vec3::Z;
        self.faced = ahead;
        self.steps = if !is_up {
            (0.0, 0.8)
        } else if ahead.y < -0.5 {
            // Off its belly they have to come forward below it.
            (0.0, 1.0)
        } else {
            // They stay together below a skirt while the trunk is not up.
            (0.4, 1.0)
        };
        self.age = 0.0;
    }

    pub(crate) fn stop(&mut self) {
        self.turns.clear();
    }

    /// `root`: where the pose that is laid out belongs. Returns from where the
    /// skeleton is seen on the way.
    pub(crate) fn apply(
        &mut self,
        skeleton: &mut Skeleton,
        root: &Affine3A,
        delta: f32,
    ) -> Option<Affine3A> {
        let hips = skeleton.bone(B::Hips).filter(|_| !self.turns.is_empty())?;
        self.age += delta;
        let share = smoothstep(0.0, RISES_S, self.age);
        if share >= 1.0 {
            self.stop();
            return None;
        }
        let turned = Quat::from_mat3a(&root.matrix3).normalize();
        let floor = lerp(self.lowest, lowest(skeleton, root), share);
        let in_model = self.hips.lerp(skeleton.at(hips), share);
        let from = self.root.transform_point3(self.hips);
        let mut at = from.lerp(root.transform_point3(skeleton.at(hips)), share);
        let was_turned = Quat::from_mat3a(&self.root.matrix3).normalize();
        let seen = was_turned.slerp(turned, share);
        let to_model = seen.inverse();
        let turns: Vec<Quat> = (self.turns.iter())
            .map(|(node, from)| to_model * from.slerp(turned * skeleton.turn(*node), share))
            .collect();
        let faces = turned * skeleton.turn(hips) * skeleton.rest_turns[hips].inverse() * Vec3::Z;
        // On and off its belly it goes over its knees.
        let kneels = smoothstep(-0.3, -0.8, self.faced.y.min(faces.y));
        let legs = legs(skeleton, root);
        skeleton.move_to(hips, in_model);
        for ((node, _), turn) in self.turns.iter().zip(turns) {
            skeleton.set_turn(*node, turn);
        }
        let share = smoothstep(self.steps.0, self.steps.1, self.age / RISES_S);
        // Feet in the air come down behind it first, and go up last.
        let down_by = if self.faced.y < faces.y {
            smoothstep(0.0, 0.4, self.age / RISES_S)
        } else {
            1.0 - smoothstep(0.6, 1.0, self.age / RISES_S)
        };
        let ahead = skeleton.turn(hips) * skeleton.rest_turns[hips].inverse() * Vec3::Z;
        let across = skeleton.turn(hips) * skeleton.rest_turns[hips].inverse() * Vec3::X;
        // The feet go straight over the ground, the knees with them.
        for (i, bones) in LEGS.into_iter().enumerate() {
            let (Some(from), Some(to)) = (self.legs[i], legs[i]) else {
                continue;
            };
            let foot = skeleton
                .bone(bones[2])
                .map(|node| (node, skeleton.turn(node)));
            let mut ankle = from.1.lerp(to.1, share);
            // Knees bend to where the hips face, not wide open.
            let half = (std::f32::consts::PI * share).sin();
            let in_air = (from.1.y - from.0.y).max(to.1.y - to.0.y);
            let in_air = smoothstep(0.1, 0.2, in_air);
            // Aside, not in through the skirt, or low and together when it kneels.
            let down = to_model * Vec3::NEG_Y * kneels * lerp(0.5, 1.2, in_air) * half;
            let aside = if i == 1 { across } else { -across };
            let aside = aside * lerp(0.9, -0.3, kneels) * half;
            let bends = ahead * (0.02 + 0.3 * half) + down + aside;
            let knee = to_model * from.0.lerp(to.0, share) + bends;
            solve_limb(skeleton, bones, in_model + to_model * ankle, 1.0, knee);
            // Kneeling, the shins lie on the ground.
            if let Some(at) = skeleton.bone(bones[1]).filter(|_| in_air > 0.0) {
                let level = (seen * (skeleton.at(at) - in_model)).y;
                ankle.y = lerp(
                    ankle.y,
                    ankle.y.min(level + 0.08),
                    kneels * down_by * in_air,
                );
                solve_limb(skeleton, bones, in_model + to_model * ankle, 1.0, knee);
            }
            if let Some((node, turn)) = foot {
                skeleton.set_turn(node, turn);
            }
        }
        self.floor = floor;
        let seen_from = |at: Vec3| Affine3A::from_rotation_translation(seen, at - seen * in_model);
        at.y += (floor - lowest(skeleton, &seen_from(at))).max(0.0);
        Some(seen_from(at))
    }
}

impl Rising {
    /// Onto the ground again, up or down, after something else moved the legs a little.
    pub(crate) fn lift(&self, skeleton: &Skeleton, seen: &mut Affine3A) {
        let sinks = self.floor - lowest(skeleton, seen);
        let ends = smoothstep(0.75, 1.0, self.age / RISES_S);
        seen.translation.y += sinks * (1.0 - ends);
    }
}

fn legs(skeleton: &Skeleton, root: &Affine3A) -> [Option<(Vec3, Vec3)>; 2] {
    LEGS.map(|[_, knee, ankle]| {
        let hips = skeleton.at(skeleton.bone(B::Hips)?);
        let from_hips =
            |bone| Some(root.transform_vector3(skeleton.at(skeleton.bone(bone)?) - hips));
        Some((from_hips(knee)?, from_hips(ankle)?))
    })
}

fn depth(skeleton: &Skeleton, node: NodeId) -> usize {
    std::iter::successors(skeleton.parent(node), |n| skeleton.parent(*n)).count()
}

fn lowest(skeleton: &Skeleton, root: &Affine3A) -> f32 {
    LOW.iter()
        .filter_map(|bone| skeleton.bone(*bone))
        .map(|node| root.transform_point3(skeleton.at(node)).y)
        .fold(f32::MAX, f32::min)
}

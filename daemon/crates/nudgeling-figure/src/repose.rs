//! Lying flat on its belly and on its side: propped up on an elbow or curled
//! up to sleep. In model space, where the floor is in front of the body or
//! beside it; distances in body heights.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::lerp;
use crate::gesture::side;
use crate::ik::{ARMS, LEGS, aim_hand, solve_limb};
use crate::skeleton::Skeleton;

/// Middle of the hips above the floor.
pub(crate) const FRONT_AT: f32 = 0.075;
pub(crate) const SIDE_AT: f32 = 0.095;
/// How far the joints of an elbow, a wrist and an ankle stay above it.
const ELBOW: f32 = 0.022;
const WRIST: f32 = 0.022;
const ANKLE: f32 = 0.03;
/// Toes stretched out (radians).
const POINTED: f32 = 1.0;

/// On its side.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    /// The side it lies on: 1 = its left (+X), -1 = its right.
    pub(crate) down: f32,
    /// 0 = propped up on its elbow, 1 = curled up.
    pub(crate) curled: f32,
    /// The knees stay together.
    pub(crate) has_skirt: bool,
}

/// On its belly, the head on its hands and turned to `to_left`: 1 = its left,
/// -1 = its right.
pub(crate) fn lie_on_front(skeleton: &mut Skeleton, height: f32, to_left: f32, weight: f32) {
    skeleton.rotate_bone(B::Neck, Vec3::X, -0.2 * weight);
    skeleton.rotate_bone(B::Neck, Vec3::Y, 0.45 * to_left * weight);
    skeleton.rotate_bone(B::Head, Vec3::Y, 0.75 * to_left * weight);
    for is_left in [true, false] {
        let bones = LEGS[usize::from(is_left)];
        let ankle = Vec3::new(side(is_left) * 0.055, 0.0, FRONT_AT - 0.045) * height;
        if let Some(foot) = skeleton.bone(bones[2]) {
            let ankle = ankle.with_y(skeleton.rest_at(foot).y);
            solve_limb(skeleton, bones, ankle, weight, Vec3::Z);
            let turn = Quat::from_rotation_x(POINTED + 0.35) * skeleton.rest_turns[foot];
            skeleton.set_turn(foot, skeleton.turn(foot).slerp(turn, weight));
        }
    }
}

/// The hands below its cheek, one on the other.
pub(crate) fn hands_on_front(skeleton: &mut Skeleton, height: f32, weight: f32) {
    let Some(head) = skeleton.bone(B::Head).map(|node| skeleton.at(node)) else {
        return;
    };
    for is_left in [true, false] {
        let out = side(is_left);
        let over = if is_left { 0.022 } else { 0.0 };
        let floor = FRONT_AT - WRIST * 0.6 - over;
        let at = Vec3::new(
            out * 0.035 * height,
            head.y + 0.035 * height,
            floor * height,
        );
        let pole = Vec3::new(out, 0.15, -0.35);
        solve_limb(skeleton, ARMS[usize::from(is_left)], at, weight, pole);
        let fingers = Vec3::new(-out, 0.25, 0.0).normalize();
        aim_hand(skeleton, is_left, fingers, Vec3::Z, weight);
    }
}

impl Side {
    /// From a body that stands and faces `yaw` to one that lies there and
    /// faces the user, or `is_away` from them.
    pub(crate) fn turn(self, yaw: f32, is_away: bool) -> Quat {
        let to = if is_away { PI } else { 0.0 };
        Quat::from_rotation_y(to - yaw) * Quat::from_rotation_z(-self.down * FRAC_PI_2)
    }

    /// So far to the side is what is `up` above the floor.
    fn above(self, up: f32) -> f32 {
        self.down * (SIDE_AT - up)
    }

    /// Trunk and legs.
    pub(crate) fn lay(self, skeleton: &mut Skeleton, height: f32, weight: f32) {
        self.raise_chest(skeleton, height, weight);
        let mix = |propped: f32, curled: f32| lerp(propped, curled, self.curled);
        skeleton.rotate_bone(B::Neck, Vec3::Z, self.down * mix(0.12, 0.0) * weight);
        skeleton.rotate_bone(B::Neck, Vec3::X, mix(0.0, 0.2) * weight);
        let Some(hips) = skeleton.bone(B::Hips).map(|node| skeleton.at(node)) else {
            return;
        };
        for is_left in [true, false] {
            let bones = LEGS[usize::from(is_left)];
            let is_down = (side(is_left) > 0.0) == (self.down > 0.0);
            // Below the hips: how high, how far down the body, how far ahead.
            let (propped, knee, toes) = if self.has_skirt {
                // The thighs stay in line with the body, or they would push the
                // skirt up.
                let over = if is_down { 0.0 } else { 0.045 };
                let at = Vec3::new(ANKLE + over, 0.46, -0.09 - over);
                (at, Vec3::Z, POINTED)
            } else if is_down {
                (Vec3::new(ANKLE, 0.465, 0.0), Vec3::Z, POINTED)
            } else {
                // The knee is up, the foot stands before the other leg.
                let knee = Vec3::new(-self.down, 0.1, 0.35);
                (Vec3::new(ANKLE + 0.032, 0.27, 0.085), knee, 0.0)
            };
            let curled = match (is_down, self.has_skirt) {
                (true, false) => Vec3::new(ANKLE, 0.33, -0.05),
                (false, false) => Vec3::new(ANKLE + 0.05, 0.36, 0.0),
                (true, true) => Vec3::new(ANKLE, 0.39, -0.21),
                (false, true) => Vec3::new(ANKLE + 0.05, 0.41, -0.18),
            };
            let at = propped.lerp(curled, self.curled);
            let ankle = Vec3::new(
                self.above(at.x) * height,
                hips.y - at.y * height,
                hips.z + at.z * height,
            );
            // Its weight pulls the upper knee down.
            let sinks = Vec3::new(self.down * if is_down { 0.0 } else { 0.12 }, 0.0, 1.0);
            let pole = knee.lerp(sinks, self.curled);
            solve_limb(skeleton, bones, ankle, weight, pole);
            let Some(foot) = skeleton.bone(bones[2]) else {
                continue;
            };
            let stretched = Quat::from_rotation_x(lerp(toes, 0.75, self.curled));
            let turn = if is_down || self.has_skirt {
                stretched
            } else {
                // The sole on the floor, the toes away from the body.
                let stands = Quat::from_rotation_z(self.down * FRAC_PI_2)
                    * Quat::from_rotation_y(self.down * 1.1);
                stands.slerp(stretched, self.curled)
            };
            let turn = turn * skeleton.rest_turns[foot];
            skeleton.set_turn(foot, skeleton.turn(foot).slerp(turn, weight));
        }
    }

    /// Where the hand is that carries the head, and the elbow below it on the
    /// floor. `None` if the shoulder is too far up for that.
    fn props(self, skeleton: &Skeleton, height: f32) -> Option<(Vec3, Vec3)> {
        let [upper, lower, _] = ARMS[usize::from(self.down > 0.0)];
        let (upper, lower) = (skeleton.bone(upper)?, skeleton.bone(lower)?);
        let head = skeleton.bone(B::Head)?;
        let shoulder = skeleton.at(upper);
        let length = skeleton.rest_at(upper).distance(skeleton.rest_at(lower));
        let turn = skeleton.turn(head) * skeleton.rest_turns[head].inverse();
        let cheek = Vec3::new(self.down * 0.062, 0.0, 0.012) * height;
        let wrist = skeleton.at(head) + turn * cheek;
        let x = self.above(ELBOW) * height;
        let ahead = 0.02 * height;
        let along = length * length - (x - shoulder.x).powi(2) - ahead * ahead;
        let elbow = Vec3::new(x, shoulder.y + along.max(0.0).sqrt(), shoulder.z + ahead);
        (along > 0.0).then_some((wrist, elbow))
    }

    /// Bends the trunk up until the forearm fits between floor and head.
    fn raise_chest(self, skeleton: &mut Skeleton, height: f32, weight: f32) {
        const SHARES: [(B, f32); 2] = [(B::Spine, 0.55), (B::Chest, 0.45)];
        const MOST: f32 = 1.05;
        const STEPS: u8 = 21;
        const CURLED: f32 = 0.04;
        let [_, lower, hand] = ARMS[usize::from(self.down > 0.0)];
        let (Some(lower), Some(hand)) = (skeleton.bone(lower), skeleton.bone(hand)) else {
            return;
        };
        let forearm = skeleton.rest_at(lower).distance(skeleton.rest_at(hand));
        let bend = |s: &mut Skeleton, angle: f32| {
            for (bone, share) in SHARES {
                s.rotate_bone(bone, Vec3::Z, self.down * angle * share);
            }
        };
        let step = MOST / f32::from(STEPS);
        let gap = |s: &Skeleton| {
            self.props(s, height)
                .map(|(wrist, elbow)| wrist.distance(elbow) - forearm)
        };
        let mut angle = 0.0;
        let mut before = gap(skeleton);
        while angle < MOST && self.curled < 1.0 {
            bend(skeleton, step);
            angle += step;
            let now = gap(skeleton);
            // Lying low the head is below the hand; it only counts on its way up.
            match (before, now) {
                (Some(was), Some(is)) if was < 0.0 && is >= 0.0 => {
                    let too_far = step * is / (is - was).max(1e-6);
                    bend(skeleton, -too_far);
                    angle -= too_far;
                    break;
                }
                (Some(_), None) => break,
                _ => before = now,
            }
        }
        bend(skeleton, lerp(angle, CURLED, self.curled) * weight - angle);
    }

    /// One hand carries the head and the other one is on the floor, or both are
    /// below the cheek.
    pub(crate) fn hands(self, skeleton: &mut Skeleton, height: f32, weight: f32) {
        let (Some(head), Some(chest)) = (skeleton.bone(B::Head), skeleton.bone(B::Chest)) else {
            return;
        };
        let turn = skeleton.turn(head) * skeleton.rest_turns[head].inverse();
        let (head, chest) = (skeleton.at(head), skeleton.at(chest));
        let up = Vec3::X * -self.down;
        let mix = |propped: Vec3, curled: Vec3| propped.lerp(curled, self.curled);
        let below = |up: f32, along: f32, ahead: f32| {
            Vec3::new(self.above(up) * height, head.y, head.z)
                + Vec3::new(0.0, along, ahead) * height
        };
        for is_left in [true, false] {
            let arm = ARMS[usize::from(is_left)];
            let is_down = (side(is_left) > 0.0) == (self.down > 0.0);
            let (at, pole, fingers, palm) = if is_down {
                let shoulder = skeleton
                    .bone(arm[0])
                    .map_or(chest, |node| skeleton.at(node));
                let (wrist, elbow) = self
                    .props(skeleton, height)
                    .unwrap_or((head, shoulder - up));
                (
                    mix(wrist, below(WRIST, 0.0, 0.05)),
                    mix(
                        (elbow - shoulder).normalize_or(-up),
                        Vec3::new(self.down * -0.12, -0.3, 1.0),
                    ),
                    mix(turn * Vec3::new(0.0, 1.0, -0.35), Vec3::new(0.0, 1.0, -0.6)),
                    mix(turn * up, up),
                )
            } else {
                let floor = Vec3::new(
                    self.above(WRIST) * height,
                    chest.y - 0.03 * height,
                    chest.z + 0.17 * height,
                );
                (
                    mix(floor, below(WRIST + 0.012, -0.055, 0.11)),
                    mix(
                        Vec3::new(-self.down, -0.7, 0.2),
                        Vec3::new(self.down * 0.3, -0.7, 0.8),
                    ),
                    mix(Vec3::new(0.0, 0.7, 0.6), Vec3::new(0.0, 1.0, -0.3)),
                    -up,
                )
            };
            solve_limb(skeleton, arm, at, weight, pole);
            let fingers = fingers.normalize_or(Vec3::Y);
            aim_hand(skeleton, is_left, fingers, palm.normalize_or(up), weight);
        }
    }
}

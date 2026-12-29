//! Yoga: some poses, one after the other, each held for a few breaths. In model
//! space, distances in body heights.

use glam::{Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::{lerp, smoothstep};
use crate::gesture::side;
use crate::ik::{ARMS, LEGS, aim_hand, solve_limb};
use crate::skeleton::Skeleton;

/// Seconds for one pose, and how many of them it takes to get there.
const LASTS_S: f32 = 7.0;
const TAKES_S: f32 = 1.8;

/// Where everything is; left first.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asana {
    /// The hips from where they are while it stands.
    hips: Vec3,
    /// The trunk bends forward (radians).
    bend: f32,
    /// Ankles above the ground of the feet, from where they stand.
    feet: [Vec3; 2],
    knees: [Vec3; 2],
    hands: [Vec3; 2],
    elbows: [Vec3; 2],
    fingers: [Vec3; 2],
    palms: [Vec3; 2],
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The same on both sides.
const fn both(at: Vec3) -> [Vec3; 2] {
    [at, v(-at.x, at.y, at.z)]
}

/// Palms together in front of the chest.
const GREETING: Asana = Asana {
    hips: Vec3::ZERO,
    bend: 0.0,
    feet: [Vec3::ZERO; 2],
    knees: [Vec3::Z; 2],
    hands: both(v(0.014, 0.71, 0.13)),
    elbows: both(v(1.0, -0.5, 0.0)),
    fingers: both(v(0.0, 1.0, 0.15)),
    palms: both(v(-1.0, 0.0, 0.0)),
};

/// Palms together high above the head.
const UPWARDS: Asana = Asana {
    hands: both(v(0.014, 1.17, 0.02)),
    elbows: both(v(1.0, 0.1, 0.2)),
    fingers: both(v(0.0, 1.0, 0.0)),
    ..GREETING
};

/// Bends down until its hands are at its feet.
const FORWARD_BEND: Asana = Asana {
    hips: v(0.0, -0.01, -0.07),
    bend: 1.75,
    hands: both(v(0.075, 0.13, 0.12)),
    elbows: both(v(1.0, 0.0, 0.3)),
    fingers: both(v(0.0, -1.0, 0.2)),
    palms: both(v(0.0, 0.0, -1.0)),
    ..GREETING
};

/// The warrior: a wide step, the left knee bent, the arms stretched out.
const WARRIOR: Asana = Asana {
    hips: v(0.05, -0.105, 0.0),
    bend: 0.0,
    feet: [v(0.21, 0.0, 0.0), v(-0.2, 0.0, 0.0)],
    knees: [v(0.9, 0.0, 0.6), v(-0.2, 0.0, 1.0)],
    hands: [v(0.5, 0.71, 0.0), v(-0.4, 0.71, 0.0)],
    elbows: both(v(0.0, -1.0, -0.2)),
    fingers: both(v(1.0, 0.0, 0.0)),
    palms: both(v(0.0, -1.0, 0.0)),
};

/// The tree: on the right leg, the left foot against its thigh.
const TREE: Asana = Asana {
    hips: v(-0.035, 0.0, 0.0),
    feet: [v(-0.055, 0.25, 0.035), v(0.0, 0.0, 0.0)],
    knees: [v(1.0, 0.1, 0.25), Vec3::Z],
    ..UPWARDS
};

const ALL: [Asana; 8] = [
    GREETING,
    UPWARDS,
    FORWARD_BEND,
    WARRIOR,
    TREE,
    GREETING,
    WARRIOR.mirrored(),
    TREE.mirrored(),
];

/// What it does `time` seconds after it began.
pub(crate) fn at(time: f32) -> Asana {
    let beat = (time / LASTS_S).max(0.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let index = beat as usize;
    let since = beat.fract() * LASTS_S;
    let now = ALL[index % ALL.len()];
    if index == 0 {
        return now;
    }
    let before = ALL[(index - 1) % ALL.len()];
    before.toward(&now, smoothstep(0.0, TAKES_S, since))
}

impl Asana {
    const fn mirrored(self) -> Self {
        const fn swap([left, right]: [Vec3; 2]) -> [Vec3; 2] {
            [v(-right.x, right.y, right.z), v(-left.x, left.y, left.z)]
        }
        Self {
            hips: v(-self.hips.x, self.hips.y, self.hips.z),
            bend: self.bend,
            feet: swap(self.feet),
            knees: swap(self.knees),
            hands: swap(self.hands),
            elbows: swap(self.elbows),
            fingers: swap(self.fingers),
            palms: swap(self.palms),
        }
    }

    fn toward(&self, to: &Self, share: f32) -> Self {
        let mix = |a: [Vec3; 2], b: [Vec3; 2]| [a[0].lerp(b[0], share), a[1].lerp(b[1], share)];
        let mut hands = mix(self.hands, to.hands);
        // Around the body and not through it.
        let way = (self.hands[0].distance(to.hands[0]) * 0.35).min(0.16);
        let arc = 4.0 * share * (1.0 - share) * way;
        hands[0].x += arc;
        hands[1].x -= arc;
        Self {
            hips: self.hips.lerp(to.hips, share),
            bend: lerp(self.bend, to.bend, share),
            feet: mix(self.feet, to.feet),
            knees: mix(self.knees, to.knees),
            hands,
            elbows: mix(self.elbows, to.elbows),
            fingers: mix(self.fingers, to.fingers),
            palms: mix(self.palms, to.palms),
        }
    }

    /// Trunk and legs.
    pub(crate) fn stand(&self, skeleton: &mut Skeleton, height: f32, weight: f32) {
        let Some(hips) = skeleton.bone(B::Hips) else {
            return;
        };
        let to = skeleton.rest_at(hips) + self.hips * height;
        skeleton.move_to(hips, skeleton.at(hips).lerp(to, weight));
        let bend = self.bend * weight;
        skeleton.rotate(hips, Quat::from_rotation_x(bend * 0.62));
        skeleton.rotate_bone(B::Spine, Vec3::X, bend * 0.2);
        skeleton.rotate_bone(B::Chest, Vec3::X, bend * 0.18);
        for is_left in [true, false] {
            let i = usize::from(!is_left);
            let bones = LEGS[usize::from(is_left)];
            let Some(foot) = skeleton.bone(bones[2]) else {
                continue;
            };
            let ankle = skeleton.rest_at(foot) + self.feet[i] * height;
            solve_limb(skeleton, bones, ankle, weight, self.knees[i]);
            // In the air the toes hang down, on a bent leg they point to its knee.
            let up = (self.feet[i].y / 0.2).clamp(0.0, 1.0);
            let out = side(is_left);
            let turned = Quat::from_rotation_y(self.knees[i].x * 0.9 * (1.0 - up))
                * Quat::from_rotation_z(-out * 0.5 * up)
                * Quat::from_rotation_x(0.9 * up);
            let turn = turned * skeleton.rest_turns[foot];
            skeleton.set_turn(foot, skeleton.turn(foot).slerp(turn, weight));
        }
    }

    /// The arms.
    pub(crate) fn reach(&self, skeleton: &mut Skeleton, height: f32, weight: f32) {
        for is_left in [true, false] {
            let i = usize::from(!is_left);
            let arm = ARMS[usize::from(is_left)];
            solve_limb(
                skeleton,
                arm,
                self.hands[i] * height,
                weight,
                self.elbows[i],
            );
            let fingers = self.fingers[i].normalize_or(Vec3::Y);
            let palm = self.palms[i].normalize_or(Vec3::NEG_Y);
            aim_hand(skeleton, is_left, fingers, palm, weight);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_through_all_poses_without_a_jump() {
        let mut before = at(0.0);
        let (mut widest, mut highest) = (0.0f32, 0.0f32);
        for frame in 1..6000u16 {
            let now = at(f32::from(frame) / 60.0);
            for i in 0..2 {
                assert!(now.hands[i].distance(before.hands[i]) < 0.04);
                assert!(now.feet[i].distance(before.feet[i]) < 0.02);
                assert!(now.feet[i].y >= 0.0, "not through the floor");
            }
            widest = widest.max(now.feet[0].x - now.feet[1].x);
            highest = highest.max(now.feet[1].y);
            before = now;
        }
        assert!(widest > 0.4 && highest > 0.2, "{widest} {highest}");
    }
}

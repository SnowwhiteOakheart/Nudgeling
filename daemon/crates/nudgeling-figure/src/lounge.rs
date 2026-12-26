//! Relaxed poses: sitting on the floor with its back against something,
//! leaning beside it and lying on its belly on an edge. Laid over the idle
//! clip, all in model space; distances in body heights.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::{move_toward, smoothstep};
use crate::gesture::{crossed_arm, side};
use crate::ik::{ARMS, LEGS, aim_hand, solve_limb, yaw_pitch};
use crate::rig::{Aabb, BodyState};
use crate::skeleton::Skeleton;

/// Seconds to get into a pose and out of it.
const TAKES_S: f32 = 0.7;
/// Middle of the hips above the ground.
const SITS_AT: f32 = 0.085;
const LIES_AT: f32 = 0.062;
/// Its back is against the wall this far behind the hips.
pub const BACK: f32 = 0.11;
/// Its shoulder touches the wall there: beside the feet, and above them.
pub const SHOULDER: (f32, f32) = (0.115, 0.79);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lounging {
    /// Sits on the floor, one leg stretched, one drawn up. What it leans on is
    /// behind it.
    Floor,
    /// Stands with crossed arms and ankles; `true`: leans to its left.
    Beside(bool),
    /// Lies on its belly, the chin in its hands.
    Belly,
}

impl Lounging {
    pub(crate) const fn of(state: BodyState) -> Option<Self> {
        match state {
            BodyState::SitOnFloor => Some(Self::Floor),
            BodyState::LeanLeft => Some(Self::Beside(true)),
            BodyState::LeanRight => Some(Self::Beside(false)),
            BodyState::LieOnBelly => Some(Self::Belly),
            _ => None,
        }
    }
}

/// How far it is in which pose.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Lounge {
    pose: Option<Lounging>,
    share: f32,
    time: f32,
    /// Seen from its other side: the leg farther away is the one drawn up.
    is_mirrored: bool,
}

impl Lounge {
    /// `ahead`: where it faces, positive to the right.
    pub(crate) fn update(&mut self, wanted: Option<Lounging>, ahead: f32, delta: f32) {
        self.time = (self.time + delta) % (PI * 2000.0);
        let is_in = wanted == self.pose;
        let goal = if is_in && wanted.is_some() { 1.0 } else { 0.0 };
        self.share = move_toward(self.share, goal, delta / TAKES_S);
        if self.share <= 0.0 && !is_in {
            self.pose = wanted;
            self.is_mirrored = ahead > 0.0;
        }
    }

    /// The pose and how much it counts.
    fn now(&self) -> Option<(Lounging, f32)> {
        let weight = smoothstep(0.0, 1.0, self.share);
        self.pose.map(|p| (p, weight)).filter(|(_, w)| *w > 0.001)
    }

    /// How far its skirt lies as on a seat.
    pub(crate) fn seated(&self) -> f32 {
        match self.now() {
            Some((Lounging::Floor, weight)) => weight,
            _ => 0.0,
        }
    }

    /// Turns the whole figure over: on its belly, the head ahead.
    pub(crate) fn root(&self, hips: f32, height: f32) -> Affine3A {
        let Some((Lounging::Belly, weight)) = self.now() else {
            return Affine3A::IDENTITY;
        };
        Affine3A::from_translation(Vec3::Y * LIES_AT * height * weight)
            * Affine3A::from_rotation_x(FRAC_PI_2 * weight)
            * Affine3A::from_translation(-Vec3::Y * hips * weight)
    }

    /// Its box around the feet if it is not as tall as usual. `ahead`: where
    /// it faces, `-1.0..=1.0` to the right.
    pub(crate) fn bounds(&self, height: f32, ahead: f32) -> Option<Aabb> {
        let (pose, _) = self.now().filter(|(_, weight)| *weight > 0.5)?;
        let (behind, before, up) = match pose {
            Lounging::Floor => (0.16, 0.5, 0.56),
            Lounging::Belly => (0.36, 0.5, 0.4),
            Lounging::Beside(_) => return None,
        };
        let side: f32 = if ahead < 0.0 { -1.0 } else { 1.0 };
        let (a, b) = (-behind * side, before * side);
        Some(Aabb {
            min: Vec3::new(a.min(b), 0.0, -0.1) * height,
            max: Vec3::new(a.max(b), up, 0.1) * height,
        })
    }

    /// Trunk and legs.
    pub(crate) fn lay(&self, skeleton: &mut Skeleton, height: f32) {
        let Some((pose, weight)) = self.now() else {
            return;
        };
        match pose {
            Lounging::Floor => sit_down(skeleton, height, self.is_mirrored, weight),
            Lounging::Beside(is_left) => cross_ankles(skeleton, height, is_left, weight),
            Lounging::Belly => {
                skeleton.rotate_bone(B::Hips, Vec3::X, -0.12 * weight);
                skeleton.rotate_bone(B::Spine, Vec3::X, -0.3 * weight);
                skeleton.rotate_bone(B::Chest, Vec3::X, -0.26 * weight);
                skeleton.rotate_bone(B::Neck, Vec3::X, -0.3 * weight);
                for (is_left, phase) in [(true, 0.0), (false, 2.5)] {
                    let [upper, lower, _] = LEGS[usize::from(is_left)];
                    let swing = (self.time * 1.9 + phase).sin();
                    skeleton.rotate_bone(upper, Vec3::X, 0.12 * weight);
                    skeleton.rotate_bone(lower, Vec3::X, (1.55 + 0.38 * swing) * weight);
                }
            }
        }
    }

    /// Hands that nothing else needs.
    pub(crate) fn hands(&self, skeleton: &mut Skeleton, height: f32) {
        let Some((pose, weight)) = self.now() else {
            return;
        };
        let bone = |s: &Skeleton, bone| s.bone(bone).map(|node| s.at(node));
        for is_left in [true, false] {
            let out = side(is_left);
            let arm = ARMS[usize::from(is_left)];
            match pose {
                Lounging::Floor => {
                    // One on the knee that is up, one on the other thigh.
                    let [upper, knee, _] = LEGS[usize::from(is_left)];
                    let (Some(upper), Some(knee)) = (bone(skeleton, upper), bone(skeleton, knee))
                    else {
                        continue;
                    };
                    let on = if is_left != self.is_mirrored {
                        upper.lerp(knee, 0.62) + Vec3::Y * 0.058 * height
                    } else {
                        knee + Vec3::new(0.0, 0.045, -0.02) * height
                    };
                    let pole = Vec3::new(out * 0.8, -0.5, -0.6);
                    solve_limb(skeleton, arm, on, weight, pole);
                    let fingers = Vec3::new(-out * 0.25, -0.35, 1.0).normalize();
                    aim_hand(skeleton, is_left, fingers, Vec3::NEG_Y, weight * 0.8);
                }
                Lounging::Beside(_) => {
                    let Some(hips) = bone(skeleton, B::Hips) else {
                        continue;
                    };
                    let target = crossed_arm(is_left, hips, height);
                    let pole = Vec3::new(out, -0.6, 0.2);
                    solve_limb(skeleton, arm, target, weight, pole);
                }
                Lounging::Belly => {
                    let Some(head) = skeleton.bone(B::Head) else {
                        continue;
                    };
                    let head = skeleton.globals[head];
                    let turn = skeleton.bone(B::Head).map_or(Quat::IDENTITY, |node| {
                        skeleton.turn(node) * skeleton.rest_turns[node].inverse()
                    });
                    // Below the jaw, wherever the head is turned.
                    let jaw = Vec3::new(out * 0.034, -0.022, 0.03) * height;
                    let at = Vec3::from(head.translation) + turn * jaw;
                    // The elbows rest on the edge in front of it.
                    let pole = Vec3::new(out * 0.25, 0.25, 1.0);
                    solve_limb(skeleton, arm, at, weight, pole);
                    let fingers = turn * Vec3::new(out * 0.3, 1.0, -0.25).normalize();
                    let palm = turn * Vec3::new(-out, 0.35, -0.3).normalize();
                    aim_hand(skeleton, is_left, fingers, palm, weight);
                }
            }
        }
    }

    /// On its belly the usual way to look does not work: the face is raised
    /// from there. Yaw and pitch for the eyes, as from `Ik::look`.
    pub(crate) fn look(
        &self,
        skeleton: &mut Skeleton,
        target: Vec3,
        gaze: f32,
    ) -> Option<(f32, f32)> {
        /// So far it turns its head.
        const MOST: f32 = 0.85;
        let (Lounging::Belly, weight) = self.now()? else {
            return None;
        };
        let head = skeleton.bone(B::Head)?;
        let ahead = Quat::from_rotation_x(-FRAC_PI_2 * 0.9);
        let want = (target - skeleton.at(head)).normalize_or(ahead * Vec3::Z);
        let from = ahead * Vec3::Z;
        let angle = (from.angle_between(want) * 0.85).min(MOST) * gaze;
        let turned = from
            .cross(want)
            .try_normalize()
            .map_or(ahead, |axis| Quat::from_axis_angle(axis, angle) * ahead);
        let wanted = turned * skeleton.rest_turns[head];
        skeleton.set_turn(head, skeleton.turn(head).slerp(wanted, weight));
        let (yaw, pitch) = yaw_pitch(turned.inverse() * want);
        Some((yaw * gaze, pitch * gaze))
    }
}

fn sit_down(skeleton: &mut Skeleton, height: f32, is_mirrored: bool, weight: f32) {
    let Some(hips) = skeleton.bone(B::Hips) else {
        return;
    };
    let at = skeleton.at(hips);
    let down = Vec3::new(0.0, SITS_AT * height, 0.0);
    skeleton.move_to(hips, at.lerp(down, weight));
    skeleton.rotate(hips, Quat::from_rotation_x(-0.2 * weight));
    skeleton.rotate_bone(B::Chest, Vec3::X, 0.12 * weight);
    for is_left in [true, false] {
        let out = side(is_left);
        let bones = LEGS[usize::from(is_left)];
        let (ankle, toes) = if is_left != is_mirrored {
            (Vec3::new(out * 0.05, 0.035, 0.5), -1.15)
        } else {
            (Vec3::new(out * 0.055, 0.045, 0.27), 0.0)
        };
        let pole = Vec3::new(out * 0.12, 1.0, 0.1);
        solve_limb(skeleton, bones, ankle * height, weight, pole);
        if let Some(foot) = skeleton.bone(bones[2]) {
            let flat = Quat::from_rotation_x(toes) * skeleton.rest_turns[foot];
            skeleton.set_turn(foot, skeleton.turn(foot).slerp(flat, weight));
        }
    }
}

/// The foot away from the wall goes across the other one and stands on its toes.
fn cross_ankles(skeleton: &mut Skeleton, height: f32, is_left: bool, weight: f32) {
    let crosses = !is_left;
    let bones = LEGS[usize::from(crosses)];
    let Some(foot) = skeleton.bone(bones[2]) else {
        return;
    };
    let rest = skeleton.rest_at(foot);
    let out = side(is_left);
    let at = Vec3::new(out * 0.12, rest.y / height + 0.03, 0.05) * height;
    solve_limb(skeleton, bones, at, weight, Vec3::new(out * 0.3, 0.2, 1.0));
    let turn = Quat::from_rotation_x(0.6) * skeleton.rest_turns[foot];
    skeleton.set_turn(foot, skeleton.turn(foot).slerp(turn, weight));
}

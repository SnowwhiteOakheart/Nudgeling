//! Somebody pulls at one hand or foot: it goes along, and the rest of the body
//! stays where it is and gives way a little.

use glam::{Affine3A, Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::smoothstep;
use crate::fingers::{self, Fingers};
use crate::gesture::side;
use crate::ik::{ARMS, LEGS, bend_leg, solve_limb};
use crate::ragdoll::Joint;
use crate::skeleton::Skeleton;

/// The elbow goes down, out and back (left arm).
const ELBOW: Vec3 = Vec3::new(0.7, -0.6, -0.8);
/// The knee goes ahead and a little out (left leg).
const KNEE: Vec3 = Vec3::new(0.25, 0.1, 1.0);
/// An arm is pulled out, or a leg is up, from and to this share of its length.
const PULLED: (f32, f32) = (0.8, 1.25);
/// How far a foot can be lifted (share of the leg).
const FOOT_HIGHEST: f32 = 0.62;
/// How close a hand may come to the middle of the body, and how far it stays
/// in front of it there (body heights).
const BODY: (f32, f32) = (0.1, 0.17);

/// Half as wide its lap is, and how high above the hips a hand stays there.
const LAP: (f32, f32) = (0.1, 0.07);

/// What is pulled where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pull {
    /// A hand or a foot; anything else is ignored.
    pub limb: Joint,
    /// Wrist or ankle, world space.
    pub at: Vec3,
    /// From there to the eye of the viewer, world space.
    pub to_eye: Vec3,
    /// How much of it, `0.0..=1.0`.
    pub weight: f32,
    /// It sits with its legs hanging: hips and the other leg stay.
    pub is_seated: bool,
}

impl Pull {
    /// Whether it is a hand, and a left one.
    const fn what(&self) -> Option<(bool, bool)> {
        Some(match self.limb {
            Joint::LHand => (true, true),
            Joint::RHand => (true, false),
            Joint::LFoot => (false, true),
            Joint::RFoot => (false, false),
            _ => return None,
        })
    }

    /// What moves along this stays where it is on the screen.
    fn eyeward(&self, to_model: &Affine3A) -> Vec3 {
        to_model
            .transform_vector3(self.to_eye)
            .normalize_or(Vec3::Z)
    }

    /// Hips, legs and back, before the arms move.
    pub(crate) fn body(&self, skeleton: &mut Skeleton, to_model: &Affine3A, height: f32) {
        let at = to_model.transform_point3(self.at);
        match self.what() {
            Some((true, is_left)) => self.lean(skeleton, is_left, at, height),
            // Its turn comes later.
            Some((false, _)) if self.is_seated => {}
            Some((false, is_left)) => self.lift_foot(skeleton, is_left, at, height),
            None => {}
        }
    }

    /// The arms, once everything else is where it belongs.
    pub(crate) fn arms(
        &self,
        skeleton: &mut Skeleton,
        to_model: &Affine3A,
        height: f32,
        fingers: &Fingers,
    ) {
        let at = to_model.transform_point3(self.at);
        let Some((is_hand, is_left)) = self.what() else {
            return;
        };
        if !is_hand && self.is_seated {
            return;
        }
        if !is_hand {
            let up = self.lifted(skeleton, is_left, height);
            for arm in [true, false] {
                spread(skeleton, arm, 0.55 * up);
            }
            return;
        }
        let bones = ARMS[usize::from(is_left)];
        let [Some(upper), Some(lower), Some(hand)] = bones.map(|b| skeleton.bone(b)) else {
            return;
        };
        let stretched = self.stretched(skeleton, is_left, at);
        spread(skeleton, !is_left, 0.2 * stretched);
        let from = skeleton.at(upper);
        let length =
            from.distance(skeleton.at(lower)) + skeleton.at(lower).distance(skeleton.at(hand));
        let mut to = at;
        // Not through the body, but around its front.
        let middle = skeleton
            .bone(B::Hips)
            .map_or(0.0, |hips| skeleton.at(hips).x);
        let before = smoothstep(BODY.0 * 2.0, BODY.0, (to.x - middle).abs() / height);
        let front = from.z + BODY.1 * height * before - (1.0 - before) * height;
        let to_eye = self.eyeward(to_model);
        to += to_eye * ((front - to.z).max(0.0) / to_eye.z.max(0.5));
        if self.is_seated {
            // Nor through its thighs.
            let lap = skeleton
                .bone(B::Hips)
                .map_or(f32::MIN, |hips| skeleton.at(hips).y);
            let above = smoothstep(LAP.0 * 1.6, LAP.0, (to.x - middle).abs() / height);
            to.y =
                to.y.max(lap + LAP.1 * height * above - (1.0 - above) * height);
        }
        // Folded up the elbow still has room.
        let way = to - from;
        to = from + way.normalize_or(Vec3::NEG_Y) * way.length().max(length * 0.35);
        let pole = ELBOW * Vec3::new(side(is_left), 1.0, 1.0);
        solve_limb(skeleton, bones, to, self.weight, pole);
        fingers.apply(skeleton, is_left, &fingers::SOFT, self.weight);
    }

    /// How far the arm is pulled out, `0.0..=1.0`.
    fn stretched(&self, skeleton: &Skeleton, is_left: bool, at: Vec3) -> f32 {
        let [Some(upper), Some(lower), Some(hand)] =
            ARMS[usize::from(is_left)].map(|b| skeleton.bone(b))
        else {
            return 0.0;
        };
        let elbow = skeleton.at(lower);
        let length = skeleton.at(upper).distance(elbow) + elbow.distance(skeleton.at(hand));
        let far = at.distance(skeleton.at(upper)) / length.max(0.01);
        smoothstep(PULLED.0, PULLED.1, far) * self.weight
    }

    /// The upper body follows the arm, the feet stay.
    fn lean(&self, skeleton: &mut Skeleton, is_left: bool, at: Vec3, height: f32) {
        let (Some(shoulder), Some(hips)) = (
            skeleton.bone(ARMS[usize::from(is_left)][0]),
            skeleton.bone(B::Hips),
        ) else {
            return;
        };
        let far = self.stretched(skeleton, is_left, at);
        let way = (at - skeleton.at(shoulder)).normalize_or(Vec3::ZERO);
        let feet = [true, false].map(|is_left| {
            let foot = skeleton.bone(LEGS[usize::from(is_left)][2])?;
            Some((is_left, foot, skeleton.at(foot), skeleton.turn(foot)))
        });
        let from = skeleton.at(hips);
        let shift = Vec3::new(way.x * 0.03, -0.006, way.z * 0.015) * height * far;
        if !self.is_seated {
            skeleton.move_to(hips, from + shift);
        }
        for (is_left, foot, at, turn) in feet.into_iter().flatten().filter(|_| !self.is_seated) {
            bend_leg(skeleton, is_left, at);
            skeleton.set_turn(foot, turn);
        }
        skeleton.rotate_bone(B::Spine, Vec3::Z, -0.17 * way.x * far);
        skeleton.rotate_bone(B::Spine, Vec3::X, 0.12 * way.z * far);
        skeleton.rotate_bone(B::Spine, Vec3::Y, 0.24 * way.x * far);
        // The shoulder goes up with a hand above it.
        let up = smoothstep(0.0, 0.9, way.y) * self.weight;
        let bone = if is_left {
            B::LeftShoulder
        } else {
            B::RightShoulder
        };
        skeleton.rotate_bone(bone, Vec3::Z, 0.3 * up * side(is_left));
    }

    /// How far the foot is off the ground, `0.0..=1.0`.
    fn lifted(&self, skeleton: &Skeleton, is_left: bool, height: f32) -> f32 {
        let feet = [is_left, !is_left].map(|l| skeleton.bone(LEGS[usize::from(l)][2]));
        let [Some(foot), Some(other)] = feet else {
            return 0.0;
        };
        let up = skeleton.at(foot).y - skeleton.at(other).y;
        smoothstep(0.0, 0.14, up / height) * self.weight
    }

    /// The foot of somebody who sits, once the costume has closed the legs.
    pub(crate) fn seated_foot(&self, skeleton: &mut Skeleton, to_model: &Affine3A) {
        if let Some((false, is_left)) = self.what().filter(|_| self.is_seated) {
            let at = to_model.transform_point3(self.at);
            self.swing_foot(skeleton, is_left, at, self.eyeward(to_model));
        }
    }

    /// How much of the arms is its own.
    pub(crate) fn leaves_arms(&self) -> f32 {
        match self.what() {
            Some((true, _)) => 1.0 - self.weight,
            _ => 1.0,
        }
    }

    /// Sitting, the lower leg goes along from the knee, and the thigh only as
    /// far as it has to.
    fn swing_foot(&self, skeleton: &mut Skeleton, is_left: bool, at: Vec3, to_eye: Vec3) {
        let bones = LEGS[usize::from(is_left)];
        let [Some(_), Some(knee), Some(foot)] = bones.map(|b| skeleton.bone(b)) else {
            return;
        };
        let (rest, knee) = (skeleton.at(foot), skeleton.at(knee));
        let shin = knee.distance(rest);
        let mut to = rest.lerp(at, self.weight);
        // Up it comes towards the viewer, as the lower leg turns around the
        // knee: there it is on the way from the pointer to their eye.
        let way = knee - to;
        let nearest = way.dot(to_eye);
        let beside = way.length_squared() - nearest.powi(2);
        let ahead = nearest + (shin.powi(2) - beside).max(0.0).sqrt();
        let up = smoothstep(0.0, 0.25, (to.y - rest.y) / shin);
        to += to_eye * ahead.max(0.0) * up;
        // Not through the other leg.
        let out = side(is_left);
        to.x = rest.x + ((to.x - rest.x) * out).max(-0.15 * shin) * out;
        to.y = to.y.min(knee.y - 0.05 * shin);
        solve_limb(skeleton, bones, to, 1.0, Vec3::new(0.1 * out, 0.5, 1.0));
    }

    /// It stands on the other leg.
    fn lift_foot(&self, skeleton: &mut Skeleton, is_left: bool, at: Vec3, height: f32) {
        let bones = LEGS[usize::from(is_left)];
        let other = LEGS[usize::from(!is_left)];
        let ([Some(hip), Some(knee), Some(foot)], Some(stands), Some(hips)) = (
            bones.map(|b| skeleton.bone(b)),
            skeleton.bone(other[2]),
            skeleton.bone(B::Hips),
        ) else {
            return;
        };
        let out = side(is_left);
        let (rest, turn) = (skeleton.at(foot), skeleton.turn(foot));
        let (stood, flat) = (skeleton.at(stands), skeleton.turn(stands));
        let leg = skeleton.at(hip).distance(skeleton.at(knee)) + skeleton.at(knee).distance(rest);
        let mut to = rest.lerp(at, self.weight);
        to.y = to.y.clamp(rest.y, rest.y + leg * FOOT_HIGHEST);
        let up = smoothstep(0.0, 0.3, (to.y - rest.y) / leg);
        let aside = smoothstep(0.0, 0.5, (to.x - rest.x) * out / leg);
        // Not through the leg it stands on.
        to.x = stood.x + ((to.x - stood.x) * out).max(0.04 * height) * out;
        to.z = to.z.max(rest.z + 0.07 * height * up);
        let raised = up.max(aside);

        let over = stood.x - skeleton.at(hips).x;
        let from = skeleton.at(hips);
        let shift = Vec3::new(over * 0.75 * raised, -0.008 * height * raised, 0.0);
        skeleton.move_to(hips, from + shift);
        bend_leg(skeleton, !is_left, stood);
        skeleton.set_turn(stands, flat);
        let pole = KNEE * Vec3::new(out, 1.0, 1.0);
        solve_limb(skeleton, bones, to, 1.0, pole);
        // The toes hang.
        skeleton.set_turn(foot, Quat::from_rotation_x(0.5 * up) * turn);
        skeleton.rotate_bone(B::Spine, Vec3::Z, 0.1 * raised * out);
        skeleton.rotate_bone(B::Spine, Vec3::X, -0.05 * up);
    }
}

/// An arm goes out to the side, to keep the balance.
fn spread(skeleton: &mut Skeleton, is_left: bool, by: f32) {
    let [upper, lower, _] = ARMS[usize::from(is_left)];
    skeleton.rotate_bone(upper, Vec3::Z, by * side(is_left));
    skeleton.rotate_bone(lower, Vec3::Z, 0.4 * by * side(is_left));
}

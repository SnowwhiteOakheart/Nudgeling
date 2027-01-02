//! What is added to the clips: analytic two-bone arms and legs, looking,
//! leaning, breathing, gestures and the mood's posture. All in model space.

use std::f32::consts::PI;

use glam::{Affine3A, Mat3, Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::dancing::Posed;
use crate::doll_pose::{self, DollPose};
use crate::ease::{lerp, smoothstep, wrap_angle};
use crate::fingers::{self, Fingers};
use crate::gesture::{Gesture, crossed_aim, side};
use crate::glass::OnGlass;
use crate::lounge::Lounge;
use crate::model::{LookAt, LookKind, NodeId};
use crate::mood::{Hands, Posture};
use crate::pulled::Pull;
use crate::ragdoll::Points;
use crate::rig::Grip;
use crate::skeleton::{Skeleton, arc};
use crate::talking::Talk;
use crate::touch::{Contact, Part, Touch};

/// The wrist of a hand that carries the chin, from the lips (left arm, body
/// heights).
const BELOW_CHIN: Vec3 = Vec3::new(0.05, -0.027, -0.018);
/// How far the eyes roll and cross, by where they go to look at something.
const ROLLS_FURTHER: f32 = 0.68;
const CROSSES_FURTHER: f32 = 1.2;
/// Elbows point down and back.
const ELBOW_POLE: Vec3 = Vec3::new(0.0, -1.0, -0.6);
/// For gestures with the elbows out to the sides (left arm).
const ELBOW_POLE_OUT: Vec3 = Vec3::new(1.0, 0.0, -0.2);
/// On an edge the forearms lie on (left arm).
const ELBOW_POLE_RESTS: Vec3 = Vec3::new(1.0, -0.5, 0.1);
/// Up beside the head, for a hand on the nape.
const ELBOW_POLE_UP: Vec3 = Vec3::new(1.0, 0.25, 0.35);
/// Behind it.
const ELBOW_POLE_BACK: Vec3 = Vec3::new(0.75, 0.0, -1.0);
/// For small movements beside the words (left arm): a little away from the body.
const ELBOW_POLE_TALK: Vec3 = Vec3::new(0.5, -1.0, -0.6);
/// Knees point forward.
const KNEE_POLE: Vec3 = Vec3::new(0.0, 0.2, 1.0);
/// 55 degrees.
const MAX_HEAD_ANGLE: f32 = 0.959_931;
/// The eyes turn this much further than the head at most (9 degrees), if the
/// file says nothing about them.
const MAX_EYE_ANGLE: f32 = 0.157_08;
/// Share of the gaze the head turns; the eyes do the rest.
const HEAD_SHARE: f32 = 0.8;
/// Forward/backward lean of the spine at `lean` = 1 (radians).
const MAX_LEAN: f32 = 0.5;
/// Chest pitch and shoulder lift at a full calm breath (radians).
const BREATH_CHEST: f32 = 0.018;
const BREATH_SHOULDER: f32 = 0.022;
/// How far the lower legs swing while sitting (radians).
const DANGLE_SWING: f32 = 0.2;
/// How far the hips go down and back when it crouches (body heights).
pub const CROUCH: (f32, f32) = (0.21, 0.07);

/// Axis for nodding and leaning forward, and for tilting to the side.
const PITCH: Vec3 = Vec3::X;
const ROLL: Vec3 = Vec3::Z;

pub(crate) const ARMS: [[B; 3]; 2] = [
    [B::RightUpperArm, B::RightLowerArm, B::RightHand],
    [B::LeftUpperArm, B::LeftLowerArm, B::LeftHand],
];
pub(crate) const LEGS: [[B; 3]; 2] = [
    [B::RightUpperLeg, B::RightLowerLeg, B::RightFoot],
    [B::LeftUpperLeg, B::LeftLowerLeg, B::LeftFoot],
];

/// A pair for the right and the left side of the body, and how much it counts.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Reach {
    /// World space.
    pub(crate) right: Vec3,
    pub(crate) left: Vec3,
    pub(crate) weight: f32,
}

/// So much higher it holds its food with a knee drawn up (body heights).
const OVER_KNEE: f32 = 0.045;

/// What the body does on top of the clips.
#[derive(Debug, Clone)]
pub(crate) struct Ik {
    pub(crate) hands: Reach,
    /// What the right and the left hand hold.
    pub(crate) grips: [Option<Grip>; 2],
    /// How far the elbows are out to the sides, with hands that are placed.
    pub(crate) elbows: f32,
    /// Ankles.
    pub(crate) soles: Reach,
    /// See [`Rig::set_folded`](crate::rig::Rig::set_folded).
    pub(crate) folded: f32,
    pub(crate) toes: f32,
    /// A hand or foot somebody pulls at.
    pub(crate) pull: Option<Pull>,
    pub(crate) look_target: Vec3,
    pub(crate) look_weight: f32,
    /// Where the head is turned to, if not to where it looks.
    pub(crate) head_target: Option<Vec3>,
    /// What a talk adds, and how far the arms may go along.
    pub(crate) talk: Talk,
    pub(crate) talk_arms: f32,
    /// How far the eyes go, from the file.
    pub(crate) look_at: Option<LookAt>,
    /// Bent knees: 1 = a usual crouch, up to 1.6 = squatting deeply.
    pub(crate) crouch: f32,
    pub(crate) lean: f32,
    /// About -1 (out) .. 1 (in).
    pub(crate) breath: f32,
    /// Dances by itself: how, and how much of it.
    pub(crate) dance: Option<(Posed, f32)>,
    /// On a seat: hips and legs stay.
    pub(crate) dances_seated: bool,
    /// How it stands, and how much of it.
    pub(crate) stance: Option<(Posed, f32)>,
    /// How far it walks (1 = it does).
    pub(crate) walks: f32,
    pub(crate) gesture: Option<Gesture>,
    pub(crate) gesture_time: f32,
    /// Where it touches a friend it greets, world space.
    pub(crate) meeting: Option<Vec3>,
    /// Where a hand touches the glass, world space.
    pub(crate) glass: Option<Vec3>,
    pub(crate) posture: Posture,
    /// Sits on the floor, leans or lies on its belly.
    pub(crate) lounge: Lounge,
    /// How far the legs dangle (1 = sitting) and the time for it.
    pub(crate) dangle: f32,
    pub(crate) dangle_time: f32,
    /// How far the lower foot is held on the ground (1 = standing or walking).
    pub(crate) grounded: f32,
    /// Body that falls or hangs, and how much it determines the pose.
    pub(crate) doll: Option<DollPose>,
    pub(crate) doll_weight: f32,
    /// Points of the standing body.
    pub(crate) rest_points: Option<Points>,
    /// Body height; distances of gestures scale with it.
    height: f32,
    fingers: Fingers,
    /// Where it can touch itself.
    pub(crate) touch: Touch,
}

impl Ik {
    pub(crate) fn new(skeleton: &Skeleton, height: f32) -> Self {
        Self {
            hands: Reach::default(),
            grips: [None; 2],
            elbows: 0.0,
            soles: Reach::default(),
            folded: 0.0,
            toes: 0.0,
            pull: None,
            look_target: Vec3::ZERO,
            look_weight: 0.0,
            head_target: None,
            talk: Talk::default(),
            talk_arms: 0.0,
            look_at: None,
            crouch: 0.0,
            lean: 0.0,
            breath: 0.0,
            dance: None,
            dances_seated: false,
            stance: None,
            walks: 0.0,
            gesture: None,
            gesture_time: 0.0,
            meeting: None,
            glass: None,
            posture: Posture::default(),
            lounge: Lounge::default(),
            dangle: 0.0,
            dangle_time: 0.0,
            grounded: 0.0,
            doll: None,
            doll_weight: 0.0,
            rest_points: doll_pose::points(skeleton, true, height),
            height,
            fingers: Fingers::new(skeleton),
            touch: Touch::default(),
        }
    }

    /// It falls or hangs, and nothing else counts.
    pub(crate) const fn is_limp(&self) -> bool {
        self.doll.is_some() && self.rest_points.is_some() && self.doll_weight > 0.001
    }

    /// `to_model`: from world to model space. Returns where it looks as seen
    /// from the body, for [`Faces::set_look`](crate::faces::Faces::set_look):
    /// degrees to its left and down.
    pub(crate) fn apply(&self, skeleton: &mut Skeleton, to_model: &Affine3A) -> (f32, f32) {
        if let (Some(doll), Some(rest)) = (&self.doll, &self.rest_points)
            && self.is_limp()
        {
            doll_pose::apply(skeleton, doll, to_model, rest, self.doll_weight);
            self.rise_above_ground(skeleton);
            return (0.0, 0.0);
        }
        if let Some((posed, weight)) = &self.dance {
            self.dance(skeleton, posed, *weight);
        }
        let stands = if let Some((posed, weight)) = &self.stance {
            self.hold_body(skeleton, posed, *weight, false);
            posed.head * *weight
        } else {
            Vec3::ZERO
        };
        if self.walks > 0.001 {
            self.stride(skeleton);
        }
        if let Some(gesture) = self.gesture {
            self.reach_along(skeleton, gesture);
        }
        let t = self.gesture_time;
        let bend =
            self.lean.clamp(-1.0, 1.0) * MAX_LEAN + self.gesture.map_or(0.0, |g| g.spine_bend(t));
        skeleton.rotate_bone(B::Spine, PITCH, bend + self.posture.bend + self.talk.lean);
        // Leaning in, the face stays up.
        skeleton.rotate_bone(B::Neck, PITCH, -self.talk.lean);
        let aside = self.gesture.map_or(0.0, |g| g.spine_roll(t));
        skeleton.rotate_bone(B::Spine, ROLL, self.posture.roll + aside);
        skeleton.rotate_bone(B::Spine, Vec3::Y, self.posture.turn);
        self.move_hips(skeleton);
        if self.dangle > 0.001 {
            self.swing_legs(skeleton);
        }
        if self.crouch > 0.001 {
            self.crouch_down(skeleton);
        }
        self.raise_leg(skeleton);
        self.stand_on_hands(skeleton);
        self.move_legs(skeleton);
        self.lounge.lay(skeleton, self.height);
        if self.soles.weight > 0.001 {
            solve_leg(
                skeleton,
                true,
                to_model.transform_point3(self.soles.left),
                self.soles.weight,
            );
            solve_leg(
                skeleton,
                false,
                to_model.transform_point3(self.soles.right),
                self.soles.weight,
            );
            for foot in [B::LeftFoot, B::RightFoot] {
                skeleton.rotate_bone(foot, PITCH, -self.toes * self.soles.weight);
            }
        }
        if let Some(pull) = &self.pull {
            pull.body(skeleton, to_model, self.height);
        }
        self.breathe(skeleton);
        self.lift_shoulders(skeleton);
        let watches = self.gesture.map_or(0.0, |g| g.watches_wrist(t));
        let looks = self.look_weight.max(watches)
            * self.gesture.map_or(1.0, |g| g.gaze(t))
            * (1.0 - self.lounge.averts())
            // Turned away it looks where it goes.
            * self
                .dance
                .map_or(1.0, |(posed, _)| smoothstep(-0.4, 0.5, posed.turn.cos()));
        let mut target = to_model.transform_point3(self.look_target);
        let mut head_to = self
            .head_target
            .map_or(target, |at| to_model.transform_point3(at));
        if let Some(wrist) = skeleton.bone(B::LeftHand).filter(|_| watches > 0.0) {
            target = turned_to(skeleton, target, skeleton.at(wrist), watches);
            // The eyes do the rest, so the face can be seen.
            head_to = turned_to(skeleton, head_to, skeleton.at(wrist), 0.45 * watches);
        }
        let gaze = if let Some(gaze) = self.lounge.look(skeleton, target, head_to, looks) {
            turn_head(skeleton, self.talk_turn());
            gaze
        } else if looks > 0.001 {
            self.look(skeleton, target, head_to, looks)
        } else {
            turn_head(skeleton, self.talk_turn());
            (0.0, 0.0)
        };
        self.tilt_head(skeleton, stands);
        // Window pushing owns the arms; gestures only play with free hands.
        if self.hands.weight > 0.001 {
            self.move_with_words(skeleton);
            for (is_left, target) in [(true, self.hands.left), (false, self.hands.right)] {
                let target = to_model.transform_point3(target);
                let rests = ELBOW_POLE_RESTS * Vec3::new(side(is_left), 1.0, 1.0);
                let pole = ELBOW_POLE.lerp(rests, self.elbows);
                solve_limb(
                    skeleton,
                    ARMS[usize::from(is_left)],
                    target,
                    self.hands.weight,
                    pole,
                );
                // Flat hands against the window.
                self.fingers
                    .apply(skeleton, is_left, &fingers::OPEN, self.hands.weight);
                if let Some(grip) = self.grips[usize::from(is_left)] {
                    let weight = self.hands.weight * grip.weight;
                    let way = to_model
                        .transform_vector3(grip.fingers)
                        .normalize_or(Vec3::Z);
                    let palm = to_model.transform_vector3(grip.palm);
                    aim_hand(skeleton, is_left, way, palm, weight);
                    self.fingers
                        .apply(skeleton, is_left, &fingers::HOLDS, weight * grip.curl);
                }
            }
        } else {
            self.pose_idle_hands(skeleton);
            // Eating, the hand that holds nothing stays where it rests.
            if self.gesture.is_none_or(Gesture::fills_mouth) {
                self.lounge.hands(skeleton, self.height);
            }
            self.move_with_words(skeleton);
            if let Some(gesture) = self.gesture {
                self.pose_hands(skeleton, gesture, to_model);
            }
        }
        if let Some(pull) = &self.pull {
            pull.arms(skeleton, to_model, self.height, &self.fingers);
        }
        if self.grounded > 0.001 {
            self.stand_on_ground(skeleton);
        }
        gaze
    }

    /// Hips and chest, then the legs to where the feet stand and the arms to
    /// where the hands are.
    fn dance(&self, skeleton: &mut Skeleton, posed: &Posed, weight: f32) {
        let upper = self.hold_body(skeleton, posed, weight, self.dances_seated);
        for is_left in [false, true] {
            self.dance_arm(skeleton, is_left, upper, posed, weight);
        }
    }

    /// Going, the hips swing with the leg ahead, the shoulders and arms
    /// against them.
    fn stride(&self, skeleton: &mut Skeleton) {
        let (Some(hips), [Some(left), Some(right)]) = (
            skeleton.bone(B::Hips),
            [B::LeftFoot, B::RightFoot].map(|b| skeleton.bone(b)),
        ) else {
            return;
        };
        let apart = (skeleton.at(left) - skeleton.at(right)) / self.height;
        // 1 = the left foot is ahead, or up.
        let ahead = (apart.z / 0.3).clamp(-1.0, 1.0) * self.walks;
        let up = (apart.y / 0.12).clamp(-1.0, 1.0) * self.walks;
        let feet = [left, right].map(|f| (skeleton.at(f), skeleton.turn(f)));
        let turn = Quat::from_rotation_y(-0.13 * ahead) * Quat::from_axis_angle(ROLL, -0.05 * up);
        skeleton.rotate(hips, turn);
        for (is_left, foot, (at, was)) in [(true, left, feet[0]), (false, right, feet[1])] {
            bend_leg(skeleton, is_left, at);
            skeleton.set_turn(foot, was);
        }
        skeleton.rotate_bone(B::Spine, Vec3::Y, 0.24 * ahead);
        skeleton.rotate_bone(B::Spine, ROLL, 0.05 * up);
        skeleton.rotate_bone(B::Neck, Vec3::Y, -0.11 * ahead);
        for is_left in [true, false] {
            let [upper, lower, hand] = ARMS[usize::from(is_left)];
            let swing = ahead * side(is_left);
            skeleton.rotate_bone(upper, PITCH, 0.24 * swing);
            // Loose arms and hands: the clip holds them like somebody who runs.
            if let [Some(shoulder), Some(elbow), Some(wrist)] =
                [upper, lower, hand].map(|b| skeleton.bone(b))
            {
                let [shoulder, at, wrist] = [shoulder, elbow, wrist].map(|b| skeleton.at(b));
                let now = (wrist - at).normalize_or(Vec3::NEG_Y);
                let straight = (at - shoulder).normalize_or(Vec3::NEG_Y);
                let turn = Quat::from_rotation_arc(now, straight);
                skeleton.rotate(elbow, Quat::IDENTITY.slerp(turn, 0.45 * self.walks));
            }
            self.fingers
                .apply(skeleton, is_left, &fingers::SOFT, self.walks);
            // The elbow gives way on the way forward.
            skeleton.rotate_bone(lower, PITCH, -0.18 * (-swing).max(0.0));
        }
    }

    /// Shoulder and chest go along with a hand that reaches for something.
    fn reach_along(&self, skeleton: &mut Skeleton, gesture: Gesture) {
        let t = self.gesture_time;
        let weight = gesture.weight(t);
        let is_quiet = gesture.tumbles()
            || gesture.is_on_one_leg()
            || gesture.touches_itself()
            || gesture.hands_on_floor(t).is_some();
        let (Some(head), Some(hips)) = (skeleton.bone(B::Head), skeleton.bone(B::Hips)) else {
            return;
        };
        if weight <= 0.001 || is_quiet {
            return;
        }
        let (head, hips) = (skeleton.at(head), skeleton.at(hips));
        let mut lifts = [0.0; 2];
        for is_left in [false, true] {
            let arm = ARMS[usize::from(is_left)][0];
            let Some(arm) = skeleton.bone(arm).filter(|_| gesture.uses_hand(is_left)) else {
                continue;
            };
            let to = gesture.hand_target(is_left, t, head, hips, self.height) - skeleton.at(arm);
            lifts[usize::from(is_left)] = smoothstep(-0.12, 0.25, to.y / self.height) * weight;
        }
        let [right, left] = lifts;
        let aside = left - right;
        skeleton.rotate_bone(B::Spine, ROLL, 0.07 * aside);
        skeleton.rotate_bone(B::Spine, Vec3::Y, -0.06 * aside);
        skeleton.rotate_bone(B::Neck, ROLL, -0.05 * aside);
        skeleton.rotate_bone(B::Neck, Vec3::Y, 0.06 * aside);
        skeleton.rotate_bone(B::LeftShoulder, ROLL, 0.2 * left);
        skeleton.rotate_bone(B::RightShoulder, ROLL, -0.2 * right);
    }

    /// Hips, chest and legs. Returns the upper bone of the chest.
    fn hold_body(
        &self,
        skeleton: &mut Skeleton,
        posed: &Posed,
        weight: f32,
        is_seated: bool,
    ) -> Option<B> {
        let turn = |angles: Vec3| {
            Quat::from_rotation_y(angles.y)
                * Quat::from_axis_angle(ROLL, angles.z)
                * Quat::from_axis_angle(PITCH, angles.x)
        };
        let hips = skeleton.bone(B::Hips)?;
        let feet = [false, true].map(|is_left| {
            let foot = skeleton.bone(LEGS[usize::from(is_left)][2])?;
            Some((foot, skeleton.at(foot), skeleton.turn(foot)))
        });
        let hips_turn = if is_seated {
            Vec3::ZERO
        } else {
            let at = skeleton.at(hips);
            skeleton.move_to(hips, at + posed.hips * self.height * weight);
            skeleton.rotate(hips, turn(posed.hips_turn * weight));
            posed.hips_turn
        };
        let upper = [B::UpperChest, B::Chest]
            .into_iter()
            .find(|b| skeleton.bone(*b).is_some());
        let twist = (posed.chest - hips_turn) * weight;
        for (bone, share) in [(Some(B::Spine), 0.45), (upper, 0.55)] {
            if let Some(node) = bone.and_then(|b| skeleton.bone(b)) {
                skeleton.rotate(node, turn(twist * share));
            }
        }
        // The head stays level and to the front.
        if let Some(neck) = skeleton.bone(B::Neck) {
            skeleton.rotate(neck, turn(posed.chest * weight * 0.8).inverse());
        }
        if !is_seated {
            self.dance_legs(skeleton, hips, feet, posed, weight);
        }
        upper
    }

    fn dance_legs(
        &self,
        skeleton: &mut Skeleton,
        hips: NodeId,
        feet: [Option<(NodeId, Vec3, Quat)>; 2],
        posed: &Posed,
        weight: f32,
    ) {
        /// Legs are never quite straight.
        const STRAIGHT: f32 = 0.99;
        let wanted = [false, true].map(|is_left| {
            let side_of = usize::from(is_left);
            let (node, at, was) = feet[side_of]?;
            let foot = posed.feet[side_of];
            let rest = skeleton.rest_at(node);
            let toes = skeleton.bone(if is_left { B::LeftToes } else { B::RightToes });
            let ball = toes.map_or(Vec3::new(0.0, -rest.y, 0.07 * self.height), |toes| {
                skeleton.rest_at(toes) - rest
            });
            let around = Quat::from_rotation_y(foot.yaw) * Quat::from_axis_angle(PITCH, foot.heel);
            // Heels up and turns happen on the ball.
            let to = rest + foot.at * self.height + ball - around * ball;
            Some((
                at.lerp(to, weight),
                was.slerp(around * skeleton.rest_turns[node], weight),
                node,
                toes,
            ))
        });
        // Down until both legs reach.
        let mut low: f32 = 0.0;
        for is_left in [false, true] {
            let side_of = usize::from(is_left);
            let (Some((to, ..)), [Some(upper), Some(lower), Some(foot)]) =
                (wanted[side_of], LEGS[side_of].map(|b| skeleton.bone(b)))
            else {
                continue;
            };
            let (from, knee) = (skeleton.at(upper), skeleton.at(lower));
            let leg = from.distance(knee) + knee.distance(skeleton.at(foot));
            let way = from - to;
            let reach = leg * STRAIGHT;
            let high = (reach * reach - way.with_y(0.0).length_squared()).max(0.0);
            low = low.max(way.y - high.sqrt());
        }
        let at = skeleton.at(hips);
        skeleton.move_to(hips, at - Vec3::Y * low);
        for is_left in [false, true] {
            let side_of = usize::from(is_left);
            let Some((to, turn, node, toes)) = wanted[side_of] else {
                continue;
            };
            let foot = posed.feet[side_of];
            let ahead = Quat::from_rotation_y(foot.yaw * weight) * Vec3::Z;
            let pole = ahead + Vec3::X * 0.12 * side(is_left);
            solve_limb(skeleton, LEGS[side_of], to, 1.0, pole);
            skeleton.set_turn(node, turn);
            // The toes stay flat, unless the foot is in the air.
            if let Some(toes) = toes {
                let stands = 1.0 - smoothstep(0.02, 0.06, foot.at.y);
                let across = ahead.cross(Vec3::NEG_Y).normalize_or(PITCH);
                skeleton.rotate(
                    toes,
                    Quat::from_axis_angle(across, -foot.heel * weight * stands),
                );
            }
        }
    }

    fn dance_arm(
        &self,
        skeleton: &mut Skeleton,
        is_left: bool,
        chest: Option<B>,
        posed: &Posed,
        weight: f32,
    ) {
        let arm = &posed.arms[usize::from(is_left)];
        let bones = ARMS[usize::from(is_left)];
        let shoulder = if is_left {
            B::LeftShoulder
        } else {
            B::RightShoulder
        };
        // High hands take the shoulder along.
        let lift = 0.28 * smoothstep(0.0, 0.9, arm.at.y) * weight;
        skeleton.rotate_bone(shoulder, ROLL, lift * side(is_left));
        let [Some(upper), Some(lower), Some(hand)] = bones.map(|b| skeleton.bone(b)) else {
            return;
        };
        let frame = chest
            .and_then(|b| skeleton.bone(b))
            .map_or(Quat::IDENTITY, |node| {
                skeleton.turn(node) * skeleton.rest_turns[node].inverse()
            });
        let (from, elbow) = (skeleton.at(upper), skeleton.at(lower));
        let long = from.distance(elbow) + elbow.distance(skeleton.at(hand));
        let own = |v: Vec3| frame * Vec3::new(v.x * side(is_left), v.y, v.z);
        // The middle between the shoulders, seen from this one.
        let inside = skeleton.rest_at(upper).x.abs() * arm.mid;
        let to = from + own(arm.at * long - Vec3::X * inside);
        solve_limb(skeleton, bones, to, weight, own(arm.elbow));
        let fingers = own(arm.fingers).normalize_or(Vec3::Y);
        aim_hand(skeleton, is_left, fingers, own(arm.palm), weight);
        self.fingers.apply(skeleton, is_left, &arm.curls, weight);
    }

    /// Clips come from bodies with other proportions: lifts or lowers the hips so
    /// that the lower foot touches the ground.
    fn stand_on_ground(&self, skeleton: &mut Skeleton) {
        if let (Some(gap), Some(hips)) = (foot_height(skeleton), skeleton.bone(B::Hips)) {
            let at = skeleton.at(hips);
            let share = self.gesture.map_or(1.0, |g| g.grounded(self.gesture_time));
            skeleton.move_to(hips, at - Vec3::Y * gap * self.grounded * share);
        }
    }

    /// Getting up, no foot goes through the floor on its way below the body.
    fn rise_above_ground(&self, skeleton: &mut Skeleton) {
        let share = smoothstep(0.0, 0.3, 1.0 - self.doll_weight);
        if let (Some(gap), Some(hips)) = (foot_height(skeleton), skeleton.bone(B::Hips))
            && gap < 0.0
        {
            let at = skeleton.at(hips);
            skeleton.move_to(hips, at - Vec3::Y * gap * share);
        }
    }

    fn breathe(&self, skeleton: &mut Skeleton) {
        if self.breath.abs() < 0.001 {
            return;
        }
        let chest = if skeleton.bone(B::UpperChest).is_some() {
            B::UpperChest
        } else {
            B::Chest
        };
        skeleton.rotate_bone(chest, PITCH, -BREATH_CHEST * self.breath);
        // The head stays level, only the chest rises.
        skeleton.rotate_bone(B::Neck, PITCH, BREATH_CHEST * self.breath);
        skeleton.rotate_bone(B::LeftShoulder, ROLL, BREATH_SHOULDER * self.breath);
        skeleton.rotate_bone(B::RightShoulder, ROLL, -BREATH_SHOULDER * self.breath);
    }

    fn lift_shoulders(&self, skeleton: &mut Skeleton) {
        let shrugs = self.talk.lifts_shoulders() * self.talk_arms;
        if shrugs > 0.001 {
            for (is_left, bone) in [(true, B::LeftShoulder), (false, B::RightShoulder)] {
                skeleton.rotate_bone(bone, ROLL, shrugs * side(is_left));
            }
        }
        let Some(gesture) = self.gesture else { return };
        let lift = gesture.shoulder_lift(self.gesture_time);
        let (up, ahead) = gesture.shoulder_round(self.gesture_time);
        for (is_left, bone) in [(true, B::LeftShoulder), (false, B::RightShoulder)] {
            if lift >= 0.001 && gesture.lifts_shoulder(is_left) {
                skeleton.rotate_bone(bone, ROLL, lift * side(is_left));
            }
            skeleton.rotate_bone(bone, ROLL, up * side(is_left));
            skeleton.rotate_bone(bone, Vec3::Y, -ahead * side(is_left));
            // The arm goes on hanging.
            let arm = ARMS[usize::from(is_left)][0];
            skeleton.rotate_bone(arm, ROLL, -up * side(is_left));
        }
    }

    fn tilt_head(&self, skeleton: &mut Skeleton, stands: Vec3) {
        let tilt = self.posture.head
            + stands
            + self
                .gesture
                .map_or(Vec3::ZERO, |g| g.head_tilt(self.gesture_time))
            + (self.dance).map_or(Vec3::ZERO, |(posed, weight)| posed.head * weight);
        skeleton.rotate_bone(B::Head, Vec3::Y, tilt.y);
        skeleton.rotate_bone(B::Head, PITCH, tilt.x);
        skeleton.rotate_bone(B::Head, ROLL, tilt.z);
    }

    fn swing_legs(&self, skeleton: &mut Skeleton) {
        for (bone, phase) in [(B::LeftLowerLeg, 0.0), (B::RightLowerLeg, 2.4)] {
            let angle = (self.dangle_time * 2.1 + phase).sin() * DANGLE_SWING * self.dangle;
            skeleton.rotate_bone(bone, PITCH, -angle);
        }
    }

    /// Hands behind the back, on the hip or crossed, depending on the mood.
    fn pose_idle_hands(&self, skeleton: &mut Skeleton) {
        let Some(hips) = skeleton.bone(B::Hips) else {
            return;
        };
        if self.posture.hand_weight <= 0.001 {
            return;
        }
        let hips_at = skeleton.at(hips);
        let weight = smoothstep(0.0, 1.0, self.posture.hand_weight);
        let hands = self.posture.hands;
        for is_left in [true, false] {
            if hands.uses(is_left) {
                let mut target = hands.target(is_left, hips_at, self.height);
                let mut pole = hands.elbow_pole(is_left);
                if hands == Hands::Crossed {
                    // In front of the chest, wherever that faces.
                    let turn = Quat::from_rotation_y(self.posture.turn);
                    target = hips_at + turn * (target - hips_at);
                    pole = turn * pole;
                }
                solve_limb(skeleton, ARMS[usize::from(is_left)], target, weight, pole);
                if hands == Hands::Crossed {
                    let turn = Quat::from_rotation_y(self.posture.turn);
                    let (fingers, palm) = crossed_aim(is_left);
                    let fingers = turn * fingers.normalize();
                    aim_hand(skeleton, is_left, fingers, turn * palm, weight);
                }
                if hands == Hands::Folded {
                    let (fingers, palm) = Hands::folded_aim(is_left);
                    aim_hand(skeleton, is_left, fingers, palm, weight);
                    self.fingers
                        .apply(skeleton, is_left, &fingers::SOFT, weight);
                }
            }
        }
    }

    /// Hands that go along with the words.
    fn move_with_words(&self, skeleton: &mut Skeleton) {
        let Some(hips) = skeleton.bone(B::Hips) else {
            return;
        };
        if self.talk_arms <= 0.001 {
            return;
        }
        let hips_at = skeleton.at(hips);
        let pole = |is_left| ELBOW_POLE_TALK * Vec3::new(side(is_left), 1.0, 1.0);
        for stroke in self.talk.strokes() {
            for is_left in [true, false] {
                // Not through its body from behind it or out of crossed arms.
                let held = match self.posture.hands {
                    Hands::Behind | Hands::Crossed => self.posture.hand_weight,
                    _ => 0.0,
                };
                let free = self.talk_arms * (1.0 - held);
                if free <= 0.001 {
                    continue;
                }
                if let Some((share, near)) = stroke.touches(is_left) {
                    let contact = Contact::chest(is_left);
                    let weight = share * free;
                    self.fingers
                        .apply(skeleton, is_left, &fingers::CUPPED, weight);
                    self.touch_spot(skeleton, is_left, contact, pole(is_left), (weight, near));
                } else if let Some(hand) = stroke.hand(is_left) {
                    let weight = hand.weight * free;
                    let at = hips_at + hand.at * self.height;
                    let arm = ARMS[usize::from(is_left)];
                    solve_limb(skeleton, arm, at, weight, pole(is_left));
                    aim_hand(skeleton, is_left, hand.fingers, hand.palm, weight);
                    self.fingers.apply(skeleton, is_left, &hand.curls, weight);
                }
            }
        }
    }

    fn pose_hands(&self, skeleton: &mut Skeleton, gesture: Gesture, to_model: &Affine3A) {
        let t = self.gesture_time;
        let weight = gesture.weight(t);
        let (Some(head), Some(hips)) = (skeleton.bone(B::Head), skeleton.bone(B::Hips)) else {
            return;
        };
        if weight <= 0.001 {
            return;
        }
        let (head_at, hips_at) = (skeleton.at(head), skeleton.at(hips));
        for is_left in [true, false] {
            if !gesture.uses_hand(is_left) {
                continue;
            }
            let pole = if gesture.elbows_out() {
                ELBOW_POLE_OUT * Vec3::new(side(is_left), 1.0, 1.0)
            } else {
                match gesture {
                    Gesture::TouchNeck => ELBOW_POLE_UP * Vec3::new(side(is_left), 1.0, 1.0),
                    Gesture::RubBottom => ELBOW_POLE_BACK * Vec3::new(side(is_left), 1.0, 1.0),
                    _ => ELBOW_POLE,
                }
            };
            let mut target = gesture.hand_target(is_left, t, head_at, hips_at, self.height);
            if let (Some(held), Some(lips)) = (
                gesture.holds(is_left, t),
                self.touch.lips(skeleton, self.height),
            ) {
                // Over a knee, except at the mouth.
                let away = smoothstep(0.03, 0.12, held.at.length());
                let lift = Vec3::Y * OVER_KNEE * away * self.lounge.knee_up();
                target = lips + (held.wrist() + lift) * self.height;
            }
            if gesture == Gesture::RestChin
                && !is_left
                && let Some(lips) = self.touch.lips(skeleton, self.height)
            {
                target = lips + BELOW_CHIN * Vec3::new(side(is_left), 1.0, 1.0) * self.height;
            }
            if let Some((down, up, wrist)) = gesture.hands_on_floor(t) {
                let depth = self.touch.palm_depth(is_left, self.height);
                target += up * (depth - wrist * self.height) * down;
            }
            if let Some(contact) = gesture.contact(is_left) {
                self.touch_itself(skeleton, is_left, contact, pole);
                continue;
            }
            let meets = gesture.meets(t);
            if let Some(at) = self.meeting.filter(|_| meets > 0.0) {
                let at = to_model.transform_point3(at);
                let to = at.with_y(0.0).normalize_or(Vec3::Z);
                target = target.lerp(gesture.touches(is_left, at, to, self.height), meets);
            }
            if let (Some(glass), Some(on)) = (self.glass, gesture.on_glass(is_left, t)) {
                let at = to_model.transform_point3(glass);
                self.touch_glass(skeleton, is_left, gesture, at, &on);
                continue;
            }
            solve_limb(skeleton, ARMS[usize::from(is_left)], target, weight, pole);
            if let Some((fingers, palm)) = gesture.hand_aim(is_left, t) {
                aim_hand(skeleton, is_left, fingers.normalize(), palm, weight);
                if let Some(apart) = gesture.tips_apart(t)
                    && let Some(tip) = self.touch.part(skeleton, Part::Tip, is_left)
                {
                    // Fingers are not equally long: the tips count.
                    let wanted = head_at.x + side(is_left) * apart * self.height;
                    target.x += (wanted - tip.x) * weight;
                    solve_limb(skeleton, ARMS[usize::from(is_left)], target, weight, pole);
                    aim_hand(skeleton, is_left, fingers.normalize(), palm, weight);
                }
            }
            if let Some(curls) = fingers::curls(gesture, is_left, t) {
                self.fingers.apply(skeleton, is_left, &curls, weight);
                if fingers::shows_a_v(gesture, is_left, t) {
                    fingers::spread(skeleton, is_left, weight);
                }
            }
        }
    }

    /// A finger or the palm at the glass before it, at `at`.
    fn touch_glass(
        &self,
        skeleton: &mut Skeleton,
        is_left: bool,
        gesture: Gesture,
        at: Vec3,
        on: &OnGlass,
    ) {
        if on.weight <= 0.001 {
            return;
        }
        if let Some(curls) = fingers::curls(gesture, is_left, self.gesture_time) {
            self.fingers.apply(skeleton, is_left, &curls, on.weight);
        }
        let fingers = on.fingers.normalize_or(Vec3::Y);
        let Some(hand) = skeleton.bone(ARMS[usize::from(is_left)][2]) else {
            return;
        };
        let (Some(part), Some(wanted)) = (
            self.touch.part(skeleton, on.part, is_left),
            hand_turn(skeleton, is_left, fingers, on.palm),
        ) else {
            return;
        };
        let from_wrist = skeleton.turn(hand).inverse() * (part - skeleton.at(hand));
        let wrist = at - Vec3::Z * on.away * self.height - wanted * from_wrist;
        let pole = ELBOW_POLE_TALK * Vec3::new(side(is_left), 1.0, 1.0);
        solve_limb(skeleton, ARMS[usize::from(is_left)], wrist, on.weight, pole);
        aim_hand(skeleton, is_left, fingers, on.palm, on.weight);
    }

    /// The hand comes to a place on the own body, and the finger or the palm
    /// meets it.
    fn touch_itself(&self, skeleton: &mut Skeleton, is_left: bool, contact: Contact, pole: Vec3) {
        let Some(gesture) = self.gesture else { return };
        let t = self.gesture_time;
        let weight = gesture.weight(t);
        // First the fingers, as they are what touches.
        if let Some(curls) = fingers::curls(gesture, is_left, t) {
            self.fingers.apply(skeleton, is_left, &curls, weight);
        }
        let contact = Contact {
            goes: gesture.goes(is_left, t),
            ..contact
        };
        let how = (weight, gesture.near(t));
        self.touch_spot(skeleton, is_left, contact, pole, how);
    }

    /// The same with the fingers as they are. `weight`, and how close it is:
    /// 1 = touches.
    fn touch_spot(
        &self,
        skeleton: &mut Skeleton,
        is_left: bool,
        contact: Contact,
        pole: Vec3,
        (weight, near): (f32, f32),
    ) {
        let Some(hand) = skeleton.bone(ARMS[usize::from(is_left)][2]) else {
            return;
        };
        let contact = contact.turned(&self.touch, skeleton, is_left);
        let fingers = contact.fingers.normalize_or(Vec3::Y);
        let (Some(spot), Some(part), Some(wanted)) = (
            self.touch
                .spot(skeleton, contact.spot, is_left != contact.crosses),
            self.touch.part(skeleton, contact.part, is_left),
            hand_turn(skeleton, is_left, fingers, contact.palm),
        ) else {
            return;
        };
        let from_wrist = skeleton.turn(hand).inverse() * (part - skeleton.at(hand));
        let rubs = self.gesture.map_or(0.0, |g| g.rubs(self.gesture_time));
        let away = (contact.away(near) + contact.rubs * rubs + contact.goes) * self.height;
        let wrist = spot + away - wanted * from_wrist;
        solve_limb(skeleton, ARMS[usize::from(is_left)], wrist, weight, pole);
        aim_hand(skeleton, is_left, fingers, contact.palm, weight);
    }

    /// Arms are not equally long: moves the body down until its hands reach the
    /// floor, and up above them until the arms are straight.
    fn stand_on_hands(&self, skeleton: &mut Skeleton) {
        const STRAIGHT: f32 = 0.985;
        const MOST: f32 = 0.2;
        let Some(gesture) = self.gesture else { return };
        let t = self.gesture_time;
        let (lowers, raises) = gesture.on_its_arms(t);
        let (Some(head), Some(hips)) = (skeleton.bone(B::Head), skeleton.bone(B::Hips)) else {
            return;
        };
        let Some((_, up, wrist)) = gesture.hands_on_floor(t).filter(|_| lowers > 0.0) else {
            return;
        };
        let (head_at, hips_at) = (skeleton.at(head), skeleton.at(hips));
        let mut way: Option<f32> = None;
        for is_left in [true, false] {
            let [Some(upper), Some(lower), Some(hand)] =
                ARMS[usize::from(is_left)].map(|b| skeleton.bone(b))
            else {
                continue;
            };
            let (shoulder, elbow) = (skeleton.at(upper), skeleton.at(lower));
            let arm = shoulder.distance(elbow) + elbow.distance(skeleton.at(hand));
            let depth = self.touch.palm_depth(is_left, self.height) - wrist * self.height;
            let target = gesture.hand_target(is_left, t, head_at, hips_at, self.height);
            let from = shoulder - target - up * depth;
            let high = from.dot(up);
            let aside = from.length_squared() - high * high;
            let reach = arm * STRAIGHT;
            let to = (reach * reach - aside).max(0.0).sqrt() - high;
            way = Some(way.map_or(to, |way| way.min(to)));
        }
        let Some(way) = way else { return };
        let way = way.clamp(-MOST * self.height, MOST * self.height);
        let share = if way < 0.0 { lowers } else { raises };
        skeleton.move_to(hips, hips_at + up * way * share);
    }

    /// Hips down, feet stay.
    fn crouch_down(&self, skeleton: &mut Skeleton) {
        let (Some(hips), Some(left), Some(right)) = (
            skeleton.bone(B::Hips),
            skeleton.bone(B::LeftFoot),
            skeleton.bone(B::RightFoot),
        ) else {
            return;
        };
        let feet = (skeleton.at(left), skeleton.at(right));
        let down = Vec3::new(0.0, CROUCH.0, CROUCH.1) * self.height * self.crouch;
        let at = skeleton.at(hips);
        skeleton.move_to(hips, at - down);
        solve_leg(skeleton, true, feet.0, 1.0);
        solve_leg(skeleton, false, feet.1, 1.0);
    }

    /// The hips swing or fold, the feet stay.
    fn move_hips(&self, skeleton: &mut Skeleton) {
        let Some(gesture) = self.gesture else { return };
        let moved = gesture.hips(self.gesture_time);
        if moved.shift == Vec3::ZERO && moved.pitch == 0.0 {
            return;
        }
        let (Some(hips), Some(left), Some(right)) = (
            skeleton.bone(B::Hips),
            skeleton.bone(B::LeftFoot),
            skeleton.bone(B::RightFoot),
        ) else {
            return;
        };
        let feet = [left, right].map(|f| (f, skeleton.at(f), skeleton.turn(f)));
        let at = skeleton.at(hips);
        skeleton.move_to(hips, at + moved.shift * self.height);
        skeleton.rotate(
            hips,
            Quat::from_rotation_z(moved.roll) * Quat::from_rotation_x(moved.pitch),
        );
        for (is_left, (foot, at, turn)) in [true, false].into_iter().zip(feet) {
            solve_leg(skeleton, is_left, at, 1.0);
            skeleton.set_turn(foot, turn);
        }
    }

    /// Legs that kick, are drawn up or hold the body on its way over.
    fn move_legs(&self, skeleton: &mut Skeleton) {
        let Some(gesture) = self.gesture else { return };
        let t = self.gesture_time;
        for is_left in [true, false] {
            let [upper, lower, foot] = LEGS[usize::from(is_left)];
            let leg = gesture.leg(is_left, t);
            skeleton.rotate_bone(upper, PITCH, leg.pitch);
            skeleton.rotate_bone(upper, ROLL, leg.out * side(is_left));
            skeleton.rotate_bone(lower, PITCH, leg.knee);
            let Some(foot) = skeleton.bone(foot) else {
                continue;
            };
            let rest = skeleton.rest_at(foot);
            if let Some((at, turn, weight)) = gesture.stands_on(is_left, t, rest, self.height) {
                solve_leg(skeleton, is_left, at, weight);
                let flat = turn * skeleton.rest_turns[foot];
                skeleton.set_turn(foot, skeleton.turn(foot).slerp(flat, weight));
            }
        }
    }

    /// One leg goes out to the side; the hips move over the other foot.
    fn raise_leg(&self, skeleton: &mut Skeleton) {
        const HIPS_ASIDE: f32 = 0.05;
        let Some(gesture) = self.gesture else { return };
        for is_left in [true, false] {
            let angle = gesture.leg_lift(is_left, self.gesture_time);
            if angle <= 0.001 {
                continue;
            }
            let stands = LEGS[usize::from(!is_left)][2];
            let (Some(hips), Some(foot)) = (skeleton.bone(B::Hips), skeleton.bone(stands)) else {
                return;
            };
            let foot = skeleton.at(foot);
            let at = skeleton.at(hips);
            let aside = side(is_left) * HIPS_ASIDE * self.height * angle;
            skeleton.move_to(hips, at - Vec3::X * aside);
            solve_leg(skeleton, !is_left, foot, 1.0);
            skeleton.rotate_bone(LEGS[usize::from(is_left)][0], ROLL, angle * side(is_left));
            // The upper body leans to the other side.
            skeleton.rotate_bone(B::Spine, ROLL, 0.14 * angle * side(is_left));
        }
    }

    /// How a talk turns the head on top of where it looks.
    fn talk_turn(&self) -> Quat {
        let turn = self.talk.turns_head();
        Quat::from_axis_angle(ROLL, turn.z)
            * Quat::from_axis_angle(PITCH, turn.x)
            * Quat::from_rotation_y(turn.y)
    }

    /// The head turns most of the way to `head_to` and the eyes add what is
    /// missing to `target`, also while it nods: they stay on it. Returns the yaw
    /// and pitch of the target in degrees, as seen by the eyes.
    ///
    /// The file's ranges for the eyes are meant for a head that keeps still.
    /// So they get the angle from before the head turned: after it, there is
    /// so little left that the eyes would hardly move. What the head still
    /// owes them comes on top. They never go past the target.
    fn look(
        &self,
        skeleton: &mut Skeleton,
        target: Vec3,
        head_to: Vec3,
        weight: f32,
    ) -> (f32, f32) {
        let Some(head) = skeleton.bone(B::Head) else {
            return (0.0, 0.0);
        };
        let eyes = self.look_at.map_or(skeleton.at(head), |l| {
            skeleton.globals[head].transform_point3(l.offset)
        });
        let turn = |at: Vec3, share: f32, most: f32| {
            let want = (at - eyes).normalize_or(Vec3::Z);
            // Straight ahead, or exactly behind: no meaningful turn.
            Vec3::Z
                .cross(want)
                .try_normalize()
                .map_or(Quat::IDENTITY, |axis| {
                    let angle = (Vec3::Z.angle_between(want) * share).min(most);
                    Quat::from_axis_angle(axis, angle * weight)
                })
        };
        let seen = turn(target, 1.0, PI) * Vec3::Z;
        let whole = turn(target, HEAD_SHARE, MAX_HEAD_ANGLE) * Vec3::Z;
        let turned = self.talk_turn() * turn(head_to, HEAD_SHARE, MAX_HEAD_ANGLE);
        turn_head(skeleton, turned);
        let left = turned.inverse() * seen;
        let Some(look) = self.look_at else {
            if let Some(axis) = Vec3::Z.cross(left).try_normalize() {
                let angle = Vec3::Z.angle_between(left).min(MAX_EYE_ANGLE);
                skeleton.rotate_bone(B::LeftEye, turned * axis, angle);
                skeleton.rotate_bone(B::RightEye, turned * axis, angle);
            }
            return (0.0, 0.0);
        };
        let (seen, whole, now) = (
            yaw_pitch(seen),
            yaw_pitch(whole),
            yaw_pitch(turned * Vec3::Z),
        );
        let seen = (seen.0 + whole.0 - now.0, seen.1 + whole.1 - now.1);
        if look.kind == LookKind::Bone {
            let left = yaw_pitch(left);
            for bone in [B::LeftEye, B::RightEye] {
                let Some(node) = skeleton.bone(bone) else {
                    continue;
                };
                let is_left = bone == B::LeftEye;
                let angles = eye_angles(&look, is_left, seen, left);
                let (yaw, pitch) = self.plays_with_eyes(&look, is_left, angles);
                let eye = Quat::from_rotation_y(yaw.to_radians())
                    * Quat::from_rotation_x(pitch.to_radians());
                skeleton.rotate(node, turned * eye * turned.inverse());
            }
        }
        // Both together, for eyes that are not turned one by one.
        match self.gesture.and_then(|g| g.rolls_eyes(self.gesture_time)) {
            Some((x, y, share)) => (
                lerp(seen.0, x * look.outer.input_max, share),
                lerp(seen.1, -y * look.up.input_max, share),
            ),
            None => seen,
        }
    }

    /// Eyes that cross or roll instead of looking at anything (degrees to the
    /// left and down).
    fn plays_with_eyes(&self, look: &LookAt, is_left: bool, angles: (f32, f32)) -> (f32, f32) {
        let Some(gesture) = self.gesture else {
            return angles;
        };
        let t = self.gesture_time;
        let mix =
            |to: (f32, f32), share: f32| (lerp(angles.0, to.0, share), lerp(angles.1, to.1, share));
        if let Some((x, y, share)) = gesture.rolls_eyes(t) {
            let height = if y > 0.0 { look.up } else { look.down };
            let aside = look.outer.output.min(look.inner.output);
            return mix((x * aside, -y * height.output * ROLLS_FURTHER), share);
        }
        let inside = -side(is_left) * look.inner.output * CROSSES_FURTHER;
        mix((inside, look.down.output * 0.3), gesture.crosses_eyes(t))
    }
}

/// Where it looks on the way from `from` to `to`, as far from the head as `to`.
fn turned_to(skeleton: &Skeleton, from: Vec3, to: Vec3, share: f32) -> Vec3 {
    let Some(head) = skeleton.bone(B::Head).map(|b| skeleton.at(b)) else {
        return from;
    };
    let far = to.distance(head);
    let way = |at: Vec3| (at - head).normalize_or(Vec3::Z);
    head + way(from).lerp(way(to), share).normalize_or(Vec3::Z) * far
}

fn turn_head(skeleton: &mut Skeleton, by: Quat) {
    if let Some(head) = skeleton.bone(B::Head)
        && by != Quat::IDENTITY
    {
        skeleton.rotate(head, by);
    }
}

/// Degrees to the left (+X) and down.
pub(crate) fn yaw_pitch(direction: Vec3) -> (f32, f32) {
    let flat = direction.x.hypot(direction.z);
    (
        direction.x.atan2(direction.z).to_degrees(),
        (-direction.y).atan2(flat).to_degrees(),
    )
}

/// How far one eye turns for a target at `seen`, of which `left` is still
/// missing after the head turned.
fn eye_angles(look: &LookAt, is_left: bool, seen: (f32, f32), left: (f32, f32)) -> (f32, f32) {
    let side = if (left.0 > 0.0) == is_left {
        look.outer
    } else {
        look.inner
    };
    let height = if left.1 > 0.0 { look.down } else { look.up };
    let limited = |want: f32, left: f32| want.clamp(0.0, left.abs()).copysign(left);
    (
        limited(side.map(seen.0), left.0),
        limited(height.map(seen.1), left.1),
    )
}

/// Height of the lower foot (ankle or toes) above its place while standing.
pub(crate) fn foot_height(skeleton: &Skeleton) -> Option<f32> {
    [B::LeftFoot, B::RightFoot, B::LeftToes, B::RightToes]
        .into_iter()
        .filter_map(|b| skeleton.bone(b))
        .map(|n| skeleton.at(n).y - skeleton.rest_at(n).y)
        .reduce(f32::min)
}

/// Turn of the hand for fingers and palm that point there.
fn hand_turn(skeleton: &Skeleton, is_left: bool, fingers: Vec3, palm: Vec3) -> Option<Quat> {
    let hand = skeleton.bone(ARMS[usize::from(is_left)][2])?;
    let out = Vec3::X * side(is_left);
    let back = (fingers * palm.dot(fingers) - palm).try_normalize()?;
    let turned = Mat3::from_cols(fingers, back, fingers.cross(back))
        * Mat3::from_cols(out, Vec3::Y, out.cross(Vec3::Y)).transpose();
    Some(Quat::from_mat3(&turned) * skeleton.rest_turns[hand])
}

/// Turns the hand from its rest (T-pose, palm down) to where fingers and palm
/// should point. The forearm takes half of the twist, as a real one does.
pub(crate) fn aim_hand(
    skeleton: &mut Skeleton,
    is_left: bool,
    fingers: Vec3,
    palm: Vec3,
    weight: f32,
) {
    let [_, lower, hand] = ARMS[usize::from(is_left)];
    let (Some(lower), Some(hand), Some(wanted)) = (
        skeleton.bone(lower),
        skeleton.bone(hand),
        hand_turn(skeleton, is_left, fingers, palm),
    ) else {
        return;
    };
    let out = Vec3::X * side(is_left);
    let along = (skeleton.at(hand) - skeleton.at(lower)).normalize_or(out);
    let change = wanted * skeleton.turn(hand).inverse();
    let twist = wrap_angle(2.0 * change.xyz().dot(along).atan2(change.w));
    skeleton.rotate(lower, Quat::from_axis_angle(along, twist * 0.5 * weight));
    skeleton.set_turn(hand, skeleton.turn(hand).slerp(wanted, weight));
}

/// The knee points forward and the foot keeps its direction.
fn solve_leg(skeleton: &mut Skeleton, is_left: bool, target: Vec3, weight: f32) {
    let bones = LEGS[usize::from(is_left)];
    let Some(foot) = skeleton.bone(bones[2]) else {
        return;
    };
    let before = skeleton.turn(foot);
    solve_limb(skeleton, bones, target, weight, KNEE_POLE);
    skeleton.set_turn(foot, before);
}

/// The leg reaches there, bent the way it was, and the foot keeps its direction.
pub(crate) fn bend_leg(skeleton: &mut Skeleton, is_left: bool, target: Vec3) {
    let bones = LEGS[usize::from(is_left)];
    let [Some(upper), Some(lower), Some(foot)] = bones.map(|b| skeleton.bone(b)) else {
        return;
    };
    let before = skeleton.turn(foot);
    let (from, knee, to) = (skeleton.at(upper), skeleton.at(lower), skeleton.at(foot));
    let bent = knee - (from + to) * 0.5;
    // A straight leg says little about where the knee goes.
    let ahead = skeleton.turn(upper) * skeleton.rest_turns[upper].inverse() * Vec3::Z;
    let pole = bent / from.distance(to).max(0.01) + ahead * 0.1;
    solve_limb(skeleton, bones, target, 1.0, pole);
    skeleton.set_turn(foot, before);
}

pub(crate) fn solve_limb(
    skeleton: &mut Skeleton,
    bones: [B; 3],
    target: Vec3,
    weight: f32,
    pole_hint: Vec3,
) {
    let [Some(upper), Some(lower), Some(end)] = bones.map(|b| skeleton.bone(b)) else {
        return;
    };
    let (p_up, p_low) = (skeleton.at(upper), skeleton.at(lower));
    let (l1, l2) = (p_up.distance(p_low), p_low.distance(skeleton.at(end)));
    if l1 < 0.0001 || l2 < 0.0001 || !target.is_finite() {
        return;
    }
    let to_target = target - p_up;
    let d = to_target.length().max(0.01).min((l1 + l2) * 0.999);
    let dir = to_target.normalize_or(Vec3::NEG_Y);
    let pole = (pole_hint - dir * pole_hint.dot(dir)).normalize_or(Vec3::NEG_Y);
    let a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d))
        .clamp(-1.0, 1.0)
        .acos();
    let elbow = p_up + (dir * a.cos() + pole * a.sin()) * l1;
    // Upper part: from where it points now to the elbow.
    blend(skeleton, upper, arc(p_low - p_up, elbow - p_up), weight);
    // Lower part: read again after its parent moved.
    let from = skeleton.at(lower);
    blend(
        skeleton,
        lower,
        arc(skeleton.at(end) - from, target - from),
        weight,
    );
}

fn blend(skeleton: &mut Skeleton, node: NodeId, by: Quat, weight: f32) {
    let now = skeleton.turn(node);
    skeleton.set_turn(node, now.slerp(by * now, weight));
}

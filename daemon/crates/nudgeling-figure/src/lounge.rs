//! Relaxed poses: sitting on the floor with its back against something,
//! leaning beside it, lying on its belly on an edge and on its back on a sofa or flat on the
//! floor on every side (see [`repose`]), sitting cross-legged and doing yoga. Laid over the idle clip, all in model space;
//! distances in body heights.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec3};

use crate::bones::HumanBone as B;
use crate::ease::{move_toward, smoothstep};
use crate::gesture::{crossed_aim, crossed_arm, side};
use crate::ik::{ARMS, LEGS, aim_hand, solve_limb, yaw_pitch};
use crate::repose::{self, Side};
use crate::rig::{Aabb, BodyState};
use crate::rising::RISES_S;
use crate::skeleton::Skeleton;
use crate::yoga;

/// Seconds to get into a pose and out of it.
const TAKES_S: f32 = 0.7;
/// Seconds to curl up on its side, or to prop itself up again.
const CURLS_S: f32 = 1.6;
/// Middle of the hips above the ground.
const SITS_AT: f32 = 0.085;
const CROSSED_AT: f32 = 0.1;
const LIES_AT: f32 = 0.075;
const FLAT_AT: f32 = 0.09;
const RECLINES_AT: f32 = 0.08;
/// How far its trunk is tipped back on a sofa (radians).
const RECLINES: f32 = 1.0;
/// Lying: how far the joint of an elbow is above what the elbow rests on, how steep the forearms are (1 = upright), and
/// how far below the middle of the head the hands hold the chin.
const ELBOW: f32 = 0.02;
const FOREARM_RISES: f32 = 0.95;
const JAW: f32 = 0.022;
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
    /// Lies on its back, propped up by the arm of a sofa: one hand behind its
    /// head, the other one on its belly.
    Back,
    /// Lies flat on its back, the arms beside it.
    Flat,
    /// Lies flat on its belly, the cheek on its hands.
    Front,
    /// Lies on its side; `true`: its back to the user.
    Aside(bool),
    /// Sits cross-legged; `true`: it meditates.
    Crossed(bool),
    /// See [`yoga`].
    Yoga,
}

impl Lounging {
    pub(crate) const fn of(state: BodyState) -> Option<Self> {
        match state {
            BodyState::SitOnFloor => Some(Self::Floor),
            BodyState::LeanLeft => Some(Self::Beside(true)),
            BodyState::LeanRight => Some(Self::Beside(false)),
            BodyState::LieOnBelly => Some(Self::Belly),
            BodyState::Recline => Some(Self::Back),
            BodyState::LieOnBack => Some(Self::Flat),
            BodyState::LieOnFront => Some(Self::Front),
            BodyState::LieOnSide { away, .. } => Some(Self::Aside(away)),
            BodyState::SitCrossed => Some(Self::Crossed(false)),
            BodyState::Meditate => Some(Self::Crossed(true)),
            BodyState::Yoga => Some(Self::Yoga),
            _ => None,
        }
    }
}

impl Lounging {
    pub(crate) const fn lies(self) -> bool {
        matches!(
            self,
            Self::Belly | Self::Flat | Self::Front | Self::Aside(_)
        )
    }
}

/// How far it is in which pose.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Lounge {
    pose: Option<Lounging>,
    share: f32,
    /// It sits up from this pose or lies down again, and what is left of it.
    before: Option<(Lounging, f32)>,
    time: f32,
    /// Seconds in this pose.
    lasts: f32,
    /// Seen from its other side: the leg farther away is the one drawn up.
    is_mirrored: bool,
    /// On its side: 1 = curled up.
    curled: f32,
    pub(crate) has_skirt: bool,
}

impl Lounge {
    /// `ahead`: where it faces, positive to the right. Is it to sit up, or to lie
    /// down again? Then it is there at once, see [`crate::rising`].
    pub(crate) fn update(&mut self, wanted: Option<Lounging>, ahead: f32, delta: f32) -> bool {
        self.time = (self.time + delta) % (PI * 2000.0);
        self.lasts += delta;
        let rises = match (self.pose, wanted) {
            (Some(now), Some(next)) => {
                now.lies() != next.lies()
                    && [now, next].contains(&Lounging::Crossed(false))
                    && self.share > 0.5
            }
            _ => false,
        };
        if rises {
            self.before = self.pose.map(|pose| (pose, 1.0));
            self.pose = wanted;
            self.share = 1.0;
            self.lasts = 0.0;
            self.is_mirrored = ahead > 0.0;
        }
        let is_in = wanted == self.pose;
        let goal = if is_in && wanted.is_some() { 1.0 } else { 0.0 };
        self.share = move_toward(self.share, goal, delta / TAKES_S);
        self.before = self
            .before
            .map(|(pose, left)| (pose, move_toward(left, 0.0, delta / RISES_S)))
            .filter(|(_, left)| *left > 0.0);
        if self.share <= 0.0 && !is_in {
            self.pose = wanted;
            self.lasts = 0.0;
            self.is_mirrored = ahead > 0.0;
        }
        rises
    }

    /// On its side it props itself up, or curls up.
    pub(crate) fn curl(&mut self, curls: bool, delta: f32) {
        let to = if curls { 1.0 } else { 0.0 };
        // Lying down it goes there at once.
        self.curled = if self.share < 0.05 {
            to
        } else {
            move_toward(self.curled, to, delta / CURLS_S)
        };
    }

    fn side(&self, is_away: bool) -> Side {
        Side {
            down: if is_away == self.is_mirrored {
                1.0
            } else {
                -1.0
            },
            curled: smoothstep(0.0, 1.0, self.curled),
            has_skirt: self.has_skirt,
        }
    }

    /// The pose and how much it counts.
    fn now(&self) -> Option<(Lounging, f32)> {
        let weight = smoothstep(0.0, 1.0, self.share);
        self.pose.map(|p| (p, weight)).filter(|(_, w)| *w > 0.001)
    }

    /// The same for what follows the pose slowly, with what is left of the one
    /// before.
    fn both(&self) -> impl Iterator<Item = (Lounging, f32)> {
        let before = (self.before).map(|(pose, left)| (pose, smoothstep(0.0, 1.0, left)));
        let left = before.map_or(0.0, |(_, left)| left);
        let now = self
            .now()
            .map(|(pose, weight)| (pose, weight * (1.0 - left)));
        before.into_iter().chain(now)
    }

    /// The pose in which it lies, if it does.
    fn lying(&self) -> Option<(Lounging, f32)> {
        self.both().find(|(pose, _)| pose.lies())
    }

    /// How far its skirt lies as on a seat.
    pub(crate) fn seated(&self) -> f32 {
        let sits = |pose: &Lounging| {
            matches!(
                pose,
                Lounging::Floor | Lounging::Back | Lounging::Crossed(_)
            )
        };
        let sits = self.both().find(|(pose, _)| sits(pose));
        let weight = sits.map_or(0.0, |(_, weight)| weight);
        if self.before.is_some() {
            // Down on the legs before they open, and until they are closed.
            // Over the belly it would go through the ground.
            let (from, to) = if self.on_belly() > 0.0 {
                (0.4, 0.8)
            } else {
                (0.0, 0.35)
            };
            smoothstep(from, to, weight)
        } else {
            weight
        }
    }

    /// How far a knee is drawn up in front of it.
    pub(crate) fn knee_up(&self) -> f32 {
        match self.now() {
            Some((Lounging::Floor, weight)) => weight,
            _ => 0.0,
        }
    }

    /// How far it lies on its belly.
    pub(crate) fn on_belly(&self) -> f32 {
        match self.lying() {
            Some((Lounging::Belly | Lounging::Front, weight)) => weight,
            _ => 0.0,
        }
    }

    /// How far it does not look at anybody: it sleeps, or it has turned away.
    pub(crate) fn averts(&self) -> f32 {
        match self.now() {
            Some((Lounging::Front | Lounging::Aside(true), weight)) => weight,
            Some((Lounging::Aside(false), weight)) => weight * smoothstep(0.0, 1.0, self.curled),
            _ => 0.0,
        }
    }

    /// How far its skirt is pressed against the body: from its sides, and from
    /// front and back.
    pub(crate) fn presses(&self) -> (f32, f32) {
        match self.now() {
            Some((Lounging::Aside(_), weight)) => (weight, 0.0),
            _ => (0.0, self.lies()),
        }
    }

    /// How limp its clothes are. On its side they would fall off its legs.
    pub(crate) fn limp(&self) -> f32 {
        match self.now() {
            Some((Lounging::Aside(_), weight)) => weight * 0.35,
            _ => self.lies(),
        }
    }

    /// How far it lies on something, on whatever side.
    pub(crate) fn lies(&self) -> f32 {
        self.lying().map_or(0.0, |(_, weight)| weight)
    }

    /// Turns the whole figure over: on its belly, the head ahead, or on its
    /// back or its side, the feet ahead. `yaw`: where it is turned to.
    pub(crate) fn root(&self, hips: f32, height: f32, yaw: f32) -> Affine3A {
        let over = |angle: f32, weight: f32| Quat::from_rotation_x(angle * FRAC_PI_2 * weight);
        let (turn, up, weight) = match self.now() {
            Some((Lounging::Belly, weight)) => (over(1.0, weight), LIES_AT, weight),
            Some((Lounging::Front, weight)) => (over(1.0, weight), repose::FRONT_AT, weight),
            Some((Lounging::Flat, weight)) => (over(-1.0, weight), FLAT_AT, weight),
            Some((Lounging::Aside(is_away), weight)) => {
                let turn = self.side(is_away).turn(yaw, is_away);
                let turn = Quat::IDENTITY.slerp(turn, weight);
                (turn, repose::SIDE_AT, weight)
            }
            _ => return Affine3A::IDENTITY,
        };
        Affine3A::from_translation(Vec3::Y * up * height * weight)
            * Affine3A::from_quat(turn)
            * Affine3A::from_translation(-Vec3::Y * hips * weight)
    }

    /// Its box around the feet if it is not as tall as usual. `ahead`: where
    /// it faces, `-1.0..=1.0` to the right.
    /// Also how far it has got there, `0.0..=1.0`.
    pub(crate) fn bounds(&self, height: f32, ahead: f32) -> Option<(Aabb, f32)> {
        let mut boxes = self
            .both()
            .filter_map(|(pose, weight)| Some((self.space(pose, height, ahead)?, weight)));
        let (low, weight) = boxes.next()?;
        let Some((next, share)) = boxes.next() else {
            return Some((low, weight.clamp(0.0, 1.0)));
        };
        // Room for both on the way.
        Some((low.merge(next), (weight + share).clamp(0.0, 1.0)))
    }

    fn space(&self, pose: Lounging, height: f32, ahead: f32) -> Option<Aabb> {
        let (behind, before, up) = match pose {
            Lounging::Floor => (0.16, 0.5, 0.56),
            Lounging::Belly => (0.36, 0.5, 0.4),
            Lounging::Back => (0.48, 0.5, 0.48),
            Lounging::Flat => (0.52, 0.54, 0.2),
            Lounging::Front => (0.54, 0.5, 0.24),
            Lounging::Aside(_) => (0.5, 0.54, 0.44 - 0.2 * self.curled),
            Lounging::Crossed(_) => (0.24, 0.24, 0.6),
            Lounging::Beside(_) => return None,
            Lounging::Yoga => (0.5, 0.5, 1.22),
        };
        let side: f32 = if ahead < 0.0 { -1.0 } else { 1.0 };
        let (a, b) = (-behind * side, before * side);
        let low = Aabb {
            min: Vec3::new(a.min(b), 0.0, -0.1) * height,
            max: Vec3::new(a.max(b), up, 0.1) * height,
        };
        Some(low)
    }

    /// Trunk and legs.
    pub(crate) fn lay(&self, skeleton: &mut Skeleton, height: f32) {
        let Some((pose, weight)) = self.now() else {
            return;
        };
        match pose {
            Lounging::Floor => sit_down(skeleton, height, self.is_mirrored, weight),
            Lounging::Back => lie_back(skeleton, height, self.is_mirrored, self.time, weight),
            Lounging::Beside(is_left) => cross_ankles(skeleton, height, is_left, weight),
            Lounging::Flat => skeleton.rotate_bone(B::Neck, Vec3::X, 0.1 * weight),
            Lounging::Front => repose::lie_on_front(skeleton, height, self.user_side(), weight),
            Lounging::Aside(is_away) => self.side(is_away).lay(skeleton, height, weight),
            Lounging::Crossed(meditates) => {
                let breath = if meditates { self.breath() } else { 0.0 };
                cross_legs(skeleton, height, breath, weight);
            }
            Lounging::Yoga => yoga::at(self.lasts).stand(skeleton, height, weight),
            Lounging::Belly => {
                skeleton.rotate_bone(B::Hips, Vec3::X, -0.12 * weight);
                skeleton.rotate_bone(B::Neck, Vec3::X, -0.3 * weight);
                raise_chest(skeleton, height, weight);
                for (is_left, phase) in [(true, 0.0), (false, 2.5)] {
                    let [upper, lower, _] = LEGS[usize::from(is_left)];
                    let swing = (self.time * 1.9 + phase).sin();
                    skeleton.rotate_bone(upper, Vec3::X, 0.12 * weight);
                    skeleton.rotate_bone(lower, Vec3::X, (1.55 + 0.38 * swing) * weight);
                }
            }
        }
    }

    /// The side the user is on while it lies on its belly: 1 = its left.
    fn user_side(&self) -> f32 {
        if self.is_mirrored { -1.0 } else { 1.0 }
    }

    /// Breathes in and out slowly, `-1.0..=1.0`.
    fn breath(&self) -> f32 {
        (self.lasts * 0.9).sin()
    }

    /// The left hand holds the skirt down between open legs. The right one is
    /// free to eat.
    fn hold_skirt(&self, skeleton: &mut Skeleton, height: f32, weight: f32) {
        let at = |bone| skeleton.bone(bone).map(|node| skeleton.at(node));
        let (Some(hips), Some(left), Some(right)) =
            (at(B::Hips), at(B::LeftLowerLeg), at(B::RightLowerLeg))
        else {
            return;
        };
        let wrist = hips.lerp((left + right) * 0.5, 0.75) + Vec3::new(0.03, 0.106, 0.0) * height;
        let arm = ARMS[usize::from(true)];
        solve_limb(skeleton, arm, wrist, weight, Vec3::new(1.0, -0.2, -0.6));
        let fingers = Vec3::new(-0.35, -0.42, 0.8).normalize();
        let palm = Vec3::new(-0.1, -0.85, -0.5).normalize();
        aim_hand(skeleton, true, fingers, palm, weight);
    }

    /// Hands that nothing else needs.
    pub(crate) fn hands(&self, skeleton: &mut Skeleton, height: f32) {
        let Some((pose, weight)) = self.now() else {
            return;
        };
        let bone = |s: &Skeleton, bone| s.bone(bone).map(|node| s.at(node));
        match pose {
            Lounging::Yoga => {
                yoga::at(self.lasts).reach(skeleton, height, weight);
                return;
            }
            Lounging::Front => {
                repose::hands_on_front(skeleton, height, weight);
                return;
            }
            Lounging::Aside(is_away) => {
                self.side(is_away).hands(skeleton, height, weight);
                return;
            }
            _ => {}
        }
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
                Lounging::Back => {
                    let (Some(hips), Some(chest), Some(head)) = (
                        bone(skeleton, B::Hips),
                        bone(skeleton, B::Chest),
                        skeleton.bone(B::Head),
                    ) else {
                        continue;
                    };
                    // Away from the back it lies on.
                    let up = (chest - hips).normalize_or(Vec3::Y);
                    let front = Vec3::X.cross(up);
                    // The arm at the back of the sofa goes behind the head.
                    if is_left == self.is_mirrored {
                        let on = hips.lerp(chest, 0.45)
                            + (front * 0.085 + Vec3::X * out * 0.02) * height;
                        solve_limb(skeleton, arm, on, weight, Vec3::new(out, -0.3, -0.4));
                        let fingers = Vec3::new(-out, 0.1, 0.25).normalize();
                        aim_hand(skeleton, is_left, fingers, -front, weight);
                    } else {
                        let head = skeleton.at(head);
                        let on = head + (Vec3::X * out * 0.05 - front * 0.05 + up * 0.03) * height;
                        solve_limb(skeleton, arm, on, weight, Vec3::new(out, 0.5, -0.1));
                        let fingers = (Vec3::X * -out + up * 0.3).normalize();
                        aim_hand(skeleton, is_left, fingers, front, weight);
                    }
                }
                Lounging::Flat => {
                    let Some(hips) = bone(skeleton, B::Hips) else {
                        continue;
                    };
                    // Beside the hips, palms down; behind it is the floor.
                    let on = hips + Vec3::new(out * 0.17, 0.0, -0.045) * height;
                    solve_limb(skeleton, arm, on, weight, Vec3::new(out, 0.2, -0.1));
                    let fingers = Vec3::new(out * 0.2, -1.0, 0.0).normalize();
                    aim_hand(skeleton, is_left, fingers, Vec3::NEG_Z, weight);
                }
                Lounging::Crossed(meditates) => {
                    let Some(knee) = bone(skeleton, LEGS[usize::from(is_left)][1]) else {
                        continue;
                    };
                    if is_left && self.has_skirt && !meditates {
                        self.hold_skirt(skeleton, height, weight);
                        continue;
                    }
                    let on = knee + Vec3::new(-out * 0.02, 0.05, 0.0) * height;
                    solve_limb(skeleton, arm, on, weight, Vec3::new(out, -0.4, -0.5));
                    let fingers = Vec3::new(out * 0.5, -0.1, 0.8).normalize();
                    let palm = if meditates { Vec3::Y } else { Vec3::NEG_Y };
                    aim_hand(skeleton, is_left, fingers, palm, weight);
                }
                Lounging::Yoga | Lounging::Front | Lounging::Aside(_) => {}
                Lounging::Beside(_) => {
                    let Some(hips) = bone(skeleton, B::Hips) else {
                        continue;
                    };
                    let target = crossed_arm(is_left, hips, height);
                    let pole = Vec3::new(out, -0.6, 0.2);
                    solve_limb(skeleton, arm, target, weight, pole);
                    let (fingers, palm) = crossed_aim(is_left);
                    aim_hand(skeleton, is_left, fingers.normalize(), palm, weight);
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
                    let jaw = Vec3::new(out * 0.034, -JAW, 0.03) * height;
                    let at = Vec3::from(head.translation) + turn * jaw;
                    // The elbows rest on the edge in front of it.
                    let pole = Vec3::new(out * 0.3, 0.1, 1.0);
                    solve_limb(skeleton, arm, at, weight, pole);
                    let fingers = turn * Vec3::new(out * 0.3, 1.0, -0.25).normalize();
                    let palm = turn * Vec3::new(-out, 0.35, -0.3).normalize();
                    aim_hand(skeleton, is_left, fingers, palm, weight);
                }
            }
        }
    }

    /// On its belly the usual way to look does not work: the face is raised
    /// from there, to `head_to`. Yaw and pitch for the eyes, as from `Ik::look`.
    pub(crate) fn look(
        &self,
        skeleton: &mut Skeleton,
        target: Vec3,
        head_to: Vec3,
        gaze: f32,
    ) -> Option<(f32, f32)> {
        /// So far it turns its head.
        const MOST: f32 = 0.85;
        let (Lounging::Belly, weight) = self.now()? else {
            return None;
        };
        let head = skeleton.bone(B::Head)?;
        let ahead = Quat::from_rotation_x(-FRAC_PI_2 * 0.9);
        let from = ahead * Vec3::Z;
        let eyes = (target - skeleton.at(head)).normalize_or(from);
        let want = (head_to - skeleton.at(head)).normalize_or(from);
        let angle = (from.angle_between(want) * 0.85).min(MOST) * gaze;
        let turned = from
            .cross(want)
            .try_normalize()
            .map_or(ahead, |axis| Quat::from_axis_angle(axis, angle) * ahead);
        let wanted = turned * skeleton.rest_turns[head];
        skeleton.set_turn(head, skeleton.turn(head).slerp(wanted, weight));
        let (yaw, pitch) = yaw_pitch(turned.inverse() * eyes);
        Some((yaw * gaze, pitch * gaze))
    }
}

/// Bends its back so far that the head is where the forearms can carry it, with
/// the elbows on the ground. That depends on how long the arms are.
fn raise_chest(skeleton: &mut Skeleton, height: f32, weight: f32) {
    /// Shares of the spine and the chest, and the most they bend together.
    const SHARES: [(B, f32); 2] = [(B::Spine, 0.54), (B::Chest, 0.46)];
    const MOST: f32 = 0.9;
    const STEPS: u8 = 12;
    let [_, elbow, wrist] = ARMS[1].map(|bone| skeleton.bone(bone));
    let (Some(elbow), Some(wrist), Some(head)) = (elbow, wrist, skeleton.bone(B::Head)) else {
        return;
    };
    let forearm = skeleton.rest_at(elbow).distance(skeleton.rest_at(wrist));
    // Lying, what is behind the body is above it.
    let wanted = ELBOW * height + forearm * FOREARM_RISES + JAW * height;
    let raised = |s: &Skeleton| LIES_AT * height - s.at(head).z;
    let bend = |s: &mut Skeleton, angle: f32| {
        for (bone, share) in SHARES {
            s.rotate_bone(bone, Vec3::X, -angle * share);
        }
    };
    let step = MOST / f32::from(STEPS);
    let (mut angle, mut before) = (0.0, raised(skeleton));
    for _ in 0..STEPS {
        if before >= wanted {
            break;
        }
        bend(skeleton, step);
        let now = raised(skeleton);
        angle += step;
        if now >= wanted {
            // Back to where it was right.
            let too_far = step * (now - wanted) / (now - before).max(1e-6);
            bend(skeleton, -too_far);
            angle -= too_far;
            break;
        }
        before = now;
    }
    bend(skeleton, -angle * (1.0 - weight));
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

/// Both shins cross in front of it, the knees point outwards.
fn cross_legs(skeleton: &mut Skeleton, height: f32, breath: f32, weight: f32) {
    let Some(hips) = skeleton.bone(B::Hips) else {
        return;
    };
    let at = skeleton.at(hips);
    let down = Vec3::new(0.0, CROSSED_AT * height, -0.03 * height);
    skeleton.move_to(hips, at.lerp(down, weight));
    skeleton.rotate(hips, Quat::from_rotation_x(-0.05 * weight));
    skeleton.rotate_bone(B::Chest, Vec3::X, -0.025 * breath * weight);
    for is_left in [true, false] {
        let out = side(is_left);
        let bones = LEGS[usize::from(is_left)];
        // One foot lies in front of the other one.
        let ahead = if is_left { 0.17 } else { 0.115 };
        let ankle = Vec3::new(-out * 0.055, 0.045, ahead) * height;
        let pole = Vec3::new(out, 0.18, 0.45);
        solve_limb(skeleton, bones, ankle, weight, pole);
        if let Some(foot) = skeleton.bone(bones[2]) {
            // On its outer side.
            let turn = Quat::from_rotation_y(-out * 1.1) * Quat::from_rotation_z(-out * 0.9);
            let lies = turn * skeleton.rest_turns[foot];
            skeleton.set_turn(foot, skeleton.turn(foot).slerp(lies, weight));
        }
    }
}

/// The back rests at an angle on the arm of the sofa, one leg is stretched out,
/// the knee of the other one is up a little and sways.
fn lie_back(skeleton: &mut Skeleton, height: f32, is_mirrored: bool, time: f32, weight: f32) {
    let Some(hips) = skeleton.bone(B::Hips) else {
        return;
    };
    let at = skeleton.at(hips);
    let down = Vec3::new(0.0, RECLINES_AT * height, 0.0);
    skeleton.move_to(hips, at.lerp(down, weight));
    skeleton.rotate(hips, Quat::from_rotation_x(-RECLINES * weight));
    skeleton.rotate_bone(B::Spine, Vec3::X, 0.12 * weight);
    skeleton.rotate_bone(B::Chest, Vec3::X, 0.14 * weight);
    skeleton.rotate_bone(B::Neck, Vec3::X, 0.3 * weight);
    for is_left in [true, false] {
        let out = side(is_left);
        let bones = LEGS[usize::from(is_left)];
        // The leg at the back of the sofa is the one drawn up.
        let is_up = is_left != is_mirrored;
        let sway = if is_up {
            0.02 * (time * 0.8).sin()
        } else {
            0.0
        };
        let (ankle, toes) = if is_up {
            (Vec3::new(out * 0.05, 0.045, 0.33), -0.1)
        } else {
            (Vec3::new(out * 0.045, 0.04, 0.485), -1.1)
        };
        let pole = Vec3::new(out * (0.15 + sway * 4.0), 1.0, 0.1);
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

//! The user takes it by the hand or by a foot: that goes with the pointer, and
//! it stays on its feet, or on the edge where it sits. Led by the hand it comes
//! along.

use glam::{Vec2, vec2};
use nudgeling_figure::pulled::Pull;
use nudgeling_figure::rig::BodyState;
use nudgeling_figure::{Gesture, Joint};
use nudgeling_protocol::WindowId;

use super::Controller;
use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::smoothstep;

/// How fast a hand and a foot follow the pointer (1/s).
const FOLLOWS: (f32, f32) = (32.0, 24.0);
/// It gives in to a hand and to a foot within this time (s), and takes them
/// back within that.
const GIVES: (f32, f32) = (0.15, 0.25);
const TAKES_BACK: (f32, f32) = (0.28, 0.48);
/// An arm reaches so far from its shoulder with the body leaning after it, a
/// leg so far from its hip (body heights).
const ARM: f32 = 0.38;
const LEG: f32 = 0.5;
/// Pulled further than this beyond it, up or at a foot, it is lifted; sideways
/// at the hand only by a real tug.
const LIFTS: f32 = 0.16;
const TUG: f32 = 0.75;
/// A foot as high as this lifts it too.
const FOOT_LIFTS: f32 = 0.6;
/// Led by the hand it goes this much faster per body height that is missing,
/// and at most so fast (body heights per second).
const HURRIES: f32 = 5.0;
const FASTEST: f32 = 0.85;

#[derive(Debug, Clone, Copy)]
struct Held {
    limb: Joint,
    /// From the pointer to the joint, pixels.
    grip: Vec2,
    /// Depth of the joint when it was taken.
    depth: f32,
    at: Vec2,
    weight: f32,
    is_held: bool,
    /// So long already (s).
    time: f32,
    /// Where it is led: -1 left, 1 right, 0 not.
    led: f32,
}

impl Held {
    const fn is_hand(&self) -> bool {
        matches!(self.limb, Joint::LHand | Joint::RHand)
    }
}

#[derive(Debug, Default)]
pub(super) struct Pulled {
    held: Option<Held>,
    pointer: Vec2,
}

impl Controller {
    /// It stands or sits on an edge, and could be taken by this hand or foot.
    #[must_use]
    pub fn can_be_pulled(&self, limb: Joint) -> bool {
        if self.sits_at_ease() {
            let is_hand = matches!(limb, Joint::LHand | Joint::RHand);
            return self.is_pulled().is_none() && (is_hand || !self.perch.crossed);
        }
        self.is_free() && !self.walk.is_moving && !self.rig.lies()
    }

    /// It sits upright on the edge of a window.
    #[must_use]
    pub fn sits_at_ease(&self) -> bool {
        self.is_at_rest()
            && self.carry.doll.is_none()
            && !self.perch.lies
            && self.perch.window != WindowId::FLOOR
    }

    /// The user takes it by this hand or foot, with the pointer there.
    pub fn take_by(&mut self, limb: Joint, pointer: Vec2) {
        let Some(joint) = self.rig.joint(limb).filter(|_| self.can_be_pulled(limb)) else {
            return;
        };
        self.stop_gesture();
        let at = self.space.world_to_screen(joint);
        self.pulled = Pulled {
            pointer,
            held: Some(Held {
                limb,
                grip: at - pointer,
                depth: joint.z,
                at,
                weight: 0.0,
                is_held: true,
                time: 0.0,
                led: 0.0,
            }),
        };
    }

    /// The pointer that holds it is there now.
    pub fn pull_to(&mut self, pointer: Vec2) {
        self.pulled.pointer = pointer;
    }

    /// How long the user has been holding its hand or foot (s).
    #[must_use]
    pub fn is_pulled(&self) -> Option<f32> {
        let held = self.pulled.held.as_ref()?;
        held.is_held.then_some(held.time)
    }

    /// Nobody holds it any more.
    pub fn free_limb(&mut self) {
        if let Some(held) = &mut self.pulled.held {
            held.is_held = false;
        }
    }

    /// Something it does by itself while it is held: it pulls away for what
    /// says no, and forgets about the rest.
    pub(super) fn pulls_away_for(&mut self, motion: Gesture) -> bool {
        let says_no = matches!(
            motion,
            Gesture::PushAwayLeft
                | Gesture::PushAwayRight
                | Gesture::Sulk
                | Gesture::Flinch
                | Gesture::ShakeHead
        );
        if says_no {
            self.free_limb();
        }
        says_no
    }

    /// The pointer pulls so hard that it loses the ground.
    #[must_use]
    pub fn is_lifted_by_it(&self) -> bool {
        let Some(held) = self.pulled.held.filter(|held| held.is_held) else {
            return false;
        };
        let height = self.height_px();
        let way = (self.pulled.pointer + held.grip - self.root_of(held.limb)) / height;
        if self.sits_at_ease() {
            // There it does not come along, and its feet are below its hips.
            return if held.is_hand() {
                way.length() > ARM + LIFTS
            } else {
                way.length() > LEG + LIFTS || -way.y > LIFTS
            };
        }
        if held.is_hand() {
            -way.y > ARM + LIFTS || way.length() > ARM + TUG
        } else {
            let up = (self.anchor.y - self.pulled.pointer.y - held.grip.y) / height;
            up > FOOT_LIFTS || way.length() > LEG + LIFTS
        }
    }

    /// Shoulder or hip of that hand or foot, desktop pixels.
    fn root_of(&self, limb: Joint) -> Vec2 {
        self.joint_px(match limb {
            Joint::LHand => Joint::LShoulder,
            Joint::RHand => Joint::RShoulder,
            Joint::LFoot => Joint::LHip,
            _ => Joint::RHip,
        })
    }

    pub(super) fn update_pull(&mut self, delta: f32) {
        let Some(mut held) = self.pulled.held else {
            return;
        };
        let is_hand = held.is_hand();
        let sits = self.sits_at_ease();
        let of = |pair: (f32, f32)| if is_hand { pair.0 } else { pair.1 };
        if self.is_carried() || self.busy || self.walk.is_moving || (self.is_seat_bound() && !sits)
        {
            // It has something else to do.
            held.is_held = false;
        }
        if held.is_held {
            held.time += delta;
            held.weight = (held.weight + delta / of(GIVES)).min(1.0);
            let share = 1.0 - (-delta * of(FOLLOWS)).exp();
            let to = self.pulled.pointer + held.grip;
            held.at = held.at.lerp(to, share);
            if is_hand && !sits {
                self.follow_hand(&mut held, delta);
            }
        } else {
            held.weight -= delta / of(TAKES_BACK);
            self.stop_following(&mut held);
        }
        if held.weight <= 0.0 && !held.is_held {
            self.pulled.held = None;
            self.rig.set_pull(None);
            return;
        }
        let at = self.space.screen_to_world(held.at, held.depth);
        let nearer = self.space.screen_to_world(held.at, held.depth + 0.1);
        self.rig.set_pull(Some(Pull {
            limb: held.limb,
            at,
            to_eye: nearer - at,
            weight: smoothstep(0.0, 1.0, held.weight),
            is_seated: self.is_seat_bound(),
        }));
        self.pulled.held = Some(held);
    }

    /// Goes where the hand is pulled, once its arm is too short.
    fn follow_hand(&mut self, held: &mut Held, delta: f32) {
        let height = self.height_px();
        let way = (held.at - self.root_of(held.limb)) / height;
        // What its arm reaches sideways at that height.
        let reach = (ARM * ARM - way.y * way.y).max(0.0).sqrt().max(ARM * 0.4);
        let missing = way.x.abs() - reach;
        // It starts late and comes all the way.
        let from = if held.led == 0.0 { 0.05 } else { -0.06 };
        if missing <= from {
            self.stop_following(held);
            return;
        }
        if held.led != way.x.signum() {
            held.led = way.x.signum();
            self.rig.set_facing(held.led);
        }
        let speed = ((missing + 0.08) * HURRIES).min(FASTEST) * height;
        let x = self.anchor.x + held.led * speed * delta;
        let layout = &self.space.layout;
        let x = layout.walkable_x(self.anchor, x, SIDE_MARGIN);
        self.anchor = vec2(x, layout.walk_height(layout.index_at(self.anchor), x));
        self.sync_position();
        self.step_along(held.led, delta);
    }

    fn stop_following(&mut self, held: &mut Held) {
        if held.led == 0.0 {
            return;
        }
        held.led = 0.0;
        if self.is_let_go() && !self.is_carried() && !self.busy && !self.walk.is_moving {
            self.rig.set_body_state(BodyState::Idle);
            self.rig.set_facing(0.0);
        }
    }

    /// The hand or foot that somebody holds, which it looks at.
    pub(super) fn held_limb(&self) -> Option<glam::Vec3> {
        let held = self.pulled.held.filter(|held| held.is_held)?;
        self.rig.joint(held.limb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, run, snowwhite};

    fn holds(limb: Joint, by: Vec2, seconds: f32) -> Controller {
        let mut c = snowwhite(BodyState::Idle);
        let from = c.joint_px(limb);
        c.take_by(limb, from);
        for step in 1..=20 {
            c.pull_to(from + by * c.height_px() * step as f32 / 20.0);
            c.update(DT);
            c.rig_mut().update(DT);
        }
        for _ in 0..(seconds / DT) as usize {
            c.update(DT);
            c.rig_mut().update(DT);
        }
        c
    }

    #[test]
    fn its_hand_goes_along_and_its_feet_stay() {
        for (limb, side) in [(Joint::LHand, 1.0), (Joint::RHand, -1.0)] {
            let before = snowwhite(BodyState::Idle);
            let by = vec2(0.12 * side, -0.2);
            let c = holds(limb, by, 0.5);
            let height = c.height_px();
            let to = before.joint_px(limb) + by * height;
            let off = c.joint_px(limb).distance(to) / height;
            assert!(off < 0.03, "{limb:?} is {off} beside the pointer");
            for foot in [Joint::LFoot, Joint::RFoot] {
                let moved = c.joint_px(foot).distance(before.joint_px(foot)) / height;
                assert!(moved < 0.015, "{foot:?} {moved}");
            }
            assert_eq!(c.anchor, before.anchor);
            assert!(!c.is_free() && !c.is_carried() && !c.is_lifted_by_it());
        }
    }

    #[test]
    fn stands_on_one_leg_while_its_foot_is_held() {
        for (limb, other, side) in [
            (Joint::LFoot, Joint::RFoot, 1.0),
            (Joint::RFoot, Joint::LFoot, -1.0),
        ] {
            let before = snowwhite(BodyState::Idle);
            let c = holds(limb, vec2(0.06 * side, -0.16), 0.8);
            let height = c.height_px();
            let up = (before.joint_px(limb).y - c.joint_px(limb).y) / height;
            assert!((0.12..0.2).contains(&up), "{limb:?} is up {up}");
            let moved = c.joint_px(other).distance(before.joint_px(other)) / height;
            assert!(moved < 0.015, "{other:?} {moved}");
            let hips = (c.joint_px(Joint::Hips).x - before.joint_px(Joint::Hips).x) * side;
            assert!(hips < 0.0, "over the other foot");
        }
    }

    #[test]
    fn comes_along_when_led_and_is_lifted_by_a_tug() {
        let before = snowwhite(BodyState::Idle);
        let c = holds(Joint::RHand, vec2(-0.7, -0.1), 2.5);
        let went = (before.anchor.x - c.anchor.x) / c.height_px();
        assert!((0.25..0.8).contains(&went), "{went}");
        assert!(!c.is_stepping(), "it is there");
        assert_eq!(c.anchor.y, before.anchor.y);
        assert!(holds(Joint::RHand, vec2(0.0, -1.0), 0.0).is_lifted_by_it());
        assert!(holds(Joint::RFoot, vec2(0.0, -0.8), 0.0).is_lifted_by_it());
    }

    fn holds_seated(limb: Joint, by: Vec2) -> (Controller, Controller) {
        let sits = || {
            let mut c = snowwhite(BodyState::Sit);
            c.perch.state = super::super::perch::Perch::Seated;
            c.perch.window = WindowId(7);
            c.perch.seat = c.anchor - c.seat_drop();
            run(&mut c, 0.5);
            c
        };
        let (before, mut c) = (sits(), sits());
        let from = c.joint_px(limb);
        c.take_by(limb, from);
        c.pull_to(from + by * c.height_px());
        for _ in 0..60 {
            c.update(DT);
            c.rig_mut().update(DT);
        }
        (before, c)
    }

    #[test]
    fn gives_its_hand_and_foot_while_it_sits() {
        for (limb, by, within) in [
            (Joint::LHand, vec2(0.1, -0.15), 0.02),
            (Joint::RHand, vec2(-0.1, -0.15), 0.02),
            (Joint::LFoot, vec2(0.05, -0.08), 0.02),
            (Joint::RFoot, vec2(-0.05, -0.08), 0.02),
        ] {
            let (before, c) = holds_seated(limb, by);
            let height = c.height_px();
            let to = before.joint_px(limb) + by * height;
            let off = c.joint_px(limb).distance(to) / height;
            assert!(off < within, "{limb:?} is {off} beside the pointer");
            let hips = c
                .joint_px(Joint::Hips)
                .distance(before.joint_px(Joint::Hips));
            assert!(hips / height < 0.01, "{limb:?} moved the hips by {hips}");
            assert!(c.is_at_rest() && !c.is_lifted_by_it());
        }
        for limb in [Joint::LHand, Joint::LFoot] {
            let (_, c) = holds_seated(limb, vec2(0.1, -0.95));
            assert!(c.is_lifted_by_it(), "{limb:?}");
        }
    }

    #[test]
    fn takes_its_hand_back() {
        let mut c = holds(Joint::LHand, vec2(0.12, -0.2), 0.5);
        assert!(c.is_pulled().is_some_and(|time| time > 0.4));
        c.play(Gesture::Wave);
        assert!(!c.is_gesturing(), "somebody holds its hand");
        c.play(Gesture::PushAwayLeft);
        assert!(c.is_gesturing() && c.is_pulled().is_none());
        let mut c = holds(Joint::LHand, vec2(0.12, -0.2), 0.5);
        c.free_limb();
        run(&mut c, 1.0);
        assert!(c.is_free() && c.pulled.held.is_none());
    }
}

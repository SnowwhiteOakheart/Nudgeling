//! Thrown into the air by its window it sometimes misses its seat: it slides
//! past the edge, catches it with both hands, dangles there and pulls itself up
//! again.

use glam::{Vec2, vec2};
use nudgeling_figure::Joint;
use nudgeling_figure::rig::BodyState;

use super::Controller;
use super::perch::{GRIP_DEPTH, GRIP_WIDTH, Perch, REACH};
use crate::geom::{Rng, smoothstep};

/// How often it misses its seat.
const MISSES: f32 = 0.4;
/// Below its feet there has to be this much room, in body heights.
const ROOM: f32 = 0.06;
/// Its hands are at the edge after this share of the way down.
const GRABS: f32 = 0.7;
/// Dangles for so long (s).
pub(super) const DANGLES_S: f32 = 2.6;
/// How far it swings (radians), how fast (radians per second), and how soon
/// that ends (1/s).
const SWINGS: f32 = 0.3;
const PACE: f32 = 4.6;
const FADES: f32 = 0.75;
/// Its arms give a little when they stop the fall, in body heights.
const SPRINGS: f32 = 0.035;

#[derive(Debug)]
pub(super) struct Slipping {
    /// How often it misses its seat, `0.0..=1.0`.
    misses: f32,
    rng: Rng,
    /// It hangs there because it slipped, not on its way up.
    has_slipped: bool,
    /// How far it has fallen past its seat, and how fast (px, px/s).
    way: f32,
    speed: f32,
    /// Its hands when it began, from its feet (px).
    hands: [Vec2; 2],
    /// The side it swings to first.
    side: f32,
}

impl Default for Slipping {
    fn default() -> Self {
        Self {
            misses: MISSES,
            rng: Rng::default(),
            has_slipped: false,
            way: 0.0,
            speed: 0.0,
            hands: [Vec2::ZERO; 2],
            side: 1.0,
        }
    }
}

impl Controller {
    /// How often it misses its seat when it is thrown into the air, from 0
    /// (never) to 1 (always).
    pub const fn set_misses(&mut self, share: f32) {
        self.slip.misses = share;
    }

    /// Slides past the edge or dangles from it.
    pub(super) fn has_slipped(&self) -> bool {
        self.slip.has_slipped && (Perch::Slip..=Perch::PullUp).contains(&self.perch.state)
    }

    /// It can hang from the edge without standing on the floor.
    fn has_room_below(&self) -> bool {
        let seat = self.perch.seat;
        self.space.layout.floor_at(seat) - seat.y > (REACH + ROOM) * self.height_px()
    }

    /// Back at its seat with this speed (px/s): does it miss it?
    pub(super) fn may_slip(&mut self, speed: f32) {
        if self.slip.rng.share() >= self.slip.misses || !self.has_room_below() {
            return;
        }
        let side = if self.slip.rng.share() < 0.5 {
            -1.0
        } else {
            1.0
        };
        self.stop_gesture();
        self.slip.has_slipped = true;
        self.slip.way = 0.0;
        self.slip.speed = speed;
        self.slip.side = side;
        self.slip.hands =
            [Joint::LHand, Joint::RHand].map(|hand| self.joint_px(hand) - self.anchor);
        self.perch.state = Perch::Slip;
        self.rig.set_facing(0.0);
        // Its legs hang down straight.
        self.rig.set_body_state(BodyState::Idle);
    }

    /// Down past the edge.
    pub(super) fn update_slip(&mut self, delta: f32, gravity: f32) {
        let (from, to) = (self.seat_anchor(), self.hang_anchor());
        let speed = self.slip.speed + gravity * self.height_px() * delta;
        self.slip.way += 0.5 * (self.slip.speed + speed) * delta;
        self.slip.speed = speed;
        let share = (self.slip.way / (to.y - from.y).max(1.0)).min(1.0);
        self.anchor = from.lerp(to, share);
        self.sync_position();
        let grabs = smoothstep(0.0, GRABS, share);
        let grip = vec2(self.height_px() * GRIP_WIDTH, 0.0);
        let [left, right] = [(0, grip), (1, -grip)].map(|(i, grip)| {
            let was = self.anchor + self.slip.hands[i];
            (self.space).screen_to_world(was.lerp(self.perch.seat + grip, grabs), GRIP_DEPTH)
        });
        self.perch.hands_on_edge = true;
        self.rig.set_hand_targets(left, right, 1.0);
        if share >= 1.0 {
            self.hang();
        }
    }

    /// How far it swings to the side after `time` at the edge (radians), and
    /// how much its arms give (body heights).
    fn dangles(&self, time: f32) -> (f32, f32) {
        let rests = 1.0 - smoothstep(DANGLES_S - 0.5, DANGLES_S, time);
        let swing = SWINGS * (time * PACE).sin() * (-time * FADES).exp() * rests;
        let spring = SPRINGS * (time * 11.0).sin().abs() * (-time * 5.0).exp();
        (self.slip.side * swing, spring)
    }

    /// Where its feet are while it dangles.
    pub(super) fn dangling_anchor(&self, time: f32) -> Vec2 {
        let (swing, spring) = self.dangles(time);
        self.perch.seat + Vec2::from(swing.sin_cos()) * self.height_px() * (REACH - spring)
    }

    /// It is tipped that far because it dangles.
    pub(super) fn dangling_tilt(&self) -> Option<f32> {
        (self.perch.state == Perch::Hang && self.has_slipped())
            .then(|| -self.dangles(self.perch.jump_time).0)
    }

    /// Time to pull itself up; at once if the floor comes too near.
    pub(super) fn has_dangled(&self) -> bool {
        self.perch.jump_time >= DANGLES_S || !self.has_room_below()
    }

    /// A usual way up to the edge.
    pub(super) const fn climbs_up(&mut self) {
        self.slip.has_slipped = false;
    }
}

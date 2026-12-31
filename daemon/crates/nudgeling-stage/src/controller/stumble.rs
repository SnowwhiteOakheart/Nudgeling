//! The window it leaned on is gone: a few quick steps, arms flailing, and it
//! has its balance back.

use glam::vec2;
use nudgeling_figure::Gesture;
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::Loss;

use super::perch::Perch;
use super::{Controller, Event};
use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::{lerp, smoothstep};

/// Until it stands still again (s).
const LASTS_S: f32 = 1.35;
/// The part of that in which it takes steps.
const STEPS: f32 = 0.6;
/// How far it gets, in body heights.
const WAY: f32 = 0.34;
/// How far it tips over at most, about (radians).
const TIPS: f32 = 0.34;

#[derive(Debug)]
pub(super) struct Stumbling {
    /// Where the window was: -1 left, 1 right.
    side: f32,
    time: f32,
    /// Where it started, desktop x.
    from: f32,
    /// How far it leaned then.
    tilt: f32,
}

impl Controller {
    /// Finds its feet again.
    #[must_use]
    pub fn is_stumbling(&self) -> bool {
        self.stumbling.is_some()
    }

    pub(super) fn stumble(&mut self, side: f32) {
        self.stop_gesture();
        self.walk.is_moving = false;
        self.perch.state = Perch::None;
        self.stumbling = Some(Stumbling {
            side,
            time: 0.0,
            from: self.anchor.x,
            tilt: self.lean.tilt,
        });
        self.rig.set_facing(side * 0.7);
        self.rig
            .set_walk_speed(self.rig.height() * WAY / (LASTS_S * STEPS) * 1.6);
        self.rig.set_body_state(BodyState::Walk);
        self.events.push(Event::SupportLost(Loss::Stumbled));
    }

    pub(super) fn update_stumble(&mut self, delta: f32) {
        let Some(mut now) = self.stumbling.take() else {
            return;
        };
        // Somebody wants something else from it. The tilt goes back by itself.
        if self.is_carried() || self.walk.is_moving || self.busy || self.is_seat_bound() {
            self.set_hands_px(self.anchor, self.anchor, 0.0);
            return;
        }
        let had = now.time / LASTS_S;
        now.time += delta;
        let share = (now.time / LASTS_S).min(1.0);
        let height = self.height_px();
        let way = 1.0 - (1.0 - (share / STEPS).min(1.0)).powi(2);
        let to = now.from + now.side * WAY * height * way;
        self.anchor.x = self.space.layout.walkable_x(self.anchor, to, SIDE_MARGIN);
        self.sync_position();
        if had < STEPS && share >= STEPS {
            self.rig.set_body_state(BodyState::Idle);
            self.rig.set_facing(0.0);
        }
        if share >= 1.0 {
            self.set_tilt(0.0);
            self.set_hands_px(self.anchor, self.anchor, 0.0);
            // How embarrassing.
            self.play(Gesture::TouchNeck);
            return;
        }
        let sways = TIPS * (-2.6 * share).exp() * (share * 8.0).sin();
        let calm = 1.0 - smoothstep(0.7, 1.0, share);
        self.set_tilt((now.tilt * (1.0 - share) + now.side * sways) * calm);
        let swing = 0.13 * (now.time * 15.0).sin();
        let at = |x: f32, y: f32| self.anchor + vec2(x, -y) * height;
        let (left, right) = (at(0.33, 0.68 + swing), at(-0.33, 0.68 - swing));
        let weight = smoothstep(0.0, 0.12, share) * calm;
        self.hold_in_front(left, right, lerp(0.0, 0.9, weight));
        self.stumbling = Some(now);
    }

    fn set_tilt(&mut self, tilt: f32) {
        self.lean.tilt = tilt;
        self.rig.set_tilt(tilt);
    }
}

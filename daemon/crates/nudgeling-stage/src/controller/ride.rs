//! The user shakes the window it sits on: it clings to the edge, waves its arms
//! to keep its balance or enjoys the ride, and falls off if that goes too far.

use std::collections::VecDeque;

use glam::{Vec2, Vec3, vec2};
use nudgeling_protocol::{Ride, Shake};

use super::carry::TOPPLE_SPEED;
use super::perch::Perch;
use super::{Controller, Event};
use crate::geom::move_toward;

/// The movements of this long count (s).
const MEMORY_S: f64 = 1.2;
/// Turns of the window within that time; moving it somewhere has none.
const TURNS: usize = 2;
/// A turn counts after this way back, in body heights: a hand trembles.
const SWING: f32 = 0.06;
/// Way within that time, in body heights: it rocks, and it is wild.
const ROCKS: f32 = 0.8;
const WILD: f32 = 3.4;
/// It holds on so long while it is wild (s).
const HOLDS_ON_S: f32 = 1.3;
/// Goes on a little after the window rests (s).
const CALMS_S: f32 = 0.7;
/// Then it is a new ride (s).
const NEXT_RIDE_S: f32 = 5.0;
/// Its hands on the edge, from the middle, in body heights.
const GRIP: f32 = 0.13;

/// Course of the window along one axis.
#[derive(Debug, Clone, Copy, Default)]
struct Axis {
    dir: f32,
    extreme: f32,
}

impl Axis {
    /// `true` if it turned around.
    fn turned(&mut self, at: f32, swing: f32) -> bool {
        if self.dir == 0.0 {
            if (at - self.extreme).abs() >= swing {
                self.dir = (at - self.extreme).signum();
                self.extreme = at;
            }
            return false;
        }
        if (at - self.extreme) * self.dir >= 0.0 {
            self.extreme = at;
            return false;
        }
        if (at - self.extreme).abs() < swing {
            return false;
        }
        self.dir = -self.dir;
        self.extreme = at;
        true
    }
}

#[derive(Debug, Default)]
pub(super) struct Riding {
    /// How it takes that.
    how: Ride,
    /// When it moved, and how far (px).
    path: VecDeque<(f64, f32)>,
    turns: VecDeque<f64>,
    axes: [Axis; 2],
    /// How much its arms are up, `0.0..=1.0`.
    weight: f32,
    /// Goes on for (s).
    left: f32,
    wild_s: f32,
    /// What was told of this ride, and how long ago it ended.
    told: Option<Shake>,
    rested_s: f32,
}

impl Riding {
    fn moved(&mut self, from: Vec2, to: Vec2, now: f64, height: f32) {
        let is_new = self.path.back().is_none_or(|(at, _)| now - at > MEMORY_S);
        if is_new {
            self.axes = [from.x, from.y].map(|extreme| Axis { dir: 0.0, extreme });
        }
        self.path.push_back((now, from.distance(to)));
        for (axis, at) in self.axes.iter_mut().zip(to.to_array()) {
            if axis.turned(at, height * SWING) {
                self.turns.push_back(now);
            }
        }
    }

    /// How it is shaken right now.
    fn shaken(&mut self, now: f64, height: f32) -> Option<Shake> {
        while self.path.front().is_some_and(|(at, _)| now - at > MEMORY_S) {
            self.path.pop_front();
        }
        while self.turns.front().is_some_and(|at| now - at > MEMORY_S) {
            self.turns.pop_front();
        }
        let way = self.path.iter().map(|(_, way)| way).sum::<f32>() / height.max(1.0);
        if self.turns.len() < TURNS || way < ROCKS {
            None
        } else if way < WILD {
            Some(Shake::Rocks)
        } else {
            Some(Shake::Wild)
        }
    }
}

impl Controller {
    /// How it takes it from now on when its window is shaken.
    pub const fn set_ride(&mut self, how: Ride) {
        self.riding.how = how;
    }

    pub(super) fn seat_moved(&mut self, from: Vec2, to: Vec2) {
        let height = self.height_px();
        self.riding.moved(from, to, self.time, height);
    }

    /// Its arms belong to the ride.
    pub(super) fn is_riding(&self) -> bool {
        self.riding.weight > 0.0
    }

    pub(super) fn update_ride(&mut self, delta: f32) {
        let sits = self.perch.state == Perch::Seated && !self.is_carried() && !self.busy;
        let height = self.height_px();
        let shaken = if sits {
            self.riding.shaken(self.time, height)
        } else {
            None
        };
        let ride = &mut self.riding;
        if let Some(shake) = shaken {
            ride.left = CALMS_S;
            ride.rested_s = 0.0;
            if ride.told.is_none_or(|told| told < shake) {
                ride.told = Some(shake);
                self.events.push(Event::Shaken(shake));
            }
        } else {
            ride.left = (ride.left - delta).max(0.0);
            ride.rested_s += delta;
            if ride.rested_s > NEXT_RIDE_S {
                ride.told = None;
            }
        }
        ride.wild_s = if shaken == Some(Shake::Wild) {
            ride.wild_s + delta
        } else {
            (ride.wild_s - delta).max(0.0)
        };
        if ride.wild_s > HOLDS_ON_S {
            self.is_thrown_off();
            return;
        }
        let was = ride.weight;
        let goal = if sits && ride.left > 0.0 { 1.0 } else { 0.0 };
        ride.weight = move_toward(ride.weight, goal, delta * 5.0);
        let (weight, how) = (ride.weight, ride.how);
        if weight > 0.0 {
            self.stop_gesture();
            self.sit_up();
            #[allow(clippy::cast_possible_truncation)]
            let time = (self.time % 100.0) as f32;
            let seat = self.seat_px();
            let at = |x: f32, y: f32| seat + vec2(x, -y) * height;
            match how {
                Ride::Clings => self.hold_edge(GRIP, weight),
                Ride::Balances => {
                    let swing = (time * 9.0).sin() * 0.1;
                    self.hold_in_front(at(0.36, 0.3 + swing), at(-0.36, 0.3 - swing), weight);
                }
                Ride::Enjoys => {
                    let swing = (time * 7.0).sin() * 0.03;
                    self.hold_in_front(at(0.2 + swing, 0.66), at(-0.2 + swing, 0.66), weight);
                }
            }
        } else if was > 0.0 {
            self.set_hands_px(self.anchor, self.anchor, 0.0);
        }
    }

    /// Shaken too hard: loses its hold and tumbles down.
    fn is_thrown_off(&mut self) {
        let side = self.riding.axes[0].dir;
        self.riding = Riding {
            how: self.riding.how,
            told: Some(Shake::ThrownOff),
            ..Riding::default()
        };
        self.events.push(Event::Shaken(Shake::ThrownOff));
        self.set_hands_px(self.anchor, self.anchor, 0.0);
        self.falls_over(if side < 0.0 { -1.0 } else { 1.0 });
    }

    /// Loses its balance where it is, also up on a window.
    pub fn falls_over(&mut self, side: f32) {
        self.falls_with(Vec3::new(side * TOPPLE_SPEED, 0.0, 0.0));
    }

    /// Falls off with this speed (m/s).
    pub(super) fn falls_with(&mut self, push: Vec3) {
        self.walk.is_moving = false;
        self.perch.state = Perch::None;
        self.rig.set_facing(0.0);
        self.topple_with(push);
        if !self.is_carried() {
            self.fall_to_floor();
        }
    }
}

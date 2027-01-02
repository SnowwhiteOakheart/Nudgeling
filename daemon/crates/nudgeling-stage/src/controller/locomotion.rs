//! Walking and floating.

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::Locomotion;

use super::perch::Perch;
use super::{Controller, Event};
use crate::body::carry_physics::SIDE_MARGIN;
use crate::body::stride::{FLOATING, Stride, WALKING};
use crate::geom::lerp;

const DEFAULT_SPEED: f32 = 220.0;
/// Fastest way up or down between two floors (px/s).
const CLIMB_SPEED: f32 = 420.0;
/// From standing it first turns towards a way longer than this, in body
/// heights,
const AIM_WAY: f32 = 0.6;
/// for so long (s).
const AIM_S: f32 = 0.25;
/// The clip of the steps is never asked to be slower than this (m/s).
const SLOWEST_CLIP: f32 = 0.1;
/// Moved along by something else it takes steps from this speed on, and stands
/// again below the second one (body heights per second).
const LED: (f32, f32) = (0.06, 0.03);
/// How long it takes to notice a new speed then (s).
const LED_S: f32 = 0.08;

#[derive(Debug, Default)]
pub(super) struct Walk {
    pub is_moving: bool,
    pub target: Vec2,
    /// Full speed of this way (px/s); how fast it is right now is in `stride`.
    pub speed: f32,
    floats: bool,
    stride: Stride,
    /// The way it goes, a unit vector.
    heading: Vec2,
    /// The side it turned to for this way: -1, 1, or 0 for none yet.
    faces: f32,
    /// Still looks where it is going to go (s).
    aim_s: f32,
    led: Option<Led>,
}

/// Something else moves it along: a window that it pushes, or that pushes it.
#[derive(Debug, Clone, Copy)]
struct Led {
    /// Where it was before.
    x: f32,
    /// Smoothed (px/s), to the right is positive.
    speed: f32,
    steps: bool,
}

impl Controller {
    pub fn teleport(&mut self, to: Vec2) {
        self.anchor = to;
        self.walk.is_moving = false;
        self.sync_position();
    }

    /// `speed` in pixels per second, 0 = as usual.
    pub fn move_to(&mut self, to: Vec2, locomotion: Locomotion, speed: f32) {
        self.perch.next = None;
        let was = std::mem::replace(&mut self.perch.state, Perch::None);
        if was > Perch::Approach && locomotion == Locomotion::Walk {
            self.carry.walk_after = Some(to.x);
            self.walk.speed = speed;
            self.fall_to_floor();
            if self.is_carried() {
                return;
            }
            // Still on the floor.
            self.carry.walk_after = None;
        }
        if !self.is_carried() {
            self.start_moving(to, locomotion, speed);
        }
    }

    /// Walks there without stopping to look first: it is after something, or
    /// it has no time.
    pub(crate) fn hurry_to(&mut self, to: Vec2, speed: f32) {
        self.move_to(to, Locomotion::Walk, speed);
        self.walk.aim_s = 0.0;
    }

    /// The side it is about to walk to, while it still looks there: -1 or 1.
    pub(super) fn aims_to(&self) -> Option<f32> {
        (self.walk.is_moving && self.walk.aim_s > 0.0).then_some(self.walk.faces)
    }

    /// A new target during a walk keeps the speed it has.
    pub(super) fn start_moving(&mut self, mut to: Vec2, locomotion: Locomotion, speed: f32) {
        if locomotion == Locomotion::Walk {
            // Only as far as the monitors are connected, on their floor line.
            let layout = &self.space.layout;
            to.x = layout.walkable_x(self.anchor, to.x, SIDE_MARGIN);
            to.y = layout.walk_height(layout.index_at(self.anchor), to.x);
        }
        if locomotion == Locomotion::Float {
            // Not into the taskbar.
            to.y = to.y.min(self.space.layout.floor_at(to));
        }
        if locomotion == Locomotion::Teleport {
            self.teleport(to);
            self.events.push(Event::Arrived);
            return;
        }
        let mut speed = if speed > 0.0 { speed } else { DEFAULT_SPEED };
        if locomotion == Locomotion::Walk {
            speed *= self.pace();
        }
        let floats = locomotion == Locomotion::Float;
        self.walk.led = None;
        let dx = to.x - self.anchor.x;
        let stood = !self.walk.is_moving;
        if stood || self.walk.floats != floats {
            let is_long = dx.abs() > AIM_WAY * self.height_px();
            self.walk = Walk {
                aim_s: if stood && !floats && is_long {
                    AIM_S
                } else {
                    0.0
                },
                ..Walk::default()
            };
            if dx.abs() > 2.0 {
                self.walk.faces = dx.signum();
                self.rig.set_facing(self.walk.faces);
            }
        }
        self.walk.is_moving = true;
        self.walk.target = to;
        self.walk.speed = speed;
        self.walk.floats = floats;
        self.pace_the_steps();
        self.rig.set_body_state(if self.walk.aim_s > 0.0 {
            BodyState::Idle
        } else if floats {
            BodyState::Float
        } else {
            BodyState::Walk
        });
    }

    #[must_use]
    pub fn is_walking(&self) -> bool {
        self.walk.is_moving
    }

    /// Walks on its feet: on the floor or on a window, but not in the air.
    #[must_use]
    pub fn is_stepping(&self) -> bool {
        let walks = self.walk.is_moving
            && !self.walk.floats
            && self.walk.aim_s <= 0.0
            && self.is_on_walkway();
        self.visible && (walks || self.is_led() || self.walks_on_window())
    }

    /// Once per frame while something else moves it over the floor: its feet go
    /// along, backwards if it looks the other way. `faces`: -1 left, 1 right.
    pub(crate) fn step_along(&mut self, faces: f32, delta: f32) {
        let x = self.anchor.x;
        let mut led = self.walk.led.unwrap_or(Led {
            x,
            speed: 0.0,
            steps: false,
        });
        if delta > 0.0 {
            let speed = (x - led.x) / delta;
            led.speed += (speed - led.speed) * (delta / LED_S).min(1.0);
            led.x = x;
        }
        let stepped = led.steps;
        let from = if stepped { LED.1 } else { LED.0 };
        led.steps = led.speed.abs() > from * self.height_px() && self.is_on_walkway();
        self.walk.led = Some(led);
        if led.steps {
            let speed = led.speed * faces.signum() / self.space.pixels_per_meter();
            self.rig.set_walk_speed(speed);
            self.rig.set_body_state(BodyState::Walk);
        } else if stepped {
            self.rig.set_body_state(BodyState::Idle);
        }
    }

    /// Something moves it along, and its feet go with it.
    pub(super) fn is_led(&self) -> bool {
        self.walk.led.is_some_and(|led| led.steps)
    }

    /// Nothing moves it along any more; `true`: something did.
    pub(super) fn is_let_go(&mut self) -> bool {
        self.walk.led.take().is_some()
    }

    pub fn stop_moving(&mut self) {
        self.walk.is_moving = false;
        self.walk.led = None;
        self.rig.set_body_state(BodyState::Idle);
    }

    fn arrive(&mut self) {
        self.stop_moving();
        self.events.push(Event::Arrived);
    }

    /// The steps go as fast as the way, so that the feet do not slide.
    fn pace_the_steps(&mut self) {
        let speed = self.walk.stride.speed().abs() / self.space.pixels_per_meter();
        self.rig.set_walk_speed(speed.max(SLOWEST_CLIP));
    }

    pub(super) fn update_locomotion(&mut self, mut delta: f32) {
        if !self.walk.is_moving {
            return;
        }
        if self.walk.aim_s > 0.0 {
            let looks = delta.min(self.walk.aim_s);
            self.walk.aim_s -= looks;
            delta -= looks;
            if delta <= 0.0 {
                return;
            }
        }
        if !self.walk.floats && self.is_on_walkway() {
            self.step_along_floor(delta);
            return;
        }
        let way = self.walk.target - self.anchor;
        let (step, is_there) = self.stride_on(way, way.length(), delta);
        self.anchor = if is_there {
            self.walk.target
        } else {
            self.anchor + self.walk.heading * step
        };
        self.sync_position();
        self.rig.set_body_state(if self.walk.floats {
            BodyState::Float
        } else {
            BodyState::Walk
        });
        if is_there {
            self.arrive();
        }
    }

    /// How far it gets along `way` of length `rest`, and whether it is there.
    /// Turns it towards the target once it no longer goes the other way.
    fn stride_on(&mut self, way: Vec2, rest: f32, delta: f32) -> (f32, bool) {
        let toward = way.normalize_or_zero();
        if toward != Vec2::ZERO {
            if toward.dot(self.walk.heading) < 0.0 {
                self.walk.stride.turn_around();
            }
            self.walk.heading = toward;
        }
        let gait = if self.walk.floats { FLOATING } else { WALKING };
        let step = self.walk.stride.advance(rest, self.walk.speed, gait, delta);
        self.pace_the_steps();
        let side = self.walk.target.x - self.anchor.x;
        if self.walk.stride.speed() >= 0.0 && side.abs() > 2.0 && side.signum() != self.walk.faces {
            self.walk.faces = side.signum();
            self.rig.set_facing(self.walk.faces);
        }
        step
    }

    /// Standing on the floor or on a ramp between two floors.
    fn is_on_walkway(&self) -> bool {
        let layout = &self.space.layout;
        (self.anchor.y - layout.walk_height(layout.index_at(self.anchor), self.anchor.x)).abs()
            < 2.0
    }

    /// One step along the floor line; hovers up or down where two floors meet.
    fn step_along_floor(&mut self, delta: f32) {
        let dx = self.walk.target.x - self.anchor.x;
        let (step, _) = self.stride_on(vec2(dx, 0.0), dx.abs(), delta);
        let layout = &self.space.layout;
        let way = layout.index_at(self.anchor);
        let mut x = self.anchor.x + self.walk.heading.x * step;
        let mut y = layout.walk_height(way, x);
        // On a steep ramp the way gets longer: slow down so it does not shoot up.
        let climb = (y - self.anchor.y).abs();
        let most = self.walk.speed.max(CLIMB_SPEED) * delta;
        if climb > most {
            x = lerp(self.anchor.x, x, most / climb);
            y = layout.walk_height(way, x);
        }
        let is_on_ramp = (y - layout.floor_at(vec2(x, y))).abs() > 2.0;
        self.rig.set_body_state(if is_on_ramp {
            BodyState::Float
        } else {
            BodyState::Walk
        });
        self.anchor = vec2(x, y);
        let is_there = (x - self.walk.target.x).abs() < 0.01;
        if is_there {
            self.anchor.x = self.walk.target.x;
        }
        self.sync_position();
        if is_there {
            self.arrive();
        }
    }

    pub(super) fn sync_position(&mut self) {
        let hop = Vec3::Y * self.gesture.hop;
        self.rig.set_position(self.ground() + self.offset + hop);
    }

    /// Where it stands, world space.
    #[must_use]
    pub fn ground(&self) -> Vec3 {
        self.space.screen_to_world(self.anchor, 0.0)
    }

    /// Moves the picture of the figure (m), because it sits or lies on
    /// something.
    pub fn offset(&mut self, meters: Vec3) {
        if self.offset != meters {
            self.offset = meters;
            self.sync_position();
        }
    }
}

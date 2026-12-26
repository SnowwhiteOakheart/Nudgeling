//! Walking and floating.

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::Locomotion;

use super::perch::Perch;
use super::{Controller, Event};
use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::{lerp, move_toward};

const DEFAULT_SPEED: f32 = 220.0;
/// Fastest way up or down between two floors (px/s).
const CLIMB_SPEED: f32 = 420.0;

#[derive(Debug, Default)]
pub(super) struct Walk {
    pub is_moving: bool,
    pub target: Vec2,
    pub speed: f32,
    floats: bool,
}

impl Controller {
    pub fn teleport(&mut self, to: Vec2) {
        self.anchor = to;
        self.walk.is_moving = false;
        self.sync_position();
    }

    /// `speed` in pixels per second, 0 = as usual.
    pub fn move_to(&mut self, to: Vec2, locomotion: Locomotion, speed: f32) {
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
        self.walk = Walk {
            is_moving: true,
            target: to,
            speed,
            floats: locomotion == Locomotion::Float,
        };
        self.rig
            .set_walk_speed(speed / self.space.pixels_per_meter());
        self.rig.set_body_state(if self.walk.floats {
            BodyState::Float
        } else {
            BodyState::Walk
        });
        let dx = to.x - self.anchor.x;
        if dx.abs() > 2.0 {
            self.rig.set_facing(dx.signum());
        }
    }

    #[must_use]
    pub fn is_walking(&self) -> bool {
        self.walk.is_moving
    }

    /// Walks on its feet: on the floor or on a window, but not in the air.
    #[must_use]
    pub fn is_stepping(&self) -> bool {
        let walks = self.walk.is_moving && !self.walk.floats && self.is_on_walkway();
        self.visible && (walks || self.walks_on_window())
    }

    pub fn stop_moving(&mut self) {
        self.walk.is_moving = false;
        self.rig.set_body_state(BodyState::Idle);
    }

    fn arrive(&mut self) {
        self.stop_moving();
        self.events.push(Event::Arrived);
    }

    pub(super) fn update_locomotion(&mut self, delta: f32) {
        if !self.walk.is_moving {
            return;
        }
        if !self.walk.floats && self.is_on_walkway() {
            self.step_along_floor(delta);
            return;
        }
        let way = self.walk.target - self.anchor;
        let step = self.walk.speed * delta;
        let is_there = way.length() <= step;
        self.anchor = if is_there {
            self.walk.target
        } else {
            self.anchor + way.normalize_or_zero() * step
        };
        self.sync_position();
        if is_there {
            self.arrive();
        }
    }

    /// Standing on the floor or on a ramp between two floors.
    fn is_on_walkway(&self) -> bool {
        let layout = &self.space.layout;
        (self.anchor.y - layout.walk_height(layout.index_at(self.anchor), self.anchor.x)).abs()
            < 2.0
    }

    /// One step along the floor line; hovers up or down where two floors meet.
    fn step_along_floor(&mut self, delta: f32) {
        let layout = &self.space.layout;
        let way = layout.index_at(self.anchor);
        let mut x = move_toward(self.anchor.x, self.walk.target.x, self.walk.speed * delta);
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

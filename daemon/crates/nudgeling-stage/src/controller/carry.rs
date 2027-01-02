//! Being carried by the user, falling, landing.

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::rig::BodyState;
use nudgeling_figure::{Gesture, Joint, Ragdoll};
use nudgeling_protocol::Locomotion;

use super::perch::Perch;
use super::{Controller, Event};
use crate::body::carry_physics::CarryPhysics;
use crate::geom::{follow, lerp, smoothstep};

/// How fast it drifts to the seat while falling (1/s).
const SEAT_DRIFT: f32 = 9.0;
/// Seconds the landing pose holds before the figure stands again.
const LANDING_TIME: f32 = 0.7;
/// Carried speed (px/s) at which the body swings out fully.
pub(super) const SWING_SPEED: f32 = 1400.0;
const MAX_SWING: f32 = 0.55;
/// The body takes this long (s) to go limp, to straighten in the air and to
/// get up from the floor.
const LIMP_TIME: f32 = 0.15;
const STRAIGHTEN_TIME: f32 = 0.4;
const GET_UP_TIME: f32 = 0.9;
/// A ragdoll fall lasts at least and at most this long (s); in between it ends
/// once the body lies nearly still (m/s).
const TUMBLE_TIME: (f32, f32) = (0.8, 3.5);
const LIES_STILL: f32 = 0.35;
/// It landed on its bottom if its hips came this close to the floor (body
/// heights) this fast (m/s), and its front looks down no more than this.
const LANDS_AT: f32 = 0.11;
const HURTS_FROM: f32 = 1.2;
const FACE_DOWN: f32 = -0.35;
/// Losing its balance it goes over this fast (m/s).
pub(super) const TOPPLE_SPEED: f32 = 1.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Carry {
    #[default]
    None,
    Held,
    Falling,
    Landing,
    Tumbling,
}

#[derive(Debug, Default)]
pub(super) struct Carrying {
    pub state: Carry,
    pub body: CarryPhysics,
    target: Vec2,
    /// Where the pointer holds the figure; decides which monitor it is on.
    pointer: Vec2,
    pub by_user: bool,
    landing_time: f32,
    /// Where to walk after landing.
    pub walk_after: Option<f32>,
    swing: f32,
    pub doll: Option<Ragdoll>,
    doll_weight: f32,
    /// World position of the root when the ragdoll was last updated.
    doll_root: Vec3,
    pub tumble_time: f32,
    /// Its hips fall this fast (m/s).
    sinks: f32,
    /// It fell on its bottom, which it rubs once it stands again.
    pub is_sore: bool,
}

impl Controller {
    /// The user holds it or just let it go.
    #[must_use]
    pub fn is_in_hand(&self) -> bool {
        self.is_carried() && self.carry.by_user
    }

    /// Held by the user, falls or gets up again.
    #[must_use]
    pub fn is_carried(&self) -> bool {
        self.carry.state != Carry::None
    }

    /// The user picked the figure up; [`Self::carry_to`] moves it from now on.
    /// `pointer` is where it was grabbed: it dangles from that part of its body.
    pub fn pick_up(&mut self, pointer: Vec2) {
        self.walk.is_moving = false;
        self.perch.state = Perch::None;
        self.perch.next = None;
        self.stop_gesture();
        self.rig.set_facing(0.0);
        self.rig.set_body_state(BodyState::Held);
        let mut doll = if self.ragdoll_falls {
            self.rig.make_ragdoll(Vec3::ZERO)
        } else {
            None
        };
        if let Some(doll) = &mut doll {
            doll.grab(
                self.grabbed_joint(doll, pointer),
                self.space.screen_to_world(pointer, 0.0),
            );
        }
        self.rig.set_ragdoll(doll.as_ref(), 0.0);
        self.carry = Carrying {
            state: Carry::Held,
            body: CarryPhysics {
                feet: self.anchor,
                velocity: Vec2::ZERO,
                ..self.carry.body
            },
            target: self.anchor,
            pointer,
            by_user: true,
            swing: self.carry.swing,
            doll,
            ..Default::default()
        };
    }

    /// Where the feet should be while the pointer carries it (desktop pixels).
    pub fn carry_to(&mut self, feet: Vec2, pointer: Vec2) {
        self.carry.target = feet;
        self.carry.pointer = pointer;
    }

    /// The user let go: the figure falls, thrown with the speed of the mouse.
    pub fn let_go(&mut self) {
        if self.carry.state == Carry::Held {
            self.start_falling();
        }
    }

    /// Loses its balance and falls over to `side` (-1 left, 1 right), whether
    /// it falls as a ragdoll otherwise or not.
    pub(super) fn topple(&mut self, side: f32) {
        self.topple_with(Vec3::new(side * TOPPLE_SPEED, 0.0, 0.0));
    }

    /// The same with this speed (m/s).
    pub(super) fn topple_with(&mut self, push: Vec3) {
        self.stop_gesture();
        let Some(doll) = self.rig.make_ragdoll(push) else {
            return;
        };
        self.rig.set_ragdoll(Some(&doll), 0.0);
        self.carry = Carrying {
            state: Carry::Tumbling,
            body: CarryPhysics {
                feet: self.anchor,
                velocity: Vec2::ZERO,
                drop_from: self.anchor.y,
            },
            doll: Some(doll),
            ..Default::default()
        };
    }

    /// Drops a figure that floats (after pushing a high window) to the floor.
    pub fn fall_to_floor(&mut self) {
        if self.is_carried() || self.anchor.y >= self.space.layout.floor_at(self.anchor) - 1.0 {
            return;
        }
        self.walk.is_moving = false;
        self.carry.body = CarryPhysics {
            feet: self.anchor,
            velocity: Vec2::ZERO,
            drop_from: self.anchor.y,
        };
        self.carry.by_user = false;
        self.start_falling();
    }

    /// Part of the body at `pointer` that a hand can hold.
    fn grabbed_joint(&self, doll: &Ragdoll, pointer: Vec2) -> Joint {
        let distance = |joint: &Joint| {
            self.space
                .world_to_screen(doll.at(*joint))
                .distance(pointer)
        };
        let best = Joint::ALL
            .into_iter()
            .filter(|joint| !matches!(joint, Joint::Hips | Joint::Neck))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        // By the collar: held at the chest it would fold over.
        best.filter(|joint| *joint != Joint::Chest)
            .unwrap_or(Joint::Neck)
    }

    fn start_falling(&mut self) {
        if let Some(doll) = &mut self.carry.doll {
            doll.let_go();
            let velocity = doll.velocity();
            self.carry.body.velocity = self.px_per_s(velocity);
            if self.ragdoll_falls && self.carry.by_user {
                self.carry.state = Carry::Tumbling;
                self.carry.tumble_time = 0.0;
                return;
            }
        }
        self.carry.state = Carry::Falling;
        self.rig.set_facing(0.0);
        self.rig.set_body_state(BodyState::Fall);
    }

    fn px_per_s(&self, velocity: Vec3) -> Vec2 {
        vec2(velocity.x, -velocity.y) * self.space.pixels_per_meter()
    }

    /// Moves the ragdoll and puts the root where its hips would stand.
    fn step_doll(&mut self, doll: &mut Ragdoll, delta: f32) {
        let is_held = self.carry.state == Carry::Held;
        let at = if is_held {
            self.carry.pointer
        } else {
            self.space.world_to_screen(doll.at(Joint::Hips))
        };
        let layout = &self.space.layout;
        let area = layout.free_area(at);
        doll.floor_y = self
            .space
            .screen_to_world(vec2(at.x, layout.floor_at(at)), 0.0)
            .y;
        let wall = |edge: Vec2| self.space.screen_to_world(edge, 0.0).x;
        doll.walls = vec2(wall(area.min), wall(area.max));
        doll.hand = self.space.screen_to_world(at, 0.0);
        let before = doll.at(Joint::Hips);
        doll.step(delta);
        if self.carry.state == Carry::Tumbling && delta > 0.0 {
            let at = doll.at(Joint::Hips);
            let is_down = at.y - doll.floor_y < LANDS_AT * self.rig.height();
            let is_on_it = doll.frame().z_axis.y > FACE_DOWN;
            if is_down && is_on_it && self.carry.sinks > HURTS_FROM {
                self.carry.is_sore = true;
            }
            self.carry.sinks = (before.y - at.y) / delta;
        }
        let hips = self.space.world_to_screen(doll.at(Joint::Hips));
        self.anchor = hips + vec2(0.0, self.rig.hips_height() * self.space.pixels_per_meter());
        self.carry.body.feet = self.anchor;
        self.sync_position();
    }

    fn update_doll(&mut self, delta: f32) {
        let Some(mut doll) = self.carry.doll.take() else {
            return;
        };
        if matches!(self.carry.state, Carry::Held | Carry::Tumbling) {
            self.carry.doll_weight = (self.carry.doll_weight + delta / LIMP_TIME).min(1.0);
            self.step_doll(&mut doll, delta);
        } else {
            // Falls together with the root while it straightens.
            doll.shift(self.space.screen_to_world(self.anchor, 0.0) - self.carry.doll_root);
            let time = if self.carry.tumble_time > 0.0 {
                GET_UP_TIME
            } else {
                STRAIGHTEN_TIME
            };
            self.carry.doll_weight -= delta / time;
        }
        if self.carry.doll_weight > 0.0 {
            self.carry.doll = Some(doll);
        } else {
            self.carry.tumble_time = 0.0;
        }
        self.carry.doll_root = self.space.screen_to_world(self.anchor, 0.0);
        self.rig.set_ragdoll(
            self.carry.doll.as_ref(),
            smoothstep(0.0, 1.0, self.carry.doll_weight),
        );
    }

    /// Lies still or tumbled long enough: gets up where it is.
    fn update_tumble(&mut self, delta: f32) {
        self.carry.tumble_time += delta;
        self.carry.body.drop_from = self.carry.body.drop_from.min(self.anchor.y);
        let is_moving = self
            .carry
            .doll
            .as_ref()
            .is_some_and(|doll| doll.speed() > LIES_STILL);
        if self.carry.tumble_time < TUMBLE_TIME.0
            || (is_moving && self.carry.tumble_time < TUMBLE_TIME.1)
        {
            return;
        }
        self.anchor.y = self.space.layout.floor_at(self.anchor);
        self.carry.body.feet = self.anchor;
        self.sync_position();
        // The body gets up from where it lies.
        self.carry.doll_root = self.space.screen_to_world(self.anchor, 0.0);
        self.land();
    }

    fn land(&mut self) {
        self.carry.state = Carry::Landing;
        self.carry.landing_time = 0.0;
        self.rig.set_body_state(BodyState::Land);
        if self.carry.by_user {
            self.events
                .push(Event::Landed(self.carry.body.drop_height()));
        }
    }

    pub(super) fn update_carry(&mut self, delta: f32) {
        let mut swing_goal = 0.0;
        self.update_doll(delta);
        match self.carry.state {
            Carry::None => {}
            Carry::Tumbling => self.update_tumble(delta),
            Carry::Held => {
                if let Some(doll) = &self.carry.doll {
                    self.carry.body.velocity = self.px_per_s(doll.velocity());
                    self.carry.body.drop_from = self.anchor.y;
                } else {
                    // The feet may point below a small monitor, the pointer never does.
                    let at = vec2(self.carry.target.x, self.carry.pointer.y);
                    let (area, floor) = (
                        self.space.layout.free_area(at),
                        self.space.layout.floor_at(at),
                    );
                    self.carry.body.hold(self.carry.target, area, floor, delta);
                    swing_goal =
                        (-self.carry.body.velocity.x / SWING_SPEED).clamp(-1.0, 1.0) * MAX_SWING;
                }
            }
            Carry::Falling => self.update_fall(delta),
            Carry::Landing => {
                self.carry.landing_time += delta;
                if self.carry.landing_time >= LANDING_TIME && self.carry.doll.is_none() {
                    self.carry.state = Carry::None;
                    self.rig.set_body_state(BodyState::Idle);
                    let is_sore = std::mem::take(&mut self.carry.is_sore);
                    if let Some(x) = self.carry.walk_after.take() {
                        self.start_moving(
                            vec2(x, self.anchor.y),
                            Locomotion::Walk,
                            self.walk.speed,
                        );
                    } else if is_sore {
                        self.play(Gesture::RubBottom);
                    }
                }
            }
        }
        self.carry.swing = lerp(self.carry.swing, swing_goal, follow(7.0, delta));
        self.rig
            .set_swing(self.carry.swing + self.trip.trip.as_ref().map_or(0.0, |trip| trip.swing));
        if self.is_carried() {
            self.anchor = self.carry.body.feet;
            self.sync_position();
        }
    }

    fn update_fall(&mut self, delta: f32) {
        let area = self.space.layout.free_area(self.carry.body.feet);
        if self.perch.state == Perch::Drop {
            let seat = self.seat_anchor();
            let body = &mut self.carry.body;
            body.velocity.x = 0.0;
            body.feet.x = lerp(body.feet.x, seat.x, follow(SEAT_DRIFT, delta));
            if body.fall(area, seat.y, delta) {
                self.end_drop();
            }
        } else if self.carry.body.fall(
            area,
            self.space.layout.floor_at(self.carry.body.feet),
            delta,
        ) {
            self.land();
        }
    }
}

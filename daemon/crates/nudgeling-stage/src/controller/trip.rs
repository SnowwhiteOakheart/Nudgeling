//! Walking around on a window and getting down from its corner.

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::Joint;
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::{Descent, WindowId};

use super::perch::Perch;
use super::{Controller, Event};
use crate::geom::Rect;
use crate::ledge::trip::PEG_DISTANCE;
use crate::ledge::{AbseilKit, LedgeTrip, Step};

/// Jumping off a window (px/s) to the side and up.
const LEAP: Vec2 = vec2(230.0, -520.0);
/// Room beside the rope that shows and can be clicked (px).
const ROPE_ROOM_PX: f32 = 16.0;

#[derive(Debug, Default)]
pub(super) struct Exploring {
    pub trip: Option<LedgeTrip>,
    thought: String,
    pub kit: AbseilKit,
}

/// What to do on the window, see `DaemonToStage::ExploreWindow`.
#[derive(Debug, Clone, PartialEq)]
pub struct Exploration {
    /// Where it sits down again if it stays.
    pub seat: Vec2,
    /// Upper corner of the window where it looks down.
    pub edge: Vec2,
    /// Length of the window's side in pixels, 0 = down to the floor.
    pub depth: f32,
    /// `None` = it stays.
    pub descent: Option<Descent>,
    /// What it thinks while looking down.
    pub thought: String,
}

impl Controller {
    /// Gets up from its seat, walks to a corner, looks down there and thinks.
    /// Then it gets down or sits down again.
    pub fn explore(&mut self, window: WindowId, plan: Exploration) {
        if self.perch.state != Perch::Seated || window != self.perch.window || self.busy {
            return;
        }
        self.stop_gesture();
        self.sit_up();
        self.trip.trip = Some(LedgeTrip::new(
            self.perch.seat.x - plan.seat.x,
            self.rig.seat_height() * self.space.pixels_per_meter(),
            self.height_px(),
            plan.edge.x - plan.seat.x,
            plan.depth,
            plan.descent,
        ));
        self.trip.thought = plan.thought;
        self.perch.seat = plan.seat;
        self.perch.state = Perch::Explore;
    }

    pub(super) fn walks_on_window(&self) -> bool {
        (self.trip.trip.as_ref()).is_some_and(LedgeTrip::is_walking)
    }

    /// The hammer hit the peg within the last `delta` seconds.
    #[must_use]
    pub fn hammers(&self, delta: f32) -> bool {
        self.visible && (self.trip.trip.as_ref()).is_some_and(|trip| trip.hits(delta))
    }

    pub(super) fn update_trip(&mut self, delta: f32) {
        let Some(mut trip) = self.trip.trip.take() else {
            return;
        };
        if self.perch.state != Perch::Explore {
            self.end_trip();
            return;
        }
        let before = trip.step;
        let seat = self.perch.seat;
        // The floor on the side where it gets down.
        let floor_y = self
            .space
            .layout
            .floor_at(vec2(seat.x + trip.edge_x + trip.side * 60.0, seat.y));
        trip.update(delta, floor_y - seat.y);
        self.anchor = seat + trip.feet;
        self.sync_position();
        if trip.is_walking() {
            self.rig
                .set_walk_speed(trip.walk_speed / self.space.pixels_per_meter());
        }
        if trip.step != before && trip.step == Step::Look && !self.trip.thought.is_empty() {
            self.events
                .push(Event::Thought(std::mem::take(&mut self.trip.thought)));
        }
        if trip.step != before && trip.step == Step::Throw {
            let long = floor_y - seat.y + self.height_px() * 0.2;
            self.space.make_room(long, long);
        }
        self.pose_for(&trip);
        let hand = if trip.has_kit() {
            self.joint_px(Joint::RHand)
        } else {
            self.anchor
        };
        self.trip
            .kit
            .follow(&trip, seat, floor_y, hand, &self.space, delta);
        if !trip.is_over() {
            self.trip.trip = Some(trip);
            return;
        }
        self.end_trip();
        if trip.step == Step::Seated {
            self.perch.jump_from = self.anchor;
            self.sit();
            return;
        }
        self.perch.state = Perch::None;
        if trip.step == Step::Down {
            self.rig.set_facing(0.0);
            return;
        }
        self.fall_to_floor();
        if trip.step == Step::Jumped {
            self.carry.body.velocity = vec2(trip.side * LEAP.x, LEAP.y);
            self.rig.set_facing(trip.side * 0.5);
        }
    }

    fn pose_for(&mut self, trip: &LedgeTrip) {
        self.rig.set_body_state(trip.state);
        self.rig.set_facing(trip.facing);
        self.rig.set_effort(trip.lean, 1.0);
        self.rig.set_crouch(trip.crouch);
        let depth = self.rig.height();
        let world = |p: Vec3| {
            self.space
                .screen_to_world(self.perch.seat + p.truncate(), p.z * depth)
        };
        let ([lh, rh], [ls, rs]) = (trip.hands.map(world), trip.soles.map(world));
        self.rig.set_hand_targets(lh, rh, trip.hand_weight);
        self.rig.set_sole_targets(ls, rs, trip.sole_weight);
    }

    /// It is over, or something came in between: hands and props away.
    fn end_trip(&mut self) {
        self.trip.trip = None;
        self.trip.kit.put_away();
        self.space.make_room(0.0, 0.0);
        self.rig.set_effort(0.0, 0.0);
        self.rig.set_crouch(0.0);
        self.rig.set_hand_targets(Vec3::ZERO, Vec3::ZERO, 0.0);
        self.rig.set_sole_targets(Vec3::ZERO, Vec3::ZERO, 0.0);
        if !self.is_carried()
            && !self.busy
            && !self.walk.is_moving
            && self.perch.state != Perch::Jump
        {
            self.rig.set_body_state(BodyState::Idle);
        }
    }

    /// Where the props are inside the stage window. They take clicks too.
    #[must_use]
    pub fn prop_rects(&self) -> Vec<Rect> {
        let Some(trip) = self.trip.trip.as_ref().filter(|t| t.has_kit()) else {
            return Vec::new();
        };
        let feet = self.space.to_local(self.anchor);
        let h = trip.height;
        if trip.step < Step::Throw {
            let x = feet.x + trip.edge_x - trip.feet.x;
            return vec![Rect {
                min: vec2(x - h * 0.12, feet.y - h * 0.4),
                max: vec2(x + h * 0.12, feet.y + 6.0),
            }];
        }
        // The rope as seen from where it stands and from where it will hang.
        let hangs = feet.x + trip.edge_x - trip.rope_x();
        let mut xs = vec![
            hangs,
            hangs + trip.side * 0.14 * h,
            hangs - trip.side * PEG_DISTANCE * h,
        ];
        if trip.step < Step::Abseil {
            let stands = feet.x + trip.edge_x - trip.work_x();
            xs.extend([
                stands - trip.side * PEG_DISTANCE * h,
                stands + trip.side * 0.3 * h,
            ]);
        }
        let band = Rect::around(xs.into_iter().map(|x| vec2(x, 0.0)));
        let bottom = self.space.window().size().y;
        vec![Rect {
            min: vec2(band.min.x - ROPE_ROOM_PX, 0.0),
            max: vec2(band.max.x + ROPE_ROOM_PX, bottom),
        }]
    }
}

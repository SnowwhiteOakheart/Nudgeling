//! Sets a ladder against a window and climbs up. If the window goes away, it
//! falls together with the ladder.

use glam::{Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::{BodyState, Grip, Prop};
use nudgeling_protocol::{Locomotion, Loss, WindowId};

use super::perch::{NextSeat, Perch};
use super::{Controller, Event};
use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::{Rect, sign, smoothstep};
use crate::ledge::LedgeTrip;
use crate::ledge::ladder::{Corner, Ladder, LadderClimb, Outcome, stand_distance};

/// A window has to be this high (body heights); it gets onto a lower one
/// without.
const LEAST_HEIGHT: f32 = 1.2;
/// So near to the corner (body heights) it sits down straight from the ladder.
const BESIDE: f32 = 0.4;
const SPEED: f32 = 200.0;
/// At most this long on the way to it (s).
const WALK_S: f32 = 7.0;
/// Nobody needs it any more: gone after this long (s).
const FADES_S: (f32, f32) = (0.7, 1.4);

#[derive(Debug, Default)]
pub(super) struct Laddering {
    /// The corner of the window, the length of its side, and where the free
    /// air is (-1 left, 1 right).
    corner: Vec2,
    depth: f32,
    side: f32,
    /// The window it was for is gone.
    is_gone: bool,
    climb: Option<LadderClimb>,
    /// Nobody is on it any more.
    left: Option<Ladder>,
    unused_s: f32,
    /// All it needed so far, so that the window does not tremble.
    area: Option<Rect>,
    props: Vec<Prop>,
}

impl Laddering {
    /// Where it looks while it is busy with it.
    pub fn look(&self) -> Option<Vec2> {
        self.climb.as_ref().map(|climb| climb.look)
    }

    /// How far the ladder tips it over.
    pub fn tilt(&self) -> Option<f32> {
        self.climb.as_ref().map(|climb| climb.tilt)
    }

    pub fn is_on_it(&self) -> bool {
        self.climb.as_ref().is_some_and(LadderClimb::is_on_it)
    }

    pub fn is_tipping(&self) -> bool {
        self.climb.as_ref().is_some_and(LadderClimb::is_tipping)
    }

    /// The window was taken away.
    pub fn loses_window(&mut self) {
        self.is_gone = true;
    }
}

impl Controller {
    /// Like [`Self::sit_on`] with a ladder at the upper corner `corner` of the
    /// window, whose side is `depth` long. Without room for one it gets up as
    /// usual.
    pub fn climb_onto(
        &mut self,
        window: WindowId,
        seat: Vec2,
        lies: bool,
        corner: Vec2,
        depth: f32,
    ) {
        if self.lies_on_window() && self.perch.window == WindowId::FLOOR {
            self.leave_seat();
        }
        if self.goes_later(NextSeat {
            window,
            seat,
            lies,
            ladder: Some((corner, depth)),
        }) {
            return;
        }
        if !self.has_room_for_ladder(seat, corner) {
            self.sit_on(window, seat, lies);
            return;
        }
        self.stop_gesture();
        self.perch.state = Perch::Ladder;
        self.perch.window = window;
        self.perch.lies = lies;
        self.perch.crossed = false;
        self.perch.seat = seat;
        self.ladder = Laddering {
            corner,
            depth,
            side: sign(corner.x - seat.x),
            ..Laddering::default()
        };
        let spot = self.ladder_spot();
        let speed = SPEED.max((spot.x - self.anchor.x).abs() / WALK_S);
        self.start_moving(spot, Locomotion::Walk, speed);
    }

    fn has_room_for_ladder(&self, seat: Vec2, corner: Vec2) -> bool {
        let layout = &self.space.layout;
        let up = layout.floor_at(corner) - corner.y;
        let spot = corner.x + sign(corner.x - seat.x) * stand_distance(up, self.height_px());
        !self.busy
            && !self.is_carried()
            && self.perch.state <= Perch::Approach
            && self.anchor.y >= layout.floor_at(self.anchor) - 1.0
            && layout.can_walk(self.anchor, corner)
            && up >= LEAST_HEIGHT * self.height_px()
            && layout.index_at(vec2(spot, corner.y)) == layout.index_at(corner)
            && (layout.walkable_x(self.anchor, spot, SIDE_MARGIN) - spot).abs() < 1.0
    }

    /// Where it stands to set the ladder up.
    fn ladder_spot(&self) -> Vec2 {
        let corner = self.ladder.corner;
        let floor = self.space.layout.floor_at(corner);
        let away = stand_distance(floor - corner.y, self.height_px());
        vec2(corner.x + self.ladder.side * away, floor)
    }

    /// Its window moved this far.
    pub(super) fn ladder_moves(&mut self, way: Vec2) {
        self.ladder.corner += way;
        if self.perch.state == Perch::Ladder && self.walk.is_moving {
            let x = self.ladder_spot().x;
            self.walk.target.x = (self.space.layout).walkable_x(self.anchor, x, SIDE_MARGIN);
        }
    }

    /// Walks up to the window or sets up the ladder, still on the floor.
    pub(super) fn is_below_ladder(&self) -> bool {
        self.perch.state == Perch::Ladder && !self.ladder.is_on_it()
    }

    /// The ladder, while there is one.
    #[must_use]
    pub fn ladder_props(&self) -> &[Prop] {
        &self.ladder.props
    }

    pub(super) fn update_ladder(&mut self, delta: f32) {
        if self.perch.state != Perch::Ladder && self.ladder.climb.is_some() {
            // Something came in between.
            self.steps_off();
        }
        let per_meter = self.space.pixels_per_meter();
        let corner = (!self.ladder.is_gone).then_some(Corner {
            at: self.ladder.corner,
            depth: self.ladder.depth,
        });
        if self.perch.state == Perch::Ladder && !self.walk.is_moving {
            self.climb_on(delta, corner.as_ref());
        }
        if let Some(left) = &mut self.ladder.left {
            left.step(delta, corner.as_ref(), per_meter);
            if left.is_held() || left.lies() {
                self.ladder.unused_s += delta;
            }
            if self.ladder.unused_s >= FADES_S.1 {
                self.ladder = Laddering::default();
            }
        }
        self.show_ladder();
    }

    fn climb_on(&mut self, delta: f32, corner: Option<&Corner>) {
        let mut climb = match (self.ladder.climb.take(), corner) {
            (Some(climb), _) => climb,
            (None, Some(corner)) => {
                let floor = self.space.layout.floor_at(self.anchor);
                let ladder = Ladder::new(corner.at, self.ladder.side, floor, self.height_px());
                let seat = self.seat_anchor() - corner.at;
                let is_beside = seat.x.abs() <= BESIDE * self.height_px();
                // Room for all of the way, so that its window stands still.
                let up = corner.at + vec2(0.0, -0.1 * self.height_px());
                let places = [self.anchor, ladder.base, up, self.seat_anchor()];
                self.ladder.area = (places.into_iter())
                    .filter_map(|feet| self.space.needed_at(feet))
                    .reduce(|all, one| all.union(&one));
                LadderClimb::new(ladder, self.anchor, is_beside.then_some(seat))
            }
            (None, None) => {
                self.leave_seat();
                return;
            }
        };
        let outcome = climb.update(delta, corner, self.space.pixels_per_meter());
        self.anchor = climb.feet;
        self.sync_position();
        self.pose_on_ladder(&climb);
        self.ladder.climb = Some(climb);
        match outcome {
            Outcome::Goes => {}
            Outcome::IsUp => {
                self.steps_off();
                let seat = self.perch.seat;
                self.trip.trip = Some(LedgeTrip::arrives(
                    self.anchor.x - seat.x,
                    self.seat_drop().y,
                    self.height_px(),
                    self.ladder.corner.x - seat.x,
                ));
                self.perch.state = Perch::Explore;
            }
            Outcome::Sits => {
                self.steps_off();
                self.perch.jump_from = self.ladder.corner;
                self.sit();
            }
            Outcome::GivesUp => {
                self.steps_off();
                if self.ladder.is_gone {
                    self.leave_seat();
                } else {
                    self.jump();
                }
            }
            Outcome::Falls(speed) => {
                self.steps_off();
                self.rig.set_body_state(BodyState::Idle);
                let speed = speed / self.space.pixels_per_meter();
                self.falls_with(vec3(speed.x, -speed.y, 0.0));
                self.events.push(Event::SupportLost(Loss::Fell));
            }
        }
    }

    fn pose_on_ladder(&mut self, climb: &LadderClimb) {
        self.rig.set_body_state(climb.state);
        self.rig.set_facing(climb.facing);
        self.rig.set_crouch(climb.crouch);
        let depth = self.rig.height();
        let world = |p: Vec3| self.space.screen_to_world(p.truncate(), p.z * depth);
        let ([lh, rh], [ls, rs]) = (climb.hands.map(world), climb.soles.map(world));
        self.rig.set_hand_targets(lh, rh, climb.hand_weight);
        self.rig.set_sole_targets(ls, rs, climb.sole_weight);
        let (fingers, palm) = climb.ladder.holds();
        for is_left in [true, false] {
            let grip = Grip {
                fingers,
                palm,
                weight: climb.hand_weight,
                curl: 1.0,
            };
            self.rig.set_grip(is_left, grip);
        }
    }

    /// Its hands and feet are its own again; the ladder stands or falls alone.
    fn steps_off(&mut self) {
        self.ladder.left = self.ladder.climb.take().map(|climb| climb.ladder);
        self.ladder.unused_s = 0.0;
        self.rig.set_crouch(0.0);
        self.rig.set_hand_targets(Vec3::ZERO, Vec3::ZERO, 0.0);
        self.rig.set_sole_targets(Vec3::ZERO, Vec3::ZERO, 0.0);
    }

    fn show_ladder(&mut self) {
        self.ladder.props.clear();
        let ladder =
            (self.ladder.climb.as_ref().map(|climb| &climb.ladder)).or(self.ladder.left.as_ref());
        let Some(ladder) = ladder.filter(|_| self.visible) else {
            return;
        };
        let alpha = 1.0 - smoothstep(FADES_S.0, FADES_S.1, self.ladder.unused_s);
        self.ladder.props = ladder.props(alpha, &self.space);
        // The window grows as far as the monitor does.
        let screen = self.space.layout.screen_at(ladder.base);
        let now = ladder.area();
        let now = Rect {
            min: now.min.max(screen.min),
            max: now.max.min(screen.max),
        };
        let area = self.ladder.area.map_or(now, |area| area.union(&now));
        self.ladder.area = Some(area);
        self.space.show_this_too(area);
    }
}

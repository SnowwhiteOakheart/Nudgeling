//! Sitting on windows: the way up, the seat, the way down.

use glam::{Vec2, vec2};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::{FloorPose, Locomotion, WindowId};

use super::carry::Carry;
use super::ride::GRAVITY;
use super::{Controller, Event};
use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::{move_toward, smoothstep};
pub(super) use crate::ledge::SEAT_FACING;

/// Let go above a window it lands this close to its seat, or hops there.
const SEAT_NEAR_PX: f32 = 4.0;
/// Walks at least this fast (px/s) to a seat, and arrives within this time (s).
const TO_SEAT_SPEED: f32 = 240.0;
const TO_SEAT_TIME: f32 = 6.0;
const JUMP_TIME: f32 = 0.75;
/// Edges it cannot jump over are caught with the hands: it hangs this long (s),
/// then pulls itself up within this long.
const HANG_TIME: f32 = 1.1;
const PULL_UP_TIME: f32 = 0.9;
/// Height of the edge above the feet while hanging, in body heights.
pub(super) const REACH: f32 = 1.16;
/// Distance of each hand from the middle, in body heights.
pub(super) const GRIP_WIDTH: f32 = 0.1;
/// The hands are a little in front of the body (m).
pub(super) const GRIP_DEPTH: f32 = 0.06;
/// Lying it is seen from the side.
const LYING_FACING: f32 = 0.86;
/// Meditating it closes its eyes within this time (s).
const EYES_CLOSE_S: f32 = 1.2;
/// On its side it is propped up so long, then curled up so long (s).
const PROPPED_S: f32 = 25.0;
const CURLED_S: f32 = 45.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(super) enum Perch {
    #[default]
    None,
    /// On the way below the window.
    Approach,
    Jump,
    /// Missed its seat and slides down past the edge (`slip.rs`).
    Slip,
    Hang,
    PullUp,
    Seated,
    /// Let go by the user, it falls onto the window.
    Drop,
    /// Walks around on it or gets down.
    Explore,
    /// Hides behind it (`peek.rs`).
    Peek,
    /// Leans against its side or is on the way there (`lean.rs`).
    Lean,
    /// Gets up with a ladder or is on the way there (`ladder.rs`).
    Ladder,
}

impl Perch {
    /// Off the floor and not just sitting.
    pub fn is_acrobatic(self) -> bool {
        self > Self::Approach && !matches!(self, Self::Seated | Self::Lean)
    }
}

#[derive(Debug)]
pub(super) struct Perching {
    pub state: Perch,
    pub window: WindowId,
    /// Point on the upper edge of the window.
    pub seat: Vec2,
    /// On its belly instead of sitting.
    pub lies: bool,
    /// What it does on the floor.
    pub pose: FloorPose,
    /// Sits cross-legged: there is no room for its legs below the edge.
    pub crossed: bool,
    /// How far its eyes are closed for that.
    pub eyes: f32,
    /// How long it has been doing that (s).
    pub lasts: f32,
    /// When the window it sits on last moved.
    pub moved_at: f64,
    pub jump_from: Vec2,
    pub jump_time: f32,
    /// The jump goes from one window to another.
    pub leaps: bool,
    /// The jump ends hanging from the edge.
    pub climbs: bool,
    pub hands_on_edge: bool,
    /// Where it goes once it has landed.
    pub next: Option<NextSeat>,
}

/// A seat it was sent to while it could not go yet.
#[derive(Debug, Clone, Copy)]
pub(super) struct NextSeat {
    pub window: WindowId,
    pub seat: Vec2,
    pub lies: bool,
    /// With a ladder: corner and height of the window.
    pub ladder: Option<(Vec2, f32)>,
}

impl Default for Perching {
    fn default() -> Self {
        Self {
            state: Perch::None,
            window: WindowId(0),
            seat: Vec2::ZERO,
            lies: false,
            pose: FloorPose::Belly,
            crossed: false,
            eyes: 0.0,
            lasts: 0.0,
            moved_at: f64::NEG_INFINITY,
            jump_from: Vec2::ZERO,
            jump_time: 0.0,
            leaps: false,
            climbs: false,
            hands_on_edge: false,
            next: None,
        }
    }
}

impl Controller {
    /// Goes to the point `seat` on the upper edge of a window and sits down
    /// there, or `lies` down.
    pub fn sit_on(&mut self, window: WindowId, seat: Vec2, lies: bool) {
        if !self.busy && matches!(self.carry.state, Carry::Falling | Carry::Tumbling) {
            self.drop_onto(window, seat);
            return;
        }
        if self.goes_later(NextSeat {
            window,
            seat,
            lies,
            ladder: None,
        }) || self.busy
            || self.is_carried()
            || self.ladder.is_tipping()
        {
            return;
        }
        self.stop_gesture();
        let is_there = self.perch.state == Perch::Seated
            && self.perch.window == window
            && self.perch.seat.distance(seat) <= SEAT_NEAR_PX;
        self.perch.window = window;
        self.perch.seat = seat;
        self.perch.lies = lies;
        self.perch.crossed = self.is_low(seat);
        if is_there {
            // It only lies down there, or sits up.
            self.sit();
            return;
        }
        let layout = &self.space.layout;
        if self.perch.state == Perch::Seated
            || self.anchor.y < layout.floor_at(self.anchor) - 1.0
            || !layout.can_walk(self.anchor, seat)
        {
            self.jump();
            return;
        }
        self.perch.state = Perch::Approach;
        let speed = TO_SEAT_SPEED.max((seat.x - self.anchor.x).abs() / TO_SEAT_TIME);
        self.start_moving(seat, Locomotion::Walk, speed);
    }

    /// It is just landing: it goes to `seat` when it stands again.
    pub(super) fn goes_later(&mut self, seat: NextSeat) -> bool {
        let lands = self.carry.state == Carry::Landing;
        self.perch.next = lands.then_some(seat);
        lands
    }

    fn goes_on(&mut self) {
        if self.is_carried() {
            return;
        }
        let Some(next) = self.perch.next.take() else {
            return;
        };
        match next.ladder {
            Some((corner, depth)) => {
                self.climb_onto(next.window, next.seat, next.lies, corner, depth);
            }
            None => self.sit_on(next.window, next.seat, next.lies),
        }
    }

    /// Lies down on the floor near `at` or does yoga there, from a window as
    /// well.
    pub fn lie_on_floor(&mut self, at: Vec2, pose: FloorPose) {
        // In the air it has other worries.
        if self.busy || self.is_carried() {
            return;
        }
        self.perch.pose = pose;
        let floor = self.space.layout.floor_at(at);
        self.sit_on(WindowId::FLOOR, vec2(at.x, floor), true);
    }

    /// It falls above a window: it lands on the edge, not on the floor.
    fn drop_onto(&mut self, window: WindowId, seat: Vec2) {
        self.perch.window = window;
        self.perch.seat = seat;
        self.perch.lies = false;
        self.perch.crossed = self.is_low(seat);
        self.perch.jump_from = self.anchor;
        if self.carry.state == Carry::Tumbling {
            self.carry.state = Carry::Falling;
            self.carry.tumble_time = 0.0;
            self.rig.set_body_state(BodyState::Fall);
        }
        self.perch.state = Perch::Drop;
        if self.carry.body.feet.y > self.seat_anchor().y {
            self.end_drop();
        }
    }

    /// Reached the height of the seat.
    pub(super) fn end_drop(&mut self) {
        self.carry.state = Carry::None;
        self.anchor = self.carry.body.feet;
        let way = (self.anchor - self.seat_anchor()).abs();
        if way.max_element() <= SEAT_NEAR_PX {
            self.sit();
        } else {
            self.jump();
        }
        if self.carry.by_user {
            self.events
                .push(Event::Landed(self.carry.body.drop_height()));
        }
    }

    /// Where its seat is right now, or would be.
    #[must_use]
    pub fn seat_px(&self) -> Vec2 {
        if self.has_slipped() {
            return self.perch.seat;
        }
        self.anchor - self.seat_drop()
    }

    /// From the seat down to the feet. Lying down there is nothing below it.
    pub(super) fn seat_drop(&self) -> Vec2 {
        if (self.perch.lies || self.perch.crossed) && self.perch.state != Perch::None {
            return Vec2::ZERO;
        }
        vec2(0.0, self.legs_px())
    }

    /// Length of its legs below a seat.
    pub(super) fn legs_px(&self) -> f32 {
        self.rig.seat_height() * self.space.pixels_per_meter()
    }

    /// Its legs would go through the floor if they hung down from `seat`.
    fn is_low(&self, seat: Vec2) -> bool {
        // Not to and fro where it is just enough.
        let needs = if self.perch.crossed { 1.08 } else { 1.0 };
        self.space.layout.floor_at(seat) - seat.y < needs * self.legs_px()
    }

    /// The user moved the window.
    pub fn move_seat(&mut self, window: WindowId, seat: Vec2) {
        if let Some(next) = self.perch.next.as_mut().filter(|n| n.window == window) {
            let way = seat - next.seat;
            next.seat = seat;
            if let Some((corner, _)) = &mut next.ladder {
                *corner += way;
            }
        }
        if self.perch.state == Perch::None || window != self.perch.window {
            return;
        }
        self.seat_moved(self.perch.seat, seat);
        let way = seat - self.perch.seat;
        self.perch.seat = seat;
        self.perch.moved_at = self.time;
        let is_low = self.is_low(seat);
        if self.perch.state == Perch::Seated && is_low != self.perch.crossed {
            self.perch.crossed = is_low;
            self.rig.set_body_state(self.seated_state());
        }
        self.ladder_moves(way);
        if self.perch.state == Perch::Approach && self.walk.is_moving {
            self.walk.target.x = self
                .space
                .layout
                .walkable_x(self.anchor, seat.x, SIDE_MARGIN);
        }
    }

    /// Gets up and hops down.
    pub fn leave_seat(&mut self) {
        self.perch.next = None;
        let was = std::mem::replace(&mut self.perch.state, Perch::None);
        if was == Perch::None {
            return;
        }
        self.rig.set_facing(0.0);
        if was != Perch::Approach {
            self.fall_to_floor();
        }
        if !self.is_carried() {
            // Still on the floor.
            self.stop_moving();
        }
    }

    /// The window it sits on, walks around on or dangles from.
    #[must_use]
    pub fn seated_on(&self) -> Option<WindowId> {
        (matches!(self.perch.state, Perch::Seated | Perch::Explore)
            || self.is_up_behind()
            || self.has_slipped()
            || self.leans())
        .then_some(self.perch.window)
    }

    /// Just sits there, on a window.
    #[must_use]
    pub fn is_at_rest(&self) -> bool {
        self.perch.state == Perch::Seated && !self.is_carried() && !self.busy
    }

    /// Sits or is on the way to a seat.
    #[must_use]
    pub fn is_seat_bound(&self) -> bool {
        self.perch.state != Perch::None
    }

    /// Still walks below or beside its window.
    #[must_use]
    pub fn is_on_the_way(&self) -> bool {
        matches!(self.perch.state, Perch::Approach | Perch::Lean) || self.is_below_ladder()
    }

    /// Root position with the seat at its place.
    pub(super) fn seat_anchor(&self) -> Vec2 {
        self.perch.seat + self.seat_drop()
    }

    /// Root position while it hangs from the edge by its hands.
    pub(super) fn hang_anchor(&self) -> Vec2 {
        self.perch.seat + vec2(0.0, self.height_px() * REACH)
    }

    pub(super) fn hold_edge(&mut self, width: f32, weight: f32) {
        self.perch.hands_on_edge = true;
        let grip = vec2(self.height_px() * width, 0.0);
        // It faces the viewer: its left hand is on the right.
        let [left, right] =
            [grip, -grip].map(|g| self.space.screen_to_world(self.perch.seat + g, GRIP_DEPTH));
        self.rig.set_hand_targets(left, right, weight);
    }

    pub(super) fn jump(&mut self) {
        self.climbs_up();
        self.walk.is_moving = false;
        self.perch.leaps = self.perch.state == Perch::Seated;
        self.perch.climbs = self.hang_anchor().y < self.anchor.y - 1.0;
        self.perch.state = Perch::Jump;
        self.perch.jump_from = self.anchor;
        self.perch.jump_time = 0.0;
        self.rig
            .set_facing(((self.perch.seat.x - self.anchor.x) / 200.0).clamp(-1.0, 1.0));
        self.rig.set_body_state(BodyState::Jump);
    }

    pub(super) fn update_perch(&mut self, delta: f32) {
        self.goes_on();
        self.update_ladder(delta);
        self.update_trip(delta);
        self.update_peek(delta);
        if self.perch.hands_on_edge
            && !(Perch::Jump..=Perch::PullUp).contains(&self.perch.state)
            && self.perch.state != Perch::Peek
            && !self.is_riding()
        {
            self.perch.hands_on_edge = false;
            self.set_hands_px(self.anchor, self.anchor, 0.0);
        }
        match self.perch.state {
            Perch::Approach if !self.walk.is_moving => {
                if self.perch.window == WindowId::FLOOR {
                    // It is there already and only lies down.
                    self.sit();
                } else {
                    self.jump();
                }
            }
            Perch::Jump => self.update_jump(delta),
            Perch::Slip => self.update_slip(delta, GRAVITY),
            Perch::Hang => {
                self.perch.jump_time += delta;
                let is_over = if self.has_slipped() {
                    self.anchor = self.dangling_anchor(self.perch.jump_time);
                    self.has_dangled()
                } else {
                    self.anchor = self.hang_anchor();
                    self.perch.jump_time >= HANG_TIME
                };
                self.sync_position();
                self.hold_edge(GRIP_WIDTH, 1.0);
                if is_over {
                    self.perch.state = Perch::PullUp;
                    self.perch.jump_time = 0.0;
                }
            }
            Perch::PullUp => {
                let before = self.perch.jump_time;
                self.perch.jump_time += delta;
                let lift = (self.perch.jump_time / PULL_UP_TIME).clamp(0.0, 1.0);
                self.anchor = self
                    .hang_anchor()
                    .lerp(self.seat_anchor(), smoothstep(0.0, 1.0, lift));
                self.sync_position();
                self.hold_edge(GRIP_WIDTH, 1.0 - smoothstep(0.8, 1.0, lift));
                // The legs are up before the hands let go.
                if lift >= 0.55 && before < 0.55 * PULL_UP_TIME {
                    self.rig.set_body_state(self.seated_state());
                }
                if lift >= 1.0 {
                    self.sit();
                }
            }
            Perch::Seated => {
                let curled = self.is_curled_up();
                self.perch.lasts = (self.perch.lasts + delta) % (PROPPED_S + CURLED_S);
                if self.is_curled_up() != curled {
                    self.rig.set_body_state(self.seated_state());
                }
                let at = self.seat_anchor() - vec2(0.0, self.tossed_px());
                if at != self.anchor {
                    self.anchor = at;
                    self.sync_position();
                }
            }
            _ => {}
        }
    }

    fn update_jump(&mut self, delta: f32) {
        let to = if self.perch.climbs {
            self.hang_anchor()
        } else {
            self.seat_anchor()
        };
        let way = self.perch.jump_from.distance(to);
        self.perch.jump_time += delta;
        let share = (self.perch.jump_time / (JUMP_TIME + way / 1600.0)).clamp(0.0, 1.0);
        // Up over the edge, then down onto it; or up until it can grab it.
        let arc = if self.perch.climbs {
            0.0
        } else {
            let height = if self.perch.leaps {
                (way * 0.35).min(self.height_px() * 0.7)
            } else {
                (way * 0.25).min(70.0)
            };
            (share * std::f32::consts::PI).sin() * height
        };
        self.anchor = self.perch.jump_from.lerp(to, smoothstep(0.0, 1.0, share)) - vec2(0.0, arc);
        self.sync_position();
        if self.perch.climbs {
            self.hold_edge(GRIP_WIDTH, smoothstep(0.55, 0.95, share));
        }
        if share < 1.0 {
            return;
        }
        if self.perch.climbs {
            self.hang();
            self.rig.set_facing(0.0);
        } else {
            self.sit();
        }
    }

    /// Its hands have the edge.
    pub(super) fn hang(&mut self) {
        self.perch.state = Perch::Hang;
        self.perch.jump_time = 0.0;
    }

    pub(super) fn sit(&mut self) {
        self.perch.state = Perch::Seated;
        self.perch.lasts = 0.0;
        let is_from_left = self.perch.jump_from.x <= self.perch.seat.x;
        let facing = match self.seated_state() {
            BodyState::LieOnBelly
            | BodyState::LieOnBack
            | BodyState::LieOnFront
            | BodyState::LieOnSide { .. } => LYING_FACING,
            BodyState::Meditate | BodyState::Yoga => 0.0,
            _ => SEAT_FACING,
        };
        self.rig
            .set_facing(if is_from_left { facing } else { -facing });
        self.rig.set_body_state(self.seated_state());
    }

    const fn seated_state(&self) -> BodyState {
        if !self.perch.lies {
            return if self.perch.crossed {
                BodyState::SitCrossed
            } else {
                BodyState::Sit
            };
        }
        match self.perch.pose {
            FloorPose::Back if self.is_floor_seat() => BodyState::LieOnBack,
            FloorPose::Front if self.is_floor_seat() => BodyState::LieOnFront,
            pose @ (FloorPose::Side | FloorPose::SideAway) if self.is_floor_seat() => {
                BodyState::LieOnSide {
                    away: matches!(pose, FloorPose::SideAway),
                    curls: self.is_curled_up(),
                }
            }
            FloorPose::Meditation if self.is_floor_seat() => BodyState::Meditate,
            FloorPose::Yoga if self.is_floor_seat() => BodyState::Yoga,
            _ => BodyState::LieOnBelly,
        }
    }

    /// On its side it curls up now and then.
    const fn is_curled_up(&self) -> bool {
        matches!(self.perch.pose, FloorPose::Side | FloorPose::SideAway)
            && self.perch.lasts >= PROPPED_S
    }

    const fn is_floor_seat(&self) -> bool {
        self.perch.window.0 == WindowId::FLOOR.0
    }

    /// What it does on the floor, once it is there.
    #[must_use]
    pub fn floor_pose(&self) -> Option<FloorPose> {
        (self.lies_on_window() && self.is_floor_seat()).then_some(self.perch.pose)
    }

    /// How far its eyes are closed because it meditates or dozes.
    pub(super) fn shuts_eyes(&mut self, delta: f32) -> f32 {
        let is_in = match self.floor_pose() {
            Some(FloorPose::Meditation) => true,
            Some(FloorPose::Front) => !self.is_talking(),
            Some(FloorPose::Side | FloorPose::SideAway) => {
                self.is_curled_up() && !self.is_talking()
            }
            _ => false,
        };
        let to = if is_in && !self.is_mouth_full() {
            1.0
        } else {
            0.0
        };
        self.perch.eyes = move_toward(self.perch.eyes, to, delta / EYES_CLOSE_S);
        smoothstep(0.0, 1.0, self.perch.eyes)
    }

    /// Lies on a window or on the floor, or does something else there.
    #[must_use]
    pub fn lies_on_window(&self) -> bool {
        self.perch.lies && self.perch.state == Perch::Seated
    }

    /// Where its head is while it lies: -1 left, 1 right.
    #[must_use]
    pub fn lies_towards(&self) -> f32 {
        if self.perch.jump_from.x <= self.perch.seat.x {
            1.0
        } else {
            -1.0
        }
    }

    /// Its hands or its balance are needed: from its belly it sits up, or stands
    /// up from the floor.
    pub fn sit_up(&mut self) {
        if self.lies_on_window() && self.perch.window == WindowId::FLOOR {
            self.leave_seat();
        } else if self.lies_on_window() {
            self.perch.lies = false;
            self.sit();
            self.anchor = self.seat_anchor();
            self.sync_position();
        }
    }
}

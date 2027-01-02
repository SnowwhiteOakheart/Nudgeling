//! Goes behind a window, pulls itself up at its upper edge and looks over it.
//! First only its hands are there, then its eyes, and at last it rests on its
//! folded arms. The overlay is in front of all windows meanwhile; the picture
//! leaves out what the window covers, except for the fingers before it.

use glam::{Vec2, Vec3, vec2};
use nudgeling_figure::CROUCH;
use nudgeling_figure::rig::{BodyState, Grip};
use nudgeling_protocol::{Locomotion, ScreenRect, WindowId};
use nudgeling_render::Over;

use super::Controller;
use super::perch::Perch;
use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::{lerp, move_toward, smoothstep};

const SPEED: f32 = 260.0;
/// It is there within this time, however far it is (s).
const WALK_S: f32 = 6.0;
/// It starts this far beside the window, in body heights.
const BESIDE: f32 = 0.35;

// How far its soles are below the edge, in body heights. With bent knees they
// would be that far below if it stood straight.
/// Nothing of it can be seen.
const DUCKED: f32 = 1.08;
/// Its hair is hidden when it stands straight behind a window.
const STANDS: f32 = 1.02;
/// Hangs from its hands.
const HANGS: f32 = 1.09;
/// Only its eyes look over the edge.
const EYES: f32 = 0.89;
/// It rests on its arms, its chest behind them.
const RESTS: f32 = 0.74;
/// The same with its chin almost on them.
const CHIN_DOWN: f32 = 0.79;
/// Deepest squat.
const MOST_CROUCH: f32 = 1.6;

/// Jumps up to the edge: at least so long, and longer for a high one (s, px/s).
const JUMP_S: f32 = 0.45;
const JUMP_SPEED: f32 = 1300.0;
/// A hand comes up and takes hold; the other one follows (s).
const GRAB_S: f32 = 0.38;
const SECOND_HAND_S: f32 = 0.4;
/// Hangs there before it pulls itself up (s).
const HANG_S: f32 = 1.15;
const PULL_UP_S: f32 = 2.1;
/// An arm is laid down on the edge; the other one follows (s).
const FOLD_S: f32 = 0.55;
const SECOND_ARM_S: f32 = 0.3;
const SETTLE_S: f32 = 1.0;
/// Takes its arms back, sinks down and lets go (s).
const UNFOLD_S: f32 = 0.35;
const SINK_S: f32 = 0.8;
const LET_GO_S: f32 = 0.22;
const STAND_UP_S: f32 = 0.7;
/// After coming up it looks at the user for so long (s).
const LOOKS_S: f32 = 7.0;
/// Every so often it lowers its chin for a while (s).
const CHIN_EVERY_S: f32 = 15.0;
const CHIN_S: f32 = 6.0;

/// Hiding it looks out for a while and then ducks again (s).
const SPIES_S: f32 = 5.0;
const DUCKS_S: f32 = 3.5;

/// The window stands so far before the middle of its body, in body heights.
const BEFORE: f32 = 0.125;
/// Fingers can be seen so far to both sides of a wrist and below the edge, in
/// body heights.
const FINGERS: Vec2 = Vec2::new(0.055, 0.02);
/// A wrist while the hand holds on: from the middle, below the edge, and in
/// front of the middle of the body, in body heights.
const GRIPS: Vec3 = Vec3::new(0.13, 0.03, 0.1);
/// How far below that the hand comes from.
const FROM_BELOW: f32 = 0.2;
/// The same for an arm that lies on the edge; the first one lies below.
const LIES: [Vec3; 2] = [Vec3::new(0.03, -0.022, 0.13), Vec3::new(0.02, -0.04, 0.15)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    /// On the way beside the window, still in front of everything.
    #[default]
    Beside,
    /// Walks behind it.
    Behind,
    /// Jumps up or ducks, and takes hold of the edge.
    Reach,
    PullUp,
    /// Lays its arms on the edge.
    Settle,
    Peek,
    /// Takes its arms back.
    Unfold,
    Sink,
    LetGo,
    /// Down to the floor.
    Drop,
    /// Comes out again.
    Out,
}

/// How far one hand is.
#[derive(Debug, Clone, Copy, Default)]
struct Hand {
    /// 0 = below the edge, 1 = holds on.
    grabs: f32,
    /// 1 = the arm lies on the edge.
    lies: f32,
}

#[derive(Debug, Default)]
pub(super) struct Peeking {
    step: Step,
    rect: ScreenRect,
    time: f32,
    /// Where it goes behind the window and comes out.
    side: f32,
    /// Its soles below the edge, now and when the step began.
    depth: f32,
    from: f32,
    /// The one that takes hold first and the other one.
    hands: [Hand; 2],
    is_right_first: bool,
    /// Its body is posed for it.
    is_posed: bool,
    /// It plays hide and seek: no more than its eyes come up.
    is_shy: bool,
}

impl Controller {
    /// Goes behind the window; called again when the window moved.
    pub fn peek_over(&mut self, window: WindowId, rect: ScreenRect, spot: Vec2) {
        if self.is_peeking() && self.perch.window == window {
            self.peek.rect = rect;
            self.perch.seat = spot;
            self.perch.moved_at = self.time;
            return;
        }
        if self.busy || self.is_carried() || self.perch.state > Perch::Approach {
            return;
        }
        self.stop_gesture();
        self.perch.state = Perch::Peek;
        self.perch.window = window;
        self.perch.seat = spot;
        // Below a window that hangs high up nobody sees where it goes behind.
        let is_high = (rect.y + rect.height) as f32 <= self.anchor.y - self.height_px();
        let side = if is_high { spot.x } else { self.way_in(rect) };
        self.peek = Peeking {
            rect,
            side,
            is_right_first: side <= spot.x,
            is_posed: self.peek.is_posed,
            ..Peeking::default()
        };
        self.walks_to(side);
    }

    /// Is behind the window at once and takes hold of its edge, for hide and
    /// seek.
    pub fn hide_at(&mut self, window: WindowId, rect: ScreenRect, spot: Vec2) {
        self.peek_over(window, rect, spot);
        if !self.is_peeking() {
            return;
        }
        let floor = self.space.layout.floor_at(vec2(spot.x, self.anchor.y));
        self.teleport(vec2(spot.x, floor));
        self.peek.is_shy = true;
        self.peek.side = self.way_in(rect);
        self.peek.depth = self.depth_of_hands();
        self.rig.set_facing(0.0);
        self.go(Step::Reach);
        self.place();
    }

    /// Hides behind a window.
    #[must_use]
    pub fn is_hiding(&self) -> bool {
        self.is_peeking() && self.peek.is_shy
    }

    /// The game is over: now it pulls itself up all the way.
    pub fn stop_hiding(&mut self) {
        if self.is_hiding() {
            self.peek.is_shy = false;
            if self.peek.step == Step::Peek {
                self.go(Step::PullUp);
            }
        }
    }

    fn walks_to(&mut self, x: f32) {
        let speed = SPEED.max((x - self.anchor.x).abs() / WALK_S);
        self.start_moving(vec2(x, self.anchor.y), Locomotion::Walk, speed);
    }

    /// The nearest place beside the window, if there is one on the desktop.
    fn way_in(&self, rect: ScreenRect) -> f32 {
        let gap = self.height_px() * BESIDE;
        let (left, right) = (rect.x as f32 - gap, (rect.x + rect.width) as f32 + gap);
        let x = self.anchor.x;
        if x <= left || x >= right {
            return x;
        }
        let mut sides = [left, right];
        if right - x < x - left {
            sides.reverse();
        }
        let layout = &self.space.layout;
        let is_there =
            |to: &f32| (layout.walkable_x(self.anchor, *to, SIDE_MARGIN) - to).abs() < 1.0;
        sides.into_iter().find(is_there).unwrap_or(x)
    }

    fn is_peeking(&self) -> bool {
        self.perch.state == Perch::Peek
    }

    /// Looks over the edge right now.
    pub(super) fn is_up_behind(&self) -> bool {
        self.is_peeking() && self.peek.step == Step::Peek
    }

    /// It holds on to the edge of a window from behind, or is about to: then it
    /// has to be in front of that one, or nobody sees its hands.
    #[must_use]
    pub fn holds_on_behind(&self) -> bool {
        self.is_peeking() && !matches!(self.peek.step, Step::Beside | Step::Behind | Step::Out)
    }

    /// It came up to look at the user.
    pub(super) fn looks_over(&self) -> bool {
        self.is_peeking()
            && match self.peek.step {
                Step::PullUp | Step::Settle => true,
                Step::Peek => self.peek.time < LOOKS_S,
                _ => false,
            }
    }

    /// The window it is behind of, desktop pixels.
    #[must_use]
    pub fn hidden_by(&self) -> Option<ScreenRect> {
        (self.is_peeking() && self.peek.step != Step::Beside).then_some(self.peek.rect)
    }

    /// Its fingers are before the window that hides the rest of it.
    #[must_use]
    pub fn reaches_over(&self) -> Option<Over> {
        if !self.holds_on_behind() {
            return None;
        }
        let (size, seat) = (self.height_px(), self.perch.seat);
        let mut hands = [None; 2];
        for (i, hand) in self.peek.hands.iter().enumerate() {
            // A hand that leaves the edge is above it.
            let seen = FINGERS * vec2(1.0, 1.0 - 3.0 * hand.lies) * size;
            if hand.grabs > 0.0 && seen.y > 0.0 {
                let x = seat.x + self.side_of(i) * GRIPS.x * size - seen.x;
                hands[i] = Some([x, seat.y, 2.0 * seen.x, seen.y].map(|v| v.round() as i32));
            }
        }
        hands.iter().any(Option::is_some).then(|| Over {
            z: BEFORE * self.rig.height(),
            hands,
        })
    }

    /// Where the first or the second hand is: it faces the viewer, so its left
    /// one is on the right.
    fn side_of(&self, hand: usize) -> f32 {
        if (hand == 0) == self.peek.is_right_first {
            -1.0
        } else {
            1.0
        }
    }

    /// Whether a window covers this point of it.
    #[must_use]
    pub fn is_covered(&self, at: Vec2) -> bool {
        self.hidden_by()
            .is_some_and(|r| crate::geom::Rect::from(r).contains(at))
    }

    /// Ducks and comes out from behind the window.
    pub fn stop_peeking(&mut self) {
        if !self.is_peeking() {
            self.leave_seat();
            return;
        }
        match self.peek.step {
            Step::Beside => self.leave_seat(),
            Step::Behind => self.come_out(),
            Step::Reach | Step::PullUp | Step::Settle | Step::Peek => self.go(Step::Unfold),
            Step::Unfold | Step::Sink | Step::LetGo | Step::Drop | Step::Out => {}
        }
    }

    fn go(&mut self, step: Step) {
        self.peek.step = step;
        self.peek.time = 0.0;
        self.peek.from = self.peek.depth;
    }

    fn come_out(&mut self) {
        self.go(Step::Out);
        self.walks_to(self.peek.side);
    }

    /// Where it stands on the floor, as a depth below the edge.
    fn depth_of_floor(&self) -> f32 {
        let seat = self.perch.seat;
        let floor = self.space.layout.floor_at(vec2(seat.x, self.anchor.y));
        (floor - seat.y).max(0.0) / self.height_px()
    }

    /// Nobody sees its feet behind a window down to the floor.
    fn hides_feet(&self) -> bool {
        let rect = self.peek.rect;
        let floor = self.perch.seat.y + self.depth_of_floor() * self.height_px();
        (rect.y + rect.height) as f32 >= floor - 4.0
    }

    /// Hangs from a high edge, and ducks behind a low one. What can be seen
    /// below the window does not duck without need.
    fn depth_of_hands(&self) -> f32 {
        let least = if self.hides_feet() { DUCKED } else { STANDS };
        self.depth_of_floor().clamp(least, HANGS)
    }

    /// Puts it behind the window: on its feet, in a squat, or in the air.
    fn place(&mut self) {
        let floor = self.depth_of_floor();
        let wanted = self.peek.depth;
        let mut soles = wanted.min(floor);
        let crouch = ((wanted - soles) / CROUCH.0).min(MOST_CROUCH);
        let seat = self.perch.seat;
        if self.hides_feet() {
            soles = wanted - crouch * CROUCH.0;
        }
        self.anchor = seat + vec2(0.0, soles * self.height_px());
        self.sync_position();
        self.rig.set_crouch(crouch);
        self.peek.is_posed = true;
    }

    /// Wrists, fingers and elbows, from how far the hands are.
    fn pose_hands(&mut self, weight: f32) {
        let (size, seat) = (self.height_px(), self.perch.seat);
        let depth = self.rig.height();
        let mut at = [Vec3::ZERO; 2];
        let mut grips = [None; 2];
        let mut out = 0.0;
        for (i, hand) in self.peek.hands.into_iter().enumerate() {
            let side = self.side_of(i);
            let is_left = side > 0.0;
            let grabs = smoothstep(0.0, 1.0, hand.grabs);
            let lies = smoothstep(0.0, 1.0, hand.lies);
            let arc = |share: f32| (share * std::f32::consts::PI).sin();
            let holds = GRIPS + Vec3::Y * (FROM_BELOW * (1.0 - grabs) - 0.05 * arc(grabs));
            let rests = LIES[i];
            let wrist = holds.lerp(rests, lies) - Vec3::Y * 0.035 * arc(lies);
            let px = seat + vec2(wrist.x * side, wrist.y) * size;
            at[i] = self.space.screen_to_world(px, wrist.z * depth);
            let up = Vec3::new(0.0, 1.0, 0.25);
            let inwards = Vec3::new(-side, -0.06, 0.12);
            grips[i] = Some((
                is_left,
                Grip {
                    fingers: up.lerp(inwards, lies).normalize_or(Vec3::Y),
                    palm: Vec3::Z.lerp(Vec3::NEG_Y, lies).normalize_or(Vec3::Z),
                    weight: 1.0,
                    curl: lerp(smoothstep(0.55, 1.0, hand.grabs), 0.14, lies),
                },
            ));
            out += 0.5 * lies;
        }
        let [left, right] = if self.peek.is_right_first {
            [at[1], at[0]]
        } else {
            at
        };
        self.perch.hands_on_edge = true;
        self.rig.set_hand_targets(left, right, weight);
        for (is_left, grip) in grips.into_iter().flatten() {
            self.rig.set_grip(is_left, grip);
        }
        self.rig.set_elbows(out);
        // On its arms it leans a little forward.
        let [a, b] = self.peek.hands.map(|hand| hand.lies);
        self.rig.set_effort(0.45 * (a + b) * 0.5, 0.0);
    }

    /// Its body is its own again.
    fn unpose(&mut self) {
        if std::mem::take(&mut self.peek.is_posed) {
            self.rig.set_crouch(0.0);
            self.rig.set_effort(0.0, 0.0);
        }
    }

    pub(super) fn update_peek(&mut self, delta: f32) {
        if !self.is_peeking() {
            self.unpose();
            return;
        }
        self.peek.time += delta;
        let time = self.peek.time;
        let share = |length: f32| smoothstep(0.0, 1.0, (time / length).min(1.0));
        match self.peek.step {
            Step::Beside if !self.walk.is_moving => {
                self.go(Step::Behind);
                self.walks_to(self.perch.seat.x);
            }
            Step::Behind if !self.walk.is_moving => {
                self.rig.set_facing(0.0);
                self.peek.depth = self.depth_of_floor();
                self.go(Step::Reach);
                if self.peek.depth > HANGS {
                    self.rig.set_body_state(BodyState::Jump);
                }
            }
            Step::Beside | Step::Behind => {}
            Step::Reach => self.reach(delta),
            Step::PullUp => {
                let is_shy = self.peek.is_shy;
                let eyes = lerp(
                    self.peek.from,
                    EYES,
                    smoothstep(0.0, 0.42, time / PULL_UP_S),
                );
                // A short look around with its eyes only.
                let more = if is_shy { EYES } else { RESTS };
                self.peek.depth = lerp(eyes, more, smoothstep(0.62, 1.0, time / PULL_UP_S));
                self.place();
                self.pose_hands(1.0);
                if time >= PULL_UP_S && is_shy {
                    self.go(Step::Peek);
                } else if time >= PULL_UP_S {
                    self.go(Step::Settle);
                }
            }
            Step::Settle => {
                self.peek.hands[0].lies = (time / FOLD_S).min(1.0);
                self.peek.hands[1].lies = ((time - SECOND_ARM_S) / FOLD_S).clamp(0.0, 1.0);
                self.place();
                self.pose_hands(1.0);
                if time >= SETTLE_S {
                    self.go(Step::Peek);
                }
            }
            Step::Peek => {
                let round = time % CHIN_EVERY_S - (CHIN_EVERY_S - CHIN_S);
                let down = smoothstep(0.0, 1.2, round) - smoothstep(CHIN_S - 1.2, CHIN_S, round);
                self.peek.depth = if self.peek.is_shy {
                    let round = time % (SPIES_S + DUCKS_S) - SPIES_S;
                    let ducks =
                        smoothstep(0.0, 0.5, round) - smoothstep(DUCKS_S - 0.7, DUCKS_S, round);
                    lerp(EYES, self.depth_of_hands(), ducks)
                } else {
                    lerp(RESTS, CHIN_DOWN, down)
                };
                self.place();
                self.pose_hands(1.0);
            }
            Step::Unfold => {
                let mut is_back = true;
                for hand in &mut self.peek.hands {
                    hand.lies = move_toward(hand.lies, 0.0, delta / UNFOLD_S);
                    is_back &= hand.lies <= 0.0;
                }
                self.place();
                self.pose_hands(1.0);
                if is_back {
                    self.go(Step::Sink);
                }
            }
            Step::Sink => {
                self.peek.depth = lerp(self.peek.from, self.depth_of_hands(), share(SINK_S));
                self.place();
                self.pose_hands(1.0);
                if time >= SINK_S {
                    self.go(Step::LetGo);
                }
            }
            Step::LetGo => {
                for hand in &mut self.peek.hands {
                    hand.grabs = move_toward(hand.grabs, 0.0, delta / LET_GO_S);
                }
                self.place();
                self.pose_hands(1.0 - 0.4 * share(LET_GO_S));
                if time >= LET_GO_S {
                    self.go(Step::Drop);
                    if self.depth_of_floor() > HANGS {
                        self.rig.set_body_state(BodyState::Fall);
                    }
                }
            }
            Step::Drop => {
                let floor = self.depth_of_floor();
                let way = (floor - self.peek.from).abs() * self.height_px();
                let fallen = if floor < self.peek.from {
                    // It gets up from a squat.
                    share(STAND_UP_S)
                } else {
                    let length = (way / JUMP_SPEED).sqrt().max(0.25);
                    (time / length).min(1.0).powi(2)
                };
                self.peek.depth = lerp(self.peek.from, floor, fallen);
                self.place();
                // Its arms come down on the way.
                self.pose_hands(0.6 * (1.0 - fallen));
                if fallen >= 1.0 {
                    self.unpose();
                    self.rig.set_body_state(BodyState::Idle);
                    self.come_out();
                }
            }
            Step::Out if !self.walk.is_moving => {
                self.perch.state = Perch::None;
                self.rig.set_facing(0.0);
            }
            Step::Out => {}
        }
    }

    /// Up to the edge, then one hand after the other.
    fn reach(&mut self, delta: f32) {
        let time = self.peek.time;
        let to = self.depth_of_hands();
        let way = (self.peek.from - to).abs() * self.height_px();
        let jump = JUMP_S + way / JUMP_SPEED;
        self.peek.depth = lerp(
            self.peek.from,
            to,
            smoothstep(0.0, 1.0, (time / jump).min(1.0)),
        );
        if time >= jump && time - delta < jump {
            self.rig.set_body_state(BodyState::Idle);
        }
        for (i, hand) in self.peek.hands.iter_mut().enumerate() {
            let begins = jump - GRAB_S * 0.5 + SECOND_HAND_S * i as f32;
            hand.grabs = ((time - begins) / GRAB_S).clamp(0.0, 1.0);
        }
        self.place();
        // Its arms are up before a hand can be seen.
        self.pose_hands(smoothstep(
            0.0,
            1.0,
            (time / (jump - GRAB_S * 0.5)).min(1.0),
        ));
        if time >= jump + HANG_S {
            self.go(Step::PullUp);
        }
    }
}

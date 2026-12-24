//! Hides behind a window and peeks over its upper edge. The overlay is always in
//! front of all windows; the picture leaves out what the window covers.

use glam::{Vec2, vec2};
use nudgeling_figure::rig::BodyState;
use nudgeling_protocol::{Locomotion, ScreenRect, WindowId};

use super::Controller;
use super::perch::Perch;
use crate::body::carry_physics::SIDE_MARGIN;
use crate::geom::smoothstep;

const SPEED: f32 = 260.0;
const RISE_S: f32 = 1.1;
const SINK_S: f32 = 0.7;
/// This much of the body is hidden while it peeks, in body heights.
const HIDDEN: f32 = 0.8;
/// It starts this far beside the window, in body heights.
const BESIDE: f32 = 0.35;
/// The fingers reach this far over the edge, in body heights.
const FINGERS: f32 = 0.03;
/// Distance of each hand from the middle, in body heights: the shoulders are
/// at the same height as the edge.
const GRIP_WIDTH: f32 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    /// On the way beside the window, still in front of everything.
    #[default]
    Beside,
    /// Walks behind it.
    Behind,
    Rise,
    Peek,
    Sink,
    /// Comes out again.
    Out,
}

#[derive(Debug, Default)]
pub(super) struct Peeking {
    step: Step,
    rect: ScreenRect,
    time: f32,
    from: Vec2,
    /// Where it goes behind the window and comes out.
    side: f32,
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
        self.peek = Peeking {
            rect,
            ..Peeking::default()
        };
        // Below a window that hangs high up nobody sees where it goes behind.
        let is_high = (rect.y + rect.height) as f32 <= self.anchor.y - self.height_px();
        let side = if is_high { spot.x } else { self.way_in(rect) };
        self.peek.side = side;
        self.start_moving(vec2(side, self.anchor.y), Locomotion::Walk, SPEED);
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

    /// The window it is behind of, desktop pixels.
    #[must_use]
    pub fn hidden_by(&self) -> Option<ScreenRect> {
        (self.is_peeking() && self.peek.step != Step::Beside).then_some(self.peek.rect)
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
            Step::Rise | Step::Peek => self.go(Step::Sink),
            Step::Sink | Step::Out => {}
        }
    }

    fn go(&mut self, step: Step) {
        self.peek.step = step;
        self.peek.time = 0.0;
        self.peek.from = self.anchor;
    }

    fn come_out(&mut self) {
        self.go(Step::Out);
        let side = if self.anchor.x == self.peek.side {
            self.anchor.x
        } else {
            self.peek.side
        };
        self.start_moving(vec2(side, self.anchor.y), Locomotion::Walk, SPEED);
    }

    /// Where its feet are while it peeks, not below the floor.
    fn peek_anchor(&self) -> Vec2 {
        let spot = self.perch.seat;
        let floor = self.space.layout.floor_at(vec2(spot.x, self.anchor.y));
        vec2(spot.x, (spot.y + self.height_px() * HIDDEN).min(floor))
    }

    pub(super) fn update_peek(&mut self, delta: f32) {
        if !self.is_peeking() {
            return;
        }
        self.peek.time += delta;
        let time = self.peek.time;
        match self.peek.step {
            Step::Beside if !self.walk.is_moving => {
                self.go(Step::Behind);
                let spot = vec2(self.perch.seat.x, self.anchor.y);
                self.start_moving(spot, Locomotion::Walk, SPEED);
            }
            Step::Behind if !self.walk.is_moving => {
                self.rig.set_facing(0.0);
                self.go(Step::Rise);
            }
            Step::Rise => {
                let share = smoothstep(0.0, 1.0, time / RISE_S);
                self.anchor = self.peek.from.lerp(self.peek_anchor(), share);
                self.sync_position();
                self.hold_over(share);
                if share >= 1.0 {
                    self.go(Step::Peek);
                }
            }
            Step::Peek => {
                self.anchor = self.peek_anchor();
                self.sync_position();
                self.hold_over(1.0);
            }
            Step::Sink => {
                let share = smoothstep(0.0, 1.0, time / SINK_S);
                let floor = vec2(self.peek.from.x, self.space.layout.floor_at(self.peek.from));
                self.anchor = self.peek.from.lerp(floor, share);
                self.sync_position();
                self.hold_over(1.0 - share);
                if share >= 1.0 {
                    self.rig.set_body_state(BodyState::Idle);
                    self.come_out();
                }
            }
            Step::Out if !self.walk.is_moving => {
                self.perch.state = Perch::None;
                self.rig.set_facing(0.0);
            }
            _ => {}
        }
    }

    /// The hands hold on to the edge from behind.
    fn hold_over(&mut self, weight: f32) {
        let up = vec2(0.0, self.height_px() * FINGERS);
        let seat = self.perch.seat;
        self.perch.seat -= up;
        self.hold_edge(GRIP_WIDTH, weight);
        self.perch.seat = seat;
    }
}

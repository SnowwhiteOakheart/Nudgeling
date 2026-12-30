//! Caught between two windows: it braces itself against both, is squashed once
//! there is no room left, and wobbles back into shape. A single window shoves it
//! along.

use glam::{Vec3, vec2};
use nudgeling_figure::rig::{BodyState, Grip};

use super::Controller;
use super::perch::Perch;
use crate::geom::{move_toward, smoothstep};

/// So wide it is without its arms, in body heights.
const BODY: f32 = 0.36;
/// It is never narrower than this part of itself.
const NARROWEST: f32 = 0.42;
/// Where the hands are on the windows, and how far in front of it.
const HANDS_UP: f32 = 0.66;
const HANDS_AHEAD: f32 = 0.05;
/// The hands are there after this long (s).
const REACHES_S: f32 = 0.22;
/// It gives way that fast (px/s).
const SLIDES: f32 = 2600.0;
/// How it springs back: stiffness and damping; pressed it does not wobble.
const SPRING: f32 = 330.0;
const WOBBLES: f32 = 7.5;
const PRESSED: f32 = 34.0;

#[derive(Debug)]
pub(super) struct Squeezed {
    /// Edges of the windows, desktop x; `None`: there is room again.
    walls: Option<(f32, f32)>,
    /// Edge of the only window, and where that shoves it: -1 left, 1 right.
    shover: Option<(f32, f32)>,
    /// How much its hands are on them.
    hands: f32,
    /// Share of its usual width, and how fast that changes.
    width: f32,
    speed: f32,
}

impl Default for Squeezed {
    fn default() -> Self {
        Self {
            walls: None,
            shover: None,
            hands: 0.0,
            width: 1.0,
            speed: 0.0,
        }
    }
}

impl Controller {
    /// Two windows are that close, one on each side (desktop x).
    pub fn squeeze_between(&mut self, left: f32, right: f32) {
        if self.is_caught(0.0) {
            self.squeezed.walls = Some((left, right.max(left)));
            self.squeezed.shover = None;
            self.stands_again();
        }
    }

    /// A window with its edge there goes on `to` the left (-1) or right (1).
    pub fn shove_aside(&mut self, edge: f32, to: f32) {
        if self.is_caught(-to) {
            self.squeezed.shover = Some((edge, to));
            self.squeezed.walls = None;
        }
    }

    /// Whether windows can move it now; then it turns to that side for it.
    fn is_caught(&mut self, faces: f32) -> bool {
        if !self.is_held_by_windows() {
            let stands = match self.perch.state {
                Perch::None => true,
                Perch::Lean => !self.sits_on_floor(),
                _ => false,
            };
            let floor = self.space.layout.floor_at(self.anchor);
            if !stands || self.busy || self.is_carried() || self.anchor.y < floor - 2.0 {
                return false;
            }
            self.stop_gesture();
            self.stumbling = None;
            self.perch.state = Perch::None;
            self.stop_moving();
            self.rig.set_body_state(BodyState::Idle);
        }
        self.rig.set_facing(faces);
        true
    }

    fn is_held_by_windows(&self) -> bool {
        self.squeezed.walls.is_some() || self.squeezed.shover.is_some()
    }

    /// There is room again.
    pub fn squeeze_ends(&mut self) {
        self.squeezed.walls = None;
        if self.squeezed.shover.take().is_some() && !self.walk.is_moving {
            self.rig.set_facing(0.0);
            self.stands_again();
        }
    }

    /// Its feet rest; what it does by now stays as it is.
    fn stands_again(&mut self) {
        if self.is_let_go() && !(self.is_carried() || self.busy || self.is_seat_bound()) {
            self.rig.set_body_state(BodyState::Idle);
        }
    }

    /// Two windows hold it, or it is not back in shape yet.
    #[must_use]
    pub fn is_squeezed(&self) -> bool {
        let now = &self.squeezed;
        self.is_held_by_windows() || now.hands > 0.0 || now.width != 1.0
    }

    pub(super) fn update_squeeze(&mut self, delta: f32) {
        if !self.is_squeezed() {
            return;
        }
        // Picked up or sent somewhere: it slips out.
        let is_elsewhere = self.is_carried() || self.walk.is_moving || self.busy;
        if is_elsewhere || self.is_seat_bound() {
            self.squeezed.walls = None;
            self.squeezed.shover = None;
            self.is_let_go();
        }
        let height = self.height_px();
        let mut goal = 1.0;
        if let Some((left, right)) = self.squeezed.walls {
            goal = ((right - left) / (BODY * height)).clamp(NARROWEST, 1.0);
            self.anchor.x = move_toward(self.anchor.x, (left + right) * 0.5, SLIDES * delta);
            self.sync_position();
        }
        if let Some((edge, to)) = self.squeezed.shover {
            // Only pushed, never pulled back.
            let clear = edge + to * BODY * 0.5 * height;
            if (clear - self.anchor.x) * to > 0.0 {
                self.anchor.x = move_toward(self.anchor.x, clear, SLIDES * delta);
                let layout = &self.space.layout;
                self.anchor.y = layout.walk_height(layout.index_at(self.anchor), self.anchor.x);
                self.sync_position();
            }
            // It looks at the window, so it goes backwards.
            self.step_along(-to, delta);
        }
        let is_held = self.is_held_by_windows();
        self.step_width(goal, if is_held { PRESSED } else { WOBBLES }, delta);
        self.rig.set_squash(self.squeezed.width);

        let had = self.squeezed.hands;
        self.squeezed.hands = move_toward(had, if is_held { 1.0 } else { 0.0 }, delta / REACHES_S);
        let weight = smoothstep(0.0, 1.0, self.squeezed.hands);
        if let Some((left, right)) = self.squeezed.walls {
            self.brace(left, right, weight);
        } else if let Some((edge, to)) = self.squeezed.shover {
            // Both hands on the one edge it looks at.
            let palm = Vec3::NEG_X * to;
            self.hold_on(edge, edge, [palm; 2], weight);
        } else if had > 0.0 {
            // Off the walls at once: they are not there any more.
            self.squeezed.hands = 0.0;
            self.set_hands_px(self.anchor, self.anchor, 0.0);
        }
    }

    /// Small steps, so that the spring stays calm whatever the frame rate.
    fn step_width(&mut self, goal: f32, damping: f32, delta: f32) {
        const STEP: f32 = 1.0 / 240.0;
        let now = &mut self.squeezed;
        let mut left = delta.min(0.25);
        while left > 0.0 {
            let step = left.min(STEP);
            now.speed += ((goal - now.width) * SPRING - now.speed * damping) * step;
            now.width += now.speed * step;
            left -= step;
        }
        now.width = now.width.clamp(NARROWEST * 0.9, 1.35);
        if (now.width - goal).abs() < 0.003 && now.speed.abs() < 0.03 {
            (now.width, now.speed) = (goal, 0.0);
        }
    }

    /// Palms against both windows.
    fn brace(&mut self, left: f32, right: f32, weight: f32) {
        self.hold_on(left, right, [Vec3::X, Vec3::NEG_X], weight);
    }

    /// Its left hand goes to `right`, because it faces the viewer; `palms`: of
    /// the left and the right hand.
    fn hold_on(&mut self, left: f32, right: f32, palms: [Vec3; 2], weight: f32) {
        let height = self.height_px();
        let ahead = self.rig.height() * HANDS_AHEAD;
        let y = self.anchor.y - HANDS_UP * height;
        // The picture is squashed afterwards, around its feet.
        let at = |x: f32| {
            let x = self.anchor.x + (x - self.anchor.x) / self.squeezed.width.max(0.2);
            self.space.screen_to_world(vec2(x, y), ahead)
        };
        let (on_right, on_left) = (at(right), at(left));
        self.rig.set_hand_targets(on_right, on_left, weight);
        for (is_left, palm) in [(true, palms[0]), (false, palms[1])] {
            self.rig.set_grip(
                is_left,
                Grip {
                    fingers: Vec3::Y,
                    palm,
                    weight,
                    curl: 0.0,
                },
            );
        }
    }
}

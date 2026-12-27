//! Caught between two windows: it braces itself against both, is squashed once
//! there is no room left, and wobbles back into shape.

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
            hands: 0.0,
            width: 1.0,
            speed: 0.0,
        }
    }
}

impl Controller {
    /// Two windows are that close, one on each side (desktop x).
    pub fn squeeze_between(&mut self, left: f32, right: f32) {
        if self.squeezed.walls.is_none() {
            let stands = match self.perch.state {
                Perch::None => true,
                Perch::Lean => !self.sits_on_floor(),
                _ => false,
            };
            let floor = self.space.layout.floor_at(self.anchor);
            if !stands || self.busy || self.is_carried() || self.anchor.y < floor - 2.0 {
                return;
            }
            self.stop_gesture();
            self.stumbling = None;
            self.perch.state = Perch::None;
            self.stop_moving();
            self.rig.set_facing(0.0);
            self.rig.set_body_state(BodyState::Idle);
        }
        self.squeezed.walls = Some((left, right.max(left)));
    }

    /// There is room again.
    pub fn squeeze_ends(&mut self) {
        self.squeezed.walls = None;
    }

    /// Two windows hold it, or it is not back in shape yet.
    #[must_use]
    pub fn is_squeezed(&self) -> bool {
        let now = &self.squeezed;
        now.walls.is_some() || now.hands > 0.0 || now.width != 1.0
    }

    pub(super) fn update_squeeze(&mut self, delta: f32) {
        if !self.is_squeezed() {
            return;
        }
        // Picked up or sent somewhere: it slips out.
        let is_elsewhere = self.is_carried() || self.walk.is_moving || self.busy;
        if is_elsewhere || self.is_seat_bound() {
            self.squeezed.walls = None;
        }
        let height = self.height_px();
        let mut goal = 1.0;
        if let Some((left, right)) = self.squeezed.walls {
            goal = ((right - left) / (BODY * height)).clamp(NARROWEST, 1.0);
            self.anchor.x = move_toward(self.anchor.x, (left + right) * 0.5, SLIDES * delta);
            self.sync_position();
        }
        let is_held = self.squeezed.walls.is_some();
        self.step_width(goal, if is_held { PRESSED } else { WOBBLES }, delta);
        self.rig.set_squash(self.squeezed.width);

        let had = self.squeezed.hands;
        self.squeezed.hands = move_toward(had, if is_held { 1.0 } else { 0.0 }, delta / REACHES_S);
        let weight = smoothstep(0.0, 1.0, self.squeezed.hands);
        if let Some((left, right)) = self.squeezed.walls {
            self.brace(left, right, weight);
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
        let height = self.height_px();
        let ahead = self.rig.height() * HANDS_AHEAD;
        let y = self.anchor.y - HANDS_UP * height;
        // The picture is squashed afterwards, around its feet.
        let at = |x: f32| {
            let x = self.anchor.x + (x - self.anchor.x) / self.squeezed.width.max(0.2);
            self.space.screen_to_world(vec2(x, y), ahead)
        };
        // It faces the viewer: its left hand is on the right.
        let (on_right, on_left) = (at(right), at(left));
        self.rig.set_hand_targets(on_right, on_left, weight);
        for (is_left, palm) in [(true, Vec3::X), (false, Vec3::NEG_X)] {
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

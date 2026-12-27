//! The door at the edge of the screen that visitors come through: it pops up on
//! the floor, a warm light shines behind it, and its leaf swings towards the
//! viewer. How somebody walks through it is up to [`doorway`](crate::doorway).

mod look;

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::rig::Prop;

use crate::controller::Controller;
use crate::geom::{Rect, move_toward, smoothstep};

/// Everything below is in heights of the figure. Inside of the frame.
const WIDE: f32 = 0.62;
const TALL: f32 = 1.13;
const FRAME: f32 = 0.07;
/// How far its middle is behind the place where figures stand.
const DEPTH: f32 = 0.3;
/// Its front looks a little to the left, where the way goes on.
const TURN: f32 = 0.35;
/// From the edge of the screen to its middle.
const FROM_EDGE: f32 = 0.5;
/// The light behind it.
const ROOM: f32 = 0.5;
/// Angle of the leaf when it is wide open.
const WIDE_OPEN: f32 = 2.05;
const POPS_UP_S: f32 = 0.45;
const SWINGS_S: f32 = 0.9;
/// The knob, from the hinge and from the floor.
const KNOB: Vec2 = vec2(0.55, 0.5);

/// See the module.
#[derive(Debug, Default)]
pub struct Door {
    /// Where it stands on the floor, desktop pixels.
    at: Vec2,
    /// 0 = away, 1 = there; the same for the leaf.
    shown: f32,
    open: f32,
    is_wanted: bool,
    is_opened: bool,
}

impl Door {
    /// Pops up at the right `edge` of the screen, for a figure `height` tall.
    pub fn appear(&mut self, edge: f32, floor: f32, height: f32) {
        self.at = vec2(edge - FROM_EDGE * height, floor);
        self.is_wanted = true;
    }

    /// Goes away once it is closed.
    pub fn vanish(&mut self) {
        self.is_wanted = false;
        self.is_opened = false;
    }

    pub fn swing(&mut self, open: bool) {
        self.is_opened = open;
    }

    /// Any of it can be seen.
    #[must_use]
    pub fn is_there(&self) -> bool {
        self.is_wanted || self.shown > 0.0
    }

    #[must_use]
    pub fn is_up(&self) -> bool {
        self.shown >= 1.0
    }

    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.open <= 0.0
    }

    /// 0 = closed, 1 = wide open.
    #[must_use]
    pub fn open(&self) -> f32 {
        self.open
    }

    /// Where it stands, desktop pixels.
    #[must_use]
    pub fn at(&self) -> Vec2 {
        self.at
    }

    /// `false` if nothing moves.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        let there = if self.is_wanted { 1.0 } else { 0.0 };
        let open = if self.is_opened { 1.0 } else { 0.0 };
        self.shown != there || self.open != open
    }

    pub fn update(&mut self, delta: f32) {
        if self.is_opened && self.is_up() {
            self.open = move_toward(self.open, 1.0, delta / SWINGS_S);
        } else if !self.is_opened {
            self.open = move_toward(self.open, 0.0, delta / SWINGS_S);
        }
        if self.is_wanted {
            self.shown = move_toward(self.shown, 1.0, delta / POPS_UP_S);
        } else if self.is_closed() {
            self.shown = move_toward(self.shown, 0.0, delta / POPS_UP_S);
        }
    }

    /// A place on the floor: `side` from its middle to the right, `front`
    /// before it (heights). Returns the desktop pixel where somebody stands
    /// there and how far that is behind the usual place (negative, m).
    #[must_use]
    pub fn place(&self, side: f32, front: f32, c: &Controller) -> (Vec2, f32) {
        let at = Self::outwards(vec2(side, front));
        let pixel = vec2(self.at.x + at.x * c.height_px(), self.at.y);
        (pixel, (at.y - DEPTH) * c.rig().height())
    }

    /// A way along the floor as the door sees it (to its right, to its front),
    /// seen from the viewer (to the right, towards them).
    #[must_use]
    pub fn outwards(way: Vec2) -> Vec2 {
        Vec2::from_angle(TURN).rotate(way)
    }

    /// The other way round: where somebody stands who is `side` to the right of
    /// its middle, as near as figures usually are.
    #[must_use]
    pub fn beside(side: f32) -> Vec2 {
        Vec2::from_angle(-TURN).rotate(vec2(side, DEPTH))
    }

    /// `front` of a place that is as near as figures usually stand.
    #[must_use]
    pub fn doorstep() -> f32 {
        DEPTH / TURN.cos()
    }

    /// Facing (see `Rig::set_facing`) of somebody who comes out of it.
    #[must_use]
    pub fn faces() -> f32 {
        -TURN / FRAC_PI_2
    }

    fn swung(&self) -> f32 {
        // It swings a little beyond and comes to rest.
        let share = smoothstep(0.0, 1.0, self.open);
        WIDE_OPEN * (share + 0.04 * (PI * share).sin() * share)
    }

    /// From heights around the middle of its threshold into the world.
    fn frame(&self, c: &Controller) -> Affine3A {
        let height = c.rig().height();
        let share = smoothstep(0.0, 1.0, self.shown);
        // Pops up a little too far.
        let size = height * (share + 0.12 * (PI * share).sin() * share);
        Affine3A::from_scale_rotation_translation(
            Vec3::splat(size.max(0.001)),
            Quat::from_rotation_y(-TURN),
            c.space.screen_to_world(self.at, -DEPTH * height),
        )
    }

    /// The same for the light: straight behind the door as the viewer sees it, so
    /// that nothing of it shows beside the frame or leaves a gap.
    fn room(&self, c: &Controller) -> Affine3A {
        let height = c.rig().height();
        let eye = c.space.camera().position.z;
        let (door, room) = (DEPTH * height, (DEPTH + ROOM) * height);
        Affine3A::from_scale_rotation_translation(
            Vec3::splat(height * (eye + room) / (eye + door)),
            Quat::from_rotation_y(-TURN),
            c.space.screen_to_world(self.at, -room),
        )
    }

    /// The leaf; its origin is at the hinge on the floor, it extends to -x.
    fn leaf(&self) -> Affine3A {
        Affine3A::from_rotation_translation(
            Quat::from_rotation_y(self.swung()),
            vec3(WIDE * 0.5, 0.0, 0.0),
        )
    }

    /// Where a hand takes hold of the knob: on the side of the room behind the
    /// door, or on that of the viewer.
    #[must_use]
    pub fn knob(&self, from_behind: bool, c: &Controller) -> Vec3 {
        let front = if from_behind { -0.05 } else { 0.05 };
        (self.frame(c) * self.leaf()).transform_point3(vec3(-KNOB.x, KNOB.y, front))
    }

    /// What the window has to show, desktop pixels.
    #[must_use]
    pub fn area(&self, height: f32) -> Option<Rect> {
        self.is_there().then(|| Rect {
            min: self.at - vec2(0.66, 1.4) * height,
            max: self.at + vec2(FROM_EDGE, 0.08) * height,
        })
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        if self.shown <= 0.0 {
            return Vec::new();
        }
        let mut props = Vec::with_capacity(160);
        let frame = self.frame(c);
        look::surround(frame, &mut props);
        if !self.is_closed() {
            look::hall(self.room(c), &mut props);
        }
        look::leaf(frame * self.leaf(), &mut props);
        props
    }
}

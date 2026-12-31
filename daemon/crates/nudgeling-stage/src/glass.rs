//! The screen as a pane of glass that the figure touches from inside: the fog
//! of its breath with the heart it draws into it, and the hand it lays against
//! the pointer when the user holds that still beside its face. How the hand
//! moves is in [`nudgeling_figure::glass`].

use std::sync::Arc;

use glam::{Affine3A, Vec2, Vec3, vec2, vec3};
use nudgeling_figure::Gesture;
use nudgeling_figure::glass::{GLASS_Z, KNOCKS_S, fogged, heart, heart_drawn};
use nudgeling_figure::rig::{Prop, PropMesh, PropShape};

use crate::controller::Controller;
use crate::geom::smoothstep;

/// Half as large the fog is, and the heart in it (body heights).
const FOG: Vec2 = vec2(0.082, 0.064);
const HEART: f32 = 0.03;
/// Its middle, from the eyes: beside the mouth, where the hand draws.
const FOG_AT: Vec2 = vec2(-0.058, -0.062);
/// Half as wide a finger draws (body heights).
const LINE: f32 = 0.0048;
/// Corners of the fog in both directions.
const GRID: (u16, u16) = (76, 60);
const FOG_COLOR: [f32; 4] = [0.93, 0.96, 1.0, 0.72];
/// It begins to dry, and has dried (s).
const DRIES_S: (f32, f32) = (8.0, 12.5);
/// Moved or grown by more than this it stands at another glass (body heights).
const MOVED: f32 = 0.04;
/// The pointer is still for so long (s) if it moved less than this (body heights).
const STILL_S: f32 = 0.9;
const STILL: f32 = 0.012;
/// Where a hand may go, from the eyes (body heights): beside the face, so far to
/// a side, down and up.
const ASIDE: (f32, f32) = (0.1, 0.25);
const UPRIGHT: (f32, f32) = (-0.2, 0.05);
/// The hand follows the pointer (1/s).
const FOLLOWS: f32 = 7.0;
/// Before it does that again (s).
const RESTS_S: f32 = 30.0;

#[derive(Debug)]
struct Fog {
    /// World, on the glass.
    at: Vec3,
    /// Where the figure stood, and how many pixels it was tall.
    feet: Vec2,
    height_px: f32,
    age: f32,
    /// How much is drawn, and what that left of the fog in each corner.
    drawn: f32,
    left: Vec<f32>,
}

/// See the module.
#[derive(Debug, Default)]
pub struct Glass {
    fog: Option<Fog>,
    /// Where its hand lies, world space.
    hand: Option<Vec3>,
    /// Where the pointer rests and for how long (s).
    rests: (Vec2, f32),
    /// Until it lays its hand there again (s).
    waits: f32,
}

impl Glass {
    /// There is something on the glass that changes.
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.fog.is_some() || self.hand.is_some()
    }

    /// `may_reach`: it stands face to face and has nothing else to do.
    pub fn update(&mut self, delta: f32, may_reach: bool, c: &mut Controller) {
        self.breathe(delta, c);
        self.reach(delta, may_reach, c);
    }

    fn breathe(&mut self, delta: f32, c: &mut Controller) {
        let time = c.gesture_time();
        let breathes = c.gesture() == Some(Gesture::BreatheGlass);
        let height = c.rig().height();
        let is_new = self.fog.as_ref().is_none_or(|fog| fog.age > time + 0.5);
        if breathes && is_new {
            let eyes = c.rig().eye_position();
            self.fog = Some(Fog {
                at: (eyes + FOG_AT.extend(0.0) * height).with_z(plane(c)),
                feet: c.anchor,
                height_px: c.height_px(),
                age: time,
                drawn: 0.0,
                left: vec![1.0; corners().count()],
            });
        }
        let Some(fog) = &mut self.fog else { return };
        fog.age += delta;
        let is_elsewhere = c.anchor.distance(fog.feet) > MOVED * fog.height_px
            || (c.height_px() / fog.height_px - 1.0).abs() > MOVED;
        // Broken off before there was any.
        let is_none = !breathes && fog.age < 1.0;
        if is_elsewhere || is_none || fog.age >= DRIES_S.1 {
            self.fog = None;
            if breathes {
                c.stop_gesture();
            }
            return;
        }
        if breathes {
            let share = heart_drawn(time);
            fog.draw(share);
            let at = fog.at + (heart(share) * HEART * height).extend(0.0);
            c.rig_mut().set_glass(Some(at));
        }
    }

    fn reach(&mut self, delta: f32, may_reach: bool, c: &mut Controller) {
        self.waits = (self.waits - delta).max(0.0);
        let height = c.rig().height();
        let at = c.space.screen_to_world(c.pointer, plane(c));
        let from = (at - c.rig().eye_position()).truncate() / height;
        let is_beside =
            (ASIDE.0..ASIDE.1).contains(&from.x.abs()) && (UPRIGHT.0..UPRIGHT.1).contains(&from.y);
        if let Some(hand) = &mut self.hand {
            let lies = matches!(
                c.gesture(),
                Some(Gesture::HandOnGlassLeft | Gesture::HandOnGlassRight)
            );
            if !lies {
                self.hand = None;
                self.waits = RESTS_S;
                return;
            }
            let is_left = c.gesture() == Some(Gesture::HandOnGlassLeft);
            if may_reach && is_beside && is_left == (from.x > 0.0) {
                *hand = hand.lerp(at, 1.0 - (-FOLLOWS * delta).exp());
            } else {
                c.takes_hand_off_glass();
            }
            let hand = *hand;
            c.rig_mut().set_glass(Some(hand));
            return;
        }
        let (was, still) = self.rests;
        let is_still = was.distance(c.pointer) < STILL * c.height_px();
        self.rests = if is_still && is_beside && may_reach {
            (was, still + delta)
        } else {
            (c.pointer, 0.0)
        };
        if self.rests.1 < STILL_S || self.waits > 0.0 || c.gesture().is_some() {
            return;
        }
        let motion = if from.x > 0.0 {
            Gesture::HandOnGlassLeft
        } else {
            Gesture::HandOnGlassRight
        };
        c.play(motion);
        if c.gesture() == Some(motion) {
            self.hand = Some(at);
            c.rig_mut().set_glass(Some(at));
        }
    }

    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        let height = c.rig().height();
        let mut all = Vec::new();
        if let Some(fog) = &self.fog {
            all.push(fog.prop(height));
        }
        if let (Some(at), Some(motion)) = (self.hand, c.gesture()) {
            // The warm hand leaves a breath on the glass.
            let out = smoothstep(0.7, 1.0, motion.weight(c.gesture_time()));
            all.push(Prop {
                shape: PropShape::Soft,
                transform: Affine3A::from_translation(at)
                    * Affine3A::from_scale(vec3(0.17, 0.2, 1.0) * height),
                color: [FOG_COLOR[0], FOG_COLOR[1], FOG_COLOR[2], 0.2 * out],
            });
        }
        all
    }
}

/// Its knuckles hit the glass within the last `delta`.
#[must_use]
pub fn knocks(delta: f32, c: &Controller) -> bool {
    let time = c.gesture_time();
    c.gesture() == Some(Gesture::KnockGlass)
        && KNOCKS_S.iter().any(|at| time - delta < *at && time >= *at)
}

/// World z of the glass.
fn plane(c: &Controller) -> f32 {
    c.rig().position().z + GLASS_Z * c.rig().height()
}

/// The corners of the fog, `-1.0..=1.0` in both directions, row by row.
fn corners() -> impl Iterator<Item = Vec2> {
    let share = |i: u16, of: u16| f32::from(i) / f32::from(of - 1) * 2.0 - 1.0;
    (0..GRID.1)
        .flat_map(move |y| (0..GRID.0).map(move |x| vec2(share(x, GRID.0), share(y, GRID.1))))
}

impl Fog {
    /// The finger has come so far with the heart.
    fn draw(&mut self, share: f32) {
        if share <= self.drawn {
            return;
        }
        let steps = ((share - self.drawn) * 120.0).ceil().max(1.0);
        let mut from = heart(self.drawn) * HEART;
        let mut step = 0.0;
        while step < steps {
            step += 1.0;
            let to = heart(self.drawn + (share - self.drawn) * step / steps) * HEART;
            for (left, corner) in self.left.iter_mut().zip(corners()) {
                let at = corner * FOG;
                let way = to - from;
                let along = (at - from).dot(way) / way.length_squared().max(1e-12);
                let off = at.distance(from + way * along.clamp(0.0, 1.0));
                *left = left.min(smoothstep(LINE * 0.6, LINE * 1.4, off));
            }
            from = to;
        }
        self.drawn = share;
    }

    fn prop(&self, height: f32) -> Prop {
        let dry = smoothstep(DRIES_S.0, DRIES_S.1, self.age);
        // It dries from the edge.
        let size = (0.45 + 0.55 * fogged(self.age)) * (1.0 - 0.45 * dry);
        let thick = fogged(self.age) * (1.0 - dry);
        let alphas = corners()
            .zip(&self.left)
            .map(|(at, left)| {
                let angle = at.y.atan2(at.x);
                let uneven = 1.0 + 0.05 * (angle * 3.0 + 1.0).sin() + 0.03 * (angle * 7.0).sin();
                let far = at.length() * uneven / size;
                thick * (1.0 - smoothstep(0.45, 0.98, far)) * left
            })
            .collect();
        let row = u32::from(GRID.0);
        let indices = (0..u32::from(GRID.1) - 1)
            .flat_map(|y| (0..row - 1).map(move |x| y * row + x))
            .flat_map(|a| [a, a + 1, a + row + 1, a, a + row + 1, a + row])
            .collect();
        let mesh = PropMesh {
            positions: corners().map(|at| (at * FOG).extend(0.0)).collect(),
            normals: vec![Vec3::Z; self.left.len()],
            colors: Vec::new(),
            alphas,
            indices,
        };
        Prop {
            shape: PropShape::Mesh(Arc::new(mesh)),
            transform: Affine3A::from_translation(self.at)
                * Affine3A::from_scale(Vec3::splat(height)),
            color: FOG_COLOR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::controller;

    const FRAME: f32 = 1.0 / 60.0;

    fn run(glass: &mut Glass, c: &mut Controller, seconds: f32, may_reach: bool) {
        let mut time = 0.0;
        while time < seconds {
            time += FRAME;
            c.update(FRAME);
            glass.update(FRAME, may_reach, c);
        }
    }

    fn alphas(glass: &Glass, c: &Controller) -> Vec<f32> {
        match glass.props(c).first().map(|p| p.shape.clone()) {
            Some(PropShape::Mesh(mesh)) => mesh.alphas.clone(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_heart_stays_in_the_fog_until_that_dries() {
        let mut c = controller();
        let mut glass = Glass::default();
        c.play(Gesture::BreatheGlass);
        run(&mut glass, &mut c, 2.3, false);
        let middle = usize::from(GRID.0) * usize::from(GRID.1 / 2) + usize::from(GRID.0 / 2);
        let clear = |all: &[f32]| all.iter().filter(|a| **a < 0.05).count();
        let before = alphas(&glass, &c);
        assert!(before[middle] > 0.9, "fog everywhere");
        run(&mut glass, &mut c, 3.0, false);
        let after = alphas(&glass, &c);
        assert!(after[middle] > 0.9, "nothing is drawn inside of it");
        assert!(clear(&after) > clear(&before) + 100, "a line in the fog");
        run(&mut glass, &mut c, 3.0, false);
        assert!(c.gesture().is_none() && glass.is_playing(), "it stays");
        run(&mut glass, &mut c, 5.0, false);
        assert!(!glass.is_playing());
    }

    #[test]
    fn lays_the_hand_of_that_side_against_a_pointer_that_waits() {
        for side in [1.0, -1.0] {
            let mut c = controller();
            let mut glass = Glass::default();
            let eyes = c.rig().eye_position();
            let aside = vec3(side * 0.18, -0.06, 0.0) * c.rig().height();
            let at = (eyes + aside).with_z(plane(&c));
            c.pointer = c.space.world_to_screen(at);
            run(&mut glass, &mut c, 1.5, false);
            assert!(!glass.is_playing(), "has something else to do");
            run(&mut glass, &mut c, 1.5, true);
            let motion = if side > 0.0 {
                Gesture::HandOnGlassLeft
            } else {
                Gesture::HandOnGlassRight
            };
            assert_eq!(c.gesture(), Some(motion));
            c.pointer = c.space.world_to_screen(eyes);
            run(&mut glass, &mut c, 1.0, true);
            assert!(c.gesture().is_none(), "it goes when the pointer does");
            c.pointer = c.space.world_to_screen(at);
            run(&mut glass, &mut c, 5.0, true);
            assert!(!glass.is_playing(), "not again and again");
        }
    }

    #[test]
    fn a_pointer_on_its_face_is_not_met() {
        let mut c = controller();
        let mut glass = Glass::default();
        c.pointer = c.space.world_to_screen(c.rig().eye_position());
        run(&mut glass, &mut c, 4.0, true);
        assert!(!glass.is_playing());
    }
}

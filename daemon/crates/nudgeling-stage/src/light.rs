//! The light around the figure: bright by day, softer and warmer in the
//! evening. Who reads in the dark lights a lantern.

use std::f32::consts::TAU;

use glam::{Vec3, vec2, vec3};
use nudgeling_figure::rig::{Prop, PropShape};
use nudgeling_render::{Light, Lights};

use crate::controller::Controller;
use crate::geom::{move_toward, smoothstep};
use crate::keepsakes;

/// Seconds from day to evening, so that nobody notices.
const CHANGES_S: f32 = 20.0;
/// Seconds until the lantern stands there and is lit.
const LIT_S: f32 = 0.9;
/// From here on it is too dark to read.
const DARK: f32 = 0.45;
/// Beside the figure, in body heights.
const BESIDE: f32 = 0.33;
const WARM: [f32; 3] = [1.0, 0.72, 0.34];

/// How bright and warm it is, and the lantern.
#[derive(Debug, Default)]
pub struct Ambience {
    /// Told by the daemon; `None` until then.
    goal: Option<f32>,
    evening: f32,
    lamp: f32,
    time: f32,
    /// Side and color of the light from a television.
    screen: Option<(f32, Vec3)>,
}

impl Ambience {
    /// `0.0` day ..= `1.0` evening. The first time it is so at once.
    pub fn set(&mut self, evening: f32) {
        let evening = if evening.is_finite() {
            evening.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.goal.is_none() {
            self.evening = evening;
        }
        self.goal = Some(evening);
    }

    /// `reads`: it reads where it is, and stays there.
    pub fn update(&mut self, delta: f32, reads: bool) {
        self.time = (self.time + delta) % TAU;
        let goal = self.goal.unwrap_or(0.0);
        self.evening = move_toward(self.evening, goal, delta / CHANGES_S);
        let lit = if reads && self.evening >= DARK {
            1.0
        } else {
            0.0
        };
        self.lamp = move_toward(self.lamp, lit, delta / LIT_S);
    }

    /// The light of a television on this side (-1 left, 1 right).
    pub const fn shine(&mut self, screen: Option<(f32, Vec3)>) {
        self.screen = screen;
    }

    /// The lantern comes or goes.
    #[must_use]
    pub fn is_changing(&self) -> bool {
        self.lamp > 0.0 && self.lamp < 1.0
    }

    #[must_use]
    pub const fn evening(&self) -> f32 {
        self.evening
    }

    #[must_use]
    pub fn lights(&self) -> Lights {
        let day = Lights::default();
        let e = smoothstep(0.0, 1.0, self.evening);
        let lamp = smoothstep(0.0, 1.0, self.lamp);
        let mix = |from: Vec3, to: Vec3| from.lerp(to, e);
        let fill = mix(day.fill.color, vec3(0.13, 0.115, 0.15));
        let lights = Lights {
            key: Light {
                direction: day.key.direction,
                color: mix(day.key.color, vec3(0.6, 0.45, 0.31)) * (1.0 - 0.25 * lamp),
            },
            // The lantern stands to its left, low.
            fill: Light {
                direction: day
                    .fill
                    .direction
                    .lerp(vec3(0.75, -0.12, 0.6), lamp)
                    .normalize_or(Vec3::Z),
                color: fill.lerp(vec3(0.62, 0.42, 0.19), lamp),
            },
            sky: mix(day.sky, vec3(0.2, 0.175, 0.19)),
            ground: mix(day.ground, vec3(0.125, 0.1, 0.09)),
        };
        let Some((side, color)) = self.screen else {
            return lights;
        };
        // By day one hardly sees it.
        let share = 0.35 + 0.5 * e;
        Lights {
            fill: Light {
                direction: lights
                    .fill
                    .direction
                    .lerp(vec3(side * 0.85, 0.1, 0.5), share)
                    .normalize_or(Vec3::Z),
                color: lights.fill.color + color * (0.1 + 0.3 * e),
            },
            ..lights
        }
    }

    /// The lantern and its glow, on the floor or on the window it sits on.
    #[must_use]
    pub fn props(&self, c: &Controller) -> Vec<Prop> {
        if self.lamp <= 0.0 {
            return Vec::new();
        }
        let ground = if c.seated_on().is_some() {
            c.seat_px()
        } else {
            c.anchor
        };
        let height = c.rig().height();
        let at = c
            .space
            .screen_to_world(ground + vec2(BESIDE * c.height_px(), 0.0), 0.04 * height);
        let shown = smoothstep(0.0, 1.0, self.lamp);
        let mut all = keepsakes::lantern_at(at, height, shown, self.time);
        let [r, g, b] = WARM;
        for (size, alpha, front) in [(0.62, 0.2, -0.08), (0.2, 0.4, 0.05)] {
            let middle = at + vec3(0.0, 0.06, front) * height;
            all.push(Prop {
                shape: PropShape::Soft,
                transform: glam::Affine3A::from_scale_rotation_translation(
                    Vec3::splat(size * height),
                    glam::Quat::IDENTITY,
                    middle,
                ),
                color: [r, g, b, alpha * shown],
            });
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::controller;

    #[test]
    fn evenings_are_softer_and_warmer() {
        let mut light = Ambience::default();
        light.update(1.0, false);
        let day = Lights::default();
        // Directions are normalized on the way.
        let is_day = |lights: Lights| {
            lights.key.color == day.key.color
                && lights.fill.color == day.fill.color
                && (lights.sky, lights.ground) == (day.sky, day.ground)
                && lights.key.direction.abs_diff_eq(day.key.direction, 1e-3)
                && lights.fill.direction.abs_diff_eq(day.fill.direction, 1e-3)
        };
        assert!(is_day(light.lights()), "as always without a word");
        light.set(1.0);
        let evening = light.lights();
        assert!(evening.key.color.length() < day.key.color.length() * 0.8);
        assert!(evening.key.color.x > evening.key.color.z * 1.5);
        light.set(f32::NAN);
        light.update(1000.0, false);
        assert!(is_day(light.lights()));
    }

    #[test]
    fn reads_by_the_light_of_a_lantern() {
        let c = controller();
        let mut light = Ambience::default();
        light.update(10.0, true);
        assert!(light.props(&c).is_empty(), "by day it needs none");
        light.set(1.0);
        light.update(100.0, true);
        light.update(0.4, true);
        assert!(light.props(&c).len() > 5);
        light.update(5.0, false);
        assert!(light.props(&c).is_empty(), "it put the book away");
    }
}

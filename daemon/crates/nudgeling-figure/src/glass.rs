//! The screen as a pane of glass between the figure and the user: it knocks at
//! it from inside, breathes on it and draws a heart, or lays its hand on it.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3, vec2, vec3};

use crate::ease::smoothstep;
use crate::gesture::{Gesture, side};
use crate::touch::Part;

/// How far the glass is before the middle of its body (body heights).
pub const GLASS_Z: f32 = 0.2;
/// A hand leaves the glass this fast (s).
pub const LEAVES_GLASS_S: f32 = 0.6;
/// When the knuckles are at the glass (s).
pub const KNOCKS_S: [f32; 3] = [0.75, 1.05, 1.35];
/// Before a knock the hand is so long on its way (s).
const KNOCK_S: f32 = 0.15;
/// It draws the heart from then to then (s).
const DRAWS_S: (f32, f32) = (2.7, 5.0);
/// Before and after it touches, a hand is so far from the glass (body heights).
const AWAY: f32 = 0.035;

/// How a hand is at the glass.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OnGlass {
    pub(crate) part: Part,
    pub(crate) fingers: Vec3,
    pub(crate) palm: Vec3,
    pub(crate) weight: f32,
    /// How far it still is from there (body heights).
    pub(crate) away: f32,
}

impl Gesture {
    /// It does something at the glass between it and the user.
    #[must_use]
    pub const fn is_at_the_glass(self) -> bool {
        matches!(self, Self::KnockGlass) || self.touches_glass()
    }

    /// A hand touches the glass where it is told to, see
    /// [`crate::rig::Rig::set_glass`].
    #[must_use]
    pub const fn touches_glass(self) -> bool {
        matches!(
            self,
            Self::BreatheGlass | Self::HandOnGlassLeft | Self::HandOnGlassRight
        )
    }

    pub(crate) fn on_glass(self, is_left: bool, t: f32) -> Option<OnGlass> {
        let out = side(is_left);
        match self {
            Self::BreatheGlass => {
                let (from, to) = DRAWS_S;
                let near = smoothstep(from - 0.25, from, t) * (1.0 - smoothstep(to, to + 0.25, t));
                Some(OnGlass {
                    part: Part::Tip,
                    fingers: vec3(-out * 0.2, 0.5, 0.85),
                    palm: vec3(-out * 0.2, -0.85, 0.5),
                    weight: smoothstep(from - 0.95, from - 0.15, t)
                        * (1.0 - smoothstep(to + 0.1, to + 0.9, t)),
                    away: AWAY * (1.0 - near),
                })
            }
            Self::HandOnGlassLeft | Self::HandOnGlassRight => {
                let left = self.duration() - t;
                let near = smoothstep(0.45, 0.75, t)
                    * smoothstep(LEAVES_GLASS_S - 0.2, LEAVES_GLASS_S, left);
                Some(OnGlass {
                    part: Part::Palm,
                    fingers: vec3(out * 0.12, 1.0, 0.0),
                    palm: Vec3::Z,
                    weight: self.weight(t),
                    away: AWAY * (1.0 - near),
                })
            }
            _ => None,
        }
    }
}

/// How close the knuckles are to the glass: 1 = they knock.
pub(crate) fn knocks(t: f32) -> f32 {
    KNOCKS_S
        .iter()
        .map(|at| 1.0 - smoothstep(0.0, KNOCK_S, (t - at).abs()))
        .fold(0.0, f32::max)
}

/// How far it breathes against the glass, `0.0..=1.0`.
#[must_use]
pub fn breath_on_glass(t: f32) -> f32 {
    smoothstep(0.35, 0.8, t) * (1.0 - smoothstep(1.4, 1.9, t))
}

/// How much of the fog is there, before it goes again.
#[must_use]
pub fn fogged(t: f32) -> f32 {
    smoothstep(0.6, 1.7, t)
}

/// How much of the heart is drawn, `0.0..=1.0`.
#[must_use]
pub fn heart_drawn(t: f32) -> f32 {
    let (from, to) = DRAWS_S;
    let share = ((t - from) / (to - from)).clamp(0.0, 1.0);
    // It begins and ends softly, but goes on at an even pace.
    0.6 * share + 0.4 * smoothstep(0.0, 1.0, share)
}

/// The line of a heart, two units wide; it begins and ends in the notch on top.
#[must_use]
pub fn heart(share: f32) -> Vec2 {
    let a = share.clamp(0.0, 1.0) * TAU;
    let y = 13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
    vec2(-a.sin().powi(3), y / 16.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knocks_three_times() {
        let mut count = 0;
        let mut was = 0.0;
        for i in 0..260_u16 {
            let now = knocks(f32::from(i) * 0.01);
            count += u32::from(now > 0.9 && was <= 0.9);
            was = now;
        }
        assert_eq!(count, 3);
        assert!(knocks(0.0) == 0.0 && knocks(2.6) == 0.0);
    }

    #[test]
    fn draws_a_closed_heart_once_there_is_fog() {
        assert_eq!(heart_drawn(2.0), 0.0);
        assert!(fogged(DRAWS_S.0) >= 1.0 && breath_on_glass(DRAWS_S.0) == 0.0);
        assert!((heart_drawn(5.1) - 1.0).abs() < 1e-5);
        assert!(heart(0.0).distance(heart(1.0)) < 1e-4);
        let low = (0..=100_u8).map(|i| heart(f32::from(i) / 100.0));
        let low = low.min_by(|a, b| a.y.total_cmp(&b.y)).expect("a point");
        assert!(low.y < -0.9 && low.x.abs() < 0.05, "its point is below");
    }
}

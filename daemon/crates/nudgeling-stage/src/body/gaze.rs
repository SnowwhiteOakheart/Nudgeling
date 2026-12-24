//! Decides where a relaxed figure looks. A living figure does not stare at the
//! pointer: a moving or nearby pointer catches its eye, it follows for a
//! moment, loses interest when the pointer rests, looks at the user, glances
//! elsewhere or back at the pointer now and then. While talking it mostly
//! looks at the user. Time is passed in.

use glam::Vec2;

use crate::geom::{Rng, lerp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Pointer,
    User,
    Away,
}

/// Pointer speed (body heights per second) that counts as catching the eye.
const MOVE_NOTICED: f32 = 0.35;
/// Within this distance from the eyes (body heights) the pointer is "near".
const NEAR: f32 = 0.6;
/// A near pointer needs only this share of `MOVE_NOTICED`.
const NEAR_SHARE: f32 = 0.3;
/// A far pointer must be this many times brisker.
const FAR_SHARE: f32 = 3.0;
/// Seconds far movements are ignored after interest was lost.
const BORED_TIME: f64 = 4.0;
const HOLD: (f32, f32) = (1.2, 3.2);
const GLANCE: (f32, f32) = (0.5, 2.6);
const USER_TIME: (f32, f32) = (0.8, 2.8);
const USER_TIME_TALKING: (f32, f32) = (1.5, 4.0);
/// Shortest time step used to derive a speed (seconds).
const MIN_STEP: f32 = 0.016;

#[derive(Debug, Clone)]
pub struct GazeAttention {
    pub target: Target,
    /// Direction of an away glance: x = -1..1 sideways, y = up (mostly below 0).
    pub away: Vec2,
    rng: Rng,
    until: f64,
    interest_until: f64,
    bored_until: f64,
    last: Option<(f64, Vec2)>,
}

impl GazeAttention {
    #[must_use]
    pub fn new(rng: Rng) -> Self {
        Self {
            target: Target::User,
            away: Vec2::ZERO,
            rng,
            until: 0.0,
            interest_until: 0.0,
            bored_until: 0.0,
            last: None,
        }
    }

    /// Feeds the pointer: `offset` is its position relative to the eyes,
    /// `pointer` its absolute position (both in body heights). Speed comes
    /// from the latter, so a moving figure does not make a resting pointer
    /// interesting.
    pub fn see(&mut self, now: f64, offset: Vec2, pointer: Vec2) {
        let Some((last_time, last_pointer)) = self.last.replace((now, pointer)) else {
            return;
        };
        let speed = pointer.distance(last_pointer) / ((now - last_time) as f32).max(MIN_STEP);
        let noticed = if offset.length() < NEAR {
            speed > MOVE_NOTICED * NEAR_SHARE
        } else {
            speed > MOVE_NOTICED * FAR_SHARE && now >= self.bored_until
        };
        if noticed {
            self.interest_until = now + self.span(HOLD);
            if self.target != Target::Pointer {
                self.target = Target::Pointer;
                self.until = self.interest_until;
            }
        }
    }

    /// Where to look at time `now` (seconds).
    pub fn update(&mut self, now: f64, talking: bool) -> Target {
        if now >= self.until {
            self.next(now, talking);
        }
        self.target
    }

    /// Skewed towards short: most fixations are brief, some linger.
    fn span(&mut self, (from, to): (f32, f32)) -> f64 {
        let r = self.rng.share();
        f64::from(lerp(from, to, r * r))
    }

    fn next(&mut self, now: f64, talking: bool) {
        if now < self.interest_until {
            self.target = Target::Pointer;
            self.until = self.interest_until;
            return;
        }
        if self.target == Target::Pointer {
            self.bored_until = now + BORED_TIME;
        }
        let (user, pointer, user_time) = if talking {
            (0.8, 0.9, USER_TIME_TALKING)
        } else {
            (0.4, 0.62, USER_TIME)
        };
        let r = self.rng.share();
        let time = if r < user {
            self.target = Target::User;
            user_time
        } else if r < pointer {
            self.target = Target::Pointer;
            GLANCE
        } else {
            let side = if self.rng.share() < 0.5 { -1.0 } else { 1.0 };
            self.away = Vec2::new(side * self.rng.range(0.25, 0.8), self.rng.range(-0.25, 0.1));
            self.target = Target::Away;
            GLANCE
        };
        self.until = now + self.span(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;

    /// Share of the time spent on `target` with the pointer resting far away.
    fn share(target: Target, talking: bool) -> f32 {
        let mut attention = GazeAttention::new(Rng::new(7));
        let hits = (0..20000)
            .filter(|i| {
                let now = f64::from(*i) * 0.05;
                attention.see(now, vec2(3.0, 0.0), vec2(3.0, 0.0));
                attention.update(now, talking) == target
            })
            .count();
        hits as f32 / 20000.0
    }

    #[test]
    fn follows_what_moves_but_does_not_stare() {
        let mut attention = GazeAttention::new(Rng::new(1));
        attention.see(0.0, vec2(0.3, 0.0), Vec2::ZERO);
        attention.see(0.1, vec2(0.3, 0.0), vec2(0.05, 0.0));
        assert_eq!(
            attention.update(0.1, false),
            Target::Pointer,
            "a near moving pointer catches the eye"
        );
        let mut attention = GazeAttention::new(Rng::new(1));
        attention.see(0.0, vec2(4.0, 0.0), Vec2::ZERO);
        attention.see(0.1, vec2(4.0, 0.0), vec2(0.05, 0.0));
        assert_ne!(
            attention.target,
            Target::Pointer,
            "slow far movement does not"
        );
        attention.see(0.2, vec2(4.0, 0.0), vec2(0.5, 0.0));
        assert_eq!(attention.target, Target::Pointer, "brisk far movement does");
        assert!(
            share(Target::Pointer, false) < 0.4,
            "does not stare at a resting pointer"
        );
        assert!(
            share(Target::User, true) > 0.7,
            "looks at the user while talking"
        );
    }
}

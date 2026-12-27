//! Decides where a relaxed figure looks. The pointer is somebody else's
//! business: the figure only follows it for a moment after it was on the figure, then loses
//! interest and calmly looks at the user or elsewhere. While talking it mostly
//! looks at the user. Time is passed in.

use glam::Vec2;

use crate::geom::{Rng, lerp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Pointer,
    User,
    Away,
}

/// Pointer speed (body heights per second) that counts as moving.
const MOVE_NOTICED: f32 = 0.1;
/// Seconds the pointer stays interesting after it was on the figure.
const CURIOUS_TIME: f64 = 4.0;
/// Seconds a movement holds the eye.
const HOLD: (f32, f32) = (0.8, 2.0);
const GLANCE: (f32, f32) = (1.0, 3.0);
const USER_TIME: (f32, f32) = (3.0, 9.0);
/// Shortest time step used to derive a speed (seconds).
const MIN_STEP: f32 = 0.016;

#[derive(Debug, Clone)]
pub struct GazeAttention {
    pub target: Target,
    /// Direction of an away glance: x = -1..1 sideways, y = up (mostly below 0).
    pub away: Vec2,
    /// Share of the glances that go to the user while it does not talk.
    pub faces_user: f32,
    rng: Rng,
    until: f64,
    curious_until: f64,
    last: Option<(f64, Vec2)>,
}

impl GazeAttention {
    #[must_use]
    pub fn new(rng: Rng) -> Self {
        Self {
            target: Target::User,
            away: Vec2::ZERO,
            faces_user: 0.7,
            rng,
            until: 0.0,
            curious_until: 0.0,
            last: None,
        }
    }

    /// Feeds the pointer: whether it is on the figure, and its position on the
    /// desktop in body heights.
    pub fn see(&mut self, now: f64, is_on_figure: bool, pointer: Vec2) {
        if is_on_figure {
            self.curious_until = now + CURIOUS_TIME;
        }
        let Some((last_time, last_pointer)) = self.last.replace((now, pointer)) else {
            return;
        };
        let speed = pointer.distance(last_pointer) / ((now - last_time) as f32).max(MIN_STEP);
        if speed > MOVE_NOTICED && now < self.curious_until {
            self.target = Target::Pointer;
            self.until = (now + self.span(HOLD)).min(self.curious_until);
        }
    }

    /// Where to look at time `now` (seconds).
    pub fn update(&mut self, now: f64, talking: bool) -> Target {
        if now >= self.until {
            self.next(now, talking);
        }
        self.target
    }

    /// Looks at the user now, and for a while.
    pub fn meet(&mut self, now: f64) {
        self.target = Target::User;
        self.until = now + f64::from(self.rng.range(1.5, 4.0));
    }

    /// Skewed towards short: most fixations are brief, some linger.
    fn span(&mut self, (from, to): (f32, f32)) -> f64 {
        let r = self.rng.share();
        f64::from(lerp(from, to, r * r))
    }

    fn next(&mut self, now: f64, talking: bool) {
        let user = if talking {
            0.9_f32.min(self.faces_user + 0.3)
        } else {
            self.faces_user
        };
        let time = if self.rng.share() < user {
            self.target = Target::User;
            USER_TIME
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

    const STEP: f64 = 0.05;

    /// What it looks at from `from` to `to` (s) while the pointer moves all the time.
    fn watch(a: &mut GazeAttention, from: f64, to: f64, is_on: bool, talking: bool) -> Vec<Target> {
        let steps = ((to - from) / STEP) as usize;
        (0..steps)
            .map(|i| {
                let now = from + i as f64 * STEP;
                a.see(now, is_on, vec2(now as f32, 0.0));
                a.update(now, talking)
            })
            .collect()
    }

    fn share(seen: &[Target], target: Target) -> f32 {
        seen.iter().filter(|t| **t == target).count() as f32 / seen.len() as f32
    }

    #[test]
    fn follows_the_pointer_only_shortly_after_it_was_on_the_figure() {
        let mut a = GazeAttention::new(Rng::new(1));
        let before = watch(&mut a, 0.0, 60.0, false, false);
        assert!(!before.contains(&Target::Pointer), "none of its business");
        let on = watch(&mut a, 60.0, 61.0, true, false);
        assert!(share(&on, Target::Pointer) > 0.9);
        let shortly = watch(&mut a, 61.0, 64.0, false, false);
        assert!(share(&shortly, Target::Pointer) > 0.9, "follows it away");
        let later = watch(&mut a, 65.5, 120.0, false, false);
        assert!(!later.contains(&Target::Pointer), "lost interest");
    }

    #[test]
    fn does_not_stare_at_a_resting_pointer() {
        let mut a = GazeAttention::new(Rng::new(1));
        watch(&mut a, 0.0, 1.0, true, false);
        a.see(1.05, true, vec2(1.0, 0.0));
        for i in 0..200 {
            let now = 4.0 + f64::from(i) * STEP;
            a.see(now, true, vec2(1.0, 0.0));
            assert_ne!(a.update(now, false), Target::Pointer);
        }
    }

    #[test]
    fn meets_the_eyes_of_the_user_before_it_speaks() {
        for seed in 0..20 {
            let mut a = GazeAttention::new(Rng::new(seed));
            watch(&mut a, 0.0, 30.0, false, false);
            a.meet(30.0);
            let seen = watch(&mut a, 30.0, 31.4, false, true);
            assert!((share(&seen, Target::User) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn keeps_its_head_calm() {
        let mut a = GazeAttention::new(Rng::new(7));
        let quiet = watch(&mut a, 0.0, 1000.0, false, false);
        let turns = quiet.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(turns < 200, "{turns} turns in 1000 s");
        assert!(share(&quiet, Target::Away) > 0.05, "but it lives");
        let talks = watch(&mut a, 1000.0, 2000.0, false, true);
        assert!(share(&talks, Target::User) > 0.85);
    }
}

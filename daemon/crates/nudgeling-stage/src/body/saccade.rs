//! How eyes and head get to where it looks: the eyes jump there, the head comes
//! after them and leaves small ways to the eyes alone. Even a calm gaze is
//! never quite still. Directions are unit vectors; time is passed in.

use glam::{Quat, Vec2, Vec3};

use super::damped::Damped;
use crate::geom::{Rng, smoothstep};

/// Farther away (radians) the eyes jump, nearer they glide along at this speed
/// (radians/s).
const JUMPS_FROM: f32 = 0.05;
const GLIDES: f32 = 0.7;
/// A jump takes this long, and longer per radian, within these limits (s).
const JUMP_S: f32 = 0.024;
const JUMP_S_PER_RADIAN: f32 = 0.12;
const JUMP_LIMITS: (f32, f32) = (0.03, 0.08);
/// No jump follows sooner after another one (s).
const PAUSE_S: f32 = 0.12;
/// The head stays where it is until the eyes are this far away from it
/// (radians), but creeps after them at this rate (1/s).
const HEAD_FROM: f32 = 0.17;
const HEAD_CREEPS: f32 = 0.35;
/// How fast the head turns (1/s): small ways are done sooner than large ones.
const HEAD_RATE: (f32, f32) = (17.0, 10.5);
const LARGE_TURN: f32 = 0.8;
/// Slower than this (radians/s) the head stands still.
const STILL: f32 = 0.06;

/// Where a calm gaze wanders off to, and how often (s).
const FIXES_S: (f32, f32) = (0.5, 2.0);
/// Radians to the side and up.
const WANDERS: f32 = 0.007;
/// Eyes and mouth of the user.
const FACE: [Vec2; 3] = [
    Vec2::new(-0.009, 0.003),
    Vec2::new(0.009, 0.003),
    Vec2::new(0.0, -0.012),
];

#[derive(Debug, Clone, Copy)]
struct Jump {
    from: Vec3,
    time: f32,
    length: f32,
}

#[derive(Debug, Clone)]
pub struct GazeMotion {
    /// Where the eyes look right now.
    pub eyes: Vec3,
    head: Damped,
    head_goal: Vec3,
    jump: Option<Jump>,
    /// Seconds since the last jump.
    rests: f32,
    fix: Vec2,
    fix_left_s: f32,
    rng: Rng,
}

impl GazeMotion {
    #[must_use]
    pub fn new(rng: Rng) -> Self {
        Self {
            eyes: Vec3::Z,
            head: Damped::resting(Vec3::Z),
            head_goal: Vec3::Z,
            jump: None,
            rests: PAUSE_S,
            fix: Vec2::ZERO,
            fix_left_s: 0.0,
            rng,
        }
    }

    /// Where the head is turned to.
    #[must_use]
    pub fn head(&self) -> Vec3 {
        self.head.at.normalize_or(self.eyes)
    }

    /// Eyes or head are on their way.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.jump.is_some() || self.head.speed.length() > STILL
    }

    /// `goal`: what it looks at, `head`: where it turns its head for that,
    /// `at_face`: that is the face of the user. Returns how far the eyes jump
    /// (radians) if they start to.
    pub fn update(&mut self, delta: f32, goal: Vec3, head: Vec3, at_face: bool) -> Option<f32> {
        let fixed = self.wander(delta, goal, at_face);
        let jumps = self.move_eyes(delta, fixed);
        let is_far = head.angle_between(self.head_goal) > HEAD_FROM;
        self.head_goal = if is_far {
            head
        } else {
            let share = 1.0 - (-HEAD_CREEPS * delta).exp();
            self.head_goal.lerp(head, share).normalize_or(head)
        };
        let way = self.head().angle_between(self.head_goal);
        let (quick, slow) = HEAD_RATE;
        let rate = quick + (slow - quick) * smoothstep(0.0, LARGE_TURN, way);
        self.head.follow(self.head_goal, rate, delta);
        jumps
    }

    /// Tiny jumps around the goal.
    fn wander(&mut self, delta: f32, goal: Vec3, at_face: bool) -> Vec3 {
        self.fix_left_s -= delta;
        if self.fix_left_s <= 0.0 {
            let (from, to) = FIXES_S;
            self.fix_left_s = self.rng.range(from, to);
            let mut near = || self.rng.range(-WANDERS, WANDERS);
            self.fix = Vec2::new(near(), near());
            if at_face {
                self.fix = self.fix * 0.3 + FACE[self.rng.pick(FACE.len())];
            }
        }
        let right = Vec3::Y.cross(goal).normalize_or(Vec3::X);
        (goal + right * self.fix.x + goal.cross(right) * self.fix.y).normalize_or(goal)
    }

    fn move_eyes(&mut self, delta: f32, goal: Vec3) -> Option<f32> {
        self.rests += delta;
        let way = self.eyes.angle_between(goal);
        let mut started = None;
        if self.jump.is_none() && way > JUMPS_FROM && self.rests >= PAUSE_S {
            let (least, most) = JUMP_LIMITS;
            self.jump = Some(Jump {
                from: self.eyes,
                time: 0.0,
                length: (JUMP_S + way * JUMP_S_PER_RADIAN).clamp(least, most),
            });
            started = Some(way);
        }
        if let Some(jump) = &mut self.jump {
            jump.time += delta;
            let share = smoothstep(0.0, jump.length, jump.time);
            self.eyes = turned(jump.from, goal, share);
            if share >= 1.0 {
                self.jump = None;
                self.rests = 0.0;
            }
        } else if way > 1e-5 {
            self.eyes = turned(self.eyes, goal, (GLIDES * delta / way).min(1.0));
        }
        started
    }
}

/// `share` of the way from one direction to the other one.
fn turned(from: Vec3, to: Vec3, share: f32) -> Vec3 {
    let turn = Quat::IDENTITY.slerp(Quat::from_rotation_arc(from, to), share);
    (turn * from).normalize_or(to)
}

#[cfg(test)]
mod tests {
    use super::GazeMotion;
    use crate::geom::Rng;
    use glam::{Quat, Vec3};

    const DT: f32 = 1.0 / 240.0;

    fn aside(degrees: f32) -> Vec3 {
        Quat::from_rotation_y(degrees.to_radians()) * Vec3::Z
    }

    /// Degrees of eyes and head at every step after the target went there.
    fn after(to: Vec3, seconds: f32) -> Vec<(f32, f32)> {
        let mut gaze = GazeMotion::new(Rng::new(3));
        let yaw = |v: Vec3| v.x.atan2(v.z).to_degrees();
        (0..(seconds / DT) as usize)
            .map(|_| {
                gaze.update(DT, to, to, false);
                (yaw(gaze.eyes), yaw(gaze.head()))
            })
            .collect()
    }

    fn first(seen: &[(f32, f32)], is: impl Fn(&(f32, f32)) -> bool) -> f32 {
        seen.iter()
            .position(is)
            .map_or(f32::INFINITY, |i| i as f32 * DT)
    }

    #[test]
    fn the_eyes_jump_and_the_head_follows() {
        let seen = after(aside(40.0), 1.0);
        let eyes = first(&seen, |s| s.0 > 38.5);
        let head = first(&seen, |s| s.1 > 38.0);
        assert!((0.03..=0.09).contains(&eyes), "eyes take {eyes} s");
        assert!((0.2..=0.5).contains(&head), "the head takes {head} s");
        assert!(first(&seen, |s| s.1 > 4.0) > 0.02, "it starts gently");
        assert!(seen.iter().all(|s| s.1 < 41.0), "and does not overshoot");
    }

    #[test]
    fn small_ways_are_for_the_eyes_alone() {
        let seen = after(aside(7.0), 0.6);
        let (eyes, head) = seen[seen.len() - 1];
        assert!((eyes - 7.0).abs() < 1.0 && head < 2.0, "{eyes} {head}");
        let (_, head) = after(aside(7.0), 15.0)[(14.0 / DT) as usize];
        assert!(head > 5.0, "after a while it turns there: {head}");
    }

    #[test]
    fn a_calm_gaze_makes_tiny_jumps_now_and_then() {
        let mut gaze = GazeMotion::new(Rng::new(5));
        let (mut shifts, mut before) = (0, gaze.fix);
        for _ in 0..(60.0 / DT) as usize {
            gaze.update(DT, Vec3::Z, Vec3::Z, true);
            shifts += usize::from(gaze.fix != before);
            before = gaze.fix;
            assert!(gaze.eyes.angle_between(Vec3::Z).to_degrees() < 1.2);
            assert!(!gaze.is_moving(), "nothing that every frame counts for");
        }
        assert!((30..=120).contains(&shifts), "{shifts} in a minute");
    }

    #[test]
    fn follows_something_that_moves() {
        let mut gaze = GazeMotion::new(Rng::new(5));
        for i in 0..(2.0 / DT) as usize {
            let at = aside(i as f32 * DT * 30.0);
            gaze.update(DT, at, at, false);
            assert!(gaze.eyes.angle_between(at).to_degrees() < 6.0);
        }
        let end = aside(60.0);
        assert!(gaze.head().angle_between(end).to_degrees() < 16.0);
    }

    #[test]
    fn a_target_behind_it_does_no_harm() {
        let mut gaze = GazeMotion::new(Rng::new(5));
        for _ in 0..200 {
            gaze.update(DT, Vec3::NEG_Z, Vec3::NEG_Z, false);
            assert!(gaze.eyes.is_normalized() && gaze.head().is_normalized());
        }
    }
}

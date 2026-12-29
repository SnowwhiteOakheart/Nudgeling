//! How the mood shows in the idle posture: bent or upright, swaying, a tilted
//! or nodding head and what the hands do. Added on top of the idle clip, so
//! every figure gets the variants without further animations.
//!
//! Moods fade into each other; angles in radians, hand positions like in
//! [`crate::gesture`] (model space, distances in body heights).

use std::f32::consts::TAU;

use glam::Vec3;

use crate::ease::{lerp, smoothstep};
use crate::gesture::{crossed_arm, side};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hands {
    #[default]
    Free,
    Behind,
    OnHip,
    /// Both of them.
    OnHips,
    Crossed,
    /// Held together in front of the body.
    Folded,
}

/// Seconds for the way from one mood to the next.
const FADE_TIME: f32 = 1.6;
/// The sleepy head sinks for this long, then jerks up again.
const NOD_PERIOD: f64 = 7.5;
const NOD_DEPTH: f32 = 0.24;

/// Values: slump, sway, sway frequency, head nod, head tilt, clip speed, turn
/// of the shoulders.
const MOODS: [(&str, [f32; 7], Hands); 14] = [
    (
        "cheerful",
        [-0.03, 0.022, 0.32, -0.02, 0.05, 1.0, 0.0],
        Hands::Free,
    ),
    (
        "playful",
        [-0.02, 0.06, 0.55, -0.02, 0.09, 1.2, 0.0],
        Hands::Behind,
    ),
    (
        "excited",
        [-0.05, 0.045, 0.95, -0.05, 0.04, 1.5, 0.0],
        Hands::Free,
    ),
    ("calm", [0.0, 0.012, 0.18, 0.0, 0.03, 0.9, 0.0], Hands::Free),
    (
        "sleepy",
        [0.15, 0.03, 0.12, 0.14, 0.05, 0.55, 0.0],
        Hands::Free,
    ),
    (
        "bored",
        [0.08, 0.02, 0.14, 0.05, 0.13, 0.7, 0.0],
        Hands::OnHip,
    ),
    (
        "grumpy",
        [0.03, 0.008, 0.2, 0.08, -0.03, 0.8, 0.0],
        Hands::Crossed,
    ),
    // No mood of the daemon: how it begs.
    ("sad", [0.2, 0.01, 0.15, 0.1, 0.12, 0.6, 0.0], Hands::Free),
    // Only its head can be seen: the face up.
    (
        "sulky",
        [0.02, 0.006, 0.15, 0.05, -0.05, 0.7, 0.5],
        Hands::Crossed,
    ),
    (
        "confident",
        [-0.06, 0.05, 0.7, -0.05, 0.06, 1.3, 0.0],
        Hands::OnHips,
    ),
    (
        "proud",
        [-0.08, 0.01, 0.2, -0.12, 0.02, 0.9, 0.12],
        Hands::Behind,
    ),
    (
        "tender",
        [0.02, 0.025, 0.16, 0.02, 0.12, 0.8, 0.0],
        Hands::Folded,
    ),
    (
        "shy",
        [0.08, 0.015, 0.25, 0.1, 0.08, 0.8, -0.16],
        Hands::Folded,
    ),
    (
        "face_up",
        [0.0, 0.01, 0.15, -0.3, 0.0, 0.6, 0.0],
        Hands::Free,
    ),
];
const CALM: usize = 3;
const SLEEPY: usize = 4;

#[derive(Debug, Clone)]
pub struct Posture {
    /// Forward bend of the spine and tilt to the side.
    pub bend: f32,
    pub roll: f32,
    /// Shoulders turned to its left; the hips stay.
    pub turn: f32,
    /// Extra head rotation (x = nod down, z = tilt).
    pub head: Vec3,
    /// Speed of the idle clip.
    pub clip_speed: f32,
    /// Pose of the hands and how far they are in it.
    pub hands: Hands,
    pub hand_weight: f32,
    mood: usize,
    values: [f32; 7],
    sleepiness: f32,
    /// Runs for days, so more digits than usual.
    time: f64,
    phase: f32,
}

impl Default for Posture {
    fn default() -> Self {
        Self {
            bend: 0.0,
            roll: 0.0,
            turn: 0.0,
            head: Vec3::ZERO,
            clip_speed: 1.0,
            hands: Hands::Free,
            hand_weight: 0.0,
            mood: CALM,
            values: MOODS[CALM].1,
            sleepiness: 0.0,
            time: 0.0,
            phase: 0.0,
        }
    }
}

impl Posture {
    /// Unknown moods are calm.
    pub fn set_mood(&mut self, label: &str) {
        self.mood = MOODS.iter().position(|m| m.0 == label).unwrap_or(CALM);
    }

    /// It holds itself like this on purpose, also while it talks.
    pub fn is_meant(&self) -> bool {
        matches!(MOODS[self.mood].0, "sulky" | "confident" | "proud")
    }

    /// `hands_free`: nothing else uses the arms right now. `stays`: it is not
    /// on its way, so its shoulders may face elsewhere.
    pub fn update(&mut self, delta: f32, hands_free: bool, stays: bool) {
        self.time += f64::from(delta);
        let (_, goal, hands) = &MOODS[self.mood];
        let share = 1.0 - (-3.0 * delta / FADE_TIME).exp();
        for (value, goal) in self.values.iter_mut().zip(goal) {
            *value = lerp(*value, *goal, share);
        }
        if !stays {
            self.values[6] = lerp(self.values[6], 0.0, 2.0 * share);
        }
        self.sleepiness = lerp(
            self.sleepiness,
            if self.mood == SLEEPY { 1.0 } else { 0.0 },
            share,
        );
        let [slump, sway, frequency, down, tilt, speed, turn] = self.values;
        // The phase is summed up: a new frequency must not make the body jump.
        self.phase = (self.phase + delta * frequency * TAU).rem_euclid(TAU);
        self.bend = slump;
        self.turn = turn;
        self.roll = sway * self.phase.sin();
        // The head stays upright against the sway and leans to one side for a while.
        #[allow(clippy::cast_possible_truncation)]
        let (lean, share) = (
            ((self.time * 0.21).sin() + 0.4 * (self.time * 0.53).sin()) as f32,
            (self.time.rem_euclid(NOD_PERIOD) / NOD_PERIOD) as f32,
        );
        self.head = Vec3::new(
            down + NOD_DEPTH * self.sleepiness * nod(share),
            0.0,
            tilt * lean.clamp(-1.0, 1.0) - self.roll * 0.6,
        );
        self.clip_speed = speed;
        self.update_hands(delta, if hands_free { *hands } else { Hands::Free });
    }

    /// Lets go of one pose before taking the next.
    fn update_hands(&mut self, delta: f32, wanted: Hands) {
        if wanted == self.hands && wanted != Hands::Free {
            self.hand_weight = (self.hand_weight + delta / 0.8).min(1.0);
            return;
        }
        self.hand_weight = (self.hand_weight - delta / 0.4).max(0.0);
        if self.hand_weight <= 0.0 {
            self.hands = wanted;
        }
    }
}

/// Falling asleep on its feet: sinks slowly, jerks up, stays up a while.
fn nod(share: f32) -> f32 {
    smoothstep(0.3, 0.86, share) * (1.0 - smoothstep(0.86, 0.91, share))
}

impl Hands {
    /// Is this hand part of the pose?
    pub(crate) fn uses(self, is_left: bool) -> bool {
        match self {
            Self::Free => false,
            Self::Behind | Self::Crossed | Self::OnHips | Self::Folded => true,
            Self::OnHip => !is_left,
        }
    }

    pub(crate) fn target(self, is_left: bool, hips: Vec3, height: f32) -> Vec3 {
        let out = side(is_left);
        match self {
            Self::Free => hips,
            Self::Behind => hips + Vec3::new(out * 0.025, 0.03, -0.1) * height,
            Self::OnHip | Self::OnHips => hips + Vec3::new(out * 0.105, 0.045, 0.02) * height,
            Self::Crossed => crossed_arm(is_left, hips, height),
            Self::Folded => {
                // The right one lies on the back of the left one.
                let ahead = if is_left { 0.112 } else { 0.133 };
                hips + Vec3::new(out * 0.045, 0.02, ahead) * height
            }
        }
    }

    /// Where fingers and palm of [`Self::Folded`] point: down to the other side
    /// and to the body.
    pub(crate) fn folded_aim(is_left: bool) -> (Vec3, Vec3) {
        let fingers = Vec3::new(-side(is_left), -0.75, 0.45).normalize();
        (fingers, Vec3::NEG_Z)
    }

    pub(crate) fn elbow_pole(self, is_left: bool) -> Vec3 {
        let out = side(is_left);
        match self {
            Self::OnHip | Self::OnHips => Vec3::new(out, 0.0, -0.35),
            Self::Folded => Vec3::new(out * 0.9, -0.6, -0.3),
            Self::Behind => Vec3::new(out * 0.8, 0.0, -0.6),
            Self::Free | Self::Crossed => Vec3::new(out * 0.4, -1.0, -0.4),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Hands, MOODS, Posture, nod};
    use glam::Vec3;

    #[test]
    fn moods_move_smoothly_and_stay_upright() {
        for (label, ..) in MOODS {
            let mut posture = Posture::default();
            posture.set_mood(label);
            let mut last = Vec3::ZERO;
            for _ in 0..1200 {
                posture.update(1.0 / 60.0, true, true);
                let now = Vec3::new(posture.bend, posture.roll, posture.head.x);
                assert!(now.distance(last) < 0.03, "{label} moves smoothly");
                assert!(
                    posture.bend.abs() < 0.3
                        && posture.turn.abs() < 0.6
                        && posture.roll.abs() < 0.15,
                    "{label} stays upright"
                );
                last = now;
            }
        }
        assert!(
            nod(0.0) == 0.0 && nod(0.86) > 0.95 && nod(1.0) == 0.0,
            "nods off and wakes up"
        );
    }

    #[test]
    fn a_grumpy_figure_crosses_its_arms_and_frees_them_again() {
        let mut posture = Posture::default();
        posture.set_mood("grumpy");
        (0..120).for_each(|_| posture.update(1.0 / 60.0, true, true));
        assert_eq!((posture.hands, posture.hand_weight), (Hands::Crossed, 1.0));
        (0..60).for_each(|_| posture.update(1.0 / 60.0, false, true));
        assert!(
            posture.hand_weight == 0.0,
            "frees its hands for other things"
        );
    }

    #[test]
    fn folded_hands_lie_on_each_other_and_not_in_each_other() {
        let at = |is_left| Hands::Folded.target(is_left, Vec3::ZERO, 1.0);
        let (left, right) = (at(true), at(false));
        assert!(left.x > 0.03 && right.x < -0.03, "wrists apart");
        assert!(right.z > left.z + 0.015, "one before the other");
        for is_left in [true, false] {
            let (fingers, palm) = Hands::folded_aim(is_left);
            assert!(fingers.x * at(is_left).x < 0.0, "to the other side");
            assert!(fingers.y < 0.0 && palm.z < 0.0, "down, palms to the body");
        }
    }
}

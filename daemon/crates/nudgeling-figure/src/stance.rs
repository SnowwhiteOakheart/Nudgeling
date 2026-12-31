//! How it stands: the weight on one leg and after a while on the other one,
//! small steps when it turns on the spot, and what hips, knees and chest do
//! while the hands make a gesture. Nobody stands like a post.

use std::f32::consts::{PI, TAU};

use glam::vec3;

use crate::dancing::Posed;
use crate::ease::{lerp, move_toward, smoothstep};
use crate::gesture::{Gesture, side};
use crate::rng::Rng;

/// Stands on one leg for so long before the weight goes over (s).
const STAYS_S: (f32, f32) = (4.5, 11.0);
/// The way from one leg to the other (s).
const SHIFTS_S: f32 = 1.5;
/// Gets into it and out of it (s).
const BLEND_S: f32 = 0.5;
/// One time in so many it goes up on its toes on the way.
const TIPTOES: usize = 6;
const TIPTOE_S: f32 = 1.5;
/// Turns so fast that it does not find its stand (radians/s).
const WHIRLS: f32 = 10.0;
/// Two steps for a quarter turn.
const STEPS_PER_RAD: f32 = 4.0;

#[derive(Debug, Clone, Default)]
pub(crate) struct Stance {
    /// How much it stands like this.
    weight: f32,
    /// -1 on its right leg, 1 on its left one: from, to, and the way so far.
    from: f32,
    to: f32,
    way: f32,
    /// Until the next change (s).
    wait: f32,
    tiptoe: Option<f32>,
    /// Stood there for a while; before, it only finds its stand.
    is_settled: bool,
    /// Steps on the spot, and how much it steps.
    step: f32,
    steps: f32,
    rng: Rng,
}

impl Stance {
    /// `may`: it stands there with its feet on the floor. `pace`: how lively it
    /// is, 1 = usual. `turned`: around its vertical axis since the last call
    /// (radians).
    pub(crate) fn update(&mut self, delta: f32, may: bool, pace: f32, turned: f32) {
        if delta <= 0.0 {
            return;
        }
        let rate = (turned / delta).abs();
        let goal = if may && rate < WHIRLS { 1.0 } else { 0.0 };
        self.weight = move_toward(self.weight, goal, delta / BLEND_S);
        self.step = (self.step + turned.abs() * STEPS_PER_RAD).rem_euclid(TAU);
        // Whirling around it does not.
        let steps = smoothstep(0.15, 1.2, rate) * (1.0 - smoothstep(12.0, 18.0, rate));
        self.steps = lerp(self.steps, steps, (delta * 12.0).min(1.0));
        self.way = (self.way + delta / SHIFTS_S).min(1.0);
        self.tiptoe = self.tiptoe.map(|t| t + delta).filter(|t| *t < TIPTOE_S);
        self.wait -= delta * pace;
        if !may {
            self.is_settled = false;
            return;
        }
        if self.wait > 0.0 {
            return;
        }
        self.wait = self.rng.range(STAYS_S.0, STAYS_S.1);
        if std::mem::replace(&mut self.is_settled, true) && self.rng.pick(TIPTOES) == 0 {
            self.tiptoe = Some(0.0);
            return;
        }
        self.from = self.lean();
        self.way = 0.0;
        let other = if self.to > 0.0 { -1.0 } else { 1.0 };
        self.to = other * self.rng.range(0.6, 1.0);
    }

    fn lean(&self) -> f32 {
        lerp(self.from, self.to, smoothstep(0.0, 1.0, self.way))
    }

    /// Hips, chest, head and feet; the arms do not count.
    pub(crate) fn posed(&self) -> Option<(Posed, f32)> {
        if self.weight <= 0.0 {
            return None;
        }
        let lean = self.lean();
        let mut p = leaning(lean);
        // A foot does not slide to its new place.
        let on_its_way = (PI * self.way).sin() * (self.to - self.from).abs().min(1.0);
        for (i, foot) in p.feet.iter_mut().enumerate() {
            let own = side(i == 1);
            let comes_free = (-self.to * own).max(0.0).ceil();
            foot.at.y += 0.007 * on_its_way * comes_free;
            foot.at.y += 0.028 * self.steps * (self.step.sin() * own).max(0.0);
        }
        p.hips.y -= 0.008 * self.steps;
        if let Some(t) = self.tiptoe {
            let up = smoothstep(0.0, 0.4, t) * smoothstep(0.0, 0.5, TIPTOE_S - t);
            p.hips.y += 0.02 * up;
            p.chest.x -= 0.03 * up;
            for foot in &mut p.feet {
                foot.heel = lerp(foot.heel, 0.42, up);
            }
        }
        Some((p, smoothstep(0.0, 1.0, self.weight)))
    }
}

/// The weight on the left leg (1), on the right one (-1) or on both (0).
fn leaning(lean: f32) -> Posed {
    let mut p = Posed::still();
    let much = lean.abs();
    p.hips = vec3(0.022 * lean, -0.004 - 0.004 * much, 0.0);
    p.hips_turn = vec3(0.0, -0.07 * lean, 0.07 * lean);
    p.chest = vec3(0.0, 0.03 * lean, -0.045 * lean);
    p.head = vec3(0.0, 0.0, 0.035 * lean);
    for (i, foot) in p.feet.iter_mut().enumerate() {
        let own = side(i == 1);
        let free = (-lean * own).max(0.0);
        // The free knee comes forward and the foot turns out.
        foot.at = vec3(0.01 * free * own, 0.0, 0.022 * free);
        foot.yaw = (0.05 + 0.2 * free) * own;
        foot.heel = 0.16 * free;
    }
    p
}

/// What the body does while the hands make a gesture, and how much of it.
/// `None`: the gesture moves all of the body itself, or nothing of it.
pub(crate) fn goes_along(gesture: Gesture, t: f32) -> Option<(Posed, f32)> {
    use Gesture as G;
    let beat = |per_second: f32| 0.5 - 0.5 * (TAU * per_second * t).cos();
    let mut p = match gesture {
        // The hips go away from the hand, and it waves with all of the body.
        G::Wave => {
            let mut p = leaning(0.9);
            let sway = (TAU * 1.1 * t).sin();
            p.chest += vec3(-0.03, 0.08, -0.04 + 0.03 * sway);
            p.head.z += 0.09;
            p
        }
        // Two little jumps for joy, on its toes.
        G::Cheer => {
            let mut p = Posed::still();
            let up = beat(2.4);
            p.hips.y = -0.03 + 0.055 * up;
            p.chest.x = -0.05 - 0.05 * up;
            for (i, foot) in p.feet.iter_mut().enumerate() {
                foot.heel = 0.5 * up;
                foot.yaw = -0.06 * side(i == 1);
            }
            p
        }
        G::Think => {
            let mut p = leaning(-1.0);
            p.chest += vec3(0.03, -0.08, 0.0);
            p
        }
        G::Shrug => {
            let mut p = leaning(0.8);
            p.hips.y -= 0.012;
            p.chest += vec3(-0.03, 0.0, -0.03);
            p
        }
        // Up on its toes as far as it goes.
        G::Stretch => {
            let mut p = Posed::still();
            let up = smoothstep(0.4, 1.2, t) * smoothstep(0.2, 0.8, gesture.duration() - t);
            p.hips = vec3(0.0, -0.004 + 0.03 * up, 0.012 * up);
            p.chest = vec3(-0.06 * up, 0.0, 0.1 * (1.6 * (t - 0.8)).sin() * up);
            for foot in &mut p.feet {
                foot.heel = 0.55 * up;
            }
            p
        }
        // Coy, with one knee before the other one.
        G::Heart => {
            let sway = (TAU * 0.45 * t).sin();
            let mut p = leaning(0.8);
            p.hips.x += 0.01 * sway;
            p.chest += vec3(0.02, 0.0, 0.05 * sway);
            p.feet[0].yaw = 0.22;
            p.feet[0].heel = 0.4;
            p
        }
        G::Victory | G::ThumbsUp | G::HighFive => {
            let mut p = leaning(1.0);
            p.hips_turn.z += 0.03;
            p.chest += vec3(-0.03, 0.1, -0.03);
            p
        }
        G::Rock | G::Paper | G::Scissors => {
            let shown = crate::gesture::shows_hand(t);
            let down = if shown {
                0.0
            } else {
                beat(1.0 / crate::gesture::BEAT_S)
            };
            let mut p = leaning(0.6);
            p.hips.y -= 0.012 * down;
            p.chest += vec3(0.05 * down, 0.1, 0.0);
            p
        }
        G::Clap => {
            let mut p = Posed::still();
            p.hips.y = -0.004 - 0.01 * beat(1.0 / 0.3);
            p.chest = vec3(-0.02, 0.0, 0.04 * (TAU * t / 1.2).sin());
            p
        }
        G::PointLeft | G::PointRight => {
            // `side` of the screen: its own left is the right one.
            let own = gesture.pointing_side();
            let mut p = leaning(own * 0.9);
            p.chest += vec3(0.0, 0.12 * own, -0.05 * own);
            p
        }
        G::RaiseLeftArm => leaning(-0.8),
        G::RaiseRightArm => leaning(0.8),
        G::Yawn => {
            let mut p = leaning(0.6);
            let deep = smoothstep(0.2, 0.9, t) * smoothstep(0.2, 0.7, gesture.duration() - t);
            p.chest.x = -0.1 * deep;
            p
        }
        G::Sigh => {
            let mut p = leaning(-0.7);
            p.hips.y -= 0.008;
            p
        }
        G::Fan => leaning(1.0),
        G::HandsOnHips => {
            let mut p = leaning(1.0);
            p.hips_turn.z += 0.04;
            p
        }
        G::FingerToLips => {
            let mut p = leaning(0.7);
            p.chest.x = 0.07;
            p
        }
        G::TiltHeadLeft => leaning(0.7),
        G::TiltHeadRight => leaning(-0.7),
        _ => return None,
    };
    p.turn = 0.0;
    Some((p, gesture.weight(t)))
}

/// Gestures during which it may go on standing as it likes: only its head or
/// its hands are busy.
pub(crate) const fn leaves_the_legs(gesture: Gesture) -> bool {
    use Gesture as G;
    matches!(
        gesture,
        G::Nod
            | G::ShakeHead
            | G::LookUp
            | G::LookDown
            | G::LookLeft
            | G::LookRight
            | G::CircleHead
            | G::CircleShoulders
            | G::Eat
            | G::EatApple
            | G::EatCake
            | G::Drink
            | G::DrinkWater
            | G::RubEyes
            | G::Nuzzle
            | G::WiggleFingers
            | G::RaiseArms
            | G::TossCoin
            | G::Shiver
            | G::Shelter
            | G::Sulk
            | G::TouchNose
            | G::TouchCheeks
            | G::TouchEars
            | G::CoverEyes
            | G::TouchHead
            | G::TouchBelly
            | G::TouchShoulders
            | G::TouchArm
            | G::TouchHands
            | G::TouchNeck
            | G::CheckTime
            | G::LookAfar
            | G::ShowFind
            | G::BrushHair
            | G::RestChin
            | G::KnockGlass
            | G::BreatheGlass
            | G::StickOutTongue
            | G::PullEyelid
            | G::MakeFace
            | G::RollEyes
            | G::Facepalm
            | G::NobleLaugh
            | G::PokeFingers
            | G::HandOnGlassLeft
            | G::HandOnGlassRight
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn puts_its_weight_on_one_leg_and_then_on_the_other() {
        let mut stance = Stance::default();
        let (mut most, mut least) = (0.0_f32, 0.0_f32);
        let mut last: Option<Posed> = None;
        for _ in 0..(120.0 / DT) as usize {
            stance.update(DT, true, 1.0, 0.0);
            let Some((p, _)) = stance.posed() else {
                panic!("it stands")
            };
            (most, least) = (most.max(p.hips.x), least.min(p.hips.x));
            if let Some(last) = last {
                assert!(p.hips.distance(last.hips) < 0.002, "gently");
                assert!(p.feet[0].at.distance(last.feet[0].at) < 0.002);
            }
            last = Some(p);
        }
        assert!(most > 0.01 && least < -0.01, "{least} {most}");
        for _ in 0..60 {
            stance.update(DT, false, 1.0, 0.0);
        }
        assert!(stance.posed().is_none());
    }

    #[test]
    fn steps_when_it_turns() {
        let mut stance = Stance::default();
        let mut lifts = [0.0_f32; 2];
        for _ in 0..90 {
            stance.update(DT, true, 1.0, 3.0 * DT);
            if let Some((p, _)) = stance.posed() {
                for (lift, foot) in lifts.iter_mut().zip(&p.feet) {
                    *lift = lift.max(foot.at.y);
                }
            }
        }
        assert!(lifts.iter().all(|l| *l > 0.02), "both feet, {lifts:?}");
    }

    #[test]
    fn goes_along_without_a_jump() {
        for gesture in [
            Gesture::Wave,
            Gesture::Cheer,
            Gesture::Stretch,
            Gesture::Heart,
        ] {
            let (_, begins) = goes_along(gesture, 0.0).expect("moves");
            let (_, ends) = goes_along(gesture, gesture.duration()).expect("moves");
            assert_eq!((begins, ends), (0.0, 0.0));
        }
        assert!(goes_along(Gesture::Backflip, 1.0).is_none());
    }
}

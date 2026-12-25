//! Breath that follows what the body does: walking and being flung about make
//! it faster and deeper (calming down takes a while), acrobatics leave it out
//! of breath, sleepiness slows it. The phase is integrated, so a change of pace
//! never jumps.

use std::f32::consts::TAU;

/// Calm breathing in rad/s: about 17 breaths a minute.
const RATE: f32 = 1.8;
const EXERTION_RISE: f32 = 3.0;
const EXERTION_FALL: f32 = 25.0;
/// Out of breath it gets it back within about this long (s).
const RECOVERS: f32 = 14.0;
/// How much faster and deeper it breathes then.
const PANTS_FASTER: f32 = 1.7;
const PANTS_DEEPER: f32 = 2.4;

#[derive(Debug, Clone, Default)]
pub struct Breathing {
    phase: f32,
    exertion: f32,
    spent: f32,
}

impl Breathing {
    /// `effort` 0..1 (walking 0.45, flung about 1), `workout` how much of its
    /// breath a second of this takes, `sleep` 0..1. Returns the breath: about
    /// -1 (out) .. 1 (in), beyond that when out of breath.
    pub fn update(&mut self, delta: f32, effort: f32, workout: f32, sleep: f32) -> f32 {
        let tau = if effort > self.exertion {
            EXERTION_RISE
        } else {
            EXERTION_FALL
        };
        self.exertion += (effort - self.exertion) * (delta / tau).min(1.0);
        self.spent = if workout > 0.0 {
            (self.spent + workout * delta).min(1.0)
        } else {
            self.spent * (1.0 - (delta / RECOVERS).min(1.0))
        };
        let faster = 1.0 + 0.7 * self.exertion + PANTS_FASTER * self.spent;
        let deeper = 1.0 + 0.9 * self.exertion + PANTS_DEEPER * self.spent;
        let pace = RATE * faster * (1.0 - 0.3 * sleep);
        self.phase = (self.phase + delta * pace).rem_euclid(TAU);
        self.phase.sin() * deeper * (1.0 + 0.3 * sleep)
    }

    /// How far it is out of breath, `0.0..=1.0`.
    #[must_use]
    pub const fn spent(&self) -> f32 {
        self.spent
    }
}

#[cfg(test)]
mod tests {
    use super::Breathing;

    fn breaths(effort: f32, workout: f32) -> usize {
        let mut breathing = Breathing::default();
        let values: Vec<f32> = (0..6000)
            .map(|_| breathing.update(0.01, effort, workout, 0.0))
            .collect();
        1 + values
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count()
    }

    #[test]
    fn breathes_as_fast_as_the_effort_demands() {
        assert!(
            (16..=18).contains(&breaths(0.0, 0.0)),
            "calm: about 17 breaths a minute"
        );
        let exerted = breaths(1.0, 0.0);
        assert!(exerted > 25, "exertion quickens the breath");
        assert!(breaths(0.0, 0.2) > exerted + 8, "acrobatics even more");
    }

    #[test]
    fn gets_its_breath_back() {
        let mut breathing = Breathing::default();
        let deepest = |breathing: &mut Breathing, seconds: u32, workout| {
            (0..seconds * 100)
                .map(|_| breathing.update(0.01, 0.0, workout, 0.0))
                .fold(0.0, f32::max)
        };
        deepest(&mut breathing, 8, 0.12);
        assert!(breathing.spent() > 0.9);
        assert!(deepest(&mut breathing, 4, 0.0) > 2.5);
        deepest(&mut breathing, 50, 0.0);
        assert!(breathing.spent() < 0.05);
        assert!(deepest(&mut breathing, 5, 0.0) < 1.2);
    }
}

//! Breath that follows what the body does: walking and being flung about make
//! it faster and deeper (calming down takes a while), sleepiness slows it. The
//! phase is integrated, so a change of pace never jumps.

use std::f32::consts::TAU;

/// Calm breathing in rad/s: about 17 breaths a minute.
const RATE: f32 = 1.8;
const EXERTION_RISE: f32 = 3.0;
const EXERTION_FALL: f32 = 25.0;

#[derive(Debug, Clone, Default)]
pub struct Breathing {
    phase: f32,
    exertion: f32,
}

impl Breathing {
    /// `effort` 0..1 (walking 0.45, flung about 1), `sleep` 0..1. Returns the
    /// breath: about -1 (out) .. 1 (in), beyond that when out of breath.
    pub fn update(&mut self, delta: f32, effort: f32, sleep: f32) -> f32 {
        let tau = if effort > self.exertion {
            EXERTION_RISE
        } else {
            EXERTION_FALL
        };
        self.exertion += (effort - self.exertion) * (delta / tau).min(1.0);
        let pace = RATE * (1.0 + 0.7 * self.exertion) * (1.0 - 0.3 * sleep);
        self.phase = (self.phase + delta * pace).rem_euclid(TAU);
        self.phase.sin() * (1.0 + 0.9 * self.exertion) * (1.0 + 0.3 * sleep)
    }
}

#[cfg(test)]
mod tests {
    use super::Breathing;

    fn breaths(effort: f32) -> usize {
        let mut breathing = Breathing::default();
        let values: Vec<f32> = (0..6000)
            .map(|_| breathing.update(0.01, effort, 0.0))
            .collect();
        1 + values
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count()
    }

    #[test]
    fn breathes_as_fast_as_the_effort_demands() {
        assert!(
            (16..=18).contains(&breaths(0.0)),
            "calm: about 17 breaths a minute"
        );
        assert!(breaths(1.0) > 25, "exertion quickens the breath");
    }
}

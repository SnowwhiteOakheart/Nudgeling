//! Its own will: now and then it does not do what it is asked.

use super::needs::{Levels, Temperament};
use crate::mood::XorShift;

/// Asked again within this time it gives in.
const GIVES_IN_MS: i64 = 3 * 60_000;
/// Tired from this level of the need for rest on.
const TIRED: f32 = 0.6;
/// It never refuses more often than this.
const MOST: f32 = 0.6;

/// Why it does not do it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Excuse {
    /// Too tired for that.
    Tired,
    /// In a bad mood.
    Grumpy,
    /// Just does not feel like it.
    NoDesire,
}

/// Remembers what it refused.
#[derive(Debug, Clone, Default)]
pub(super) struct Will {
    refused_ms: Option<i64>,
}

impl Will {
    /// `None`: it does it. `hard`: takes strength, not just a nod. How
    /// stubborn it is by its character is a factor on that of its temperament.
    pub(super) fn excuse(
        &mut self,
        now_ms: i64,
        hard: bool,
        grumpy: bool,
        needs: Levels,
        (temperament, stubbornness): (Temperament, f32),
        rng: &mut XorShift,
    ) -> Option<Excuse> {
        // Whoever insists gets it.
        if self
            .refused_ms
            .take()
            .is_some_and(|at| (0..GIVES_IN_MS).contains(&(now_ms - at)))
        {
            return None;
        }
        let whim = if hard { 0.07 } else { 0.03 };
        let tired = if hard {
            0.9 * (needs.rest - TIRED).max(0.0)
        } else {
            0.0
        };
        let cross = if grumpy { 0.2 } else { 0.0 };
        let stubborn = match temperament {
            Temperament::Lazy if hard => 1.8,
            Temperament::Playful | Temperament::Cuddly => 0.6,
            _ => 1.0,
        };
        let chance = ((whim + tired + cross) * stubborn * stubbornness).min(MOST);
        if rng.next_f32() >= chance {
            return None;
        }
        self.refused_ms = Some(now_ms);
        Some(if cross >= tired.max(whim) {
            Excuse::Grumpy
        } else if tired > whim {
            Excuse::Tired
        } else {
            Excuse::NoDesire
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusals(hard: bool, grumpy: bool, rest: f32, temperament: Temperament) -> usize {
        let needs = Levels {
            rest,
            curiosity: 0.5,
            closeness: 0.5,
            play: 0.5,
            food: 0.2,
        };
        let mut rng = XorShift::new(11);
        (0..1000)
            .filter(|_| {
                Will::default()
                    .excuse(0, hard, grumpy, needs, (temperament, 1.0), &mut rng)
                    .is_some()
            })
            .count()
    }

    #[test]
    fn mostly_does_what_it_is_asked() {
        let calm = refusals(true, false, 0.2, Temperament::Curious);
        assert!((30..120).contains(&calm), "{calm}");
        assert!(refusals(false, false, 1.0, Temperament::Curious) < calm);
        let tired = refusals(true, false, 1.0, Temperament::Lazy);
        assert!(tired > 400, "{tired}");
        assert!(refusals(false, true, 0.2, Temperament::Shy) > calm);
    }

    #[test]
    fn gives_in_when_asked_again() {
        let needs = Levels {
            rest: 1.0,
            curiosity: 0.0,
            closeness: 0.0,
            play: 0.0,
            food: 0.0,
        };
        let mut rng = XorShift::new(3);
        let mut will = Will::default();
        let mut ask = |will: &mut Will, ms| {
            will.excuse(ms, true, false, needs, (Temperament::Lazy, 1.0), &mut rng)
        };
        let mut refused = 0;
        for i in 0..200 {
            let at = i * 10 * GIVES_IN_MS;
            if let Some(excuse) = ask(&mut will, at) {
                assert_eq!(excuse, Excuse::Tired);
                assert_eq!(ask(&mut will, at + 5_000), None, "asked twice");
                refused += 1;
            }
        }
        assert!(refused > 50, "{refused}");
    }
}

//! How the buddy takes being touched, with memory of the touches just before.

/// Pokes within this time add up.
const POKE_MEMORY_MS: i64 = 7000;
/// Pats at most this far apart are one long petting.
const PAT_STREAK_MS: i64 = 4500;
/// It remembers this long that it did not want to be stroked there.
const PRIVATE_MEMORY_MS: i64 = 3 * 60_000;
/// Awake for at least this long after being woken.
const AWAKE_MS: i64 = 5 * 60_000;

/// How a touch is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchReaction {
    /// A pat on the head: pleased.
    Blush,
    /// Petted on and on: melts.
    Melt,
    /// Poked: startled.
    Startle,
    /// Poked again and again: annoyed.
    Annoyed,
    /// Enough: turns away with its arms crossed.
    Sulk,
    /// Touched while drowsy.
    Woken,
    /// Stroked where it does not want to be: embarrassed, says so.
    Embarrassed,
    /// The same again, or in a bad mood: pushes the hand away.
    HandsOff,
}

/// Memory of recent touches.
#[derive(Debug, Clone, Default)]
pub struct TouchMemory {
    pokes: Vec<i64>,
    pats: u32,
    last_pat: Option<i64>,
    private: Vec<i64>,
    last_touch: Option<i64>,
}

impl TouchMemory {
    /// A touch at `now`: `petted` (head or stroking) or a poke. Patient
    /// natures take one poke more.
    pub fn take(&mut self, now: i64, petted: bool, sleepy: bool, patient: bool) -> TouchReaction {
        let rested = self.last_touch.is_none_or(|last| now - last > AWAKE_MS);
        self.last_touch = Some(now);
        if sleepy && rested {
            return TouchReaction::Woken;
        }
        if petted {
            let goes_on = self.last_pat.is_some_and(|last| now - last < PAT_STREAK_MS);
            self.pats = if goes_on { self.pats + 1 } else { 1 };
            self.last_pat = Some(now);
            self.pokes.clear();
            return if self.pats >= 3 {
                TouchReaction::Melt
            } else {
                TouchReaction::Blush
            };
        }
        self.pokes.retain(|at| now - at < POKE_MEMORY_MS);
        self.pokes.push(now);
        match self.pokes.len() - usize::from(patient) {
            0..=2 => TouchReaction::Startle,
            3 => TouchReaction::Annoyed,
            _ => {
                self.pokes.clear();
                TouchReaction::Sulk
            }
        }
    }

    /// Stroked where it does not want to be. `cross`: it is in a bad mood
    /// already. Never a pleasure, and the end of any petting.
    pub fn take_private(
        &mut self,
        now: i64,
        cross: bool,
        sleepy: bool,
        patient: bool,
    ) -> TouchReaction {
        let rested = self.last_touch.is_none_or(|last| now - last > AWAKE_MS);
        self.last_touch = Some(now);
        self.pats = 0;
        self.last_pat = None;
        self.private.retain(|at| now - at < PRIVATE_MEMORY_MS);
        self.private.push(now);
        let times = self.private.len() + usize::from(cross) - usize::from(patient && !cross);
        match times {
            _ if sleepy && rested => TouchReaction::Woken,
            0 | 1 => TouchReaction::Embarrassed,
            2 | 3 => TouchReaction::HandsOff,
            _ => {
                self.private.clear();
                TouchReaction::Sulk
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchReaction::{Annoyed, Blush, Embarrassed, HandsOff, Melt, Startle, Sulk, Woken};

    fn run(petted: bool, patient: bool, gap: i64, n: i64) -> Vec<TouchReaction> {
        let mut m = TouchMemory::default();
        (0..n)
            .map(|i| m.take(i * gap, petted, false, patient))
            .collect()
    }

    #[test]
    fn pokes_escalate_and_start_over() {
        assert_eq!(
            run(false, false, 1000, 5),
            vec![Startle, Startle, Annoyed, Sulk, Startle]
        );
        assert_eq!(
            run(false, true, 1000, 5),
            vec![Startle, Startle, Startle, Annoyed, Sulk]
        );
        assert_eq!(run(false, false, 8000, 5), vec![Startle; 5]);
    }

    #[test]
    fn petting_on_melts() {
        assert_eq!(run(true, false, 3000, 4), vec![Blush, Blush, Melt, Melt]);
        assert_eq!(run(true, false, 6000, 4), vec![Blush; 4]);
    }

    #[test]
    fn some_places_are_private() {
        let run = |cross, patient, gap: i64| -> Vec<TouchReaction> {
            let mut m = TouchMemory::default();
            (0..4)
                .map(|i| m.take_private(i * gap, cross, false, patient))
                .collect()
        };
        assert_eq!(
            run(false, false, 3000),
            [Embarrassed, HandsOff, HandsOff, Sulk]
        );
        assert_eq!(
            run(false, true, 3000),
            [Embarrassed, Embarrassed, HandsOff, HandsOff]
        );
        assert_eq!(run(true, true, 3000)[..3], [HandsOff, HandsOff, Sulk]);
        assert_eq!(run(false, false, 200_000), [Embarrassed; 4]);
        let mut m = TouchMemory::default();
        for i in 0..3 {
            m.take(i * 1000, true, false, false);
        }
        assert_eq!(m.take_private(3000, false, false, false), Embarrassed);
        assert_eq!(m.take(4000, true, false, false), Blush, "starts over");
    }

    #[test]
    fn wakes_up_once() {
        let mut m = TouchMemory::default();
        assert_eq!(m.take(0, true, true, false), Woken);
        assert_eq!(m.take(2000, true, true, false), Blush);
    }
}

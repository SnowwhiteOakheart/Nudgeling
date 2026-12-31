//! It has something else on and wants to know whether it suits it.

use super::lines::Topic;
use super::{Companion, Now};

/// So long the next words of the user are the answer (ms).
const WAITS_MS: i64 = 45_000;

impl Companion {
    /// "Does it suit me?"
    pub fn asks_opinion(&mut self, now: Now) -> String {
        self.opinion_ms = Some(now.ms);
        self.words(Topic::MirrorAsk)
    }

    /// It has just asked that.
    #[must_use]
    pub fn waits_for_opinion(&self, now: Now) -> bool {
        self.opinion_ms
            .is_some_and(|at| (0..WAITS_MS).contains(&(now.ms - at)))
    }

    /// What it says to the user's opinion.
    pub fn hears_opinion(&mut self, likes: bool) -> String {
        self.opinion_ms = None;
        self.words(if likes {
            Topic::MirrorPraised
        } else {
            Topic::MirrorNo
        })
    }
}

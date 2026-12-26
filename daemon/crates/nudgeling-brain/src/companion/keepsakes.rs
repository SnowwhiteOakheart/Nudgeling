//! Small things that stand at its favourite place: some come with what it
//! reached, some are gifts.

use nudgeling_protocol::Keepsake;
use serde::{Deserialize, Serialize};

use super::CompanionState;
use super::progress::{First, Skill};

/// More would be clutter.
const MOST: usize = 3;
/// Reads so well that it earned a cushion.
const READS_FROM: usize = 2;
/// Caught so many kinds of things that it kept one.
const KINDS_FROM: usize = 5;

/// What it was given, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Gifts(Vec<Keepsake>);

impl Gifts {
    /// `false` if it has one of these already.
    pub fn add(&mut self, gift: Keepsake) -> bool {
        let is_new = !self.0.contains(&gift);
        if is_new {
            self.0.push(gift);
        }
        is_new
    }
}

/// What stands there: the last gifts first, then what it reached last.
#[must_use]
pub fn of(state: &CompanionState) -> Vec<Keepsake> {
    let kinds = (0..super::Collection::KINDS)
        .filter(|kind| state.catches.count(*kind) > 0)
        .count();
    let reached = [
        (Keepsake::Shell, kinds >= KINDS_FROM),
        (
            Keepsake::Cushion,
            state.skills.level(Skill::Reading) >= READS_FROM,
        ),
        (Keepsake::Cup, state.album.day(First::Worked).is_some()),
        (Keepsake::Plant, state.album.day(First::Friends).is_some()),
    ];
    let mut all: Vec<Keepsake> = state.keepsakes.0.iter().rev().copied().collect();
    for (what, _) in reached.into_iter().filter(|(_, is_there)| *is_there) {
        if !all.contains(&what) {
            all.push(what);
        }
    }
    all.truncate(MOST);
    all
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    #[test]
    fn gathers_a_few_things_over_time() {
        let mut state = CompanionState::default();
        assert_eq!(of(&state), []);
        let day = NaiveDate::from_ymd_opt(2026, 5, 1).expect("date");
        state.album.note(First::Friends, day);
        assert_eq!(of(&state), [Keepsake::Plant]);
        while state.skills.level(Skill::Reading) < READS_FROM {
            state.skills.practise(Skill::Reading);
        }
        state.album.note(First::Worked, day);
        let all = [Keepsake::Cushion, Keepsake::Cup, Keepsake::Plant];
        assert_eq!(of(&state), all);
        assert!(state.keepsakes.add(Keepsake::Lantern));
        assert!(!state.keepsakes.add(Keepsake::Lantern), "has one");
        let all = [Keepsake::Lantern, Keepsake::Cushion, Keepsake::Cup];
        assert_eq!(of(&state), all, "only a few");
        let json = serde_json::to_string(&state).expect("json");
        let read: CompanionState = serde_json::from_str(&json).expect("state");
        assert_eq!(read.keepsakes, state.keepsakes);
    }
}

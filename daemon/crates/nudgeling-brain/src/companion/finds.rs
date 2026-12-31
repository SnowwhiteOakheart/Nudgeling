//! Small things it finds while the user works, seldom a precious one. It counts
//! only how long the user is active, never what they do. Nothing gets lost when
//! the user stays away.

use std::collections::BTreeMap;

use jiff::civil::Date;
use nudgeling_protocol::{Expression, Find};
use serde::{Deserialize, Serialize};

use super::lines::{self, Topic, fill};
use super::{Companion, Now, Reaction};
use crate::mood::XorShift;

const MINUTE_MS: i64 = 60_000;
/// It finds something after at least so much work, and this much more at most.
const AFTER_MS: i64 = 40 * MINUTE_MS;
const LATER_MS: f32 = 40.0;
/// More would be nothing special any more.
const MOST_A_DAY: u8 = 5;
/// One in so many is precious.
const PRECIOUS: f32 = 0.1;

/// What it found so far.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Finds {
    /// How often it found what.
    found: BTreeMap<Find, u32>,
    /// The last one.
    last: Option<Find>,
    /// So long the user was active since then (ms).
    active_ms: i64,
    /// It finds the next one after this much of that; 0 = not drawn yet.
    next_ms: i64,
    /// The day of the last one, and how many there were on it.
    on: Option<(Date, u8)>,
}

impl Finds {
    /// How often it found this.
    #[must_use]
    pub fn count(&self, find: Find) -> u32 {
        self.found.get(&find).copied().unwrap_or(0)
    }

    /// The next one comes soon.
    pub(super) const fn hurry(&mut self) {
        self.next_ms = 1;
        self.active_ms = if self.active_ms > 0 {
            self.active_ms
        } else {
            1
        };
    }

    /// The user was active for this long.
    pub(super) const fn active(&mut self, ms: i64) {
        self.active_ms = self.active_ms.saturating_add(ms);
    }

    fn is_due(&mut self, today: Date, rng: &mut XorShift) -> bool {
        if self.next_ms == 0 {
            #[allow(clippy::cast_possible_truncation)]
            let later = (rng.next_f32() * LATER_MS) as i64 * MINUTE_MS;
            self.next_ms = AFTER_MS + later;
        }
        let is_enough = self
            .on
            .is_some_and(|(day, count)| day == today && count >= MOST_A_DAY);
        self.active_ms >= self.next_ms && !is_enough
    }

    /// Draws one; rather something new.
    fn draw(&self, rng: &mut XorShift) -> Find {
        let is_precious = rng.next_f32() < PRECIOUS;
        let all: Vec<Find> = Find::ALL
            .into_iter()
            .filter(|find| find.is_precious() == is_precious)
            .collect();
        let mut pick = || {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let index = (rng.next_f32() * all.len() as f32) as usize;
            all[index.min(all.len() - 1)]
        };
        let first = pick();
        if self.count(first) == 0 {
            first
        } else {
            pick()
        }
    }

    pub(super) fn add(&mut self, find: Find, today: Date) -> bool {
        self.active_ms = 0;
        self.next_ms = 0;
        self.last = Some(find);
        let before = self.on.filter(|(day, _)| *day == today);
        self.on = Some((
            today,
            before.map_or(0, |(_, count)| count).saturating_add(1),
        ));
        let count = self.found.entry(find).or_default();
        *count = count.saturating_add(1);
        *count == 1
    }
}

impl Companion {
    /// It found something, and shows it to the user.
    pub fn take_find(&mut self, now: Now) -> Option<(Find, Reaction)> {
        let is_there = self.user_present(now) && !self.is_asleep() && !self.is_sulking(now);
        if !is_there || !self.state.finds.is_due(now.day, &mut self.rng) {
            return None;
        }
        let find = self.state.finds.draw(&mut self.rng);
        let is_new = self.state.finds.add(find, now.day);
        self.dirty = true;
        let topic = match (find.is_precious(), is_new) {
            (true, _) => Topic::FindPrecious,
            (false, true) => Topic::FindNew,
            (false, false) => Topic::FindAgain,
        };
        let line = fill(&self.words(topic), &[("{find}", self.name_of_find(find))]);
        let face = if find.is_precious() {
            Expression::Sparkle
        } else {
            Expression::Happy
        };
        let reaction = Reaction {
            face: Some((face, 5000)),
            line: Some(line),
            ..Reaction::default()
        };
        Some((find, reaction))
    }

    /// "ein Knopf".
    #[must_use]
    pub fn name_of_find(&self, find: Find) -> &'static str {
        let index = Find::ALL.iter().position(|f| *f == find);
        index
            .and_then(|i| lines::of(self.language).finds.get(i))
            .map_or("", String::as_str)
    }

    /// Tells what it found so far, with the last one to show.
    pub fn says_finds(&mut self) -> (Option<Find>, String) {
        let names: Vec<&str> = Find::ALL
            .into_iter()
            .filter(|find| self.state.finds.count(*find) > 0)
            .map(|find| self.name_of_find(find))
            .collect();
        if names.is_empty() {
            return (None, self.words(Topic::FindsNone));
        }
        let line = fill(
            &self.words(Topic::FindsAre),
            &[("{list}", &names.join(", "))],
        );
        (self.state.finds.last, line)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CompanionState, needs::Temperament};
    use super::*;
    use crate::dates::moment;

    /// Works so many minutes from eight o'clock on; when it found what.
    fn works(c: &mut Companion, day: u32, minutes: u32) -> Vec<(u32, Find)> {
        let mut all = Vec::new();
        for m in 0..minutes {
            let now = Now::at(&moment(3, day, 8 + m / 60, m % 60));
            c.user_active(now);
            all.extend(c.take_find(now).map(|(find, reaction)| {
                assert!(
                    reaction
                        .line
                        .is_some_and(|line| line.contains(c.name_of_find(find)))
                );
                (m, find)
            }));
        }
        all
    }

    fn companion(seed: u64) -> Companion {
        let now = Now::at(&moment(3, 2, 8, 0));
        Companion::new(CompanionState::default(), Temperament::Curious, seed, now)
    }

    #[test]
    fn finds_something_now_and_then_while_the_user_works() {
        let mut c = companion(7);
        let found = works(&mut c, 2, 14 * 60);
        assert!(
            (3..=usize::from(MOST_A_DAY)).contains(&found.len()),
            "{found:?}"
        );
        assert!(found[0].0 >= 40);
        for pair in found.windows(2) {
            assert!((40..=81).contains(&(pair[1].0 - pair[0].0)), "{found:?}");
        }
        let (last, line) = c.says_finds();
        assert_eq!(last, found.last().map(|(_, find)| *find));
        assert!(line.contains(c.name_of_find(found[0].1)), "{line}");
    }

    #[test]
    fn a_pause_takes_nothing_away_and_brings_nothing() {
        let mut c = companion(7);
        assert_eq!(works(&mut c, 2, 35), []);
        // Two days later it goes on where it was.
        let kept = c.state().finds.active_ms;
        assert!(kept >= 30 * MINUTE_MS);
        let json = serde_json::to_string(c.state()).expect("json");
        let state: CompanionState = serde_json::from_str(&json).expect("state");
        let now = Now::at(&moment(3, 4, 8, 0));
        let mut c = Companion::new(state, Temperament::Curious, 7, now);
        assert_eq!(works(&mut c, 4, 2), []);
        assert!((kept..kept + 3 * MINUTE_MS).contains(&c.state().finds.active_ms));
    }

    #[test]
    fn something_precious_is_seldom() {
        let mut rng = XorShift::new(3);
        let finds = Finds::default();
        let precious = (0..2000)
            .filter(|_| finds.draw(&mut rng).is_precious())
            .count();
        assert!((120..300).contains(&precious), "{precious}");
    }

    #[test]
    fn there_is_nothing_to_tell_at_first() {
        let (find, line) = companion(7).says_finds();
        assert!(find.is_none() && !line.is_empty());
    }
}

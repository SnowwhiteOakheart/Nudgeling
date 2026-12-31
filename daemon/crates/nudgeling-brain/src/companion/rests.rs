//! One beat for everything that is good for somebody at a computer: a drink, a
//! rest for the eyes, moving together, and the plain suggestion of a break. They
//! never come one right after the other; what would be due soon comes along with
//! what is due now, and what the user passes over comes less often.

use nudgeling_protocol::{Expression, Gesture};

use super::lines::Topic;
use super::presence::{AWAY_AFTER_MS, PAUSE_MS, Presence};
use super::{Companion, Now, Reaction};

const MINUTE_MS: i64 = 60_000;
/// So long after one of them there is no other.
const APART_MS: i64 = 10 * MINUTE_MS;
/// So long after it wanted something of the user it reminds of nothing, and the
/// other way round.
const CALM_MS: i64 = 3 * MINUTE_MS;
/// Passed over so often in a row, something comes half as often.
const MOST_SKIPPED: u8 = 2;

/// After how many minutes at the computer it reminds of what; 0 = never.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Every {
    /// To drink.
    pub drink: u16,
    /// To rest the eyes.
    pub eyes: u16,
    /// To move.
    pub moves: u16,
}

/// What a break together is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rests {
    /// Exercises, which rest the eyes as well.
    pub moves: bool,
    /// A look into the distance.
    pub eyes: bool,
    /// A glass of water, at the end.
    pub drink: bool,
}

/// One thing it reminds of.
#[derive(Debug, Clone, Copy, Default)]
struct Rest {
    /// Counts from here.
    since: i64,
    /// Passed over so often in a row.
    skipped: u8,
}

impl Rest {
    /// How long until it is due (ms); `None`: it is off. Switched on it counts anew.
    fn due_in(&mut self, now: i64, every: u16) -> Option<i64> {
        if every == 0 {
            *self = Self {
                since: now,
                skipped: 0,
            };
            return None;
        }
        let times = if self.skipped >= MOST_SKIPPED { 2 } else { 1 };
        Some(i64::from(every) * MINUTE_MS * times - (now - self.since))
    }
}

/// When the last ones were.
#[derive(Debug, Clone)]
pub(super) struct Beat {
    drink: Rest,
    eyes: Rest,
    moves: Rest,
    last: Option<i64>,
    /// It wanted something else of the user.
    wanted: Option<i64>,
}

impl Beat {
    pub(super) fn new(now: i64) -> Self {
        let rest = Rest {
            since: now,
            skipped: 0,
        };
        Self {
            drink: rest,
            eyes: rest,
            moves: rest,
            last: None,
            wanted: None,
        }
    }

    /// Input at `now`, `gap` after the one before: a pause rests eyes and body,
    /// and after a long absence the user had something to drink.
    pub(super) const fn active(&mut self, now: i64, gap: i64) {
        if gap >= PAUSE_MS {
            self.eyes.since = now;
            self.moves.since = now;
        }
        if gap >= AWAY_AFTER_MS {
            self.drink.since = now;
        }
    }

    fn is_free(&self, now: i64) -> bool {
        self.last.is_none_or(|at| now - at >= APART_MS)
            && self.wanted.is_none_or(|at| now - at >= CALM_MS)
    }

    /// What is due now, with what would be due before the next one may come.
    /// Counts it as given.
    fn take(&mut self, now: i64, every: Every, is_there: bool) -> Option<Rests> {
        let drink = self.drink.due_in(now, every.drink);
        let eyes = self.eyes.due_in(now, every.eyes);
        let moves = self.moves.due_in(now, every.moves);
        let is_due = [drink, eyes, moves].into_iter().flatten().any(|ms| ms <= 0);
        if !is_due || !is_there || !self.is_free(now) {
            return None;
        }
        let soon = |ms: Option<i64>| ms.is_some_and(|ms| ms <= APART_MS);
        let rests = Rests {
            moves: soon(moves),
            // Who moves does not look at the screen.
            eyes: soon(eyes) && !soon(moves),
            drink: soon(drink),
        };
        self.given(now, rests);
        Some(rests)
    }

    fn given(&mut self, now: i64, rests: Rests) {
        self.last = Some(now);
        if rests.drink {
            self.drink.since = now;
        }
        if rests.moves {
            self.moves.since = now;
        }
        if rests.moves || rests.eyes {
            self.eyes.since = now;
        }
    }
}

impl Companion {
    /// What is good for the user now, see [`Every`]. Whoever calls this does it
    /// with the user, and tells with [`Self::rested`] how that went.
    pub fn take_rests(&mut self, now: Now, every: Every) -> Option<Rests> {
        let is_there = self.user_present(now);
        self.beat.take(now.ms, every, is_there)
    }

    /// The user asked for this break: the next one is a while away.
    pub fn rests_now(&mut self, now: Now, rests: Rests) {
        self.beat.given(now.ms, rests);
    }

    /// The break is over. `joined`: the user left the keyboard alone meanwhile.
    pub fn rested(&mut self, rests: Rests, joined: bool) {
        let count = |rest: &mut Rest| {
            rest.skipped = if joined {
                0
            } else {
                rest.skipped.saturating_add(1)
            };
        };
        if rests.moves {
            count(&mut self.beat.moves);
        }
        if rests.eyes {
            count(&mut self.beat.eyes);
        }
    }

    /// It has just reminded the user of something of that kind.
    #[must_use]
    pub fn has_reminded(&self, now: Now) -> bool {
        self.beat.last.is_some_and(|at| now.ms - at < CALM_MS)
    }

    /// It wants something else of the user.
    pub fn wants_something(&mut self, now: Now) {
        self.beat.wanted = Some(now.ms);
    }

    /// Reminds the user to drink, and has a glass itself.
    pub fn drinks_along(&mut self) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 5000)),
            gesture: Some(Gesture::DrinkWater),
            ..self.remarks(Topic::DrinkReminder)
        }
    }

    /// Suggests a break after a long stretch of work, unless the two move
    /// together anyway.
    pub fn take_break_hint(&mut self, now: Now, every: Every) -> Option<Reaction> {
        let may = every.moves == 0 && self.beat.is_free(now.ms);
        if !may || !Presence::break_due(&mut self.presence, now.ms) {
            return None;
        }
        self.beat.last = Some(now.ms);
        let lines = self.lines();
        Some(Reaction {
            stimulus: None,
            face: Some((Expression::Relaxed, 3000)),
            gesture: Some(Gesture::Stretch),
            line: Some(lines.break_hint(&mut self.speaker)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRINK: Rests = Rests {
        moves: false,
        eyes: false,
        drink: true,
    };

    /// Works for `minutes` without a pause; when it was reminded of what.
    fn work(
        beat: &mut Beat,
        minutes: std::ops::RangeInclusive<i64>,
        every: Every,
    ) -> Vec<(i64, Rests)> {
        let mut all = Vec::new();
        for m in minutes {
            beat.active(m * MINUTE_MS, MINUTE_MS);
            all.extend(
                beat.take(m * MINUTE_MS, every, true)
                    .map(|rests| (m, rests)),
            );
        }
        all
    }

    #[test]
    fn reminds_as_often_as_wanted() {
        let mut beat = Beat::new(0);
        assert_eq!(work(&mut beat, 0..=10, Every::default()), []);
        // Switched on after ten minutes.
        let every = Every {
            drink: 30,
            ..Every::default()
        };
        assert_eq!(work(&mut beat, 11..=75, every), [(40, DRINK), (70, DRINK)]);
        // A short pause is no glass of water, a long one is.
        beat.active(77 * MINUTE_MS, 6 * MINUTE_MS);
        assert_eq!(work(&mut beat, 78..=101, every), [(100, DRINK)]);
        beat.active(125 * MINUTE_MS, 24 * MINUTE_MS);
        assert_eq!(work(&mut beat, 126..=154, every), []);
        assert_eq!(
            beat.take(155 * MINUTE_MS, every, false),
            None,
            "an empty chair"
        );
    }

    #[test]
    fn puts_together_what_would_come_soon() {
        let mut beat = Beat::new(0);
        let every = Every {
            drink: 45,
            eyes: 20,
            moves: 60,
        };
        let all = work(&mut beat, 0..=240, every);
        for pair in all.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= 10, "{pair:?}");
        }
        assert!(all.iter().all(|(_, r)| !(r.moves && r.eyes)));
        assert!(all.iter().any(|(_, r)| r.moves && r.drink), "{all:?}");
        let last_look = |m: i64| all.iter().rfind(|(at, r)| *at <= m && (r.eyes || r.moves));
        for m in 20..=240 {
            let at = last_look(m).map_or(0, |(at, _)| *at);
            assert!(m - at <= 20, "eyes at {m}: {all:?}");
        }
    }

    #[test]
    fn what_is_passed_over_comes_less_often() {
        let every = Every {
            eyes: 20,
            ..Every::default()
        };
        let mut beat = Beat::new(0);
        beat.eyes.skipped = MOST_SKIPPED;
        let times: Vec<i64> = work(&mut beat, 0..=85, every).iter().map(|r| r.0).collect();
        assert_eq!(times, [40, 80]);
        beat.eyes.skipped = 0;
        assert_eq!(work(&mut beat, 86..=105, every).len(), 1, "joined again");
    }

    #[test]
    fn keeps_away_from_its_other_wishes() {
        let every = Every {
            drink: 30,
            ..Every::default()
        };
        let mut beat = Beat::new(0);
        beat.wanted = Some(29 * MINUTE_MS);
        assert_eq!(work(&mut beat, 0..=40, every), [(32, DRINK)]);
    }
}

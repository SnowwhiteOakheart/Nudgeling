//! Whether the user is at the computer, for greetings and the break reminder.
//! Fed only with "there was input", never with what was typed.

use super::bond::Visit;

/// Without input this long the user counts as away; coming back is greeted.
pub const AWAY_AFTER_MS: i64 = 20 * 60_000;
/// A pause of this long ends a stretch of work.
pub const PAUSE_MS: i64 = 5 * 60_000;
/// Working this long without a pause, a break is suggested ...
pub const BREAK_AFTER_MS: i64 = 90 * 60_000;
/// ... and again after this long.
pub const BREAK_AGAIN_MS: i64 = 30 * 60_000;

/// Tracks activity.
#[derive(Debug, Clone)]
pub struct Presence {
    last_active: i64,
    working_since: i64,
    last_reminder: Option<i64>,
}

impl Presence {
    /// Starts observing.
    #[must_use]
    pub const fn new(now: i64) -> Self {
        Self {
            last_active: now,
            working_since: now,
            last_reminder: None,
        }
    }

    /// Input at `now`; returns the time since the input before it.
    pub fn active(&mut self, now: i64) -> i64 {
        let gap = (now - self.last_active).max(0);
        self.last_active = self.last_active.max(now);
        if gap >= PAUSE_MS {
            self.working_since = now;
            self.last_reminder = None;
        }
        gap
    }

    /// There was input within the last pause.
    #[must_use]
    pub const fn is_present(&self, now: i64) -> bool {
        now - self.last_active < PAUSE_MS
    }

    /// How long the user has been there without a pause.
    #[must_use]
    pub const fn stays_ms(&self, now: i64) -> i64 {
        now - self.working_since
    }

    /// Time for a break suggestion? Counts it as given.
    pub fn break_due(&mut self, now: i64) -> bool {
        let due = self.is_present(now)
            && now - self.working_since >= BREAK_AFTER_MS
            && self
                .last_reminder
                .is_none_or(|last| now - last >= BREAK_AGAIN_MS);
        if due {
            self.last_reminder = Some(now);
        }
        due
    }
}

/// Which greeting fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Greeting {
    /// The very first day.
    First,
    /// After days away.
    LongAway {
        /// Number of days.
        days: i64,
    },
    /// First visit of a morning.
    Morning,
    /// First visit of a day.
    NewDay,
    /// Back after a while.
    Back,
    /// Started once more on the same day.
    Later,
    /// Started again after a moment.
    Again,
}

/// The greeting for an arrival after `gap_ms` without the user.
/// `starts`: the program just started, then there is always one.
#[must_use]
pub fn greeting_for(visit: Visit, gap_ms: i64, hour: u16, starts: bool) -> Option<Greeting> {
    if visit.new_day {
        return Some(match visit.days_away {
            0 => Greeting::First,
            2.. => Greeting::LongAway {
                days: visit.days_away,
            },
            _ if (5..11).contains(&hour) => Greeting::Morning,
            _ => Greeting::NewDay,
        });
    }
    match (gap_ms >= AWAY_AFTER_MS, starts) {
        (true, true) => Some(Greeting::Later),
        (false, true) => Some(Greeting::Again),
        (true, false) => Some(Greeting::Back),
        (false, false) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    #[test]
    fn suggests_breaks_after_long_work() {
        let mut p = Presence::new(0);
        let mut hints = Vec::new();
        for m in 0..=125 {
            p.active(m * MIN);
            if p.break_due(m * MIN) {
                hints.push(m);
            }
        }
        assert_eq!(hints, vec![90, 120]);
        // A pause starts it over.
        assert_eq!(p.active(131 * MIN), 6 * MIN);
        assert!(!p.break_due(131 * MIN));
    }

    #[test]
    fn no_break_hint_to_an_empty_chair() {
        let mut p = Presence::new(0);
        p.active(88 * MIN);
        let mut p2 = Presence::new(0);
        for m in 0..=89 {
            p2.active(m * MIN);
        }
        assert!(!p2.break_due(95 * MIN));
        assert!(!p2.is_present(95 * MIN));
    }

    #[test]
    fn picks_the_greeting() {
        let new_day = |days_away| Visit {
            new_day: true,
            days_away,
            level_up: None,
        };
        assert_eq!(greeting_for(new_day(0), 0, 9, true), Some(Greeting::First));
        assert_eq!(
            greeting_for(new_day(1), 0, 9, true),
            Some(Greeting::Morning)
        );
        assert_eq!(
            greeting_for(new_day(1), 0, 15, true),
            Some(Greeting::NewDay)
        );
        assert_eq!(
            greeting_for(new_day(3), 0, 9, true),
            Some(Greeting::LongAway { days: 3 })
        );
        assert_eq!(
            greeting_for(Visit::default(), 21 * MIN, 9, false),
            Some(Greeting::Back)
        );
        let same_day = |gap, starts| greeting_for(Visit::default(), gap, 9, starts);
        assert_eq!(same_day(10 * MIN, false), None);
        assert_eq!(same_day(10 * MIN, true), Some(Greeting::Again));
        assert_eq!(same_day(21 * MIN, true), Some(Greeting::Later));
    }
}

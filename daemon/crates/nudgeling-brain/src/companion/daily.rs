//! One small new thing a day: a question, or something it found early. And
//! what happened on this day a month, half a year or a year ago. Whoever stays
//! away misses nothing: there is no counting and no asking about it.

use jiff::ToSpan as _;
use jiff::civil::Date;
use nudgeling_protocol::Expression;
use serde::{Deserialize, Serialize};

use super::alarms::clean;
use super::hello::memory_of;
use super::lines::{self, Topic, fill};
use super::progress::First;
use super::{Companion, Now, Reaction};
use crate::dates::number_of;

/// The user has said hello and begun before it comes with something.
const FROM_HOUR: u16 = 10;
/// Later the evening chat follows soon.
const TO_HOUR: u16 = 19;
/// It waits this long for an answer.
const WAITS_MS: i64 = 3 * 60_000;
/// Longest answer it writes down.
const ANSWER_CHARS: usize = 300;

/// What it came with.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Daily {
    /// The last day it had something.
    last: Option<Date>,
    /// The day and the question, and what the user said to it.
    question: Option<(Date, String)>,
    answer: Option<String>,
}

impl Companion {
    /// The small new thing of today, once: a question, or it finds something
    /// soon if it `may_find`, taking turns by the day.
    pub fn take_daily(&mut self, now: Now, may_find: bool) -> Option<Reaction> {
        let is_time = (FROM_HOUR..TO_HOUR).contains(&now.hour());
        if !is_time
            || self.discreet
            || self.state.daily.last == Some(now.day)
            || !self.user_present(now)
            || self.is_asleep()
            || self.is_sulking(now)
            || self.waits_for_evening(now)
            || self.has_closed(now)
        {
            return None;
        }
        self.state.daily.last = Some(now.day);
        self.dirty = true;
        if may_find && number_of(now.day).rem_euclid(2) == 0 {
            self.state.finds.hurry();
            return None;
        }
        self.asks_question(now)
    }

    /// Asks the question of today.
    pub fn asks_question(&mut self, now: Now) -> Option<Reaction> {
        // In turns, so that none comes twice within weeks.
        let all = self.lines().all_about(Topic::DailyQuestion);
        let count = i64::try_from(all.len()).ok().filter(|count| *count > 0)?;
        let day = number_of(now.day);
        // Even counts would leave out every other one.
        let turn = day.div_euclid(2) + day.rem_euclid(2) * (count / 2);
        let index = usize::try_from(turn.rem_euclid(count)).ok()?;
        let question = all.get(index)?.clone();
        self.state.daily.question = Some((now.day, question.clone()));
        self.state.daily.answer = None;
        self.daily_ms = Some(now.ms);
        self.dirty = true;
        Some(Reaction {
            face: Some((Expression::Happy, 4000)),
            line: Some(question),
            ..Reaction::default()
        })
    }

    /// It has just asked its question of the day.
    #[must_use]
    pub fn waits_for_daily(&self, now: Now) -> bool {
        self.daily_ms
            .is_some_and(|at| (0..WAITS_MS).contains(&(now.ms - at)))
    }

    /// The user does not want to answer.
    pub fn no_daily(&mut self) -> String {
        self.daily_ms = None;
        self.words(Topic::AskDeclined)
    }

    /// The user's answer; it goes into the diary.
    pub fn hears_daily(&mut self, now: Now, text: &str) -> String {
        self.daily_ms = None;
        let answer: String = clean(text).chars().take(ANSWER_CHARS).collect();
        self.state.daily.answer = Some(answer);
        self.first(now, First::Talked);
        self.dirty = true;
        self.words(Topic::DailyThanks)
    }

    /// The question of `day` and the user's answer, for the diary.
    #[must_use]
    pub fn answered_on(&self, day: Date) -> Option<(&str, &str)> {
        let (then, question) = self.state.daily.question.as_ref()?;
        let answer = self.state.daily.answer.as_deref()?;
        (*then == day).then_some((question.as_str(), answer))
    }

    /// Something from this day a month, half a year or years ago.
    pub(super) fn anniversary(&mut self, today: Date) -> Option<String> {
        let ago = |months: i32| today.checked_sub(months.months()).ok();
        let years = (2..=30).filter_map(|years| Some((3, ago(12 * years)?)));
        let days: Vec<(usize, Date)> = [(2, 12), (1, 6), (0, 1)]
            .into_iter()
            .filter_map(|(when, months)| Some((when, ago(months)?)))
            .chain(years)
            .collect();
        let (when, topic) = days.into_iter().find_map(|(when, day)| {
            let first = First::ALL
                .into_iter()
                .filter(|what| self.state.album.day(*what) == Some(day))
                .find_map(memory_of);
            // A month ago only first times count.
            let others = || {
                let page = self.state.journal.pages().find(|page| page.day == day)?;
                (self.state.journal.moments_of(page).into_iter()).find_map(memory_of)
            };
            let topic = first.or_else(|| if when > 0 { others() } else { None })?;
            Some((when, topic))
        })?;
        let when = lines::of(self.language).ago.get(when)?;
        Some(fill(&self.words(topic), &[("{when}", when)]))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CompanionState, needs::Temperament};
    use super::*;
    use crate::dates::moment;

    fn at(month: u32, day: u32, hour: u32) -> Now {
        Now::at(&moment(month, day, hour, 0))
    }

    fn there(c: &mut Companion, now: Now) -> Option<Reaction> {
        c.user_active(now);
        c.take_daily(now, true)
    }

    fn companion() -> Companion {
        let state = CompanionState::default();
        Companion::new(state, Temperament::Curious, 7, at(3, 2, 8))
    }

    #[test]
    fn asks_every_other_day_and_finds_something_in_between() {
        let mut c = companion();
        assert_eq!(there(&mut c, at(3, 2, 9)), None, "too early");
        let mut asked = Vec::new();
        let mut found = 0;
        for day in 2..12 {
            let now = at(3, day, 11);
            let before = c.state().finds.clone();
            if let Some(question) = there(&mut c, now) {
                asked.push(question.line.expect("a question"));
            } else if c.state().finds != before {
                found += 1;
            }
            assert_eq!(there(&mut c, at(3, day, 12)), None, "once a day");
        }
        assert_eq!(asked.len(), 5);
        assert!(
            found > 0,
            "nothing takes the first find, so it only hurries once"
        );
        let count = asked.len();
        asked.sort();
        asked.dedup();
        assert_eq!(asked.len(), count, "always another one");
    }

    #[test]
    fn an_answer_goes_into_the_diary() {
        let mut c = companion();
        let now = [2, 3]
            .map(|day| at(3, day, 11))
            .into_iter()
            .find(|now| there(&mut c, *now).is_some())
            .expect("a question");
        assert!(c.waits_for_daily(now));
        assert!(!c.hears_daily(now, "Am Meer!").is_empty());
        assert!(!c.waits_for_daily(now));
        let (question, answer) = c.answered_on(now.day).expect("an answer");
        assert!(question.contains('?') && answer == "Am Meer!");
        assert_eq!(c.answered_on(at(3, 9, 11).day), None);
    }

    #[test]
    fn remembers_what_was_on_this_day() {
        let mut c = companion();
        c.first(at(1, 28, 12), First::Ball);
        let line = c.anniversary(at(2, 28, 9).day).expect("a month later");
        assert!(line.contains("Heute vor einem Monat"), "{line}");
        assert_eq!(c.anniversary(at(2, 27, 9).day), None);
        assert!(
            c.anniversary(at(7, 28, 9).day)
                .is_some_and(|line| line.contains("halben Jahr"))
        );
    }
}

//! The user's day with it: a goal for the pomodoro, the look at the day after
//! the first greeting, the chat in the evening, and what it keeps to itself
//! while others watch.

use jiff::ZonedDateTime;
use jiff::civil::Date;
use nudgeling_protocol::{Expression, Gesture};
use serde::{Deserialize, Serialize};

use super::alarms::{Phase, Pomodoro, clean};
use super::diary::joined;
use super::lines::{Topic, fill};
use super::progress::First;
use super::{Companion, Now, Reaction};
use crate::mood::Stimulus;

/// It asks this long after the break began.
const CHECK_AFTER_MS: i64 = 60_000;
/// "Done!" counts for so long after it asked.
const DONE_WITHIN_MS: i64 = 5 * 60_000;
/// It reads out so many tasks or appointments in the morning.
const MOST_NAMED: usize = 3;
/// So much of what they did it tells about a day.
const MOST_DEEDS: usize = 2;
/// So long it waits in the evening for an answer.
const EVENING_MS: i64 = 5 * 60_000;
/// Longest answer it keeps, in characters.
const EVENING_CHARS: usize = 300;
/// Most alarms it tells about later.
const MOST_WITHHELD: usize = 20;

/// What the user told it in the evening.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Evening {
    /// The last day it asked.
    pub asked: Option<Date>,
    /// The day and the user's words, until they are in the diary.
    pub told: Option<(Date, String)>,
}

/// What it says about the day after the first greeting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DayAhead {
    /// Today's appointments, as it says them.
    pub appointments: Vec<String>,
    /// An appointment of yesterday, to ask how it was.
    pub yesterday: Option<String>,
}

fn says(face: Expression, gesture: Option<Gesture>, line: String) -> Reaction {
    Reaction {
        face: Some((face, 3500)),
        gesture,
        line: Some(line),
        ..Reaction::default()
    }
}

impl Companion {
    /// While `discreet` it says nothing unasked that is only between the two,
    /// and the language model does not hear of it.
    pub fn set_discreet(&mut self, discreet: bool) {
        self.discreet = discreet;
    }

    /// See [`Self::set_discreet`].
    #[must_use]
    pub const fn is_discreet(&self) -> bool {
        self.discreet
    }

    /// Keeps `text` for when nobody watches any more.
    pub fn withhold(&mut self, text: String) {
        let withheld = &mut self.state.withheld;
        if !text.is_empty() && withheld.len() < MOST_WITHHELD {
            withheld.push(text);
            self.dirty = true;
        }
    }

    /// What it could not say while others watched, once they are gone.
    pub fn take_withheld(&mut self) -> Option<Reaction> {
        if self.discreet || self.state.withheld.is_empty() {
            return None;
        }
        self.dirty = true;
        let list = std::mem::take(&mut self.state.withheld).join("; ");
        let line = fill(&self.words(Topic::Withheld), &[("{list}", &list)]);
        Some(says(Expression::Relaxed, None, line))
    }

    // --- Pomodoro ---------------------------------------------------------------

    /// Starts a pomodoro for `goal`, or takes it for the one that runs.
    /// Returns what it says.
    pub fn start_pomodoro_for(&mut self, now: Now, goal: &str) -> String {
        let goal = clean(goal);
        self.dirty = true;
        match &mut self.state.pomodoro {
            Some(runs) if !goal.is_empty() => runs.goal.clone_from(&goal),
            _ => {
                self.state.pomodoro = Some(Pomodoro {
                    goal: goal.clone(),
                    ..Pomodoro::start(now.ms)
                });
            }
        }
        if goal.is_empty() {
            let line = self.words(Topic::PomodoroOn);
            return joined(&line, &self.words(Topic::PomodoroAskGoal));
        }
        fill(&self.words(Topic::PomodoroGoal), &[("{goal}", &goal)])
    }

    /// Its question in the break how it went, once a break.
    pub fn take_check_in(&mut self, now: Now) -> Option<Reaction> {
        let pomodoro = self.state.pomodoro.as_mut()?;
        let since = now.ms - pomodoro.began_ms();
        if pomodoro.phase != Phase::Break || pomodoro.checked_ms.is_some() || since < CHECK_AFTER_MS
        {
            return None;
        }
        pomodoro.checked_ms = Some(now.ms);
        let goal = pomodoro.goal.clone();
        self.dirty = true;
        let line = if goal.is_empty() || self.discreet {
            self.words(Topic::PomodoroCheckPlain)
        } else {
            fill(&self.words(Topic::PomodoroCheck), &[("{goal}", &goal)])
        };
        Some(says(Expression::Happy, None, line))
    }

    /// It has just asked whether the goal is reached.
    #[must_use]
    pub fn waits_for_goal(&self, now: Now) -> bool {
        self.state.pomodoro.as_ref().is_some_and(|p| {
            !p.goal.is_empty()
                && p.checked_ms
                    .is_some_and(|at| (0..DONE_WITHIN_MS).contains(&(now.ms - at)))
        })
    }

    /// The user reached the goal of the pomodoro. A task of the same name is
    /// ticked off with it.
    pub fn reach_goal(&mut self, now: Now) -> Option<Reaction> {
        let goal = std::mem::take(&mut self.state.pomodoro.as_mut()?.goal);
        if goal.is_empty() {
            return None;
        }
        self.dirty = true;
        let same = |text: &str| text.to_lowercase() == goal.to_lowercase();
        let task = self.state.tasks.iter().find(|t| same(&t.text));
        if let Some(id) = task.map(|task| task.id) {
            self.finish_task(now, id);
        }
        let line = fill(&self.words(Topic::PomodoroGoalDone), &[("{goal}", &goal)]);
        Some(Reaction {
            stimulus: Some(Stimulus::TaskSucceeded),
            ..says(Expression::Happy, Some(Gesture::Dance), line)
        })
    }

    // --- Morning and evening --------------------------------------------------------

    /// Appointments, open tasks and a question about yesterday, for after the
    /// greeting.
    pub(super) fn looks_ahead(&mut self, day: &DayAhead) -> String {
        let tasks: Vec<String> = self.state.tasks.iter().map(|t| t.text.clone()).collect();
        let named = |all: &[String]| {
            let rest = all.len().saturating_sub(MOST_NAMED);
            let mut list = all[..all.len() - rest].join(", ");
            if rest > 0 {
                list.push_str(&format!(" (+{rest})"));
            }
            list
        };
        let mut parts = Vec::new();
        if day.appointments.is_empty() {
            parts.push(self.words(Topic::DayFree));
        } else {
            let list = named(&day.appointments);
            parts.push(fill(
                &self.words(Topic::DayAppointments),
                &[("{list}", &list)],
            ));
        }
        if !tasks.is_empty() {
            let list = named(&tasks);
            parts.push(fill(&self.words(Topic::DayTasks), &[("{list}", &list)]));
        }
        if let Some(title) = &day.yesterday {
            let line = self.words(Topic::DayYesterday);
            parts.push(fill(&line, &[("{title}", title)]));
        }
        parts
            .into_iter()
            .reduce(|all, part| joined(&all, &part))
            .unwrap_or_default()
    }

    /// What today still brings, for a user who asks: `day` and what rings.
    pub fn says_day_ahead(&mut self, day: &DayAhead, now: &ZonedDateTime) -> String {
        let language = self.language;
        let rings: Vec<String> = self
            .state
            .alarms
            .iter()
            .filter(|alarm| {
                crate::dates::local(alarm.at_ms, now.time_zone())
                    .is_some_and(|at| at.date() == now.date())
            })
            .take(MOST_NAMED)
            .map(|alarm| {
                let when = alarm.when(now, language);
                if alarm.text.is_empty() {
                    when
                } else {
                    format!("{when} ({})", alarm.text)
                }
            })
            .collect();
        let mut line = self.looks_ahead(day);
        if let Some(plan) = self.says_plan(Now::at(now).day) {
            line = joined(&line, &plan);
        }
        if rings.is_empty() {
            return line;
        }
        let alarms = self.words(Topic::DayAlarms);
        joined(&line, &fill(&alarms, &[("{list}", &rings.join(", "))]))
    }

    /// How the day was so far, for a user who asks. `appointments`: those of
    /// today that are over, as it says them.
    pub fn says_day_back(&mut self, appointments: &[String], now: Now) -> String {
        if let Some(page) = self.state.journal.page(now.day).map(str::to_owned) {
            return fill(&self.words(Topic::DayBackDiary), &[("{list}", &page)]);
        }
        let mut parts = Vec::new();
        if !appointments.is_empty() {
            let line = self.words(Topic::DayBackAppointments);
            parts.push(fill(&line, &[("{list}", &appointments.join(", "))]));
        }
        for (what, topic) in [
            (First::Task, Topic::DayBackDone),
            (First::Worked, Topic::DayBackWork),
        ] {
            let count = self.state.journal.count(what, now.day);
            if count > 0 {
                parts.push(fill(&self.words(topic), &[("{n}", &count.to_string())]));
            }
        }
        parts.extend(self.did_today(now, MOST_DEEDS));
        parts
            .into_iter()
            .reduce(|all, part| joined(&all, &part))
            .unwrap_or_else(|| self.words(Topic::DayBackQuiet))
    }

    /// Asks in the evening how the day was, once, half an hour before it
    /// writes its diary. `quiet_from`: minute at which its quiet hours begin.
    pub fn take_evening(&mut self, now: Now, quiet_from: u16) -> Option<Reaction> {
        let is_time = self.state.journal.is_before_writing(now, quiet_from);
        if !is_time
            || self.discreet
            || self.state.evening.asked == Some(now.day)
            || !self.user_present(now)
            || self.is_asleep()
            || self.has_closed(now)
        {
            return None;
        }
        self.state.evening.asked = Some(now.day);
        self.evening_ms = Some(now.ms);
        self.dirty = true;
        let line = self.words(Topic::EveningAsk);
        Some(says(Expression::Happy, None, line))
    }

    /// It has just asked how the day was.
    #[must_use]
    pub fn waits_for_evening(&self, now: Now) -> bool {
        self.evening_ms
            .is_some_and(|at| (0..EVENING_MS).contains(&(now.ms - at)))
    }

    /// The user does not want to tell anything.
    pub fn no_evening(&mut self) -> String {
        self.evening_ms = None;
        self.words(Topic::AskDeclined)
    }

    /// What the user told about the day; it goes into the diary.
    pub fn hears_evening(&mut self, now: Now, text: &str) -> String {
        self.evening_ms = None;
        let told: String = clean(text).chars().take(EVENING_CHARS).collect();
        self.state.evening.told = Some((now.day, told));
        self.first(now, First::Talked);
        self.dirty = true;
        self.words(Topic::EveningThanks)
    }

    /// The user's words about `day`, for its page in the diary.
    #[must_use]
    pub fn told_about(&self, day: Date) -> Option<&str> {
        let (then, words) = self.state.evening.told.as_ref()?;
        (*then == day).then_some(words)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CompanionState, needs::Temperament};
    use super::*;
    use crate::dates::moment;

    fn at(hour: u32, minute: u32) -> Now {
        let time = moment(3, 2, hour, minute);
        Now::at(&time)
    }

    fn companion() -> Companion {
        let mut c = Companion::new(CompanionState::default(), Temperament::Curious, 7, at(9, 0));
        c.user_active(at(9, 0));
        c
    }

    #[test]
    fn a_pomodoro_has_a_goal_a_question_and_a_celebration() {
        let mut c = companion();
        assert!(c.start_pomodoro_for(at(9, 0), "").contains("Ziel"));
        let line = c.start_pomodoro_for(at(9, 1), "Steuer");
        assert!(line.contains("Steuer"), "{line}");
        c.add_task("Steuer");
        assert_eq!(c.take_check_in(at(9, 10)), None, "works");
        assert!(c.take_pomodoro(at(9, 25)).is_some());
        assert_eq!(c.take_check_in(at(9, 25)), None, "the break only began");
        assert!(!c.waits_for_goal(at(9, 26)));
        let line = c.take_check_in(at(9, 26)).and_then(|r| r.line);
        assert!(line.expect("asks").contains("Steuer"));
        assert_eq!(c.take_check_in(at(9, 27)), None, "once");
        assert!(c.waits_for_goal(at(9, 27)));
        let joy = c.reach_goal(at(9, 27)).expect("reached");
        assert_eq!(joy.stimulus, Some(Stimulus::TaskSucceeded));
        assert_eq!(c.state().tasks.iter().count(), 0, "ticked off as well");
        assert_eq!(c.reach_goal(at(9, 27)), None);
        // The next break has its own question.
        c.take_pomodoro(at(9, 30));
        c.take_pomodoro(at(9, 55));
        assert!(c.take_check_in(at(9, 56)).is_some());
    }

    #[test]
    fn asks_in_the_evening_once_and_keeps_the_answer() {
        let mut c = companion();
        assert_eq!(c.take_evening(at(12, 0), 22 * 60), None);
        c.user_active(at(20, 5));
        assert!(c.take_evening(at(20, 5), 22 * 60).is_some());
        assert_eq!(c.take_evening(at(20, 6), 22 * 60), None);
        assert!(c.waits_for_evening(at(20, 6)));
        // The page waits for the answer.
        assert_eq!(c.journal_due(at(20, 6), 22 * 60), None);
        c.hears_evening(at(20, 7), "Ich war mit Eva im Zoo.");
        assert!(!c.waits_for_evening(at(20, 7)));
        let day = at(20, 7).day;
        assert_eq!(c.told_about(day), Some("Ich war mit Eva im Zoo."));
        let notes = c.journal_due(at(20, 40), 22 * 60).expect("worth a page");
        assert_eq!(notes.day, day);
        c.write_page(day, "Ein Tag im Zoo.");
        assert_eq!(c.told_about(day), None, "it is in the diary now");
    }

    #[test]
    fn keeps_to_itself_what_is_private_while_others_watch() {
        let mut c = companion();
        c.set_discreet(true);
        c.withhold("Tabletten nehmen".to_owned());
        assert_eq!(c.take_withheld(), None);
        assert_eq!(c.take_evening(at(20, 5), 22 * 60), None);
        c.set_discreet(false);
        let line = c.take_withheld().and_then(|r| r.line).expect("tells");
        assert!(line.contains("Tabletten nehmen"));
        assert_eq!(c.take_withheld(), None);
    }
}

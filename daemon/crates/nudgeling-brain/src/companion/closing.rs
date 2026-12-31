//! The end of the user's working day: it goes through what is still open and
//! asks what comes first tomorrow. In the first greeting of the next day it
//! reminds the user of that.

use jiff::civil::Date;
use nudgeling_protocol::Expression;
use serde::{Deserialize, Serialize};

use super::alarms::clean;
use super::diary::joined;
use super::lines::{Topic, fill};
use super::progress::First;
use super::{Companion, Now, Reaction};

/// So long after the hour the user chose it still asks.
const WINDOW_MIN: u16 = 3 * 60;
/// So long it waits for an answer.
const ANSWER_MS: i64 = 5 * 60_000;
/// So long after this it does not ask how the day was.
const APART_MS: i64 = 15 * 60_000;
/// It reads out so many tasks.
const MOST_NAMED: usize = 3;
/// Longest plan, in characters.
const PLAN_CHARS: usize = 140;
/// After so many days a plan is forgotten.
const PLAN_DAYS: i64 = 14;

/// What it knows of the end of the day.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Closing {
    /// The last day it asked by itself.
    pub asked: Option<Date>,
    /// What the user wants to do first.
    pub plan: Option<Plan>,
}

/// What comes first the next time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// The day the user said so.
    pub made: Date,
    /// In the user's words, or those of the task.
    pub text: String,
    /// Number of the task on the list, if it is one.
    #[serde(default)]
    pub task: Option<u32>,
}

impl Companion {
    /// Ends the user's day at minute `at` (0 = never), once a day.
    pub fn take_closing(&mut self, now: Now, at: u16) -> Option<Reaction> {
        let is_time = at > 0 && (at..at.saturating_add(WINDOW_MIN)).contains(&now.minute);
        if !is_time
            || self.discreet
            || self.state.closing.asked == Some(now.day)
            || !self.user_present(now)
            || self.is_asleep()
            || self.waits_for_evening(now)
        {
            return None;
        }
        self.state.closing.asked = Some(now.day);
        let line = self.closes_day(now);
        Some(Reaction {
            face: Some((Expression::Happy, 4000)),
            line: Some(line),
            ..Reaction::default()
        })
    }

    /// Goes through what is open and asks what comes first tomorrow.
    pub fn closes_day(&mut self, now: Now) -> String {
        self.closing_ms = Some(now.ms);
        self.dirty = true;
        let mut line = self.words(Topic::ClosingTime);
        let done = self.state.journal.count(First::Task, now.day);
        if done > 0 {
            let count = fill(
                &self.words(Topic::DayBackDone),
                &[("{n}", &done.to_string())],
            );
            line = joined(&line, &count);
        }
        let open = self.state.tasks.iter().len();
        if open > 0 {
            let names: Vec<&str> = self
                .state
                .tasks
                .iter()
                .take(MOST_NAMED)
                .map(|task| task.text.as_str())
                .collect();
            let mut list = names.join(", ");
            if open > MOST_NAMED {
                list.push_str(&format!(" (+{})", open - MOST_NAMED));
            }
            let tasks = fill(&self.words(Topic::DayTasks), &[("{list}", &list)]);
            line = joined(&line, &tasks);
        }
        joined(&line, &self.words(Topic::ClosingAsk))
    }

    /// It has just asked what comes first tomorrow.
    #[must_use]
    pub fn waits_for_plan(&self, now: Now) -> bool {
        self.closing_ms
            .is_some_and(|at| (0..ANSWER_MS).contains(&(now.ms - at)))
    }

    /// The day has just ended with a question; another one can wait.
    pub(super) fn has_closed(&self, now: Now) -> bool {
        self.closing_ms
            .is_some_and(|at| (0..APART_MS).contains(&(now.ms - at)))
    }

    /// The user has no plan for tomorrow.
    pub fn no_plan(&mut self) -> String {
        // Answered: what is said next is no plan.
        self.closing_ms = None;
        self.words(Topic::ClosingNone)
    }

    /// What the user wants to do first tomorrow.
    pub fn hears_plan(&mut self, now: Now, text: &str) -> String {
        self.closing_ms = None;
        let said: String = clean(text).chars().take(PLAN_CHARS).collect();
        let task = self.state.tasks.meant(&said).cloned();
        let plan = Plan {
            made: now.day,
            text: task.as_ref().map_or(said, |task| task.text.clone()),
            task: task.map(|task| task.id),
        };
        let line = fill(&self.words(Topic::ClosingPlan), &[("{goal}", &plan.text)]);
        self.state.closing.plan = Some(plan);
        self.dirty = true;
        line
    }

    /// What the user wanted to do first today, unless it is done.
    #[must_use]
    pub fn plan_for(&self, today: Date) -> Option<&str> {
        let plan = self.state.closing.plan.as_ref()?;
        let days = crate::dates::days_since(today, plan.made);
        let is_open = plan
            .task
            .is_none_or(|id| self.state.tasks.iter().any(|task| task.id == id));
        ((1..=PLAN_DAYS).contains(&days) && is_open).then_some(&plan.text)
    }

    /// Reminds the user of that.
    pub(super) fn says_plan(&mut self, today: Date) -> Option<String> {
        let plan = self.plan_for(today)?.to_owned();
        Some(fill(&self.words(Topic::DayPlan), &[("{goal}", &plan)]))
    }
}

/// `text` says that there is nothing planned.
#[must_use]
pub fn is_nothing(text: &str) -> bool {
    const NOTHING: &[&str] = &[
        "nichts",
        "gar nichts",
        "nichts besonderes",
        "keine ahnung",
        "weiß nicht",
        "weiß ich nicht",
        "weiß ich noch nicht",
        "mal sehen",
        "nothing",
        "nothing special",
        "no idea",
        "i don't know",
        "don't know yet",
        "we'll see",
        "rien",
        "je ne sais pas",
        "nada",
        "no sé",
        "no lo sé",
        "niente",
        "non lo so",
        "não sei",
        "ничего",
        "не знаю",
        "没有",
        "不知道",
        "ない",
        "わからない",
        "없어",
        "몰라",
    ];
    let text = text.to_lowercase().replace('’', "'");
    let text = text.trim_matches(|c: char| !c.is_alphanumeric());
    NOTHING.contains(&text)
}

#[cfg(test)]
mod tests {
    use super::super::hello::News;
    use super::super::{CompanionState, needs::Temperament};
    use super::*;
    use crate::dates::moment;

    const FIVE: u16 = 17 * 60;

    fn at(day: u32, hour: u32, minute: u32) -> Now {
        Now::at(&moment(3, day, hour, minute))
    }

    fn companion(state: CompanionState, now: Now) -> Companion {
        let mut c = Companion::new(state, Temperament::Curious, 7, now);
        c.user_active(now);
        c
    }

    /// Asked on the second of March, with two tasks.
    fn asked() -> Companion {
        let mut c = companion(CompanionState::default(), at(2, 17, 5));
        c.add_task("Steuer machen");
        c.add_task("Milch kaufen");
        let line = c.take_closing(at(2, 17, 5), FIVE).and_then(|r| r.line);
        let line = line.expect("asks");
        assert!(line.contains("Steuer machen, Milch kaufen"), "{line}");
        assert!(line.ends_with('?'), "{line}");
        c
    }

    #[test]
    fn asks_once_a_day_at_the_chosen_hour() {
        let mut c = asked();
        assert_eq!(c.take_closing(at(2, 17, 6), FIVE), None, "once");
        assert!(c.waits_for_plan(at(2, 17, 6)) && !c.waits_for_plan(at(2, 17, 20)));
        for (hour, setting) in [(16, FIVE), (17, 0), (21, FIVE)] {
            let mut c = companion(CompanionState::default(), at(2, hour, 5));
            assert_eq!(c.take_closing(at(2, hour, 5), setting), None, "{hour}");
        }
        let mut c = companion(CompanionState::default(), at(2, 17, 5));
        c.set_discreet(true);
        assert_eq!(c.take_closing(at(2, 17, 5), FIVE), None);
    }

    #[test]
    fn does_not_ask_about_the_day_right_after() {
        let mut c = companion(CompanionState::default(), at(2, 20, 5));
        assert!(c.take_closing(at(2, 20, 5), 20 * 60).is_some());
        c.user_active(at(2, 20, 12));
        assert_eq!(c.take_evening(at(2, 20, 12), 22 * 60), None);
        c.user_active(at(2, 20, 25));
        assert!(c.take_evening(at(2, 20, 25), 22 * 60).is_some());
    }

    #[test]
    fn reminds_the_next_morning_of_what_comes_first() {
        let mut c = asked();
        let line = c.hears_plan(at(2, 17, 6), "Zuerst die Steuer.");
        assert!(line.contains("Steuer machen"), "{line}");
        assert!(!c.waits_for_plan(at(2, 17, 6)));
        assert_eq!(c.plan_for(at(2, 17, 6).day), None, "not today");
        let greets = |state: &CompanionState, now: Now| {
            let mut c = companion(state.clone(), now);
            let line = c.take_greeting(now, &News::default());
            line.and_then(|r| r.line).expect("greets")
        };
        let state = c.state().clone();
        assert!(greets(&state, at(3, 9, 0)).contains("Steuer machen"));
        assert!(!greets(&state, at(25, 9, 0)).contains("Steuer"), "too old");
        // Done meanwhile.
        c.finish_task_called(at(2, 18, 0), "Steuer");
        assert!(!greets(c.state(), at(3, 9, 0)).contains("Steuer"));
    }

    #[test]
    fn a_plan_need_not_be_on_the_list() {
        let mut c = asked();
        c.hears_plan(at(2, 17, 6), "Oma anrufen");
        assert_eq!(c.plan_for(at(3, 9, 0).day), Some("Oma anrufen"));
        c.forget_user(None);
        assert_eq!(c.plan_for(at(3, 9, 0).day), None);
        assert!(is_nothing("Nichts.") && is_nothing("Keine Ahnung!") && is_nothing("I don’t know"));
        assert!(!is_nothing("Nichts vergessen"));
    }
}

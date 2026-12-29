//! The user's alarms and timers, and the pomodoro.

use jiff::ZonedDateTime;
use jiff::civil::{Date, Time};
use nudgeling_protocol::{Language, UiLanguage};
use serde::{Deserialize, Serialize};

use crate::dates;

use super::lines::{self, Lines};
use super::recurrence::{self, Habit, Repeat, next_at};

/// Most alarms at once.
pub const MAX_ALARMS: usize = 20;
/// Longest text in characters.
pub const TEXT_MAX: usize = 120;
/// Longest timer: beyond a day a time of day is meant.
const MAX_MINUTES: u32 = 24 * 60;
const MAX_SECONDS: u32 = MAX_MINUTES * 60;
/// So close to its end a timer is told in seconds.
const IN_SECONDS_MS: i64 = 100_000;
const MIN_MS: i64 = 60_000;
/// Rung later than this it says when it was meant for.
const LATE_MS: i64 = 2 * MIN_MS;
const WORK_MIN: i64 = 25;
const BREAK_MIN: i64 = 5;

/// Why an alarm was not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AlarmError {
    /// The list is full.
    #[error("there are already {MAX_ALARMS} alarms")]
    Full,
    /// Timer length out of range.
    #[error("a timer runs 1 second to {MAX_MINUTES} minutes")]
    Duration,
    /// Not a time of day.
    #[error("not a time of day")]
    Clock,
    /// Too often or too rarely.
    #[error("a reminder repeats every {least} to {most} minutes", least = recurrence::LEAST_MINUTES, most = recurrence::MOST_MINUTES)]
    Repeat,
}

/// A local time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockTime {
    /// `0..24`
    pub hour: u32,
    /// `0..60`
    pub minute: u32,
}

impl ClockTime {
    /// Reads `7:30`, `7.30`, `0730` or `7`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (hour, minute) = match text.split_once([':', '.']) {
            Some((h, m)) if m.len() == 2 => (h, m),
            Some(_) => return None,
            None if text.len() == 4 && text.is_ascii() => text.split_at(2),
            None => (text, "0"),
        };
        if hour.is_empty() || hour.len() > 2 {
            return None;
        }
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if !digits(hour) || !digits(minute) {
            return None;
        }
        let clock = Self {
            hour: hour.parse().ok()?,
            minute: minute.parse().ok()?,
        };
        clock.time().map(|_| clock)
    }

    pub(super) fn time(self) -> Option<Time> {
        dates::time(self.hour, self.minute)
    }
}

/// Reads a duration in seconds: `30s`, `90 sec`, or what [`parse_minutes`]
/// reads.
#[must_use]
pub fn parse_seconds(text: &str) -> Option<u32> {
    let lower = text.trim().to_lowercase();
    let seconds = ["sek", "sec", "s"]
        .iter()
        .find_map(|unit| lower.strip_suffix(unit));
    match seconds {
        Some(number) => (number.trim().parse().ok()).filter(|s| (1..=MAX_SECONDS).contains(s)),
        None => parse_minutes(text).map(|minutes| minutes * 60),
    }
}

/// Reads a duration in minutes: `25`, `90m`, `1:30`, `2h`, `1,5h`.
#[must_use]
pub fn parse_minutes(text: &str) -> Option<u32> {
    let text = text.trim().to_lowercase().replace(',', ".");
    let minutes = if let Some((h, m)) = text.split_once(':') {
        if m.len() != 2 {
            return None;
        }
        let minutes = m.parse::<u32>().ok().filter(|m| *m < 60)?;
        h.parse::<u32>()
            .ok()?
            .checked_mul(60)?
            .checked_add(minutes)?
    } else if let Some(hours) = text.strip_suffix("std").or_else(|| text.strip_suffix('h')) {
        let hours: f32 = hours.trim().parse().ok()?;
        if !(0.0..=24.0).contains(&hours) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let minutes = (hours * 60.0).round() as u32;
        minutes
    } else {
        text.trim_end_matches("min")
            .trim_end_matches('m')
            .trim()
            .parse()
            .ok()?
    };
    (1..=MAX_MINUTES).contains(&minutes).then_some(minutes)
}

/// What the user asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmWish {
    /// After a while.
    In {
        /// Seconds from now.
        seconds: u32,
    },
    /// At a time of day.
    At {
        /// Local time.
        clock: ClockTime,
        /// Once, or on which days.
        repeat: Repeat,
    },
    /// Again and again.
    Every {
        /// Minutes in between.
        minutes: u32,
    },
}

impl AlarmWish {
    /// After so many minutes.
    #[must_use]
    pub const fn in_minutes(minutes: u32) -> Self {
        Self::In {
            seconds: minutes.saturating_mul(60),
        }
    }
}

/// One alarm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored", into = "Stored")]
pub struct Alarm {
    /// Small number the user can name.
    pub id: u32,
    /// When it rings next (ms since the epoch).
    pub at_ms: i64,
    /// Set for a time of day, `None` for a timer.
    pub clock: Option<ClockTime>,
    /// Whether and when it rings again.
    pub repeat: Repeat,
    /// What to say, may be empty.
    pub text: String,
}

/// An alarm in the file. Before there was `repeat` an alarm was daily or not;
/// versions of that time still need `daily`.
#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    id: u32,
    at_ms: i64,
    clock: Option<ClockTime>,
    daily: bool,
    #[serde(default)]
    repeat: Repeat,
    text: String,
}

impl From<Stored> for Alarm {
    fn from(stored: Stored) -> Self {
        Self {
            id: stored.id,
            at_ms: stored.at_ms,
            clock: stored.clock,
            repeat: if stored.daily {
                Repeat::Daily
            } else {
                stored.repeat
            },
            text: stored.text,
        }
    }
}

impl From<Alarm> for Stored {
    fn from(alarm: Alarm) -> Self {
        Self {
            id: alarm.id,
            at_ms: alarm.at_ms,
            clock: alarm.clock,
            daily: alarm.repeat == Repeat::Daily,
            repeat: alarm.repeat,
            text: alarm.text,
        }
    }
}

/// `"heute um 07:30"`, `"morgen um 07:30"`, `"am 3.5. um 07:30"`.
pub(super) fn when(at_ms: i64, now: &ZonedDateTime, lines: &Lines) -> String {
    let Some(at) = dates::local(at_ms, now.time_zone()) else {
        return lines.sometime.clone();
    };
    let line = match dates::days_since(at.date(), now.date()) {
        -1 => &lines.yesterday,
        0 => &lines.today,
        1 => &lines.tomorrow,
        _ => &lines.on_day,
    };
    lines::fill(
        line,
        &[
            ("{day}", &at.day().to_string()),
            ("{month}", &at.month().to_string()),
            ("{time}", &format!("{:02}:{:02}", at.hour(), at.minute())),
        ],
    )
}

impl Alarm {
    /// When it rings, as the figure says it.
    #[must_use]
    pub fn when(&self, now: &ZonedDateTime, language: Language) -> String {
        let lines = lines::of(language);
        let left = self.at_ms - now.timestamp().as_millisecond();
        if self.is_timer() && (1..IN_SECONDS_MS).contains(&left) {
            let seconds = (left + 999) / 1000;
            return lines::fill(&lines.in_seconds, &[("{n}", &seconds.to_string())]);
        }
        when(self.at_ms, now, lines)
    }

    /// It runs from when it was set, once.
    fn is_timer(&self) -> bool {
        self.clock.is_none() && self.repeat == Repeat::Once
    }

    /// How long a timer still runs, exactly: nobody should have to guess.
    fn time_left(&self, now: &ZonedDateTime, language: UiLanguage) -> Option<String> {
        let left = self.at_ms - now.timestamp().as_millisecond();
        if !self.is_timer() || left <= 0 {
            return None;
        }
        let seconds = (left + 999) / 1000;
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let parts: Vec<String> = [
            (hours, language.pick("Std.", "h", "小时")),
            (minutes, language.pick("min", "min", "分")),
            (seconds, language.pick("s", "s", "秒")),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, unit)| format!("{count} {unit}"))
        .collect();
        Some(match language {
            UiLanguage::De => format!("läuft noch {}", parts.join(" ")),
            UiLanguage::En => format!("{} left", parts.join(" ")),
            UiLanguage::Zh => format!("还剩 {}", parts.join(" ")),
        })
    }

    /// Short description for lists and the language model, with the time that is
    /// left of a timer.
    #[must_use]
    pub fn describe(&self, now: &ZonedDateTime, language: UiLanguage) -> String {
        let number = language.pick("Nr.", "No.", "编号");
        let summary = self.summary(now, language);
        match self.time_left(now, language) {
            Some(left) => format!("{number} {}, {summary}, {left}", self.id),
            None => format!("{number} {}, {summary}", self.id),
        }
    }

    /// The same without its number.
    #[must_use]
    pub fn summary(&self, now: &ZonedDateTime, language: UiLanguage) -> String {
        let lines = lines::of(language.spoken());
        let mut out = when(self.at_ms, now, lines);
        let repeat = self.repeat.words(lines);
        if !repeat.is_empty() {
            out.push_str(&format!(", {repeat}"));
        }
        if !self.text.is_empty() {
            out.push_str(&format!(", „{}“", self.text));
        }
        out
    }

    /// What it does along when this rings: only what comes back is a habit.
    #[must_use]
    pub fn habit(&self) -> Option<Habit> {
        (self.repeat != Repeat::Once)
            .then(|| Habit::of(&self.text))
            .flatten()
    }

    /// What is said when it rings.
    #[must_use]
    pub fn words(&self, now: &ZonedDateTime, language: Language) -> String {
        let lines = lines::of(language);
        let text = match (self.text.as_str(), self.clock) {
            ("", Some(c)) => {
                let time = format!("{:02}:{:02}", c.hour, c.minute);
                lines::fill(&lines.clock, &[("{time}", &time)])
            }
            ("", None) => lines.time_is_up.clone(),
            (text, _) => text.to_owned(),
        };
        if now.timestamp().as_millisecond() - self.at_ms <= LATE_MS {
            return text;
        }
        let what = if self.text.is_empty() {
            &lines.your_alarm
        } else {
            &self.text
        };
        // The user's text goes in last: it may look like a place.
        lines::fill(
            &lines.late,
            &[("{when}", &when(self.at_ms, now, lines)), ("{what}", what)],
        )
    }
}

/// One line that is safe to show and speak.
pub(super) fn clean(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|c| !"[]*_\\`~<>".contains(*c))
        .collect();
    let line = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = line.chars().take(TEXT_MAX).collect();
    short.trim().to_owned()
}

/// `clock` on `date` in the zone of `now`; a time skipped by a clock change
/// rings an hour later, one that comes twice rings the first time.
pub(super) fn on_date(date: Date, clock: Time, now: &ZonedDateTime) -> Option<i64> {
    let local = date.to_datetime(clock);
    let at = now.time_zone().to_zoned_datetime(local).ok()?;
    Some(at.timestamp().as_millisecond())
}

/// Alarms, soonest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct AlarmList(Vec<Alarm>);

impl AlarmList {
    /// Soonest first.
    pub fn iter(&self) -> impl Iterator<Item = &Alarm> {
        self.0.iter()
    }

    fn insert(&mut self, alarm: Alarm) {
        self.0.push(alarm);
        self.0.sort_by_key(|a| (a.at_ms, a.id));
    }

    /// Smallest free number.
    fn free_id(&self) -> u32 {
        (1..)
            .find(|id| self.0.iter().all(|a| a.id != *id))
            .unwrap_or(u32::MAX)
    }

    /// Adds an alarm.
    ///
    /// # Errors
    /// [`AlarmError`] if the list is full or the time makes no sense.
    pub fn add(
        &mut self,
        wish: AlarmWish,
        text: &str,
        now: &ZonedDateTime,
    ) -> Result<Alarm, AlarmError> {
        if self.0.len() >= MAX_ALARMS {
            return Err(AlarmError::Full);
        }
        let (at_ms, clock, repeat) = match wish {
            AlarmWish::In { seconds } if (1..=MAX_SECONDS).contains(&seconds) => (
                now.timestamp().as_millisecond() + i64::from(seconds) * 1000,
                None,
                Repeat::Once,
            ),
            AlarmWish::In { .. } => return Err(AlarmError::Duration),
            AlarmWish::At { clock, repeat } => (
                next_at(clock, repeat, now).ok_or(AlarmError::Clock)?,
                Some(clock),
                repeat,
            ),
            AlarmWish::Every { minutes }
                if (recurrence::LEAST_MINUTES..=recurrence::MOST_MINUTES).contains(&minutes) =>
            {
                (
                    now.timestamp().as_millisecond() + i64::from(minutes) * MIN_MS,
                    None,
                    Repeat::Every(minutes),
                )
            }
            AlarmWish::Every { .. } => return Err(AlarmError::Repeat),
        };
        let alarm = Alarm {
            id: self.free_id(),
            at_ms,
            clock,
            repeat,
            text: clean(text),
        };
        self.insert(alarm.clone());
        Ok(alarm)
    }

    /// Removes one; `false` if there is no such id.
    pub fn cancel(&mut self, id: u32) -> bool {
        let before = self.0.len();
        self.0.retain(|a| a.id != id);
        self.0.len() < before
    }

    /// Takes the first due alarm. One that repeats moves on to its next time
    /// and rings once, however many days have passed. What comes back every
    /// few hours is silent while it is `quiet`, and nobody needs a late one.
    pub fn take_due(&mut self, now: &ZonedDateTime, quiet: bool) -> Option<Alarm> {
        let now_ms = now.timestamp().as_millisecond();
        while self.0.first()?.at_ms <= now_ms {
            let due = self.0.remove(0);
            let next = match (due.repeat, due.clock) {
                (Repeat::Once, _) => None,
                (Repeat::Every(minutes), _) => {
                    let pause = i64::from(minutes.max(1)) * MIN_MS;
                    // After a long gap it counts from now.
                    Some(due.at_ms + pause)
                        .filter(|at| *at > now_ms)
                        .or(Some(now_ms + pause))
                }
                (repeat, clock) => clock.and_then(|clock| next_at(clock, repeat, now)),
            };
            if let Some(at_ms) = next {
                self.insert(Alarm {
                    at_ms,
                    ..due.clone()
                });
            }
            let is_frequent = matches!(due.repeat, Repeat::Every(_));
            if !(is_frequent && (quiet || now_ms - due.at_ms > LATE_MS)) {
                return Some(due);
            }
        }
        None
    }

    /// Rings `alarm` again as a one-off with its old time.
    pub fn put_back(&mut self, mut alarm: Alarm) {
        if matches!(alarm.repeat, Repeat::Every(_)) {
            // The next one comes soon enough.
            return;
        }
        alarm.repeat = Repeat::Once;
        if self.0.iter().any(|a| a.id == alarm.id) {
            alarm.id = self.free_id();
        }
        self.insert(alarm);
    }
}

/// Phase of a pomodoro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// 25 minutes.
    Work,
    /// 5 minutes.
    Break,
}

/// Running pomodoro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pomodoro {
    /// Current phase.
    pub phase: Phase,
    /// Its end (ms since the epoch).
    pub ends_ms: i64,
    /// What the user wants to get done, may be empty.
    #[serde(default)]
    pub goal: String,
    /// When it asked in this break how it goes (ms since the epoch).
    #[serde(default)]
    pub checked_ms: Option<i64>,
}

impl Pomodoro {
    /// Starts with a work phase.
    #[must_use]
    pub const fn start(now_ms: i64) -> Self {
        Self {
            phase: Phase::Work,
            ends_ms: now_ms + WORK_MIN * MIN_MS,
            goal: String::new(),
            checked_ms: None,
        }
    }

    /// Beginning of the current phase (ms since the epoch).
    #[must_use]
    pub const fn began_ms(&self) -> i64 {
        let minutes = match self.phase {
            Phase::Work => WORK_MIN,
            Phase::Break => BREAK_MIN,
        };
        self.ends_ms - minutes * MIN_MS
    }

    /// The phase that just ended, if any. After a long gap the next one starts
    /// from now, not from the past.
    pub fn advance(&mut self, now_ms: i64) -> Option<Phase> {
        if now_ms < self.ends_ms {
            return None;
        }
        let finished = self.phase;
        let (next, minutes) = match finished {
            Phase::Work => (Phase::Break, BREAK_MIN),
            Phase::Break => (Phase::Work, WORK_MIN),
        };
        self.phase = next;
        self.ends_ms = now_ms + minutes * MIN_MS;
        self.checked_ms = None;
        Some(finished)
    }

    /// Minutes left, at least 1.
    #[must_use]
    pub fn minutes_left(&self, now_ms: i64) -> i64 {
        ((self.ends_ms - now_ms + MIN_MS - 1) / MIN_MS).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::moment;
    use jiff::ToSpan as _;

    fn time(day: u32, hour: u32, minute: u32) -> ZonedDateTime {
        moment(5, day, hour, minute)
    }

    fn at(clock: &str, daily: bool) -> AlarmWish {
        AlarmWish::At {
            clock: ClockTime::parse(clock).expect("clock"),
            repeat: if daily { Repeat::Daily } else { Repeat::Once },
        }
    }

    #[test]
    fn parses_durations() {
        for (text, minutes) in [
            ("25", 25),
            ("90m", 90),
            ("90 min", 90),
            ("1:30", 90),
            ("2h", 120),
            ("1,5h", 90),
            ("1440", 1440),
        ] {
            assert_eq!(parse_minutes(text), Some(minutes), "{text}");
        }
        for text in ["", "0", "1441", "1:75", "abc", "-5", "99h", "99999999:00"] {
            assert_eq!(parse_minutes(text), None, "{text}");
        }
    }

    #[test]
    fn timers_run_for_seconds() {
        for (text, seconds) in [("10s", 10), ("90 sek", 90), ("5", 300), ("2h", 7200)] {
            assert_eq!(parse_seconds(text), Some(seconds), "{text}");
        }
        for text in ["0s", "s", "-3s", "86401s", "abc"] {
            assert_eq!(parse_seconds(text), None, "{text}");
        }
        let now = time(3, 8, 0);
        let later = |seconds: i64| &now + seconds.seconds();
        let mut list = AlarmList::default();
        let timer = list
            .add(AlarmWish::In { seconds: 10 }, "", &now)
            .expect("add");
        assert_eq!(timer.when(&now, Language::De), "in 10 Sekunden");
        assert_eq!(timer.when(&later(4), Language::En), "in 6 seconds");
        assert!(list.take_due(&later(9), false).is_none());
        assert_eq!(list.take_due(&later(10), false), Some(timer));
        // What is left is told, not guessed.
        let timer = list.add(AlarmWish::in_minutes(65), "", &now).expect("add");
        assert_eq!(timer.when(&now, Language::De), "heute um 09:05");
        assert_eq!(
            timer.describe(&later(30), UiLanguage::De),
            "Nr. 1, heute um 09:05, läuft noch 1 Std. 4 min 30 s"
        );
        assert_eq!(
            timer.describe(&later(3600), UiLanguage::En),
            "No. 1, today at 09:05, 5 min left"
        );
    }

    #[test]
    fn parses_clock_times() {
        for (text, hour, minute) in [
            ("7:30", 7, 30),
            ("7.30", 7, 30),
            ("0730", 7, 30),
            ("7", 7, 0),
            ("23:59", 23, 59),
        ] {
            assert_eq!(
                ClockTime::parse(text),
                Some(ClockTime { hour, minute }),
                "{text}"
            );
        }
        for text in ["", "24:00", "7:60", "7:3", "+7:30", "abc", "12345", "ä1b"] {
            assert_eq!(ClockTime::parse(text), None, "{text}");
        }
    }

    #[test]
    fn clock_alarms_ring_today_or_tomorrow() {
        let now = time(3, 8, 0);
        let mut list = AlarmList::default();
        let today = list.add(at("9:15", false), "", &now).expect("add");
        assert_eq!(today.at_ms, time(3, 9, 15).timestamp().as_millisecond());
        let tomorrow = list.add(at("8:00", false), "", &now).expect("add");
        assert_eq!(tomorrow.at_ms, time(4, 8, 0).timestamp().as_millisecond());
        assert_eq!(
            tomorrow.describe(&now, UiLanguage::De),
            "Nr. 2, morgen um 08:00"
        );
        assert_eq!(
            tomorrow.describe(&now, UiLanguage::En),
            "No. 2, tomorrow at 08:00"
        );
    }

    #[test]
    fn a_clock_change_costs_no_alarm() {
        let zone = jiff::tz::TimeZone::get("Europe/Berlin").expect("zone");
        let rings = |month, day, before| {
            let date = dates::date(2026, month, day).expect("day");
            let now = moment(month, before, 12, 0).with_time_zone(zone.clone());
            on_date(date, dates::time(2, 30).expect("time"), &now)
        };
        // In March there is no half past two, in October there are two.
        let spring = moment(3, 29, 2, 30).timestamp().as_millisecond();
        assert_eq!(rings(3, 29, 28), Some(spring), "03:30 summer time");
        let autumn = moment(10, 25, 1, 30).timestamp().as_millisecond();
        assert_eq!(rings(10, 25, 24), Some(autumn), "the first one");
    }

    #[test]
    fn due_alarms_come_one_by_one() {
        let now = time(3, 8, 0);
        let mut list = AlarmList::default();
        list.add(AlarmWish::in_minutes(10), "b", &now).expect("add");
        list.add(AlarmWish::in_minutes(5), "a", &now).expect("add");
        assert_eq!(list.take_due(&now, false), None);
        let later = time(3, 8, 11);
        assert_eq!(
            list.take_due(&later, false).map(|a| a.text),
            Some("a".into())
        );
        assert_eq!(
            list.take_due(&later, false).map(|a| a.text),
            Some("b".into())
        );
        assert_eq!(list.take_due(&later, false), None);
    }

    #[test]
    fn daily_alarms_ring_once_after_days_off() {
        let mut list = AlarmList::default();
        list.add(at("7:00", true), "", &time(3, 8, 0)).expect("add");
        let now = time(9, 12, 0);
        let due = list.take_due(&now, false).expect("due");
        assert_eq!(
            due.words(&now, Language::De),
            "Etwas verspätet, eigentlich am 4.5. um 07:00: dein Wecker"
        );
        assert_eq!(
            due.words(&now, Language::Ja),
            "ちょっと遅くなったけど、5月4日の07:00の予定だったよ。アラーム"
        );
        assert_eq!(list.take_due(&now, false), None);
        assert_eq!(
            list.iter().next().map(|a| a.at_ms),
            Some(time(10, 7, 0).timestamp().as_millisecond())
        );
        // Nobody heard it: once more, without a second daily one.
        list.put_back(due);
        assert_eq!(list.iter().filter(|a| a.repeat == Repeat::Daily).count(), 1);
        assert!(list.take_due(&now, false).is_some());
        assert_eq!(list.iter().count(), 1);
    }

    #[test]
    fn frequent_reminders_are_quiet_at_night_and_never_late() {
        let mut list = AlarmList::default();
        let every = |minutes| AlarmWish::Every { minutes };
        assert_eq!(
            list.add(every(5), "", &time(3, 8, 0)),
            Err(AlarmError::Repeat)
        );
        list.add(every(60), "trinken", &time(3, 8, 0)).expect("add");
        let due = list.take_due(&time(3, 9, 0), false).expect("due");
        assert_eq!(due.habit(), Some(Habit::Drink));
        assert_eq!(list.take_due(&time(3, 9, 0), false), None);
        // Nobody heard it: the next one will do.
        list.put_back(due);
        assert_eq!(list.iter().count(), 1);
        let next = |list: &AlarmList| list.iter().next().map(|a| a.at_ms);
        assert_eq!(list.take_due(&time(3, 10, 0), true), None, "quiet hours");
        assert_eq!(
            next(&list),
            Some(time(3, 11, 0).timestamp().as_millisecond())
        );
        assert_eq!(list.take_due(&time(4, 8, 30), false), None, "a day late");
        assert_eq!(
            next(&list),
            Some(time(4, 9, 30).timestamp().as_millisecond())
        );
        // Something else that is due does not wait for it.
        list.add(at("9:30", false), "Zahnarzt", &time(4, 9, 0))
            .expect("add");
        let due = list.take_due(&time(4, 9, 30), true).expect("due");
        assert_eq!(due.text, "Zahnarzt");
    }

    #[test]
    fn reads_alarms_of_older_versions() {
        let old = r#"[
            {"id":1,"at_ms":5,"clock":{"hour":7,"minute":0},"daily":true,"text":"a"},
            {"id":2,"at_ms":6,"clock":null,"daily":false,"text":""}
        ]"#;
        let mut list: AlarmList = serde_json::from_str(old).expect("readable");
        let repeats: Vec<Repeat> = list.iter().map(|a| a.repeat).collect();
        assert_eq!(repeats, [Repeat::Daily, Repeat::Once]);
        list.add(AlarmWish::Every { minutes: 90 }, "", &time(3, 8, 0))
            .expect("add");
        let json = serde_json::to_string(&list).expect("json");
        assert!(json.contains(r#""daily":true"#), "for an older version");
        assert_eq!(serde_json::from_str::<AlarmList>(&json).ok(), Some(list));
    }

    #[test]
    fn limits_and_text() {
        let now = time(3, 8, 0);
        let mut list = AlarmList::default();
        let alarm = list
            .add(AlarmWish::in_minutes(1), " *Tee*\n [kochen] ", &now)
            .expect("add");
        assert_eq!(alarm.text, "Tee kochen");
        assert_eq!(alarm.words(&time(3, 8, 1), Language::En), "Tee kochen");
        for minutes in [0, 1441] {
            assert_eq!(
                list.add(AlarmWish::in_minutes(minutes), "", &now),
                Err(AlarmError::Duration)
            );
        }
        for _ in 1..MAX_ALARMS {
            list.add(AlarmWish::in_minutes(9), &"x".repeat(500), &now)
                .expect("add");
        }
        assert!(list.iter().all(|a| a.text.len() <= TEXT_MAX));
        assert_eq!(
            list.add(AlarmWish::in_minutes(9), "", &now),
            Err(AlarmError::Full)
        );
        assert!(list.cancel(1) && !list.cancel(1));
        assert_eq!(
            list.add(AlarmWish::in_minutes(9), "", &now).map(|a| a.id),
            Ok(1)
        );
    }

    #[test]
    fn pomodoro_alternates_from_now() {
        let mut p = Pomodoro::start(0);
        assert_eq!(p.advance(24 * MIN_MS), None);
        assert_eq!(p.minutes_left(24 * MIN_MS), 1);
        assert_eq!(p.advance(300 * MIN_MS), Some(Phase::Work));
        assert_eq!(p.advance(304 * MIN_MS), None);
        assert_eq!(p.advance(305 * MIN_MS), Some(Phase::Break));
        assert_eq!(p.ends_ms, 330 * MIN_MS);
    }
}

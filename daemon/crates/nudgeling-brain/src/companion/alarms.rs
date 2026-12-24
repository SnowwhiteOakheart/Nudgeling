//! The user's alarms and timers, and the pomodoro.

use chrono::{
    DateTime, Datelike, LocalResult, NaiveDate, NaiveTime, TimeDelta, TimeZone, Timelike,
};
use nudgeling_protocol::{Language, UiLanguage};
use serde::{Deserialize, Serialize};

use super::lines::{self, Lines};

/// Most alarms at once.
pub const MAX_ALARMS: usize = 20;
/// Longest text in characters.
pub const TEXT_MAX: usize = 120;
/// Longest timer: beyond a day a time of day is meant.
const MAX_MINUTES: u32 = 24 * 60;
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
    #[error("a timer runs 1 to {MAX_MINUTES} minutes")]
    Duration,
    /// Not a time of day.
    #[error("not a time of day")]
    Clock,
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

    fn time(self) -> Option<NaiveTime> {
        NaiveTime::from_hms_opt(self.hour, self.minute, 0)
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
        h.parse::<u32>().ok()?.checked_mul(60)? + m.parse::<u32>().ok().filter(|m| *m < 60)?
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
        /// Minutes from now.
        minutes: u32,
    },
    /// At a time of day.
    At {
        /// Local time.
        clock: ClockTime,
        /// Every day.
        daily: bool,
    },
}

/// One alarm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    /// Small number the user can name.
    pub id: u32,
    /// When it rings next (ms since the epoch).
    pub at_ms: i64,
    /// Set for a time of day, `None` for a timer.
    pub clock: Option<ClockTime>,
    /// Rings every day.
    pub daily: bool,
    /// What to say, may be empty.
    pub text: String,
}

/// `"heute um 07:30"`, `"morgen um 07:30"`, `"am 3.5. um 07:30"`.
fn when<Tz: TimeZone>(at_ms: i64, now: &DateTime<Tz>, lines: &Lines) -> String {
    let Some(at) = now.timezone().timestamp_millis_opt(at_ms).earliest() else {
        return lines.sometime.clone();
    };
    let at = at.naive_local();
    let line = match (at.date() - now.naive_local().date()).num_days() {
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
    pub fn when<Tz: TimeZone>(&self, now: &DateTime<Tz>, language: Language) -> String {
        when(self.at_ms, now, lines::of(language))
    }

    /// Short description for lists and the language model.
    #[must_use]
    pub fn describe<Tz: TimeZone>(&self, now: &DateTime<Tz>, language: UiLanguage) -> String {
        let number = language.pick("Nr.", "No.");
        format!("{number} {}, {}", self.id, self.summary(now, language))
    }

    /// The same without its number.
    #[must_use]
    pub fn summary<Tz: TimeZone>(&self, now: &DateTime<Tz>, language: UiLanguage) -> String {
        let (language, daily) = match language {
            UiLanguage::De => (Language::De, "täglich"),
            UiLanguage::En => (Language::En, "daily"),
        };
        let mut out = when(self.at_ms, now, lines::of(language));
        if self.daily {
            out.push_str(&format!(", {daily}"));
        }
        if !self.text.is_empty() {
            out.push_str(&format!(", „{}“", self.text));
        }
        out
    }

    /// What is said when it rings.
    #[must_use]
    pub fn words<Tz: TimeZone>(&self, now: &DateTime<Tz>, language: Language) -> String {
        let lines = lines::of(language);
        let text = match (self.text.as_str(), self.clock) {
            ("", Some(c)) => {
                let time = format!("{:02}:{:02}", c.hour, c.minute);
                lines::fill(&lines.clock, &[("{time}", &time)])
            }
            ("", None) => lines.time_is_up.clone(),
            (text, _) => text.to_owned(),
        };
        if now.timestamp_millis() - self.at_ms <= LATE_MS {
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
fn clean(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|c| !"[]*_\\`~<>".contains(*c))
        .collect();
    let line = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = line.chars().take(TEXT_MAX).collect();
    short.trim().to_owned()
}

/// `clock` on `date` in the zone of `now`; a time skipped by a clock change
/// rings an hour later.
fn on_date<Tz: TimeZone>(date: NaiveDate, clock: NaiveTime, now: &DateTime<Tz>) -> Option<i64> {
    let zone = now.timezone();
    let local = date.and_time(clock);
    match zone.from_local_datetime(&local) {
        LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => Some(t.timestamp_millis()),
        LocalResult::None => zone
            .from_local_datetime(&(local + TimeDelta::hours(1)))
            .earliest()
            .map(|t| t.timestamp_millis()),
    }
}

/// Next time it is this late. Counted in calendar days, so a clock change
/// does not shift a daily alarm.
fn next_at<Tz: TimeZone>(clock: ClockTime, now: &DateTime<Tz>) -> Option<i64> {
    let time = clock.time()?;
    let today = now.naive_local().date();
    [Some(today), today.succ_opt()]
        .into_iter()
        .flatten()
        .filter_map(|date| on_date(date, time, now))
        .find(|at| *at > now.timestamp_millis())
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
    pub fn add<Tz: TimeZone>(
        &mut self,
        wish: AlarmWish,
        text: &str,
        now: &DateTime<Tz>,
    ) -> Result<Alarm, AlarmError> {
        if self.0.len() >= MAX_ALARMS {
            return Err(AlarmError::Full);
        }
        let (at_ms, clock, daily) = match wish {
            AlarmWish::In { minutes } if (1..=MAX_MINUTES).contains(&minutes) => (
                now.timestamp_millis() + i64::from(minutes) * MIN_MS,
                None,
                false,
            ),
            AlarmWish::In { .. } => return Err(AlarmError::Duration),
            AlarmWish::At { clock, daily } => (
                next_at(clock, now).ok_or(AlarmError::Clock)?,
                Some(clock),
                daily,
            ),
        };
        let alarm = Alarm {
            id: self.free_id(),
            at_ms,
            clock,
            daily,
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

    /// Takes the first due alarm. A daily one moves on to its next day and
    /// rings once, however many days have passed.
    pub fn take_due<Tz: TimeZone>(&mut self, now: &DateTime<Tz>) -> Option<Alarm> {
        if self.0.first()?.at_ms > now.timestamp_millis() {
            return None;
        }
        let due = self.0.remove(0);
        if let (true, Some(at_ms)) = (due.daily, due.clock.and_then(|c| next_at(c, now))) {
            self.insert(Alarm {
                at_ms,
                ..due.clone()
            });
        }
        Some(due)
    }

    /// Rings `alarm` again as a one-off with its old time.
    pub fn put_back(&mut self, mut alarm: Alarm) {
        alarm.daily = false;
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
}

impl Pomodoro {
    /// Starts with a work phase.
    #[must_use]
    pub const fn start(now_ms: i64) -> Self {
        Self {
            phase: Phase::Work,
            ends_ms: now_ms + WORK_MIN * MIN_MS,
        }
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
    use chrono::FixedOffset;

    fn time(day: u32, hour: u32, minute: u32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(7200)
            .expect("offset")
            .with_ymd_and_hms(2026, 5, day, hour, minute, 0)
            .single()
            .expect("time")
    }

    fn at(clock: &str, daily: bool) -> AlarmWish {
        AlarmWish::At {
            clock: ClockTime::parse(clock).expect("clock"),
            daily,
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
        assert_eq!(today.at_ms, time(3, 9, 15).timestamp_millis());
        let tomorrow = list.add(at("8:00", false), "", &now).expect("add");
        assert_eq!(tomorrow.at_ms, time(4, 8, 0).timestamp_millis());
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
    fn due_alarms_come_one_by_one() {
        let now = time(3, 8, 0);
        let mut list = AlarmList::default();
        list.add(AlarmWish::In { minutes: 10 }, "b", &now)
            .expect("add");
        list.add(AlarmWish::In { minutes: 5 }, "a", &now)
            .expect("add");
        assert_eq!(list.take_due(&now), None);
        let later = time(3, 8, 11);
        assert_eq!(list.take_due(&later).map(|a| a.text), Some("a".into()));
        assert_eq!(list.take_due(&later).map(|a| a.text), Some("b".into()));
        assert_eq!(list.take_due(&later), None);
    }

    #[test]
    fn daily_alarms_ring_once_after_days_off() {
        let mut list = AlarmList::default();
        list.add(at("7:00", true), "", &time(3, 8, 0)).expect("add");
        let now = time(9, 12, 0);
        let due = list.take_due(&now).expect("due");
        assert_eq!(
            due.words(&now, Language::De),
            "Etwas verspätet, eigentlich am 4.5. um 07:00: dein Wecker"
        );
        assert_eq!(
            due.words(&now, Language::Ja),
            "ちょっと遅くなったけど、5月4日の07:00の予定だったよ。アラーム"
        );
        assert_eq!(list.take_due(&now), None);
        assert_eq!(
            list.iter().next().map(|a| a.at_ms),
            Some(time(10, 7, 0).timestamp_millis())
        );
        // Nobody heard it: once more, without a second daily one.
        list.put_back(due);
        assert_eq!(list.iter().filter(|a| a.daily).count(), 1);
        assert!(list.take_due(&now).is_some());
        assert_eq!(list.iter().count(), 1);
    }

    #[test]
    fn limits_and_text() {
        let now = time(3, 8, 0);
        let mut list = AlarmList::default();
        let alarm = list
            .add(AlarmWish::In { minutes: 1 }, " *Tee*\n [kochen] ", &now)
            .expect("add");
        assert_eq!(alarm.text, "Tee kochen");
        assert_eq!(alarm.words(&time(3, 8, 1), Language::En), "Tee kochen");
        for minutes in [0, 1441] {
            assert_eq!(
                list.add(AlarmWish::In { minutes }, "", &now),
                Err(AlarmError::Duration)
            );
        }
        for _ in 1..MAX_ALARMS {
            list.add(AlarmWish::In { minutes: 9 }, &"x".repeat(500), &now)
                .expect("add");
        }
        assert!(list.iter().all(|a| a.text.len() <= TEXT_MAX));
        assert_eq!(
            list.add(AlarmWish::In { minutes: 9 }, "", &now),
            Err(AlarmError::Full)
        );
        assert!(list.cancel(1) && !list.cancel(1));
        assert_eq!(
            list.add(AlarmWish::In { minutes: 9 }, "", &now)
                .map(|a| a.id),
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

//! How often a reminder comes back: every day, on some days of the week or
//! every few minutes or hours.

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Weekday};
use serde::{Deserialize, Serialize};

use super::alarms::{ClockTime, on_date};
use super::lines::{Lines, fill};

/// Shortest time between two reminders of the same kind, in minutes: more
/// often it would only be a nuisance.
pub const LEAST_MINUTES: u32 = 15;
/// Longest one; beyond that a time of day is meant.
pub const MOST_MINUTES: u32 = 24 * 60;

/// Some days of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Weekdays(u8);

impl Weekdays {
    /// Monday to Friday.
    pub const WORKDAYS: Self = Self(0b001_1111);
    /// Saturday and Sunday.
    pub const WEEKEND: Self = Self(0b110_0000);
    /// All seven.
    pub const ALL: Self = Self(0b111_1111);

    /// The same days and `day`.
    #[must_use]
    pub fn with(self, day: Weekday) -> Self {
        Self(self.0 | 1 << day.num_days_from_monday())
    }

    /// Bit 0 is Monday; anything beyond Sunday is ignored.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// Whether `day` is one of them.
    #[must_use]
    pub fn has(self, day: Weekday) -> bool {
        self.0 & (1 << day.num_days_from_monday()) != 0
    }

    /// No day at all.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Their places in a list that starts with Monday.
    fn places(self) -> impl Iterator<Item = usize> {
        (0..7).filter(move |day| self.0 & (1 << day) != 0)
    }
}

impl FromIterator<Weekday> for Weekdays {
    fn from_iter<T: IntoIterator<Item = Weekday>>(days: T) -> Self {
        days.into_iter().fold(Self::default(), Self::with)
    }
}

/// How often something rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    /// Only once.
    #[default]
    Once,
    /// Every day at the same time.
    Daily,
    /// On these days of the week at the same time.
    On(Weekdays),
    /// Again and again after so many minutes.
    Every(u32),
}

impl Repeat {
    /// On `days`; all seven are every day, none is once.
    #[must_use]
    pub fn on(days: Weekdays) -> Self {
        match days {
            Weekdays::ALL => Self::Daily,
            days if days.is_empty() => Self::Once,
            days => Self::On(days),
        }
    }

    /// Whether it rings on `date`.
    fn fits(self, date: NaiveDate) -> bool {
        match self {
            Self::On(days) => days.has(date.weekday()),
            _ => true,
        }
    }

    /// How the figure says it; empty for something that rings once.
    #[must_use]
    pub fn words(self, lines: &Lines) -> String {
        match self {
            Self::Once => String::new(),
            Self::Daily => lines.every_day.clone(),
            Self::On(Weekdays::WORKDAYS) => lines.workdays.clone(),
            Self::On(Weekdays::WEEKEND) => lines.weekends.clone(),
            Self::On(days) => {
                let names: Vec<&str> = days
                    .places()
                    .filter_map(|day| lines.weekdays.get(day))
                    .map(String::as_str)
                    .collect();
                let days = match names.split_last() {
                    Some((last, [])) => (*last).to_owned(),
                    Some((last, others)) => format!("{}{}{last}", others.join(", "), lines.and),
                    None => return String::new(),
                };
                fill(&lines.on_days, &[("{days}", &days)])
            }
            Self::Every(60) => lines.every_hour.clone(),
            Self::Every(minutes) if minutes.is_multiple_of(60) => {
                let hours = (minutes / 60).to_string();
                fill(&lines.every_hours, &[("{n}", &hours)])
            }
            Self::Every(minutes) => fill(&lines.every_minutes, &[("{n}", &minutes.to_string())]),
        }
    }
}

/// Next time after `now` that it is `clock` on a day that fits. Counted in
/// calendar days, so a clock change does not shift it.
pub(super) fn next_at<Tz: TimeZone>(
    clock: ClockTime,
    repeat: Repeat,
    now: &DateTime<Tz>,
) -> Option<i64> {
    let time = clock.time()?;
    // A week and a day: today's time may be over.
    now.naive_local()
        .date()
        .iter_days()
        .take(8)
        .filter(|date| repeat.fits(*date))
        .filter_map(|date| on_date(date, time, now))
        .find(|at| *at > now.timestamp_millis())
}

/// A habit it joins in, so that a reminder is more than words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Habit {
    /// It drinks a cup of tea itself.
    Drink,
    /// It stretches as well.
    Stretch,
}

impl Habit {
    /// The habit a reminder with this text is about.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        #[rustfmt::skip]
        const DRINK: &[&str] = &[
            "trink", "wasser", "drink", "water", "hydrat", "boire", "bois", "eau", "beber", "agua",
            "bere", "bevi", "acqua", "água", "вод", "пить", "попей", "喝水", "水を飲", "水分", "마시",
        ];
        #[rustfmt::skip]
        const STRETCH: &[&str] = &[
            "streck", "dehn", "stretch", "étire", "étirer", "estira", "stiracchi", "allunga",
            "along", "потян", "размя", "размин", "拉伸", "伸展", "伸懒腰", "ストレッチ", "伸び", "스트레칭",
        ];
        // Longer ones are about something else, "Trinkgeld für den Kellner".
        const MOST_WORDS: usize = 5;
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if words.len() > MOST_WORDS {
            return None;
        }
        let is_about = |starts: &[&str]| {
            words.iter().any(|word| {
                starts.iter().any(|start| {
                    let dense = start.chars().all(|c| c >= '\u{3000}');
                    let short = start.chars().count() <= 4 && start.is_ascii();
                    // Short ones begin many a word: "eau" and "beautiful".
                    (dense && word.contains(start))
                        || (short && word == start)
                        || (!short && word.starts_with(start))
                })
            }) && !lower.contains("trinkgeld")
        };
        if is_about(DRINK) {
            Some(Self::Drink)
        } else if is_about(STRETCH) {
            Some(Self::Stretch)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::lines;
    use super::*;
    use chrono::{FixedOffset, TimeDelta};
    use nudgeling_protocol::Language;

    /// May 2026 begins on a Friday.
    fn time(day: u32, hour: u32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(7200)
            .expect("offset")
            .with_ymd_and_hms(2026, 5, day, hour, 0, 0)
            .single()
            .expect("time")
    }

    fn next(repeat: Repeat, now: &DateTime<FixedOffset>) -> DateTime<FixedOffset> {
        let clock = ClockTime { hour: 9, minute: 0 };
        let at = next_at(clock, repeat, now).expect("some day");
        *now + TimeDelta::milliseconds(at - now.timestamp_millis())
    }

    #[test]
    fn finds_the_next_day_that_fits() {
        let workdays = Repeat::On(Weekdays::WORKDAYS);
        assert_eq!(next(workdays, &time(1, 8)), time(1, 9));
        assert_eq!(next(workdays, &time(1, 9)), time(4, 9), "over the weekend");
        let fridays = Repeat::on([Weekday::Fri].into_iter().collect());
        assert_eq!(next(fridays, &time(1, 9)), time(8, 9), "a week later");
        assert_eq!(next(Repeat::Daily, &time(1, 9)), time(2, 9));
        assert_eq!(Repeat::on(Weekdays::ALL), Repeat::Daily);
        assert_eq!(Repeat::on(Weekdays::default()), Repeat::Once);
    }

    #[test]
    fn says_how_often() {
        let days = [Weekday::Wed, Weekday::Mon, Weekday::Fri];
        for (repeat, german, english) in [
            (Repeat::Once, "", ""),
            (Repeat::Daily, "jeden Tag", "every day"),
            (
                Repeat::On(Weekdays::WORKDAYS),
                "an Werktagen",
                "on weekdays",
            ),
            (
                Repeat::on(days.into_iter().collect()),
                "jeden Montag, Mittwoch und Freitag",
                "every Monday, Wednesday and Friday",
            ),
            (Repeat::Every(60), "jede Stunde", "every hour"),
            (Repeat::Every(120), "alle 2 Stunden", "every 2 hours"),
            (Repeat::Every(90), "alle 90 Minuten", "every 90 minutes"),
        ] {
            assert_eq!(repeat.words(lines::of(Language::De)), german);
            assert_eq!(repeat.words(lines::of(Language::En)), english);
        }
        for language in Language::ALL {
            assert_eq!(lines::of(language).weekdays.len(), 7, "{language:?}");
        }
    }

    #[test]
    fn knows_the_habits_it_can_join() {
        for (text, habit) in [
            ("Wasser trinken", Some(Habit::Drink)),
            ("drink some water", Some(Habit::Drink)),
            ("boire de l'eau", Some(Habit::Drink)),
            ("水を飲む", Some(Habit::Drink)),
            ("strecken", Some(Habit::Stretch)),
            ("stretch", Some(Habit::Stretch)),
            ("Trinkgeld einpacken", None),
            ("beautiful flowers", None),
            ("Müll rausbringen", None),
            ("", None),
        ] {
            assert_eq!(Habit::of(text), habit, "{text}");
        }
    }
}

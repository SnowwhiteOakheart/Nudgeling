//! What a day and an hour are good for: small talk about the season, holidays
//! and days together worth a word.

use chrono::{Datelike, NaiveDate, Weekday};

use super::lines::Topic;

/// Numbers of days together that it celebrates.
const DAYS_TOGETHER: [u32; 8] = [7, 30, 50, 100, 200, 365, 500, 1000];

/// What it may think aloud about at this time, besides everything else.
pub(super) fn thoughts(day: NaiveDate, minute: u16) -> Vec<Topic> {
    let hour = minute / 60;
    let mut topics = vec![match day.month() {
        12 | 1 | 2 => Topic::MuseWinter,
        3..=5 => Topic::MuseSpring,
        6..=8 => Topic::MuseSummer,
        _ => Topic::MuseAutumn,
    }];
    topics.extend(match hour {
        5..=10 => Some(Topic::MuseMorning),
        17..=21 => Some(Topic::MuseEvening),
        22.. | 0..=4 => Some(Topic::MuseNight),
        _ => None,
    });
    topics.extend(match day.weekday() {
        Weekday::Mon => Some(Topic::MuseMonday),
        Weekday::Fri => Some(Topic::MuseFriday),
        Weekday::Sat | Weekday::Sun => Some(Topic::MuseWeekend),
        _ => None,
    });
    topics
}

pub(super) fn holiday(day: NaiveDate) -> Option<Topic> {
    match (day.month(), day.day()) {
        (1, 1) => Some(Topic::NewYear),
        (10, 31) => Some(Topic::Halloween),
        (12, 24..=26) => Some(Topic::Christmas),
        _ => None,
    }
}

/// Born on the 29th of February they celebrate on the 28th in other years.
pub(super) fn is_birthday(day: NaiveDate, (month, date): (u32, u32)) -> bool {
    let date = if (month, date) == (2, 29) && !day.leap_year() {
        28
    } else {
        date
    };
    (day.month(), day.day()) == (month, date)
}

pub(super) fn is_anniversary(days: u32) -> bool {
    DAYS_TOGETHER.contains(&days) || days > 365 && days.is_multiple_of(365)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("date")
    }

    #[test]
    fn knows_days_and_hours() {
        // A Friday evening in autumn.
        let topics = thoughts(day(2026, 10, 30), 18 * 60);
        assert_eq!(
            topics,
            [Topic::MuseAutumn, Topic::MuseEvening, Topic::MuseFriday]
        );
        assert_eq!(holiday(day(2026, 12, 25)), Some(Topic::Christmas));
        assert_eq!(holiday(day(2026, 12, 27)), None);
        assert!(is_birthday(day(2028, 2, 29), (2, 29)));
        assert!(is_birthday(day(2027, 2, 28), (2, 29)));
        assert!(!is_birthday(day(2028, 2, 28), (2, 29)));
        assert!(is_anniversary(100) && is_anniversary(730) && !is_anniversary(101));
    }
}

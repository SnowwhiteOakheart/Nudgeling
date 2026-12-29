//! What days and times need besides `jiff`: numbers as they come from the user
//! and the memory, and whole days in between.

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use nudgeling_protocol::UiLanguage;

/// The day, if there is one.
#[must_use]
pub fn date(year: i32, month: u32, day: u32) -> Option<Date> {
    let year = i16::try_from(year).ok()?;
    Date::new(year, i8::try_from(month).ok()?, i8::try_from(day).ok()?).ok()
}

/// The time of day, if there is one.
#[must_use]
pub fn time(hour: u32, minute: u32) -> Option<Time> {
    let (hour, minute) = (i8::try_from(hour).ok()?, i8::try_from(minute).ok()?);
    Time::new(hour, minute, 0, 0).ok()
}

/// Minute of the day, `0..1440`.
#[must_use]
pub fn minute_of_day(time: Time) -> u16 {
    u16::from(time.hour().unsigned_abs()) * 60 + u16::from(time.minute().unsigned_abs())
}

/// The weekday with this English name, "friday" or "Fri".
#[must_use]
pub fn weekday(name: &str) -> Option<Weekday> {
    const NAMES: [(&str, &str); 7] = [
        ("mon", "monday"),
        ("tue", "tuesday"),
        ("wed", "wednesday"),
        ("thu", "thursday"),
        ("fri", "friday"),
        ("sat", "saturday"),
        ("sun", "sunday"),
    ];
    let name = name.trim().to_lowercase();
    Weekday::Monday
        .cycle_forward()
        .zip(NAMES)
        .find_map(|(day, (short, long))| (name == short || name == long).then_some(day))
}

/// What the day of the week is called.
#[must_use]
pub const fn weekday_name(day: Weekday, language: UiLanguage) -> &'static str {
    match day {
        Weekday::Monday => language.pick("Montag", "Monday", "星期一"),
        Weekday::Tuesday => language.pick("Dienstag", "Tuesday", "星期二"),
        Weekday::Wednesday => language.pick("Mittwoch", "Wednesday", "星期三"),
        Weekday::Thursday => language.pick("Donnerstag", "Thursday", "星期四"),
        Weekday::Friday => language.pick("Freitag", "Friday", "星期五"),
        Weekday::Saturday => language.pick("Samstag", "Saturday", "星期六"),
        Weekday::Sunday => language.pick("Sonntag", "Sunday", "星期日"),
    }
}

/// How many days `day` is after `earlier`, negative if it is before.
#[must_use]
pub fn days_since(day: Date, earlier: Date) -> i64 {
    day.duration_since(earlier).as_hours() / 24
}

/// Running number of a day; the first of January of the year 1 is 1.
#[must_use]
pub fn number_of(day: Date) -> i64 {
    days_since(day, Date::constant(0, 12, 31))
}

/// What the clocks in `zone` show at `ms` since the epoch.
#[must_use]
pub fn local(ms: i64, zone: &TimeZone) -> Option<DateTime> {
    let at = Timestamp::from_millisecond(ms).ok()?;
    Some(at.to_zoned_datetime(zone.clone()).datetime())
}

/// A time in the year 2026 for tests, an hour ahead of UTC.
#[cfg(test)]
pub(crate) fn moment(month: u32, day: u32, hour: u32, minute: u32) -> jiff::ZonedDateTime {
    let day = date(2026, month, day).expect("day");
    let time = time(hour, minute).expect("time");
    let zone = TimeZone::fixed(jiff::tz::Offset::constant(1));
    day.to_datetime(time)
        .to_zoned_datetime(zone)
        .expect("a time")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_days_and_times() {
        assert_eq!(date(2028, 2, 29), Some(Date::constant(2028, 2, 29)));
        assert_eq!(date(2027, 2, 29), None);
        assert_eq!(date(2027, 300, 1), None);
        assert!(time(23, 59).is_some() && time(24, 0).is_none() && time(7, 60).is_none());
        assert_eq!(time(23, 59).map(minute_of_day), Some(1439));
    }

    #[test]
    fn reads_weekdays() {
        assert_eq!(weekday("mon"), Some(Weekday::Monday));
        assert_eq!(weekday("Sunday"), Some(Weekday::Sunday));
        assert_eq!(weekday("2026-03-01"), None);
    }

    #[test]
    fn counts_whole_days() {
        let day = Date::constant(2026, 3, 1);
        assert_eq!(days_since(day, Date::constant(2026, 2, 27)), 2);
        assert_eq!(days_since(day, Date::constant(2027, 3, 1)), -365);
        assert_eq!(number_of(Date::constant(1, 1, 1)), 1);
        assert_eq!(number_of(Date::constant(1970, 1, 1)), 719_163);
    }
}

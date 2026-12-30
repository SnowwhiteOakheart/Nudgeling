//! Understands without a language model when something is or comes back: "alle
//! zwei Stunden", "every Monday at 8", "Termin morgen um 14 Uhr Zahnarzt". In
//! German and English, as the alarms in [`crate::reflexes`]; what a pomodoro is
//! for is understood in every language the figure speaks.

use std::ops::Range;

use jiff::civil::{Date, Time, Weekday};
use jiff::{ToSpan as _, ZonedDateTime};
use nudgeling_brain::companion::alarms::{AlarmWish, ClockTime};
use nudgeling_brain::companion::appointments::AppointmentWish;
use nudgeling_brain::companion::recurrence::{Repeat, Weekdays};
use nudgeling_brain::dates;
use nudgeling_protocol::Language;

use crate::reflexes::{any_phrase, clock, duration, has, number, words};

const EACH: &[&str] = &["jeden", "jede", "jedes", "alle", "every", "each"];

/// "alle zwei Stunden", "jede halbe Stunde", "hourly", and which words that
/// takes.
pub(crate) fn every(words: &[&str]) -> Option<(AlarmWish, Range<usize>)> {
    let every = |minutes, used| Some((AlarmWish::Every { minutes }, used));
    for (i, word) in words.iter().enumerate() {
        match *word {
            "stündlich" | "hourly" => return every(60, i..i + 1),
            "halbstündlich" => return every(30, i..i + 1),
            each if EACH.contains(&each) => {}
            _ => continue,
        }
        match words.get(i + 1).copied() {
            Some("stunde" | "hour") => return every(60, i..i + 2),
            Some("minute") => return every(1, i..i + 2),
            _ => {}
        }
        if let Some((minutes, used)) = duration(&words[i + 1..])
            && used.start == 0
        {
            return every(minutes, i..i + 1 + used.end);
        }
    }
    None
}

/// The weekday a word names, and whether it means every one of them ("montags").
fn weekday(word: &str) -> Option<(Weekday, bool)> {
    use Weekday::{
        Friday as Fri, Monday as Mon, Saturday as Sat, Sunday as Sun, Thursday as Thu,
        Tuesday as Tue, Wednesday as Wed,
    };
    #[rustfmt::skip]
    const NAMES: [(Weekday, &str, &str, &str); 8] = [
        (Mon, "montag", "montags", "monday"), (Tue, "dienstag", "dienstags", "tuesday"),
        (Wed, "mittwoch", "mittwochs", "wednesday"), (Thu, "donnerstag", "donnerstags", "thursday"),
        (Fri, "freitag", "freitags", "friday"), (Sat, "samstag", "samstags", "saturday"),
        (Sat, "sonnabend", "sonnabends", "saturday"), (Sun, "sonntag", "sonntags", "sunday"),
    ];
    NAMES.iter().find_map(|(day, one, all, english)| {
        let is_plural = word == *all || word.strip_suffix('s') == Some(english);
        (word == *one || word == *english || is_plural).then_some((*day, is_plural))
    })
}

/// On which days something at a time of day comes back.
pub(crate) fn repeat(words: &[&str]) -> Repeat {
    let is_each = has(words, EACH);
    let mut days = Weekdays::default();
    if has(words, &["werktags", "wochentags", "weekdays"])
        || is_each && has(words, &["werktag", "wochentag", "weekday"])
        || any_phrase(
            words,
            &["unter der woche", "montag bis freitag", "monday to friday"],
        )
    {
        days = Weekdays::WORKDAYS;
    } else if has(words, &["wochenenden", "weekends"])
        || is_each && has(words, &["wochenende", "weekend"])
    {
        days = Weekdays::WEEKEND;
    } else {
        for (day, is_plural) in words.iter().filter_map(|w| weekday(w)) {
            if is_plural || is_each {
                days = days.with(day);
            }
        }
    }
    if days.is_empty() && (is_each || has(words, &["täglich", "daily"])) {
        return Repeat::Daily;
    }
    Repeat::on(days)
}

/// Words that say when a reminder comes, not what it is about.
pub(crate) fn is_about_days(word: &str) -> bool {
    #[rustfmt::skip]
    const OTHERS: &[&str] = &[
        "täglich", "jeden", "jede", "jedes", "alle", "tag", "every", "each", "day", "daily", "werktags",
        "wochentags", "werktag", "wochentag", "weekday", "weekdays", "wochenende", "wochenenden",
        "weekend", "weekends", "und", "and",
    ];
    OTHERS.contains(&word) || weekday(word).is_some()
}

/// What the user wants with their appointments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wish {
    Note(AppointmentWish),
    /// A new one, but it does not say when.
    Unclear,
    List,
    /// The one with this title; empty = the only one.
    Cancel(String),
}

const APPOINTMENT: &[&str] = &[
    "termin",
    "termine",
    "kalender",
    "appointment",
    "appointments",
    "calendar",
];
const MEETING: &[&str] = &["meeting", "meetings", "besprechung", "besprechungen"];

/// What the user wants, if this is about appointments.
pub(crate) fn hear(text: &str, now: &ZonedDateTime) -> Option<Wish> {
    let lower = text.to_lowercase();
    let words = words(&lower);
    let is_named = has(&words, APPOINTMENT);
    if !is_named && !has(&words, MEETING) {
        return None;
    }
    // A reminder at that time, or a story.
    #[rustfmt::skip]
    const ELSE: &[&str] = &[
        "erinner", "erinnere", "remind", "weck", "wecke", "timer", "wecker", "alarm", "war", "waren",
        "was", "nicht", "not", "don", "kein", "keinen", "keine", "no",
    ];
    let asks = text.contains('?')
        || has(
            &words,
            &[
                "wann", "welche", "welcher", "zeig", "zeige", "when", "which", "what", "show",
                "list",
            ],
        );
    if !asks && has(&words, ELSE) {
        return None;
    }
    #[rustfmt::skip]
    const STOPS: &[&str] = &[
        "lösch", "lösche", "löschen", "streich", "streiche", "streichen", "storniere", "absagen",
        "entferne", "cancel", "delete", "remove",
    ];
    let falls_out = any_phrase(
        &words,
        &["fällt aus", "is off", "is cancelled", "is canceled"],
    ) || has(&words, &["sag", "sage"]) && has(&words, &["ab"]);
    if falls_out || has(&words, STOPS) {
        let title = title(text, &words, &[], &[STOPS, CANCELS]);
        return Some(Wish::Cancel(title));
    }
    if asks {
        return is_named.then_some(Wish::List).or_else(|| {
            let about_own = has(
                &words,
                &["mein", "meine", "my", "ich", "i", "nächste", "next"],
            );
            about_own.then_some(Wish::List)
        });
    }
    match when(&words, now) {
        Some((wish, used)) => Some(Wish::Note(AppointmentWish {
            title: title(text, &words, &used, &[]),
            ..wish
        })),
        // "Mein Termin steht noch nicht fest" is only talk.
        None if is_named && (words.len() <= 4 || has(&words, NOTES)) => Some(Wish::Unclear),
        None => None,
    }
}

const NOTES: &[&str] = &[
    "trag", "trage", "notier", "notiere", "neuer", "neuen", "add", "new",
];
const CANCELS: &[&str] = &[
    "fällt",
    "aus",
    "sag",
    "sage",
    "ab",
    "off",
    "cancelled",
    "canceled",
];

fn clock_of(time: Time) -> ClockTime {
    ClockTime {
        hour: time.hour().unsigned_abs().into(),
        minute: time.minute().unsigned_abs().into(),
    }
}

/// Day, time and length; the words this takes are marked.
fn when(words: &[&str], now: &ZonedDateTime) -> Option<(AppointmentWish, Vec<bool>)> {
    let mut used = vec![false; words.len()];
    let mark = |used: &mut Vec<bool>, range: Range<usize>| {
        let end = range.end.min(used.len());
        used[range.start.min(end)..end].fill(true);
    };
    let today = now.date();
    let day = day(words, today).map(|(day, range)| {
        mark(&mut used, range);
        day
    });
    // What names the day must not count as a time of day: "24.12".
    let rest = |used: &[bool]| -> Vec<&str> {
        let kept = words.iter().zip(used);
        kept.map(|(word, used)| if *used { "" } else { *word })
            .collect()
    };
    let wish = |day, clock, minutes| AppointmentWish {
        day,
        clock,
        minutes,
        title: String::new(),
        is_meeting: None,
    };
    let left = rest(&used);
    let (from, to, range) = if let Some((from, to, range)) = span(&left) {
        (from, Some(to), range)
    } else if let Some((clock, range)) = clock(&left) {
        (clock, None, range)
    } else {
        // "In zwei Stunden".
        let (minutes, range) = duration(&left)?;
        let before = range.start.checked_sub(1)?;
        if left[before] != "in" {
            return None;
        }
        mark(&mut used, before..range.end);
        let at = now.datetime() + i64::from(minutes).minutes();
        let clock = clock_of(at.time());
        let length = duration(&rest(&used)).map(|(minutes, range)| {
            mark(&mut used, range);
            minutes
        });
        return Some((wish(at.date(), clock, length), used));
    };
    mark(&mut used, range.clone());
    let said = &words[range.start.min(words.len())..range.end.min(words.len())];
    let is_exact = said
        .iter()
        .any(|w| w.contains(':') || w.starts_with('0') || matches!(*w, "am" | "pm"));
    #[rustfmt::skip]
    const LATE: &[&str] = &["nachmittag", "nachmittags", "abend", "abends", "afternoon", "evening"];
    #[rustfmt::skip]
    const EARLY: &[&str] = &["früh", "morgens", "vormittag", "vormittags", "nachts", "morning", "night"];
    let late = |clock: ClockTime| {
        // Nobody meets at three in the night.
        let is_late = !is_exact && !has(words, EARLY) && clock.hour < 12;
        let hour = if is_late && (clock.hour < 7 || has(words, LATE)) {
            clock.hour + 12
        } else {
            clock.hour
        };
        ClockTime { hour, ..clock }
    };
    let clock = late(from);
    let minutes = if let Some(to) = to {
        let ends = late(to);
        let of = |c: ClockTime| c.hour * 60 + c.minute;
        // Past midnight as well.
        Some((of(ends) + 24 * 60 - of(clock)) % (24 * 60))
    } else {
        duration(&rest(&used)).map(|(minutes, range)| {
            mark(&mut used, range);
            minutes
        })
    };
    let day = day.unwrap_or_else(|| {
        let time = clock_of(now.time());
        let is_over = (clock.hour, clock.minute) <= (time.hour, time.minute);
        if is_over { today + 1.days() } else { today }
    });
    Some((wish(day, clock, minutes), used))
}

/// "von 14 bis 15 Uhr", "from 2 to 3 pm".
fn span(words: &[&str]) -> Option<(ClockTime, ClockTime, Range<usize>)> {
    let start = words.iter().position(|w| matches!(*w, "von" | "from"))?;
    let middle = (start + 2..words.len().min(start + 5))
        .find(|i| matches!(words[*i], "bis" | "to" | "until"))?;
    let half = words.get(middle + 2).filter(|w| matches!(**w, "am" | "pm"));
    let at = |i: usize| {
        let word = *words.get(i)?;
        if let Some(own) = words
            .get(i + 1)
            .or(half)
            .filter(|w| **w == "pm" || **w == "am")
        {
            return Some(clock(&["at", word, own])?.0);
        }
        if let Some(half) = half {
            return Some(clock(&["at", word, half])?.0);
        }
        Some(clock(&["um", word])?.0)
    };
    let minutes = |i: usize| {
        let value = words.get(i).and_then(|w| number(w)).filter(|m| *m < 60);
        value.filter(|_| words.get(i - 1) == Some(&"uhr"))
    };
    let (mut from, mut to) = (at(start + 1)?, at(middle + 1)?);
    if start + 3 < middle {
        from.minute = minutes(start + 3).unwrap_or(from.minute);
    }
    let mut end = middle + 2;
    if matches!(words.get(end), Some(&("uhr" | "am" | "pm"))) {
        end += 1;
        if let Some(minute) = minutes(end) {
            to.minute = minute;
            end += 1;
        }
    }
    Some((from, to, start..end))
}

/// "morgen", "am Freitag", "am 24.12.", "3. Januar", "in drei Tagen".
pub(crate) fn day(words: &[&str], today: Date) -> Option<(Date, Range<usize>)> {
    let after = |days: i64| today.checked_add(days.days()).ok();
    if let Some(i) = words.windows(4).position(|w| {
        w == ["day", "after", "tomorrow", ""] || w[..3] == ["day", "after", "tomorrow"]
    }) {
        return Some((after(2)?, i..i + 3));
    }
    for (i, word) in words.iter().enumerate() {
        let next = |n: usize| words.get(i + n).copied().unwrap_or_default();
        let before = i.checked_sub(1).map_or("", |i| words[i]);
        let from = if matches!(before, "am" | "on" | "den" | "the" | "nächsten" | "next") {
            i - 1
        } else {
            i
        };
        match *word {
            "heute" | "today" | "tonight" => return Some((today, i..i + 1)),
            "übermorgen" => return Some((after(2)?, i..i + 1)),
            // "Heute Morgen" was today above.
            "morgen" | "tomorrow" => return Some((after(1)?, i..i + 1)),
            _ => {}
        }
        if let Some((day, _)) = weekday(word) {
            let ahead = day.since(today.weekday());
            let ahead = if ahead == 0 { 7 } else { ahead };
            return Some((after(ahead.into())?, from..i + 1));
        }
        if before == "in"
            && let Some(count) = number(word)
                .or_else(|| matches!(*word, "einem" | "einer" | "a" | "one").then_some(1))
        {
            let unit = match next(1) {
                "tag" | "tagen" | "day" | "days" => 1,
                "woche" | "wochen" | "week" | "weeks" => 7,
                _ => 0,
            };
            if unit > 0 && count <= 365 {
                return Some((after(i64::from(count) * unit)?, i - 1..i + 2));
            }
        }
        if let Some(date) = dotted(word, from < i, today) {
            return Some((date, from..i + 1));
        }
        if let Some(month) = month(word) {
            // "3. Januar", "January 3".
            let day = |w: &str| w.trim_end_matches(char::is_alphabetic).parse::<u32>().ok();
            let (day, range) = if let Some(day) = day(before) {
                let on = i.checked_sub(2).map_or("", |i| words[i]);
                let has_word = matches!(on, "am" | "on" | "den" | "the");
                (day, i - 1 - usize::from(has_word)..i + 1)
            } else {
                (day(next(1))?, from..i + 2)
            };
            return Some((coming(day, month, today)?, range));
        }
    }
    None
}

/// "24.12" or "24.12.2026". Without a year it looks like a time, so it needs an
/// "am" before it.
fn dotted(word: &str, is_led: bool, today: Date) -> Option<Date> {
    let mut parts = word.split('.');
    let day = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    match parts.next() {
        Some(year) => {
            let year: i32 = year.parse().ok()?;
            let year = if year < 100 { year + 2000 } else { year };
            dates::date(year, month, day)
        }
        None if is_led => coming(day, month, today),
        None => None,
    }
}

/// The next time it is that day.
fn coming(day: u32, month: u32, today: Date) -> Option<Date> {
    // Leap days wait longest.
    (0..=8)
        .filter_map(|years| dates::date(i32::from(today.year()) + years, month, day))
        .find(|date| *date >= today)
}

fn month(word: &str) -> Option<u32> {
    #[rustfmt::skip]
    const MONTHS: [&[&str]; 12] = [
        &["januar", "jänner", "january"], &["februar", "february"], &["märz", "march"], &["april"],
        // "May" is also a verb, but not beside a number.
        &["mai", "may"], &["juni", "june"], &["juli", "july"], &["august"], &["september"],
        &["oktober", "october"], &["november"], &["dezember", "december"],
    ];
    let index = MONTHS.iter().position(|names| names.contains(&word))?;
    u32::try_from(index + 1).ok()
}

/// What is left of the user's words without the time and what only leads there.
fn title(text: &str, lower: &[&str], used: &[bool], more: &[&[&str]]) -> String {
    #[rustfmt::skip]
    const LEADS: &[&str] = &[
        "ich", "habe", "hab", "wir", "haben", "da", "es", "gibt", "ist", "steht", "an", "ein", "eine",
        "einen", "der", "die", "das", "den", "dem", "mein", "meine", "meinen", "neuer", "neuen", "termin",
        "termine", "kalender", "beim", "zum", "zur", "für", "im", "in", "am", "um", "bitte", "mir", "mal",
        "trag", "trage", "notier", "notiere", "mach", "setz", "schreib", "dauert", "lang", "uhr", "und",
        "nachmittag", "nachmittags", "abend", "abends", "früh", "morgens", "vormittag", "vormittags",
        "i", "ve", "have", "got", "we", "a", "an", "the", "my", "appointment", "calendar", "at", "on",
        "for", "to", "there", "s", "is", "please", "put", "add", "new", "schedule", "it", "takes", "long",
        "afternoon", "evening", "morning", "from", "von",
    ];
    let original = words(text);
    if original.len() != lower.len() {
        return String::new();
    }
    let extra = |i: usize| LEADS.contains(&lower[i]) || more.iter().any(|m| m.contains(&lower[i]));
    let kept: Vec<usize> = (0..lower.len())
        .filter(|i| !used.get(*i).copied().unwrap_or(false))
        .collect();
    let Some(from) = kept.iter().position(|i| !extra(*i)) else {
        return String::new();
    };
    let to = kept.iter().rposition(|i| !extra(*i)).unwrap_or(from);
    let title: Vec<&str> = kept[from..=to].iter().map(|i| original[*i]).collect();
    let title = title.join(" ");
    // "Mit Eva" alone sounds odd.
    match lower[kept[from]] {
        "mit" => format!("Termin {title}"),
        "with" => format!("Appointment {title}"),
        _ => title,
    }
}

/// What a pomodoro is for: "Pomodoro für die Steuer". `runs`: one is going on,
/// then "Mein Ziel ist die Steuer" as well.
pub(crate) fn goal(text: &str, runs: bool) -> Option<String> {
    #[rustfmt::skip]
    const GOAL_IS: &[&str] = &[
        "mein ziel ist es", "mein ziel ist", "mein ziel:", "ich will", "my goal is to", "my goal is",
        "my goal:", "mi objetivo es", "mon objectif est de", "mon objectif est", "il mio obiettivo è",
        "o meu objetivo é", "meu objetivo é", "моя цель", "目標は", "내 목표는", "我的目标是",
    ];
    const FOR: &[&str] = &["für", "for", "mit dem ziel", "with the goal", ":"];
    let text = text.trim();
    let lower = text.to_lowercase();
    // Lower case may take another number of bytes.
    if lower.len() != text.len() || text.contains('?') {
        return None;
    }
    let cleaned = |from: usize| {
        let goal = text.get(from..)?.trim_matches(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    ':' | '-' | '–' | '.' | '!' | '。' | '…' | '„' | '“' | '"'
                )
        });
        (!goal.is_empty()).then(|| goal.to_owned())
    };
    if runs && let Some(lead) = GOAL_IS.iter().find(|lead| lower.starts_with(**lead)) {
        return cleaned(lead.len());
    }
    let after = lower.find("pomodoro")? + "pomodoro".len();
    let rest = &lower[after..];
    let begin = after + rest.len() - rest.trim_start().len();
    let lead = FOR.iter().find(|lead| lower[begin..].starts_with(**lead))?;
    let goal = cleaned(begin + lead.len())?;
    // "Pomodoro für 25 Minuten".
    let is_time = duration(&words(&goal.to_lowercase())).is_some();
    (!is_time).then_some(goal)
}

/// The user got done what the pomodoro was for. Only asked right after the
/// figure asked, so short words are enough.
pub(crate) fn is_done(text: &str, language: Language) -> bool {
    let done: &[&str] = match language {
        Language::De => &["geschafft", "fertig", "erledigt"],
        Language::En => &["done", "finished", "did it", "made it"],
        Language::Es => &["hecho", "terminado", "listo", "lista"],
        Language::Fr => &["terminé", "fini", "c'est fait"],
        Language::It => &["fatto", "finito"],
        Language::Pt => &["feito", "terminei", "pronto", "acabei"],
        Language::Ru => &["готово", "сделано", "закончил", "сделал"],
        Language::Ja => &["できた", "終わった", "おわった"],
        Language::Ko => &["다 했어", "다했어", "끝났어", "끝냈어"],
        Language::Zh => &["完成", "做完", "做好了"],
    };
    #[rustfmt::skip]
    const NOT_YET: &[&str] = &[
        "nicht", "noch", "fast", "not", "almost", "yet", "no", "casi", "pas", "presque", "non", "quasi",
        "não", "ainda", "не", "почти", "ещё",
    ];
    let lower = text.to_lowercase();
    let is_open = has(&words(&lower), NOT_YET)
        || ["まだ", "아직", "没", "还"]
            .iter()
            .any(|w| lower.contains(w));
    lower.chars().count() <= 40 && !is_open && done.iter().any(|w| lower.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monday, 2 March 2026, 9:00.
    fn now() -> ZonedDateTime {
        jiff::civil::date(2026, 3, 2)
            .at(9, 0, 0, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .expect("time")
    }

    #[test]
    fn hears_what_comes_back() {
        for (text, minutes) in [
            ("alle zwei stunden", 120),
            ("jede stunde", 60),
            ("jede halbe stunde", 30),
            ("alle 45 minuten", 45),
            ("stündlich", 60),
            ("every 90 minutes", 90),
            ("every hour", 60),
        ] {
            let heard = every(&words(text)).map(|(wish, _)| wish);
            assert_eq!(heard, Some(AlarmWish::Every { minutes }), "{text}");
        }
        for text in ["in zwei stunden", "jeden tag", "alle termine"] {
            assert_eq!(every(&words(text)), None, "{text}");
        }
    }

    #[test]
    fn hears_on_which_days() {
        use Weekday::{Friday as Fri, Monday as Mon, Thursday as Thu};
        let on = |days: &[Weekday]| Repeat::On(days.iter().copied().collect());
        for (text, wanted) in [
            ("um 8", Repeat::Once),
            ("am montag um 8", Repeat::Once),
            ("jeden tag um 8", Repeat::Daily),
            ("täglich um 8", Repeat::Daily),
            ("werktags um 8", Repeat::On(Weekdays::WORKDAYS)),
            ("every weekday at 8", Repeat::On(Weekdays::WORKDAYS)),
            ("jedes wochenende um 10", Repeat::On(Weekdays::WEEKEND)),
            ("jeden montag um 8", on(&[Mon])),
            ("montags und donnerstags um 8", on(&[Mon, Thu])),
            ("every friday at 5 pm", on(&[Fri])),
            ("on mondays and fridays", on(&[Mon, Fri])),
        ] {
            assert_eq!(repeat(&words(text)), wanted, "{text}");
        }
    }

    #[test]
    fn hears_appointments() {
        for (text, day, hour, minute, minutes, title) in [
            (
                "Termin morgen um 14 Uhr Zahnarzt",
                (3, 3),
                14,
                0,
                None,
                "Zahnarzt",
            ),
            (
                "Ich habe morgen um 14 Uhr ein Meeting für eine Stunde",
                (3, 3),
                14,
                0,
                Some(60),
                "Meeting",
            ),
            (
                "I have a meeting tomorrow at 14:00 for an hour",
                (3, 3),
                14,
                0,
                Some(60),
                "meeting",
            ),
            (
                "Trag am Freitag um halb drei einen Termin beim Friseur ein",
                (3, 6),
                14,
                30,
                None,
                "Friseur",
            ),
            (
                "Termin am 24.12. um 18:30 Familie",
                (12, 24),
                18,
                30,
                None,
                "Familie",
            ),
            (
                "Termin am 3. April um 9 Uhr mit Eva",
                (4, 3),
                9,
                0,
                None,
                "Termin mit Eva",
            ),
            (
                "Meeting mit Eva heute von 14 bis 15 Uhr",
                (3, 2),
                14,
                0,
                Some(60),
                "Meeting mit Eva",
            ),
            ("Meeting in 2 Stunden", (3, 2), 11, 0, None, "Meeting"),
            ("Termin in drei Tagen um 10 Uhr", (3, 5), 10, 0, None, ""),
            (
                "Appointment on January 5 at 3 pm: dentist",
                (1, 5),
                15,
                0,
                None,
                "dentist",
            ),
            ("Besprechung um 8:30", (3, 3), 8, 30, None, "Besprechung"),
            (
                "Termin nächsten Montag um 7 Uhr abends Kino",
                (3, 9),
                19,
                0,
                None,
                "Kino",
            ),
            (
                "add an appointment tomorrow at 3 dentist",
                (3, 3),
                15,
                0,
                None,
                "dentist",
            ),
        ] {
            let Some(Wish::Note(wish)) = hear(text, &now()) else {
                panic!("{text}: {:?}", hear(text, &now()));
            };
            assert_eq!((wish.day.month(), wish.day.day()), day, "{text}");
            assert_eq!(
                (wish.clock.hour, wish.clock.minute),
                (hour, minute),
                "{text}"
            );
            assert_eq!(wish.minutes, minutes, "{text}");
            assert_eq!(wish.title, title, "{text}");
        }
    }

    #[test]
    fn hears_the_other_wishes_about_appointments() {
        for (text, wish) in [
            ("Welche Termine habe ich?", Some(Wish::List)),
            ("Habe ich morgen um 14 Uhr einen Termin?", Some(Wish::List)),
            ("When is my next meeting?", Some(Wish::List)),
            (
                "Lösch den Termin beim Zahnarzt",
                Some(Wish::Cancel("Zahnarzt".into())),
            ),
            (
                "Der Termin beim Friseur fällt aus",
                Some(Wish::Cancel("Friseur".into())),
            ),
            ("Cancel the meeting", Some(Wish::Cancel("meeting".into()))),
            ("Lösch den Termin", Some(Wish::Cancel(String::new()))),
            ("Neuer Termin", Some(Wish::Unclear)),
            ("Das Meeting war um 14 Uhr", None),
            ("Das Meeting war langweilig", None),
            ("Erinnere mich um 14 Uhr an das Meeting", None),
            ("Wie wird das Wetter morgen um 14 Uhr?", None),
            ("Was hältst du von Meetings?", None),
        ] {
            assert_eq!(hear(text, &now()), wish, "{text}");
        }
    }

    #[test]
    fn hears_a_goal() {
        for (text, wanted) in [
            ("Pomodoro für die Steuer", Some("die Steuer")),
            ("Starte einen Pomodoro: Folien", Some("Folien")),
            ("Start a pomodoro for my essay!", Some("my essay")),
            ("Pomodoro für 25 Minuten", None),
            ("Pomodoro stopp", None),
            ("Mein Ziel ist die Steuer.", Some("die Steuer")),
            ("Meu objetivo é terminar o texto", Some("terminar o texto")),
            ("我的目标是写报告", Some("写报告")),
        ] {
            assert_eq!(goal(text, true).as_deref(), wanted, "{text}");
        }
        assert_eq!(goal("Mein Ziel ist die Steuer", false), None);
        assert!(is_done("Geschafft!", Language::De));
        assert!(is_done("다 했어", Language::Ko));
        assert!(!is_done("Noch nicht fertig", Language::De));
        assert!(!is_done("Wie spät ist es?", Language::De));
    }
}

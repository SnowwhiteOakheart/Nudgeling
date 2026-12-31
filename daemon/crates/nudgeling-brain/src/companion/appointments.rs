//! The user's appointments: when they are, how long they take and which of
//! them are meetings. They live in their own table of the memory
//! ([`MemoryStore::appointments`](crate::memory::MemoryStore::appointments));
//! this is the list the program works with.

use jiff::civil::Date;
use jiff::{ToSpan as _, ZonedDateTime};
use nudgeling_protocol::Language;

use crate::dates;

use super::alarms::{ClockTime, clean, on_date, when};
use super::lines::{self, Lines};

/// Most appointments at once.
pub const MOST: usize = 200;
/// Taken for granted if the user says nothing about the length.
pub const USUAL_MINUTES: u32 = 60;
/// Longest one.
pub const MOST_MINUTES: u32 = 24 * 60;
/// It reminds of an appointment this long before.
pub const LEAD_MS: i64 = 10 * MIN_MS;
const MIN_MS: i64 = 60_000;
/// Past ones stay this long, to ask how they were.
const KEEP_MS: i64 = 48 * 3_600_000;

/// Why an appointment was not noted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AppointmentError {
    /// The list is full.
    #[error("there are already {MOST} appointments")]
    Full,
    /// It would be over already.
    #[error("that time is over")]
    Past,
    /// Not a time of day or not a length.
    #[error("not a time or a length of 1 to {MOST_MINUTES} minutes")]
    Time,
}

/// What the user wants noted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppointmentWish {
    /// The day.
    pub day: Date,
    /// Local time.
    pub clock: ClockTime,
    /// How long; missing = [`USUAL_MINUTES`].
    pub minutes: Option<u32>,
    /// What, may be empty.
    pub title: String,
    /// The figure stays silent and out of the way meanwhile; missing = the
    /// title tells.
    pub is_meeting: Option<bool>,
}

/// One appointment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appointment {
    /// Number, for the user and the menu.
    pub id: u32,
    /// Beginning (ms since the epoch).
    pub starts_ms: i64,
    /// End (ms since the epoch).
    pub ends_ms: i64,
    /// What, may be empty.
    pub title: String,
    /// The figure is silent and out of the way meanwhile.
    pub is_meeting: bool,
    /// It reminded of it already.
    pub is_reminded: bool,
}

impl Appointment {
    /// Its title, or words that stand for it.
    #[must_use]
    pub fn title<'a>(&'a self, lines: &'a Lines) -> &'a str {
        if self.title.is_empty() {
            &lines.your_appointment
        } else {
            &self.title
        }
    }

    /// `"morgen um 14:00"`.
    #[must_use]
    pub fn when(&self, now: &ZonedDateTime, language: Language) -> String {
        when(self.starts_ms, now, lines::of(language))
    }

    /// `"morgen um 14:00 (Zahnarzt)"`, for lists that are read out.
    #[must_use]
    pub fn summary(&self, now: &ZonedDateTime, language: Language) -> String {
        let when = self.when(now, language);
        if self.title.is_empty() {
            return when;
        }
        format!("{when} ({})", self.title)
    }

    /// The same with its end, for the menu and the language model.
    #[must_use]
    pub fn describe(&self, now: &ZonedDateTime, language: Language) -> String {
        let mut out = self.when(now, language);
        if let Some(end) = dates::local(self.ends_ms, now.time_zone()) {
            out.push_str(&format!("–{}", end.strftime("%H:%M")));
        }
        if !self.title.is_empty() {
            out.push_str(&format!(", „{}“", self.title));
        }
        out
    }

    fn day(&self, now: &ZonedDateTime) -> Option<Date> {
        dates::local(self.starts_ms, now.time_zone()).map(|at| at.date())
    }

    const fn runs(&self, now_ms: i64) -> bool {
        self.starts_ms <= now_ms && now_ms < self.ends_ms
    }
}

/// Whether something with this title is a meeting, where nobody wants to be
/// disturbed.
#[must_use]
pub fn is_meeting(title: &str) -> bool {
    #[rustfmt::skip]
    const MEETINGS: &[&str] = &[
        "meeting", "besprechung", "sitzung", "konferenz", "call", "telefonat", "videoanruf", "daily",
        "standup", "stand-up", "jour fixe", "workshop", "präsentation", "vorstellungsgespräch",
        "interview", "webinar", "conference", "presentation", "réunion", "visio", "conférence",
        "reunión", "conferencia", "videollamada", "riunione", "conferenza", "videochiamata",
        "reunião", "conferência", "videochamada", "совещание", "созвон", "митинг", "конференция",
        "会议", "开会", "会議", "ミーティング", "打ち合わせ", "회의", "미팅",
    ];
    let lower = title.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .collect();
    MEETINGS.iter().any(|name| {
        if name.is_ascii() && name.len() <= 5 {
            // "Call", but not "calligraphy".
            words.contains(name)
        } else {
            lower.contains(name)
        }
    })
}

/// All appointments, the next one first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Appointments(Vec<Appointment>);

impl Appointments {
    /// As they were stored.
    #[must_use]
    pub fn new(mut all: Vec<Appointment>) -> Self {
        all.sort_by_key(|a| (a.starts_ms, a.id));
        Self(all)
    }

    /// All of them, past ones too.
    #[must_use]
    pub fn all(&self) -> &[Appointment] {
        &self.0
    }

    /// Those that are not over.
    pub fn ahead(&self, now_ms: i64) -> impl Iterator<Item = &Appointment> {
        self.0.iter().filter(move |a| a.ends_ms > now_ms)
    }

    /// Notes one.
    ///
    /// # Errors
    /// [`AppointmentError`] if the list is full or the time makes no sense.
    pub fn add(
        &mut self,
        wish: &AppointmentWish,
        now: &ZonedDateTime,
    ) -> Result<Appointment, AppointmentError> {
        let now_ms = now.timestamp().as_millisecond();
        if self.ahead(now_ms).count() >= MOST {
            return Err(AppointmentError::Full);
        }
        let minutes = wish.minutes.unwrap_or(USUAL_MINUTES);
        if !(1..=MOST_MINUTES).contains(&minutes) {
            return Err(AppointmentError::Time);
        }
        let starts_ms = wish
            .clock
            .time()
            .and_then(|time| on_date(wish.day, time, now))
            .ok_or(AppointmentError::Time)?;
        let ends_ms = starts_ms + i64::from(minutes) * MIN_MS;
        if ends_ms <= now_ms {
            return Err(AppointmentError::Past);
        }
        let title = clean(&wish.title);
        let id = (1..)
            .find(|id| self.0.iter().all(|a| a.id != *id))
            .unwrap_or(u32::MAX);
        let appointment = Appointment {
            id,
            starts_ms,
            ends_ms,
            is_meeting: wish.is_meeting.unwrap_or_else(|| is_meeting(&title)),
            title,
            // Whoever just said so needs no reminder.
            is_reminded: starts_ms - now_ms <= LEAD_MS,
        };
        self.0.push(appointment.clone());
        self.0.sort_by_key(|a| (a.starts_ms, a.id));
        Ok(appointment)
    }

    /// Removes one.
    pub fn cancel(&mut self, id: u32) -> Option<Appointment> {
        let index = self.0.iter().position(|a| a.id == id)?;
        Some(self.0.remove(index))
    }

    /// The one ahead the user means by `text`; `None` if it could be several.
    /// Without words it is the only one there is.
    #[must_use]
    pub fn meant(&self, text: &str, now_ms: i64) -> Option<&Appointment> {
        let wanted = text.trim().to_lowercase();
        let mut like = self.ahead(now_ms).filter(|a| {
            let title = a.title.to_lowercase();
            wanted.is_empty()
                || !title.is_empty() && (title.contains(&wanted) || wanted.contains(&title))
        });
        let first = like.next()?;
        like.next().is_none().then_some(first)
    }

    /// The one it should remind of now, once.
    pub fn take_reminder(&mut self, now_ms: i64) -> Option<Appointment> {
        let due = self
            .0
            .iter_mut()
            .find(|a| !a.is_reminded && a.starts_ms - LEAD_MS <= now_ms && now_ms < a.ends_ms)?;
        due.is_reminded = true;
        Some(due.clone())
    }

    /// Nobody heard the reminder: once more later.
    pub fn put_back(&mut self, id: u32) {
        if let Some(known) = self.0.iter_mut().find(|a| a.id == id) {
            known.is_reminded = false;
        }
    }

    /// The meeting that goes on, the one that ends last.
    #[must_use]
    pub fn meeting(&self, now_ms: i64) -> Option<&Appointment> {
        self.0
            .iter()
            .filter(|a| a.is_meeting && a.runs(now_ms))
            .max_by_key(|a| a.ends_ms)
    }

    /// The meeting is over earlier; `false` if there is none.
    pub fn end_meeting(&mut self, now_ms: i64) -> bool {
        let mut ended = false;
        for appointment in &mut self.0 {
            if appointment.is_meeting && appointment.runs(now_ms) {
                appointment.ends_ms = now_ms;
                ended = true;
            }
        }
        ended
    }

    /// Those that begin on the day of `now` and are not over.
    pub fn today<'a>(&'a self, now: &'a ZonedDateTime) -> impl Iterator<Item = &'a Appointment> {
        let today = now.date();
        self.ahead(now.timestamp().as_millisecond())
            .filter(move |a| a.day(now) == Some(today))
    }

    /// Those of today that have begun.
    pub fn earlier<'a>(&'a self, now: &'a ZonedDateTime) -> impl Iterator<Item = &'a Appointment> {
        let (today, now_ms) = (now.date(), now.timestamp().as_millisecond());
        self.0
            .iter()
            .filter(move |a| a.starts_ms <= now_ms && a.day(now) == Some(today))
    }

    /// The last one of the day before, if it has a title to ask about.
    #[must_use]
    pub fn yesterday(&self, now: &ZonedDateTime) -> Option<&Appointment> {
        let yesterday = now.date() - 1.days();
        self.0
            .iter()
            .rfind(|a| !a.title.is_empty() && a.day(now) == Some(yesterday))
    }

    /// Drops what is long over; `true` if there was something.
    pub fn clear_past(&mut self, now_ms: i64) -> bool {
        let before = self.0.len();
        self.0.retain(|a| a.ends_ms + KEEP_MS > now_ms);
        self.0.len() < before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::moment;

    fn time(day: u32, hour: u32, minute: u32) -> ZonedDateTime {
        moment(3, day, hour, minute)
    }

    fn wish(day: u32, hour: u32, title: &str) -> AppointmentWish {
        AppointmentWish {
            day: crate::dates::date(2026, 3, day).expect("day"),
            clock: ClockTime { hour, minute: 0 },
            minutes: None,
            title: title.to_owned(),
            is_meeting: None,
        }
    }

    #[test]
    fn reminds_once_before_it_begins() {
        let now = time(2, 9, 0);
        let mut all = Appointments::default();
        let dentist = all.add(&wish(3, 14, " *Zahnarzt* "), &now).expect("add");
        assert_eq!(dentist.title, "Zahnarzt");
        assert!(!dentist.is_meeting && !dentist.is_reminded);
        assert_eq!(
            dentist.describe(&now, Language::De),
            "morgen um 14:00–15:00, „Zahnarzt“"
        );
        let at = |hour, minute| time(3, hour, minute).timestamp().as_millisecond();
        assert_eq!(all.take_reminder(at(13, 49)), None);
        assert!(all.take_reminder(at(13, 50)).is_some());
        assert_eq!(all.take_reminder(at(13, 51)), None);
        all.put_back(dentist.id);
        assert!(all.take_reminder(at(14, 30)).is_some(), "it still goes on");
        all.put_back(dentist.id);
        assert_eq!(all.take_reminder(at(15, 0)), None, "over");
        assert!(all.add(&wish(2, 9, ""), &now).expect("add").is_reminded);
    }

    #[test]
    fn a_meeting_goes_on_until_its_end_or_until_the_user_says_so() {
        let now = time(2, 9, 0);
        let mut all = Appointments::default();
        all.add(&wish(2, 10, "Team-Meeting"), &now).expect("add");
        all.add(&wish(2, 10, "Zahnarzt"), &now).expect("add");
        let at = |hour, minute| time(2, hour, minute).timestamp().as_millisecond();
        assert_eq!(all.meeting(at(9, 59)), None);
        let runs = all.meeting(at(10, 0)).expect("runs");
        assert_eq!(runs.title, "Team-Meeting");
        assert_eq!(all.meeting(at(11, 0)), None);
        assert!(all.end_meeting(at(10, 20)));
        assert_eq!(all.meeting(at(10, 20)), None);
        assert!(!all.end_meeting(at(10, 21)));
    }

    #[test]
    fn knows_meetings_by_their_names() {
        for title in ["Teammeeting", "Call mit Eva", "Réunion", "会議", "Созвон"] {
            assert!(is_meeting(title), "{title}");
        }
        for title in ["", "Zahnarzt", "Calligraphy", "Kino mit Eva"] {
            assert!(!is_meeting(title), "{title}");
        }
    }

    #[test]
    fn finds_the_one_that_is_meant() {
        let now = time(2, 9, 0);
        let now_ms = now.timestamp().as_millisecond();
        let mut all = Appointments::default();
        assert_eq!(all.meant("", now_ms), None);
        all.add(&wish(3, 14, "Zahnarzt"), &now).expect("add");
        assert!(all.meant("", now_ms).is_some());
        all.add(&wish(4, 14, "Friseur"), &now).expect("add");
        assert_eq!(all.meant("", now_ms), None, "which one?");
        let found = all.meant("den zahnarzt", now_ms).expect("found");
        assert_eq!(found.title, "Zahnarzt");
        assert_eq!(all.meant("Kino", now_ms), None);
    }

    #[test]
    fn yesterday_stays_for_a_question_and_then_goes() {
        let mut all = Appointments::default();
        all.add(&wish(2, 14, "Kino"), &time(2, 9, 0)).expect("add");
        let today = time(3, 9, 0);
        assert!(!all.clear_past(today.timestamp().as_millisecond()));
        assert_eq!(all.today(&today).count(), 0);
        assert_eq!(
            all.yesterday(&today).map(|a| a.title.as_str()),
            Some("Kino")
        );
        assert!(all.clear_past(time(4, 16, 0).timestamp().as_millisecond()));
        assert!(all.all().is_empty());
    }

    #[test]
    fn refuses_what_makes_no_sense() {
        let now = time(2, 9, 0);
        let mut all = Appointments::default();
        assert_eq!(all.add(&wish(2, 7, ""), &now), Err(AppointmentError::Past));
        assert_eq!(all.add(&wish(3, 25, ""), &now), Err(AppointmentError::Time));
        for minutes in [0, 1441] {
            let wish = AppointmentWish {
                minutes: Some(minutes),
                ..wish(3, 9, "")
            };
            assert_eq!(all.add(&wish, &now), Err(AppointmentError::Time));
        }
        for _ in 0..MOST {
            all.add(&wish(3, 9, ""), &now).expect("add");
        }
        assert_eq!(all.add(&wish(3, 9, ""), &now), Err(AppointmentError::Full));
    }
}

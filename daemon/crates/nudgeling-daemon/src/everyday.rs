//! The user's day as all of the daemon sees it: the appointments, whether a
//! meeting is going on, and the modes that hold the figure back
//! ([`Discretion`]). Menu, voice and tools change it here.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::ZonedDateTime;
use nudgeling_brain::companion::appointments::{
    Appointment, AppointmentError, AppointmentWish, Appointments,
};
use nudgeling_brain::companion::lines::{self, Topic, fill};
use nudgeling_brain::companion::routine::DayAhead;
use nudgeling_brain::dates;
use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::{AppointmentItem, DaemonToStage, Language};

use crate::backup::Backups;
use crate::discretion::Discretion;
use crate::life::{self, SharedCompanion};
use crate::settings::{Settings, SharedSettings};

/// A mode the user switches by voice or in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// It keeps to this monitor.
    Stay,
    /// Others watch.
    Public,
}

/// Cheap to clone.
#[derive(Debug, Clone)]
pub struct Everyday {
    settings: SharedSettings,
    companion: SharedCompanion,
    list: Arc<Mutex<Appointments>>,
    memory: Option<Arc<dyn MemoryStore>>,
    backups: Option<Backups>,
    /// One writes after the other, each what is there by then.
    writing: Arc<tokio::sync::Mutex<()>>,
}

impl Everyday {
    /// Reads the appointments from `memory` (blocking).
    #[must_use]
    pub fn load(
        settings: SharedSettings,
        companion: SharedCompanion,
        memory: Option<Arc<dyn MemoryStore>>,
    ) -> Self {
        let stored = memory.as_ref().map(|m| m.appointments());
        let all = stored.transpose().unwrap_or_else(|err| {
            tracing::warn!(%err, "cannot load the appointments");
            None
        });
        Self {
            settings,
            companion,
            list: Arc::new(Mutex::new(Appointments::new(all.unwrap_or_default()))),
            memory,
            backups: None,
            writing: Arc::default(),
        }
    }

    /// What the user deletes disappears from `backups` as well.
    #[must_use]
    pub fn with_backups(mut self, backups: Backups) -> Self {
        self.backups = Some(backups);
        self
    }

    fn lock(&self) -> MutexGuard<'_, Appointments> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn words(&self, topic: Topic) -> String {
        life::lock(&self.companion).words(topic)
    }

    fn language(&self) -> Language {
        life::lock(&self.companion).language()
    }

    /// What holds it back at `now_ms`.
    #[must_use]
    pub fn discretion_at(&self, now_ms: i64) -> Discretion {
        let meeting = self.lock().meeting(now_ms).is_some();
        Discretion::of(&self.settings.get(), meeting)
    }

    /// What holds it back right now.
    #[must_use]
    pub fn discretion(&self) -> Discretion {
        self.discretion_at(ZonedDateTime::now().timestamp().as_millisecond())
    }

    // --- Appointments -----------------------------------------------------------

    /// Notes an appointment.
    ///
    /// # Errors
    /// See [`AppointmentError`].
    pub fn add(
        &self,
        wish: &AppointmentWish,
        now: &ZonedDateTime,
    ) -> Result<Appointment, AppointmentError> {
        let added = self.lock().add(wish, now)?;
        self.store();
        Ok(added)
    }

    /// The same, with what it says about it.
    pub fn notes(&self, wish: &AppointmentWish, now: &ZonedDateTime) -> String {
        match self.add(wish, now) {
            Ok(added) => {
                let language = self.language();
                if !self.discretion().may_tell_private() {
                    return lines::of(language).all_right.clone();
                }
                let title = added.title(lines::of(language));
                let line = self.words(Topic::AppointmentSet);
                // The user's words go in last: they may look like a place.
                fill(
                    &line,
                    &[("{when}", &added.when(now, language)), ("{title}", title)],
                )
            }
            Err(err) => {
                tracing::info!(%err, "appointment not noted");
                self.words(Topic::AppointmentFailed)
            }
        }
    }

    /// The user deletes the appointment `id`.
    pub fn cancel(&self, id: u32) -> Option<Appointment> {
        let gone = self.lock().cancel(id)?;
        self.store();
        if let Some(backups) = &self.backups {
            backups.forget();
        }
        Some(gone)
    }

    /// Deletes the one that `text` names, with what it says about it.
    pub fn cancels(&self, text: &str, now_ms: i64) -> String {
        let meant = self.lock().meant(text, now_ms).map(|a| a.id);
        let Some(gone) = meant.and_then(|id| self.cancel(id)) else {
            return self.words(Topic::AppointmentUnknown);
        };
        let lines = lines::of(self.language());
        if !self.discretion().may_tell_private() {
            return lines.all_right.clone();
        }
        let title = gone.title(lines).to_owned();
        fill(&self.words(Topic::AppointmentGone), &[("{title}", &title)])
    }

    /// Those that are not over, for the language model.
    #[must_use]
    pub fn described(&self, now: &ZonedDateTime) -> Vec<String> {
        let language = self.language().of_prompts().shown().spoken();
        self.lock()
            .ahead(now.timestamp().as_millisecond())
            .map(|a| {
                let meeting = if a.is_meeting { " (meeting)" } else { "" };
                format!("Nr. {}: {}{meeting}", a.id, a.describe(now, language))
            })
            .collect()
    }

    /// Says what is in the calendar; keeps it to itself if others watch.
    pub fn says_appointments(&self, now: &ZonedDateTime) -> String {
        /// More nobody wants to hear.
        const MOST: usize = 5;
        let now_ms = now.timestamp().as_millisecond();
        if !self.discretion_at(now_ms).may_tell_private() {
            return self.words(Topic::NotInPublic);
        }
        let language = self.language();
        let list: Vec<String> = self
            .lock()
            .ahead(now_ms)
            .take(MOST)
            .map(|a| a.summary(now, language))
            .collect();
        if list.is_empty() {
            return self.words(Topic::AppointmentsNone);
        }
        fill(
            &self.words(Topic::AppointmentsAre),
            &[("{list}", &list.join(", "))],
        )
    }

    /// What the day brings, for the first greeting.
    #[must_use]
    pub fn day_ahead(&self, now: &ZonedDateTime) -> DayAhead {
        let language = self.language();
        let list = self.lock();
        DayAhead {
            appointments: list.today(now).map(|a| a.summary(now, language)).collect(),
            yesterday: list.yesterday(now).map(|a| a.title.clone()),
        }
    }

    /// The appointments of today that have begun, as it says them.
    #[must_use]
    pub fn day_back(&self, now: &ZonedDateTime) -> Vec<String> {
        let language = self.language();
        let list = self.lock();
        list.earlier(now)
            .map(|a| a.summary(now, language))
            .collect()
    }

    /// The appointment that begins soon and its reminder, once.
    pub fn take_reminder(&self, now: &ZonedDateTime) -> Option<(u32, String)> {
        let now_ms = now.timestamp().as_millisecond();
        let due = self.lock().take_reminder(now_ms)?;
        self.store();
        let language = self.language();
        let line = if self.discretion_at(now_ms).may_tell_private() {
            let title = due.title(lines::of(language));
            fill(
                &self.words(Topic::AppointmentSoon),
                &[("{when}", &due.when(now, language)), ("{title}", title)],
            )
        } else {
            self.words(Topic::AppointmentSoonDiscreet)
        };
        Some((due.id, line))
    }

    /// Nobody heard the reminder: it comes again.
    pub fn put_back(&self, id: u32) {
        self.lock().put_back(id);
        self.store();
    }

    /// Lets go of what is long over.
    pub fn clear_past(&self, now_ms: i64) {
        if self.lock().clear_past(now_ms) {
            self.store();
        }
    }

    // --- Modes ------------------------------------------------------------------

    /// The meeting is over earlier; `false` if there is none.
    pub fn end_meeting(&self, now_ms: i64) -> bool {
        let ended = self.lock().end_meeting(now_ms);
        if ended {
            self.store();
        }
        ended
    }

    /// The same, with what it says about it.
    pub fn ends_meeting(&self, now_ms: i64) -> String {
        self.words(if self.end_meeting(now_ms) {
            Topic::MeetingOver
        } else {
            Topic::MeetingNone
        })
    }

    /// Switches a mode, with what it says about it. The program stores it and
    /// tells the menu.
    pub fn switch(&self, mode: Mode, on: bool) -> String {
        self.settings.change(|s| match mode {
            Mode::Stay => s.stay(on),
            Mode::Public => s.in_public = on,
        });
        if mode == Mode::Public {
            life::lock(&self.companion).set_discreet(on);
        }
        self.words(match (mode, on) {
            (Mode::Stay, true) => Topic::StayOn,
            (Mode::Stay, false) => Topic::StayOff,
            (Mode::Public, true) => Topic::StreamOn,
            (Mode::Public, false) => Topic::StreamOff,
        })
    }

    /// It stays on this monitor until the program ends or it may go again.
    pub fn stays_for_now(&self) -> String {
        self.settings.change(Settings::stay_for_now);
        self.words(Topic::StayOn)
    }

    /// All of it for the menu.
    #[must_use]
    pub fn for_stage(&self, now: &ZonedDateTime) -> DaemonToStage {
        let settings = self.settings.get();
        let language = settings.ui_language.spoken();
        let now_ms = now.timestamp().as_millisecond();
        let list = self.lock();
        DaemonToStage::Everyday {
            appointments: list
                .ahead(now_ms)
                .map(|a| AppointmentItem {
                    id: a.id,
                    text: a.describe(now, language),
                })
                .collect(),
            meeting: list.meeting(now_ms).and_then(|a| {
                let end = dates::local(a.ends_ms, now.time_zone())?;
                Some(end.strftime("%H:%M").to_string())
            }),
            morning_summary: settings.morning_summary,
            evening_chat: settings.evening_chat,
            closes_at: settings.closes_at,
            drink_minutes: settings.drink_minutes,
            eyes_minutes: settings.eyes_minutes,
            moves_minutes: settings.moves_minutes,
            stays_on_monitor: settings.stays_on_monitor,
            in_public: settings.in_public,
            still_in_public: settings.still_in_public,
        }
    }

    /// Writes the list in the background. Without a runtime (tests) nobody waits
    /// for it.
    fn store(&self) {
        let Some(memory) = self.memory.clone() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let it = self.clone();
        runtime.spawn(async move { it.write(memory).await });
    }

    async fn write(&self, memory: Arc<dyn MemoryStore>) {
        let _turn = self.writing.lock().await;
        let all = self.lock().all().to_vec();
        let kept = tokio::task::spawn_blocking(move || memory.keep_appointments(&all)).await;
        match kept {
            Ok(Ok(())) => {}
            Ok(Err(err)) => tracing::warn!(%err, "appointments not stored"),
            Err(err) => tracing::warn!(%err, "appointments not stored"),
        }
    }

    /// Writes everything, for the end of the program.
    pub async fn stored(&self) {
        if let Some(memory) = self.memory.clone() {
            self.write(memory).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan as _;
    use nudgeling_brain::companion::alarms::ClockTime;
    use nudgeling_brain::companion::needs::Temperament;
    use nudgeling_brain::memory::SqliteMemoryStore;

    fn at(hour: i8, minute: i8) -> ZonedDateTime {
        jiff::civil::date(2026, 3, 2)
            .at(hour, minute, 0, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .expect("time")
    }

    fn wish(hour: u32, title: &str) -> AppointmentWish {
        AppointmentWish {
            day: dates::date(2026, 3, 2).expect("day"),
            clock: ClockTime { hour, minute: 0 },
            minutes: None,
            title: title.into(),
            is_meeting: None,
        }
    }

    fn everyday(memory: Option<Arc<dyn MemoryStore>>) -> Everyday {
        let companion = life::load_companion(None, Temperament::Curious, 1);
        Everyday::load(SharedSettings::default(), companion, memory)
    }

    #[tokio::test]
    async fn appointments_survive_a_restart_until_the_user_deletes_them() {
        let memory: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
        let it = everyday(Some(Arc::clone(&memory)));
        let line = it.notes(&wish(14, "Zahnarzt"), &at(9, 0));
        assert!(
            line.contains("Zahnarzt") && line.contains("14:00"),
            "{line}"
        );
        it.add(&wish(16, "Meeting"), &at(9, 0)).expect("add");
        // Those written in the background wait for their turn before the second.
        it.stored().await;
        it.stored().await;
        let again = everyday(Some(Arc::clone(&memory)));
        assert_eq!(again.described(&at(9, 0)).len(), 2);
        let now_ms = at(9, 0).timestamp().as_millisecond();
        assert!(again.cancels("Zahnarzt", now_ms).contains("Zahnarzt"));
        again.stored().await;
        let left = memory.appointments().expect("read");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].title, "Meeting");
    }

    #[test]
    fn a_meeting_makes_it_silent_until_it_ends() {
        let it = everyday(None);
        it.add(&wish(14, "Meeting"), &at(9, 0)).expect("add");
        let ms = |hour, minute| at(hour, minute).timestamp().as_millisecond();
        assert!(it.discretion_at(ms(13, 59)).may_speak());
        assert!(!it.discretion_at(ms(14, 0)).may_speak());
        let DaemonToStage::Everyday { meeting, .. } = it.for_stage(&at(14, 0)) else {
            panic!("the day");
        };
        assert_eq!(meeting.as_deref(), Some("15:00"));
        assert!(it.discretion_at(ms(15, 0)).may_speak(), "over");
        let over = it.ends_meeting(ms(14, 10));
        assert!(it.discretion_at(ms(14, 10)).may_speak());
        assert_ne!(over, it.ends_meeting(ms(14, 11)), "there is none any more");
    }

    #[test]
    fn in_public_nobody_hears_of_appointments() {
        let it = everyday(None);
        it.add(&wish(14, "Zahnarzt"), &at(9, 0)).expect("add");
        assert!(it.says_appointments(&at(9, 0)).contains("Zahnarzt"));
        it.switch(Mode::Public, true);
        assert!(!it.says_appointments(&at(9, 0)).contains("Zahnarzt"));
        assert!(life::lock(&it.companion).is_discreet());
        let (id, line) = it.take_reminder(&at(13, 52)).expect("due");
        assert!(!line.contains("Zahnarzt") && !line.contains('{'), "{line}");
        it.put_back(id);
        it.switch(Mode::Public, false);
        let (_, line) = it.take_reminder(&at(13, 53)).expect("again");
        assert!(line.contains("Zahnarzt"), "{line}");
        assert_eq!(it.take_reminder(&at(13, 54)), None);
    }

    #[test]
    fn tells_what_the_day_brings() {
        let it = everyday(None);
        assert_eq!(it.day_ahead(&at(9, 0)), DayAhead::default());
        it.add(&wish(14, "Kino"), &at(9, 0)).expect("add");
        let today = it.day_ahead(&at(9, 0));
        assert!(today.appointments[0].contains("Kino"));
        let tomorrow = at(9, 0) + 1.days();
        let day = it.day_ahead(&tomorrow);
        assert!(day.appointments.is_empty());
        assert_eq!(day.yesterday.as_deref(), Some("Kino"));
    }

    #[test]
    fn stays_where_it_is_until_it_may_go() {
        let it = everyday(None);
        it.settings.change(|s| s.home = Some(Default::default()));
        it.switch(Mode::Stay, true);
        assert!(!it.discretion_at(0).may_change_monitor());
        assert_eq!(it.settings.get().home, None, "where it stands now");
        it.switch(Mode::Stay, false);
        assert!(it.discretion_at(0).may_change_monitor());
        // Said, that is forgotten with the next start; the menu's is not.
        let memory = nudgeling_brain::memory::SqliteMemoryStore::open_in_memory().expect("memory");
        let stored = || {
            it.settings.get().save(&memory).expect("saved");
            Settings::load(Some(&memory), Settings::default()).stays_on_monitor
        };
        it.stays_for_now();
        assert!(!it.discretion_at(0).may_change_monitor() && !stored());
        it.switch(Mode::Stay, true);
        it.stays_for_now();
        assert!(!it.discretion_at(0).may_change_monitor() && stored());
    }
}

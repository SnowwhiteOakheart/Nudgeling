//! The buddy's life with the user, independent of any language model: a bond
//! that grows with care, habits it picks up, needs that rise and fall, whether
//! the user is there, how it takes being touched, and the user's alarms.
//!
//! Everything here is pure: time ([`Now`]) and randomness are passed in, and
//! nothing touches the OS, the network or the stage. [`Companion`] bundles the
//! parts; the daemon turns its [`Reaction`]s into gestures and speech.
//!
//! Ported from OtakuSoul's desktop pet (`src/components/companion`) by the
//! same author, relicensed under MIT.

pub mod alarms;
pub mod bond;
pub mod habits;
pub mod lines;
pub mod needs;
pub mod presence;
pub mod touch;
pub mod will;

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike};
use nudgeling_protocol::{
    BoardResult, Descent, Expression, Food, Gesture, HideState, Language, UiLanguage,
};
use serde::{Deserialize, Serialize};

use crate::mood::{Stimulus, XorShift};
use alarms::{Alarm, AlarmError, AlarmList, AlarmWish, Phase, Pomodoro};
use bond::{Bond, Care};
use habits::Habits;
use lines::Lines;
use needs::{Happening, IdleAction, Needs, Taste, Temperament};
use presence::{Greeting, Presence};
use touch::{TouchMemory, TouchReaction};
use will::{Excuse, Will};

/// A new day together starts at this hour, not at midnight: somebody working
/// late is still in the same day.
const DAY_STARTS_HOUR: i64 = 4;
/// A greeting that could not be shown for this long is dropped.
const GREETING_VALID_MS: i64 = 10 * 60_000;
/// Falls from this height on (pixels) hurt.
const HARD_LANDING_PX: u32 = 450;
/// Share of small touches that get a spoken answer.
const CHATTY_SHARE: f32 = 0.35;

/// A moment as the companion sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// Milliseconds since the Unix epoch.
    pub ms: i64,
    /// Day together (local calendar day, starting at 4 a.m.).
    pub day: NaiveDate,
    /// Local minute of the day, `0..1440`.
    pub minute: u16,
}

impl Now {
    /// Reads a zoned time.
    #[must_use]
    pub fn at<Tz: TimeZone>(time: &DateTime<Tz>) -> Self {
        let local = time.naive_local();
        Self {
            ms: time.timestamp_millis(),
            day: (local - Duration::hours(DAY_STARTS_HOUR)).date(),
            minute: u16::try_from(local.hour() * 60 + local.minute()).unwrap_or(0),
        }
    }

    /// Local hour, `0..24`.
    #[must_use]
    pub const fn hour(&self) -> u16 {
        self.minute / 60
    }
}

/// What the buddy does about something that happened.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reaction {
    /// Effect on the mood.
    pub stimulus: Option<Stimulus>,
    /// Face and how long it stays, in milliseconds.
    pub face: Option<(Expression, u32)>,
    /// Body gesture.
    pub gesture: Option<Gesture>,
    /// Words.
    pub line: Option<String>,
}

/// Everything that survives a restart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CompanionState {
    /// Bond with the user.
    pub bond: Bond,
    /// What it picked up about everyday life.
    pub habits: Habits,
    /// Needs and what happened today.
    pub needs: Needs,
    /// Its last snacks, newest last.
    pub meals: Vec<Food>,
    /// The user's alarms.
    pub alarms: AlarmList,
    /// Running pomodoro.
    pub pomodoro: Option<Pomodoro>,
    /// When it last saw the user (ms since the epoch, 0 = never).
    pub seen_ms: i64,
}

/// What it thinks of a program on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opinion {
    /// Likes it.
    Good,
    /// Can stay.
    Fine,
    /// Wants to throw it away.
    Trash,
}

impl Opinion {
    /// Always the same about the same program.
    #[must_use]
    pub fn of(name: &str) -> Self {
        let sum = name
            .to_lowercase()
            .bytes()
            .fold(7u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b.into()));
        match (sum ^ (sum >> 13)) % 10 {
            0..=3 => Self::Good,
            4..=6 => Self::Fine,
            _ => Self::Trash,
        }
    }
}

/// The companion's inner life.
#[derive(Debug)]
pub struct Companion {
    state: CompanionState,
    language: Language,
    temperament: Temperament,
    presence: Presence,
    touch: TouchMemory,
    will: Will,
    rng: XorShift,
    met: bool,
    greeting: Option<(i64, Greeting, bool)>,
    level_up: Option<usize>,
    next_idle_ms: i64,
    dirty: bool,
}

impl Companion {
    /// Continues from a stored state. `seed` makes its choices reproducible.
    #[must_use]
    pub fn new(state: CompanionState, temperament: Temperament, seed: u64, now: Now) -> Self {
        Self {
            state,
            language: Language::default(),
            temperament,
            presence: Presence::new(now.ms),
            touch: TouchMemory::default(),
            will: Will::default(),
            rng: XorShift::new(seed),
            met: false,
            greeting: None,
            level_up: None,
            next_idle_ms: now.ms + 60_000,
            dirty: false,
        }
    }

    /// Speaks `language` from now on.
    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    /// The language it speaks.
    #[must_use]
    pub const fn language(&self) -> Language {
        self.language
    }

    fn lines(&self) -> &'static Lines {
        lines::of(self.language)
    }

    /// The persistent part.
    #[must_use]
    pub const fn state(&self) -> &CompanionState {
        &self.state
    }

    /// The state if it changed since the last call.
    pub fn take_unsaved(&mut self) -> Option<CompanionState> {
        std::mem::take(&mut self.dirty).then(|| self.state.clone())
    }

    /// The state could not be stored: offer it again.
    pub fn mark_unsaved(&mut self) {
        self.dirty = true;
    }

    fn care(&mut self, now: Now, care: Care) {
        if let Some(level) = self.state.bond.care(now.day, care) {
            self.level_up = Some(level);
        }
        self.state.habits.did(care);
        self.dirty = true;
    }

    // --- Presence -----------------------------------------------------------

    /// The user did something at the computer (any key or mouse input).
    pub fn user_active(&mut self, now: Now) {
        let gap = if self.met {
            self.presence.active(now.ms)
        } else {
            self.presence.active(now.ms);
            now.ms - self.state.seen_ms
        };
        let first = !std::mem::replace(&mut self.met, true);
        // Only an arrival counts as a visit, not a day changing mid-work.
        if first || gap >= presence::PAUSE_MS {
            let punctual = self.state.habits.is_punctual(now.minute);
            let visit = self.state.bond.visit(now.day);
            if visit.new_day {
                self.state.habits.arrived(now.minute);
                self.dirty = true;
            }
            if visit.level_up.is_some() {
                self.level_up = visit.level_up;
            }
            if let Some(greeting) = presence::greeting_for(visit, gap, now.hour()) {
                self.greeting = Some((now.ms, greeting, punctual));
            }
        }
        // Stored about once a minute, that is precise enough.
        if now.ms - self.state.seen_ms >= 60_000 {
            self.state.seen_ms = now.ms;
            self.dirty = true;
        }
    }

    /// The user is at the computer.
    #[must_use]
    pub fn user_present(&self, now: Now) -> bool {
        self.met && self.presence.is_present(now.ms)
    }

    /// It pushed a window to get attention.
    pub fn nudged(&mut self) -> Reaction {
        Reaction {
            stimulus: Some(Stimulus::Custom {
                energy: -0.05,
                valence: 0.1,
                playfulness: -0.1,
            }),
            face: Some((Expression::Happy, 2500)),
            line: Some(self.lines().nudged(&mut self.rng)),
            ..Reaction::default()
        }
    }

    /// It peeks over a window.
    pub fn peeking(&mut self) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 4000)),
            line: Some(self.lines().peeking(&mut self.rng)),
            ..Reaction::default()
        }
    }

    /// It threw a copy away: the real icon is still there.
    pub fn threw_away(&mut self) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 2500)),
            line: Some(self.lines().icon_was_a_copy(&mut self.rng)),
            ..Reaction::default()
        }
    }

    /// It has a look at an icon of the desktop.
    pub fn judged(&mut self, opinion: Opinion, name: &str) -> Reaction {
        let face = match opinion {
            Opinion::Good => Expression::Happy,
            Opinion::Fine => Expression::Neutral,
            Opinion::Trash => Expression::Angry,
        };
        Reaction {
            face: Some((face, 3500)),
            line: Some(self.lines().icon(opinion, name, &mut self.rng)),
            ..Reaction::default()
        }
    }

    /// It made a window narrower to have room.
    pub fn squeezed(&mut self) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 3000)),
            gesture: Some(Gesture::Dance),
            line: Some(self.lines().squeezed(&mut self.rng)),
            ..Reaction::default()
        }
    }

    /// A die for small decisions (0..1).
    pub fn roll(&mut self) -> f32 {
        self.rng.next_f32()
    }

    /// The user asks it to do something: `None` = it does it. `hard`: takes
    /// strength, not just a nod; `grumpy`: it is in a bad mood.
    pub fn excuse(&mut self, now: Now, hard: bool, grumpy: bool) -> Option<Excuse> {
        self.will.excuse(
            now.ms,
            hard,
            grumpy,
            self.state.needs.levels,
            self.temperament,
            &mut self.rng,
        )
    }

    /// The greeting that is due, once.
    pub fn take_greeting(&mut self, now: Now) -> Option<Reaction> {
        let (at, greeting, punctual) = self.greeting.take()?;
        if now.ms - at > GREETING_VALID_MS {
            return None;
        }
        Some(Reaction {
            stimulus: Some(Stimulus::UserGreeted),
            face: Some((Expression::Happy, 2500)),
            gesture: Some(if greeting == Greeting::Morning {
                Gesture::Stretch
            } else {
                Gesture::Wave
            }),
            line: Some(self.lines().greeting(
                greeting,
                punctual,
                self.state.bond.days,
                &mut self.rng,
            )),
        })
    }

    /// Words for a bond level reached since the last call, or for a gift the
    /// user does not know about yet.
    pub fn take_level_up(&mut self) -> Option<Reaction> {
        let lines = self.lines();
        let bond = &mut self.state.bond;
        let gifts = bond.gifts();
        let gift = if gifts.blossom && !bond.told_of_blossom {
            Some(&lines.blossom)
        } else if gifts.blossom_colors && !bond.told_of_colors {
            Some(&lines.colors)
        } else {
            None
        };
        bond.told_of_blossom = gifts.blossom;
        bond.told_of_colors = gifts.blossom_colors;
        self.dirty |= gift.is_some();
        if self.level_up.take().is_none() && gift.is_none() {
            return None;
        }
        Some(Reaction {
            stimulus: Some(Stimulus::UserPraised),
            face: Some((Expression::Happy, 3500)),
            gesture: Some(Gesture::Heart),
            line: Some(gift.unwrap_or(&lines.level_up).clone()),
        })
    }

    /// Suggests a break after a long stretch of work.
    pub fn take_break_hint(&mut self, now: Now) -> Option<Reaction> {
        let lines = self.lines();
        self.presence.break_due(now.ms).then(|| Reaction {
            stimulus: None,
            face: Some((Expression::Relaxed, 3000)),
            gesture: Some(Gesture::Stretch),
            line: Some(lines.break_hint.clone()),
        })
    }

    // --- Touch & talk ---------------------------------------------------------

    /// The user touched it. `spot` is where it stands (0 left .. 1 right),
    /// `sleepy` whether it is drowsy.
    pub fn touched(&mut self, now: Now, petted: bool, sleepy: bool, spot: Option<f32>) -> Reaction {
        self.user_active(now);
        let kind = self
            .touch
            .take(now.ms, petted, sleepy, self.temperament.is_patient());
        if matches!(kind, TouchReaction::Blush | TouchReaction::Melt) {
            self.care(now, Care::Pat);
            self.state.needs.happened(now, Happening::Petted);
            if let Some(spot) = spot {
                self.state.habits.spot_used(spot, 1.0);
            }
        }
        self.postpone_idle(now);
        let small = matches!(kind, TouchReaction::Blush | TouchReaction::Startle);
        let speaks = !small || self.rng.next_f32() < CHATTY_SHARE;
        let (stimulus, face, gesture) = match kind {
            TouchReaction::Blush => (Stimulus::Petted, (Expression::Happy, 2200), None),
            TouchReaction::Melt => (
                Stimulus::Petted,
                (Expression::Relaxed, 3000),
                Some(Gesture::Nuzzle),
            ),
            TouchReaction::Startle => (
                Stimulus::Startled,
                (Expression::Surprised, 900),
                Some(Gesture::Flinch),
            ),
            TouchReaction::Annoyed => (
                Stimulus::Annoyed,
                (Expression::Angry, 1500),
                Some(Gesture::Flinch),
            ),
            TouchReaction::Sulk => (
                Stimulus::Annoyed,
                (Expression::Angry, 3400),
                Some(Gesture::Sulk),
            ),
            TouchReaction::Woken => (
                Stimulus::Startled,
                (Expression::Relaxed, 2600),
                Some(Gesture::RubEyes),
            ),
        };
        Reaction {
            stimulus: Some(stimulus),
            face: Some(face),
            gesture,
            line: speaks.then(|| self.lines().touch(kind, &mut self.rng)),
        }
    }

    /// It ate a snack from the user.
    pub fn fed(&mut self, now: Now, food: Food) -> Reaction {
        self.user_active(now);
        let taste = self.temperament.taste(food, &self.state.meals);
        self.state.meals.push(food);
        let old = self.state.meals.len().saturating_sub(needs::SAME_FOOD);
        self.state.meals.drain(..old);
        let favorite = taste == Taste::Favorite;
        self.care(now, if favorite { Care::Treat } else { Care::Feed });
        self.state.needs.happened(now, Happening::Fed);
        self.postpone_idle(now);
        let (stimulus, expression, gesture) = match taste {
            Taste::Favorite => (
                Some(Stimulus::UserPraised),
                Expression::Happy,
                Some(Gesture::Cheer),
            ),
            Taste::Fine => (Some(Stimulus::Petted), Expression::Happy, None),
            Taste::Again => (None, Expression::Relaxed, None),
            Taste::Disliked => (None, Expression::Sad, None),
        };
        Reaction {
            stimulus,
            face: Some((expression, 2500)),
            gesture,
            line: Some(self.lines().eaten(taste, &mut self.rng)),
        }
    }

    /// The user lifted it off the ground.
    pub fn picked_up(&mut self, now: Now) -> Reaction {
        self.user_active(now);
        self.postpone_idle(now);
        Reaction {
            stimulus: None,
            face: Some((Expression::Surprised, 1500)),
            gesture: None,
            line: (self.rng.next_f32() < CHATTY_SHARE)
                .then(|| self.lines().picked_up(&mut self.rng)),
        }
    }

    /// It is back on the ground at `spot` after falling `drop_px`.
    pub fn landed(&mut self, now: Now, drop_px: u32, spot: Option<f32>) -> Reaction {
        self.postpone_idle(now);
        if let Some(spot) = spot {
            self.state.habits.spot_used(spot, 2.0);
            self.dirty = true;
        }
        if drop_px < HARD_LANDING_PX {
            return Reaction::default();
        }
        self.state.needs.happened(now, Happening::Dropped);
        Reaction {
            stimulus: Some(Stimulus::Startled),
            face: Some((Expression::Sad, 2200)),
            gesture: None,
            line: Some(self.lines().dizzy(&mut self.rng)),
        }
    }

    /// The user talked with it.
    pub fn talked(&mut self, now: Now) {
        self.user_active(now);
        // They are talking already, a late "hello" would be odd.
        self.greeting = None;
        self.care(now, Care::Talk);
        self.state.needs.happened(now, Happening::Talked);
        self.postpone_idle(now);
    }

    /// They did something together (it moved a window for the user, danced ...).
    pub fn played(&mut self, now: Now) {
        self.care(now, Care::Play);
        self.state.needs.happened(now, Happening::Played);
        self.postpone_idle(now);
    }

    // --- Its own life ---------------------------------------------------------

    /// Two numbers in 0..1 for choices that need no reason.
    pub fn rolls(&mut self) -> (f32, f32) {
        (self.rng.next_f32(), self.rng.next_f32())
    }

    /// It looks down from the edge of a window: how it gets down (`None` = it
    /// stays) and what it thinks. `must`: it has sat there long enough.
    pub fn at_the_edge(
        &mut self,
        high: bool,
        must: bool,
        wanted: Option<Descent>,
    ) -> (Option<Descent>, String) {
        let descent = wanted.or_else(|| self.state.needs.dares(high, must, &mut self.rng));
        (
            descent,
            self.lines().at_the_edge(descent, high, &mut self.rng),
        )
    }

    /// Hide and seek went on.
    pub fn hid(&mut self, now: Now, state: HideState) -> Reaction {
        self.user_active(now);
        // It counts once, however it ends.
        if state != HideState::Counting {
            self.played(now);
        }
        let (stimulus, gesture) = match state {
            HideState::Counting => (None, None),
            HideState::Found => (Some(Stimulus::Petted), Some(Gesture::Cheer)),
            HideState::NotFound => (Some(Stimulus::UserPraised), Some(Gesture::Bow)),
        };
        Reaction {
            stimulus,
            face: Some((Expression::Happy, 2500)),
            gesture,
            line: Some(self.lines().hiding(state, &mut self.rng)),
        }
    }

    /// A game on the board is over.
    pub fn finished_board(&mut self, now: Now, result: BoardResult) -> Reaction {
        self.user_active(now);
        self.played(now);
        let (stimulus, gesture, face) = match result {
            BoardResult::UserWon => (None, Some(Gesture::Bow), Expression::Surprised),
            BoardResult::AvatarWon => (
                Some(Stimulus::UserPraised),
                Some(Gesture::Cheer),
                Expression::Happy,
            ),
            BoardResult::Draw => (None, None, Expression::Happy),
        };
        Reaction {
            stimulus,
            face: Some((face, 2500)),
            gesture,
            line: Some(self.lines().board(result, &mut self.rng)),
        }
    }

    /// Lets time pass for its needs.
    pub fn drift(&mut self, now: Now) {
        self.state.needs.drift(now, self.temperament);
    }

    fn postpone_idle(&mut self, now: Now) {
        self.next_idle_ms = self.next_idle_ms.max(now.ms + 30_000);
    }

    /// Something it does by itself now, if it is time. `drive` (0..1, from the
    /// mood engine) makes it more or less busy.
    pub fn take_idle(&mut self, now: Now, drive: f32) -> Option<IdleAction> {
        if now.ms < self.next_idle_ms {
            return None;
        }
        let pause_s = (45.0 + 90.0 * self.rng.next_f32()) * self.temperament.pause()
            / (0.5 + drive.clamp(0.0, 1.0));
        #[allow(clippy::cast_possible_truncation)]
        let pause_ms = (pause_s * 1000.0) as i64;
        self.next_idle_ms = now.ms + pause_ms;
        Some(self.state.needs.choose(
            self.state.habits.favorite_spot(),
            self.state.bond.level(),
            &mut self.rng,
        ))
    }

    // --- Alarms ---------------------------------------------------------------

    /// Sets an alarm.
    ///
    /// # Errors
    /// [`AlarmError`] if the list is full or the time makes no sense.
    pub fn add_alarm<Tz: TimeZone>(
        &mut self,
        wish: AlarmWish,
        text: &str,
        now: &DateTime<Tz>,
    ) -> Result<Alarm, AlarmError> {
        let alarm = self.state.alarms.add(wish, text, now)?;
        self.dirty = true;
        Ok(alarm)
    }

    /// Removes an alarm by id; `false` if there is none.
    pub fn cancel_alarm(&mut self, id: u32) -> bool {
        let removed = self.state.alarms.cancel(id);
        self.dirty |= removed;
        removed
    }

    /// The alarm that is due, if any (one per call).
    pub fn take_due_alarm<Tz: TimeZone>(&mut self, now: &DateTime<Tz>) -> Option<Alarm> {
        let due = self.state.alarms.take_due(now)?;
        self.dirty = true;
        Some(due)
    }

    /// The alarm could not be told to anybody: it rings again later.
    pub fn put_back_alarm(&mut self, alarm: Alarm) {
        self.state.alarms.put_back(alarm);
        self.dirty = true;
    }

    /// Starts a pomodoro (25 minutes of work, 5 of break, ...).
    pub fn start_pomodoro(&mut self, now: Now) {
        self.state.pomodoro = Some(Pomodoro::start(now.ms));
        self.dirty = true;
    }

    /// Stops the pomodoro; `false` if none was running.
    pub fn stop_pomodoro(&mut self) -> bool {
        let stopped = self.state.pomodoro.take().is_some();
        self.dirty |= stopped;
        stopped
    }

    /// Words for a pomodoro phase that just ended.
    pub fn take_pomodoro(&mut self, now: Now) -> Option<Reaction> {
        let lines = self.lines();
        let finished = self.state.pomodoro.as_mut()?.advance(now.ms)?;
        self.dirty = true;
        Some(match finished {
            Phase::Work => {
                self.care(now, Care::Pomodoro);
                Reaction {
                    stimulus: Some(Stimulus::TaskSucceeded),
                    face: Some((Expression::Happy, 2500)),
                    gesture: Some(Gesture::Cheer),
                    line: Some(lines.pomodoro_break.clone()),
                }
            }
            Phase::Break => Reaction {
                stimulus: None,
                face: Some((Expression::Happy, 1500)),
                gesture: Some(Gesture::Wave),
                line: Some(lines.pomodoro_work.clone()),
            },
        })
    }

    // --- For the language model -------------------------------------------------

    /// Its state in a few sentences for the per-turn context note, in the
    /// language of the prompts.
    #[must_use]
    pub fn prompt_note<Tz: TimeZone>(&self, now: &DateTime<Tz>) -> String {
        const WEEKDAYS: [&str; 7] = [
            "Montag",
            "Dienstag",
            "Mittwoch",
            "Donnerstag",
            "Freitag",
            "Samstag",
            "Sonntag",
        ];
        let language = self.language.of_prompts();
        let german = language == UiLanguage::De;
        let at = Now::at(now);
        let local = now.naive_local();
        let time = local.format("%H:%M");
        let (title, days) = (self.state.bond.title(language), self.state.bond.days.max(1));
        let mut note = if german {
            let weekday = WEEKDAYS[local.weekday().num_days_from_monday() as usize];
            format!("Es ist {weekday}, {time} Uhr. Ihr seid {title} (Tag {days} zusammen).")
        } else {
            let weekday = local.format("%A");
            format!("It is {weekday}, {time}. You two are {title} (day {days} together).")
        };
        if let Some(needs) = self.state.needs.prompt_note(at, language) {
            note.push(' ');
            note.push_str(&needs);
        }
        if let Some(next) = self.state.alarms.iter().next() {
            let label = if german {
                "Nächster Wecker"
            } else {
                "Next alarm"
            };
            note.push_str(&format!(" {label}: {}.", next.describe(now, language)));
        }
        if let Some(pomodoro) = &self.state.pomodoro {
            let left = pomodoro.minutes_left(at.ms);
            note.push_str(&match (german, pomodoro.phase) {
                (true, Phase::Work) => {
                    format!(" Pomodoro läuft: Arbeitsphase, noch {left} Minuten.")
                }
                (true, Phase::Break) => format!(" Pomodoro läuft: Pause, noch {left} Minuten."),
                (false, Phase::Work) => {
                    format!(" A pomodoro is running: work, {left} minutes left.")
                }
                (false, Phase::Break) => {
                    format!(" A pomodoro is running: break, {left} minutes left.")
                }
            });
        }
        note
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, TimeDelta};

    fn time(day: u32, hour: u32, minute: u32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(3600)
            .expect("offset")
            .with_ymd_and_hms(2026, 3, day, hour, minute, 0)
            .single()
            .expect("time")
    }

    fn companion(now: &DateTime<FixedOffset>) -> Companion {
        Companion::new(
            CompanionState::default(),
            Temperament::Curious,
            7,
            Now::at(now),
        )
    }

    #[test]
    fn tastes_differ() {
        let now = Now::at(&time(2, 14, 0));
        let mut c = companion(&time(2, 14, 0));
        assert_eq!(c.fed(now, Food::Onigiri).gesture, Some(Gesture::Cheer));
        let treat = c.state.bond.care_points;
        assert!(treat > 0);
        c.fed(now, Food::Tea);
        assert!(
            c.state.bond.care_points - treat < treat,
            "less than a treat"
        );
        let taste = |last: &[Food]| Temperament::Curious.taste(Food::Onigiri, last);
        assert_eq!(taste(&[Food::Onigiri]), Taste::Favorite);
        assert_eq!(taste(&[Food::Onigiri, Food::Onigiri]), Taste::Again);
        assert_eq!(taste(&[Food::Onigiri, Food::Apple]), Taste::Favorite);
        for _ in 0..10 {
            c.fed(now, Food::Cake);
        }
        assert_eq!(c.state.meals, [Food::Cake, Food::Cake]);
    }

    #[test]
    fn greets_once_per_arrival() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        let hello = c.take_greeting(Now::at(&start)).expect("first greeting");
        assert!(hello.line.is_some());
        assert_eq!(c.take_greeting(Now::at(&start)), None);

        // Working on: no greeting.
        for m in 1..30 {
            let now = start + TimeDelta::minutes(m);
            c.user_active(Now::at(&now));
            assert_eq!(c.take_greeting(Now::at(&now)), None);
        }
        // Back after an hour.
        let back = start + TimeDelta::minutes(95);
        c.user_active(Now::at(&back));
        assert!(c.take_greeting(Now::at(&back)).is_some());
        assert_eq!(c.state().bond.days, 1);
    }

    #[test]
    fn a_restart_is_not_an_arrival() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        c.take_greeting(Now::at(&start));
        let state = c.take_unsaved().expect("changed");
        assert_eq!(c.take_unsaved(), None);

        let later = start + TimeDelta::minutes(3);
        let mut again = Companion::new(state, Temperament::Curious, 7, Now::at(&later));
        again.user_active(Now::at(&later));
        assert_eq!(again.take_greeting(Now::at(&later)), None);
    }

    #[test]
    fn midnight_does_not_start_a_new_day() {
        let start = time(2, 23, 50);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        c.take_greeting(Now::at(&start));
        let late = start + TimeDelta::minutes(16);
        c.user_active(Now::at(&late));
        assert_eq!(c.state().bond.days, 1);
        assert_eq!(c.take_greeting(Now::at(&late)), None);
    }

    #[test]
    fn stale_greetings_are_dropped() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        assert_eq!(
            c.take_greeting(Now::at(&(start + TimeDelta::minutes(11)))),
            None
        );
    }

    #[test]
    fn talking_first_replaces_the_greeting() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.talked(Now::at(&start));
        assert_eq!(c.take_greeting(Now::at(&start)), None);
        assert_eq!(c.state().bond.days, 1);
    }

    #[test]
    fn hide_and_seek_counts_once() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        let now = Now::at(&start);
        c.user_active(now);
        assert!(c.hid(now, HideState::Counting).line.is_some());
        assert_eq!(c.state().bond.care_points, 0);
        assert_eq!(c.hid(now, HideState::Found).gesture, Some(Gesture::Cheer));
        assert_eq!(c.state().bond.care_points, 3);
    }

    #[test]
    fn a_board_game_is_playing_together() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        let reaction = c.finished_board(Now::at(&start), BoardResult::AvatarWon);
        assert_eq!(reaction.gesture, Some(Gesture::Cheer));
        assert!(reaction.line.is_some());
        assert_eq!(c.state().bond.care_points, 3);
    }

    #[test]
    fn petting_builds_the_bond() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        for i in 0..40 {
            let now = start + TimeDelta::seconds(i * 10);
            c.touched(Now::at(&now), true, false, Some(0.75));
        }
        // 10 for the day, care capped at 60.
        assert_eq!(c.state().bond.points, 70);
        assert_eq!(c.state().habits.favorite_spot(), Some(0.75));
        assert!(c.take_level_up().is_some());
        assert_eq!(c.take_level_up(), None);
        c.state.bond.points = 300;
        let line = c.take_level_up().and_then(|r| r.line);
        assert_eq!(
            line.as_deref(),
            Some(lines::of(Language::De).blossom.as_str()),
            "already friends"
        );
        assert_eq!(c.take_level_up(), None);
        // Saved by a version without colors.
        c.state.bond.told_of_colors = false;
        let line = c.take_level_up().and_then(|r| r.line);
        assert_eq!(
            line.as_deref(),
            Some(lines::of(Language::De).colors.as_str())
        );
        assert_eq!(c.take_level_up(), None);
    }

    #[test]
    fn hard_landings_hurt_soft_ones_do_not() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        assert_eq!(c.landed(Now::at(&start), 60, None), Reaction::default());
        assert!(c.landed(Now::at(&start), 900, None).line.is_some());
    }

    #[test]
    fn idle_life_has_pauses() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        let mut actions = 0;
        for s in 0..3600 {
            if c.take_idle(Now::at(&(start + TimeDelta::seconds(s))), 0.5)
                .is_some()
            {
                actions += 1;
            }
        }
        assert!((20..=80).contains(&actions), "{actions} per hour");
    }

    #[test]
    fn state_survives_json_and_missing_fields() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.talked(Now::at(&start));
        c.add_alarm(AlarmWish::In { minutes: 5 }, "Tee", &start)
            .expect("alarm");
        let json = serde_json::to_string(c.state()).expect("json");
        let back: CompanionState = serde_json::from_str(&json).expect("parse");
        assert_eq!(&back, c.state());
        let old: CompanionState = serde_json::from_str("{}").expect("empty");
        assert_eq!(old, CompanionState::default());
    }

    #[test]
    fn prompt_note_names_time_bond_and_alarm() {
        let start = time(2, 14, 5);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        c.add_alarm(AlarmWish::In { minutes: 25 }, "Tee", &start)
            .expect("alarm");
        let note = c.prompt_note(&start);
        assert!(note.contains("Montag, 14:05 Uhr"), "{note}");
        assert!(note.contains("Tag 1"), "{note}");
        assert!(note.contains("14:30") && note.contains("Tee"), "{note}");
        c.set_language(Language::Fr);
        assert_eq!(
            c.prompt_note(&start),
            "It is Monday, 14:05. You two are new to each other (day 1 together). \
             Next alarm: No. 1, today at 14:30, „Tee“."
        );
        let hello = c.take_greeting(Now::at(&start)).and_then(|r| r.line);
        assert_eq!(
            hello.as_deref(),
            Some("Salut ! Quel plaisir de te rencontrer.")
        );
    }
}

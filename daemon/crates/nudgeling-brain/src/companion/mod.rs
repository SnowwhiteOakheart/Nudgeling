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
pub mod antics;
pub mod appointments;
pub mod bond;
pub mod book;
mod calendar;
pub mod character;
pub mod closing;
mod daily;
mod diary;
pub mod feeling;
pub mod finds;
pub mod friends;
mod grudge;
pub mod habits;
pub mod hearing;
pub mod hello;
pub mod journal;
pub mod keepsakes;
pub mod lines;
pub mod lives;
pub mod needs;
pub mod nook;
pub mod open_topics;
mod outfit;
pub mod parts;
pub mod pastimes;
pub mod play;
pub mod presence;
pub mod profile;
pub mod progress;
pub mod recurrence;
pub mod rests;
pub mod routine;
mod speaker;
pub mod tasks;
pub mod threads;
pub mod touch;
pub mod travel;
pub mod will;
pub mod wishes;

use jiff::civil::Date;
use jiff::{ToSpan as _, ZonedDateTime};
use nudgeling_protocol::{
    Activity, BoardResult, Descent, Expression, Food, Gesture, HideState, Keepsake, Language,
    MoodLabel, NeedBars, Posture, PromptLanguage,
};
use serde::{Deserialize, Serialize};

use crate::mood::{Stimulus, XorShift};
use alarms::{Alarm, AlarmError, AlarmList, AlarmWish, Phase, Pomodoro};
use antics::Cue;
use bond::{Bond, Care};
use character::words::Moment;
use character::{Characters, Lesson, Trait};
use feeling::{Feeling, Pleasure};
use friends::Friends;
use friends::words::Say;
use habits::Habits;
use journal::Journal;
use lines::{Lines, Topic};
use needs::{Character as _, Happening, Idea, IdleAction, Need, Needs, Snack, Taste, Temperament};
use open_topics::OpenTopics;
use pastimes::Pastime;
use presence::{Greeting, Presence};
use profile::{About, Profile};
use progress::{Album, Collection, First, Skill, Skills};
use routine::Evening;
use speaker::Speaker;
use tasks::TaskList;
use touch::{TouchMemory, TouchReaction};
use will::{Excuse, Will};
use wishes::{Wish, Wishes};

/// A new day together starts at this hour, not at midnight: somebody working
/// late is still in the same day.
const DAY_STARTS_HOUR: i64 = 4;
/// Falls from this height on (pixels) hurt.
const HARD_LANDING_PX: u32 = 450;
/// Share of small touches that get a spoken answer.
const CHATTY_SHARE: f32 = 0.35;
/// So often it gently pushes the pointer away when it is embarrassed.
const PUSHES_SHARE: f32 = 0.5;
/// Woken by the user it stays up at least this long.
const AWAKE_MS: i64 = 10 * 60_000;
/// After the start it does not fall asleep at once.
const FIRST_AWAKE_MS: i64 = 3 * 60_000;
/// Alone for this long it falls asleep; very tired already after the second.
const ALONE_MS: i64 = 20 * 60_000;
const ALONE_TIRED_MS: i64 = 3 * 60_000;
const VERY_TIRED: f32 = 0.9;
/// The user counts as back with input within this time.
const BACK_MS: i64 = 10_000;
/// It does not wake up again before this time.
const LEAST_SLEEP_MS: i64 = 60_000;
/// Sent to bed it sleeps this long, even if the user goes on working.
const SENT_TO_BED_MS: i64 = 20 * 60_000;
/// Something nice or annoying colors its mood for this long.
const FRESH_MS: i64 = 10 * 60_000;
/// Strict needs: starving from this level on ...
const STARVING: f32 = 0.97;
/// ... and after this time on its feet it lies down.
const COLLAPSES_AFTER_MS: i64 = 2 * 3_600_000;
/// Strict needs: from this level on it complains, this often.
const COMPLAINS: f32 = 0.8;
const COMPLAINS_EVERY_MS: i64 = 30 * 60_000;
/// Share of answers that come out of its character, with a trait at its
/// strongest.
const CHARACTER_SHARE: f32 = 0.6;
/// From this hunger on it eats whatever it gets; below it may turn food down.
const PECKISH: f32 = 0.2;
/// Offered something again within this time, it gives in.
const INSISTS_MS: i64 = 3 * 60_000;
/// It does not begin with what it misses.
const FIRST_NEED_MS: i64 = 10 * 60_000;
/// Between two needs it speaks of, and until it speaks of the same one again.
const NEEDS_EVERY_MS: i64 = 40 * 60_000;
const SAME_NEED_MS: i64 = 3 * 3_600_000;
/// Away for so many days it takes it personally.
const LONG_AWAY_DAYS: i64 = 4;
/// Strict needs: what neglect costs the bond.
const FADES_PER_COMPLAINT: u32 = 2;
const FADES_PER_DAY: u32 = 5;
const FADES_AT_MOST: u32 = 60;
/// So many alarms the language model hears about without asking.
const TOLD_ALARMS: usize = 5;
/// It thinks aloud for the first time so long after the start.
const FIRST_THOUGHT_MS: i64 = 4 * 60_000;

/// A moment as the companion sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// Milliseconds since the Unix epoch.
    pub ms: i64,
    /// Day together (local calendar day, starting at 4 a.m.).
    pub day: Date,
    /// Local minute of the day, `0..1440`.
    pub minute: u16,
}

impl Now {
    /// Reads a zoned time.
    #[must_use]
    pub fn at(time: &ZonedDateTime) -> Self {
        let local = time.datetime();
        Self {
            ms: time.timestamp().as_millisecond(),
            day: (local - DAY_STARTS_HOUR.hours()).date(),
            minute: crate::dates::minute_of_day(local.time()),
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
    /// What the user gave it to eat and drink, newest last.
    pub snacks: Vec<Snack>,
    /// The user's alarms.
    pub alarms: AlarmList,
    /// Running pomodoro.
    pub pomodoro: Option<Pomodoro>,
    /// When it last saw the user (ms since the epoch, 0 = never).
    pub seen_ms: i64,
    /// What it would like.
    pub wishes: Wishes,
    /// How long it has been starving (strict needs only).
    pub starving_ms: i64,
    /// Checksums of what it said lately, so that it does not repeat itself.
    pub said: Vec<u32>,
    /// What it knows about the user.
    pub profile: Profile,
    /// Last day it asked the user something.
    pub asked_on: Option<Date>,
    /// What it congratulated on, on which day (one bit each).
    pub celebrated: Option<(Date, u8)>,
    /// The user's tasks.
    pub tasks: TaskList,
    /// What it wants to ask the user about later.
    pub open_topics: OpenTopics,
    /// What it practises.
    pub skills: Skills,
    /// What it caught while fishing.
    pub catches: Collection,
    /// Who the figures are and what became of them.
    pub characters: Characters,
    /// Other figures that visited it.
    pub friends: Friends,
    /// First times.
    pub album: Album,
    /// What it found while the user worked.
    pub finds: finds::Finds,
    /// What it was given for its favourite place.
    pub keepsakes: keepsakes::Gifts,
    /// Its own place.
    pub nook: nook::Nook,
    /// Its diary.
    pub journal: Journal,
    /// The first of the month in which it last looked back on the one before.
    pub looked_back: Option<jiff::civil::Date>,
    /// The small new thing of the day.
    pub daily: daily::Daily,
    /// The chat in the evening.
    pub evening: Evening,
    /// The end of the user's working day.
    pub closing: closing::Closing,
    /// Alarms whose words it kept to itself while others watched.
    pub withheld: Vec<String>,
    /// How the games against the user went.
    pub rivalry: threads::Rivalry,
    /// The other figures, as they were when they left.
    pub lives: lives::Lives,
    /// Files of figures, and as whom each of them lives.
    pub persons: lives::Persons,
}

/// It falls asleep or wakes up.
#[derive(Debug, Clone, PartialEq)]
pub enum Slumber {
    /// Lies down, maybe with words.
    Begins(Option<Reaction>),
    /// Wakes up by itself.
    Ends(Reaction),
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

/// It has been there for a while before it looks in from a corner.
const CORNER_FIRST_MS: i64 = 10 * 60_000;

/// The companion's inner life.
#[derive(Debug)]
pub struct Companion {
    state: CompanionState,
    language: Language,
    temperament: Temperament,
    presence: Presence,
    beat: rests::Beat,
    touch: TouchMemory,
    last_touch: Option<parts::LastTouch>,
    will: Will,
    rng: XorShift,
    speaker: Speaker,
    /// For the way it talks.
    mood: MoodLabel,
    met: bool,
    greeting: Option<(i64, Greeting, bool)>,
    level_up: Option<usize>,
    next_idle_ms: i64,
    /// It does not look in from a corner before this.
    next_corner_ms: i64,
    dirty: bool,
    /// Happened for the first time, and nobody took a picture yet.
    new_firsts: Vec<progress::First>,
    snapshots: book::Snapshots,
    reading: book::Reading,
    /// See [`Self::set_strict`].
    strict: bool,
    /// See [`Self::set_on_phone`].
    is_on_phone: bool,
    /// Another device leads it, see [`Self::set_led_elsewhere`].
    is_led_elsewhere: bool,
    asleep_since: Option<i64>,
    /// Sent to bed: the user may go on working until then.
    sleeps_until_ms: i64,
    awake_until_ms: i64,
    pleased: Option<(Pleasure, i64)>,
    offended_ms: Option<i64>,
    /// It sulks until somebody makes up for it.
    grudge: Option<grudge::Grudge>,
    /// How it was asked to hold itself, and until when.
    asked_posture: Option<(Posture, i64)>,
    /// A wish came true and it has not said so yet.
    granted: bool,
    next_complaint_ms: i64,
    /// Not before this it says what it misses.
    next_need_ms: i64,
    /// The needs it spoke of and when.
    told_needs: Vec<(Need, i64)>,
    /// When it turned food down.
    declined_ms: Option<i64>,
    next_thought_ms: i64,
    /// Its last question and when it asked.
    asked: Option<(About, i64)>,
    skill_up: Option<(Skill, usize)>,
    /// The kind of thing at the hook, until it is done fishing.
    hooked: Option<usize>,
    /// See [`Self::set_discreet`].
    discreet: bool,
    /// See [`Self::set_asks_back`].
    asks_back: bool,
    /// Not before this it asks about an open topic.
    asks_from_ms: Option<i64>,
    playing: play::Playing,
    /// When it asked how the day was.
    evening_ms: Option<i64>,
    daily_ms: Option<i64>,
    /// When it asked whether something suits it.
    opinion_ms: Option<i64>,
    /// The user last changed something at its place.
    arranged_ms: Option<i64>,
    /// When it asked what comes first tomorrow.
    closing_ms: Option<i64>,
    /// How the other figures felt.
    reasons: std::collections::BTreeMap<String, lives::Reasons>,
}

impl Companion {
    /// Continues from a stored state. `seed` makes its choices reproducible.
    #[must_use]
    pub fn new(state: CompanionState, temperament: Temperament, seed: u64, now: Now) -> Self {
        let speaker = Speaker::new(seed ^ 0x5bd1_e995, &state.said);
        Self {
            state,
            speaker,
            mood: MoodLabel::Calm,
            language: Language::default(),
            temperament,
            presence: Presence::new(now.ms),
            beat: rests::Beat::new(now.ms),
            touch: TouchMemory::default(),
            last_touch: None,
            will: Will::default(),
            rng: XorShift::new(seed),
            met: false,
            greeting: None,
            level_up: None,
            next_idle_ms: now.ms + 60_000,
            next_corner_ms: now.ms + CORNER_FIRST_MS,
            dirty: false,
            new_firsts: Vec::new(),
            snapshots: book::Snapshots::default(),
            reading: book::Reading::default(),
            strict: false,
            is_on_phone: false,
            is_led_elsewhere: false,
            asleep_since: None,
            sleeps_until_ms: 0,
            awake_until_ms: now.ms + FIRST_AWAKE_MS,
            pleased: None,
            offended_ms: None,
            grudge: None,
            asked_posture: None,
            granted: false,
            next_complaint_ms: now.ms + COMPLAINS_EVERY_MS,
            next_need_ms: now.ms + FIRST_NEED_MS,
            told_needs: Vec::new(),
            declined_ms: None,
            next_thought_ms: now.ms + FIRST_THOUGHT_MS,
            asked: None,
            skill_up: None,
            hooked: None,
            discreet: false,
            asks_back: true,
            asks_from_ms: None,
            playing: play::Playing::default(),
            evening_ms: None,
            daily_ms: None,
            opinion_ms: None,
            arranged_ms: None,
            closing_ms: None,
            reasons: std::collections::BTreeMap::new(),
        }
    }

    /// What the user once chose; it only counts until a figure is there, see
    /// [`Self::is_figure`].
    pub fn set_temperament(&mut self, temperament: Temperament) {
        self.temperament = temperament;
    }

    /// Strict needs: it can starve until it lies down, says that it feels
    /// neglected, and the bond fades. Off unless the user wants it; it never
    /// dies and nothing is lost for good either way.
    pub fn set_strict(&mut self, strict: bool) {
        if self.strict && !strict {
            self.state.needs.relax(self.temperament());
            self.state.starving_ms = 0;
            self.dirty = true;
        }
        self.strict = strict;
    }

    /// One of its lines about `topic`.
    pub fn words(&mut self, topic: Topic) -> String {
        self.lines().about(topic, &mut self.speaker)
    }

    /// Words after a round of a quick game; `None` = a draw.
    pub fn round_over(&mut self, now: Now, user_won: Option<bool>) -> String {
        match user_won {
            Some(true) => {
                let line = self.words(Topic::RpsLost);
                self.has_lost(now, line)
            }
            Some(false) => {
                let line = self.words(Topic::RpsWon);
                self.has_won(now, line)
            }
            None => self.lines().drawn(&mut self.speaker),
        }
    }

    /// A friendly remark about something it noticed.
    pub fn remarks(&mut self, topic: Topic) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 3000)),
            line: {
                let line = self.words(topic);
                Some(self.flavored(line))
            },
            ..Reaction::default()
        }
    }

    /// Like [`Self::remarks`] about something with a name, for `{what}`.
    pub fn remarks_on(&mut self, topic: Topic, what: &str) -> Reaction {
        let line = lines::fill(&self.words(topic), &[("{what}", what)]);
        Reaction {
            face: Some((Expression::Happy, 3000)),
            line: Some(self.flavored(line)),
            ..Reaction::default()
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

    /// It lives on a phone, on its own: without windows, a mouse or anybody who
    /// understands what the user says. So it wishes only for what they can do
    /// there and talks about its world.
    pub fn set_on_phone(&mut self, is_on_phone: bool) {
        self.is_on_phone = is_on_phone;
    }

    /// It is on a device that counts what the user does with it. Here the same
    /// would count twice.
    pub fn set_led_elsewhere(&mut self, is_led_elsewhere: bool) {
        self.is_led_elsewhere = is_led_elsewhere;
    }

    fn lines(&self) -> &'static Lines {
        if self.is_on_phone {
            return lines::of_phone(self.language);
        }
        lines::of(self.language)
    }

    /// The persistent part.
    #[must_use]
    pub const fn state(&self) -> &CompanionState {
        &self.state
    }

    /// The state if it changed since the last call.
    pub fn take_unsaved(&mut self) -> Option<CompanionState> {
        std::mem::take(&mut self.dirty).then(|| {
            self.state.said = self.speaker.said();
            self.state.clone()
        })
    }

    /// The state could not be stored: offer it again.
    pub fn mark_unsaved(&mut self) {
        self.dirty = true;
    }

    fn care(&mut self, now: Now, care: Care) {
        if let Some(level) = self.state.bond.care(now.day, care) {
            self.level_up = Some(level);
        }
        self.note_friendship(now);
        self.state.habits.did(care);
        self.dirty = true;
    }

    fn note_friendship(&mut self, now: Now) {
        for (level, first) in [(2, First::Friends), (4, First::BestFriends)] {
            if self.state.bond.level() >= level {
                self.first(now, first);
            }
        }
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
        self.beat.active(now.ms, gap);
        let first = !std::mem::replace(&mut self.met, true);
        if !first && gap < presence::PAUSE_MS {
            self.state.finds.active(gap);
        }
        self.first(now, First::Met);
        // Only an arrival counts as a visit, not a day changing mid-work.
        let arrives = first || gap >= presence::PAUSE_MS;
        if arrives && !self.is_led_elsewhere {
            let punctual = self.state.habits.is_punctual(now.minute);
            let visit = self.state.bond.visit(now.day);
            if self.strict && visit.days_away > 1 {
                let days = u32::try_from(visit.days_away - 1).unwrap_or(FADES_AT_MOST);
                let lost = days.saturating_mul(FADES_PER_DAY).min(FADES_AT_MOST);
                self.state.bond.fade(lost);
            }
            if visit.days_away >= LONG_AWAY_DAYS {
                self.learns(Lesson::LeftAlone, now);
            }
            if visit.new_day {
                self.state.habits.arrived(now.minute);
                self.dirty = true;
            }
            if visit.level_up.is_some() {
                self.level_up = visit.level_up;
            }
            self.note_friendship(now);
            if let Some(greeting) = presence::greeting_for(visit, gap, now.hour(), first) {
                self.greeting = Some((now.ms, greeting, punctual));
            }
        }
        self.state.habits.sees(now.day, now.hour());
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
            line: Some(self.lines().nudged(&mut self.speaker)),
            ..Reaction::default()
        }
    }

    /// It peeks over a window.
    pub fn peeking(&mut self) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 4000)),
            line: Some(self.lines().peeking(&mut self.speaker)),
            ..Reaction::default()
        }
    }

    /// It threw a copy away: the real icon is still there.
    pub fn threw_away(&mut self) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 2500)),
            line: Some(self.lines().icon_was_a_copy(&mut self.speaker)),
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
            line: Some(self.lines().icon(opinion, name, &mut self.speaker)),
            ..Reaction::default()
        }
    }

    /// It made a window narrower to have room.
    pub fn squeezed(&mut self) -> Reaction {
        Reaction {
            face: Some((Expression::Happy, 3000)),
            gesture: Some(Gesture::Dance),
            line: Some(self.lines().squeezed(&mut self.speaker)),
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
        let temperament = self.temperament();
        let stubborn = self.stubbornness();
        self.will.excuse(
            now.ms,
            hard,
            grumpy,
            self.state.needs.levels,
            (temperament, stubborn),
            &mut self.rng,
        )
    }

    /// Words for a bond level reached since the last call, or for a gift the
    /// user does not know about yet.
    pub fn take_level_up(&mut self) -> Option<Reaction> {
        let lines = self.lines();
        if self.is_on_phone {
            // It is given the blossom in the menu of the desktop, and tells there.
            return self.level_up.take().map(|_| Reaction {
                stimulus: Some(Stimulus::UserPraised),
                face: Some((Expression::Happy, 3500)),
                gesture: Some(Gesture::Heart),
                line: Some(lines.level_up.clone()),
            });
        }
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

    // --- Touch & talk ---------------------------------------------------------

    /// The user touched it. `spot` is where it stands (0 left .. 1 right),
    /// `sleepy` whether it is drowsy.
    pub fn touched(&mut self, now: Now, petted: bool, sleepy: bool, spot: Option<f32>) -> Reaction {
        self.user_active(now);
        let patient = self.is_patient();
        let kind = self.touch.take(now.ms, petted, sleepy, patient);
        if matches!(kind, TouchReaction::Blush | TouchReaction::Melt)
            && let Some(reaction) = self.petted_while_sulking(now)
        {
            return reaction;
        }
        if matches!(kind, TouchReaction::Blush | TouchReaction::Melt) {
            self.care(now, Care::Pat);
            self.state.needs.happened(now, Happening::Petted);
            self.learns(Lesson::Petted, now);
            self.pleased(now, Pleasure::Petted, Wish::Petting);
            self.first(now, First::Petted);
            if let Some(spot) = spot {
                self.state.habits.spot_used(spot, 1.0);
            }
        }
        let is_friendly = matches!(kind, TouchReaction::Blush | TouchReaction::Melt);
        if (is_friendly || kind == TouchReaction::Annoyed)
            && let Some(answer) = self.answers_prank(now, is_friendly)
        {
            return answer;
        }
        self.took(now, kind)
    }

    /// The user stroked it where it does not want to be. Never counts as care.
    pub fn touched_private(&mut self, now: Now, cross: bool, sleepy: bool) -> Reaction {
        self.user_active(now);
        let patient = self.is_patient();
        let kind = self.touch.take_private(now.ms, cross, sleepy, patient);
        self.took(now, kind)
    }

    fn took(&mut self, now: Now, kind: TouchReaction) -> Reaction {
        if matches!(
            kind,
            TouchReaction::Annoyed | TouchReaction::Sulk | TouchReaction::HandsOff
        ) {
            self.offended_ms = Some(now.ms);
            self.learns(Lesson::Teased, now);
            if kind != TouchReaction::Annoyed {
                self.sulks(now);
            }
        }
        self.postpone_idle(now);
        let small = matches!(kind, TouchReaction::Blush | TouchReaction::Startle);
        let speaks = !small || self.rng.next_f32() < CHATTY_SHARE;
        let line = speaks.then(|| {
            let line = self.lines().touch(kind, &mut self.speaker);
            match kind {
                TouchReaction::Blush | TouchReaction::Melt => self
                    .character_words(Moment::Petted, CHARACTER_SHARE)
                    .unwrap_or_else(|| self.flavored(line)),
                TouchReaction::Startle | TouchReaction::Annoyed => {
                    self.in_character(Moment::Poked, line)
                }
                _ => line,
            }
        });
        let (stimulus, face, gesture) = match kind {
            TouchReaction::Blush => (
                Stimulus::Petted,
                (Expression::Happy, 2200),
                self.is_bashful().then_some(Gesture::PokeFingers),
            ),
            TouchReaction::Melt => (
                Stimulus::Petted,
                (self.melts_with(), 3000),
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
                (Expression::Pout, 3400),
                Some(Gesture::Sulk),
            ),
            TouchReaction::Embarrassed => (
                Stimulus::Startled,
                (Expression::Surprised, 1600),
                Some(if self.rng.next_f32() < PUSHES_SHARE {
                    Gesture::PushAway
                } else {
                    Gesture::Flinch
                }),
            ),
            TouchReaction::HandsOff => (
                Stimulus::Annoyed,
                (Expression::Angry, 2000),
                Some(Gesture::FlingAway),
            ),
            TouchReaction::Woken => (
                Stimulus::Startled,
                (Expression::Relaxed, 2600),
                Some(Gesture::RubEyes),
            ),
        };
        let reaction = Reaction {
            stimulus: Some(stimulus),
            face: Some(face),
            gesture,
            line,
        };
        if matches!(kind, TouchReaction::Startle | TouchReaction::Annoyed) {
            self.makes_a_face(Cue::Teased, reaction)
        } else {
            reaction
        }
    }

    /// The user has something to eat in the hand. What it says if it wants it so
    /// much that it comes for it: it likes it or wished for it, or it is hungry.
    pub fn sees_food(&mut self, now: Now, food: Food) -> Option<Reaction> {
        self.user_active(now);
        self.postpone_idle(now);
        // Sulking it waits until somebody brings it.
        if self.is_sulking(now) {
            return None;
        }
        let is_wanted = self.wish(now) == Some(Wish::Snack(food));
        let is_hungry = !food.is_drink() && self.state.needs.levels.food >= PECKISH;
        if !is_wanted && !is_hungry && self.liking(food) != Taste::Favorite {
            return None;
        }
        self.declined_ms = None;
        Some(Reaction {
            stimulus: None,
            face: Some((Expression::Happy, 2500)),
            gesture: None,
            line: Some(self.words(Topic::WantsFood)),
        })
    }

    /// The user holds out something to eat. `None`: it takes it. Full it may
    /// say no, but not twice in a row, and not to what it wished for.
    pub fn offered(&mut self, now: Now, food: Food) -> Option<Reaction> {
        self.user_active(now);
        let insists =
            (self.declined_ms.take()).is_some_and(|at| (0..INSISTS_MS).contains(&(now.ms - at)));
        let hunger = self.state.needs.levels.food;
        let is_wanted = self.wish(now) == Some(Wish::Snack(food));
        // A cup of tea always fits in, and while it sulks food is a way to make up.
        if insists || is_wanted || food.is_drink() || hunger >= PECKISH || self.is_sulking(now) {
            return None;
        }
        let taste = self.temperament().taste(food, &self.state.meals);
        let tempts = if taste == Taste::Favorite { 0.5 } else { 1.0 };
        let chance = (0.85 - 0.5 * hunger / PECKISH) * tempts;
        if self.rng.next_f32() >= chance {
            return None;
        }
        self.declined_ms = Some(now.ms);
        self.postpone_idle(now);
        Some(Reaction {
            face: Some((Expression::Relaxed, 2500)),
            gesture: Some(Gesture::ShakeHead),
            line: Some(self.words(Topic::NotHungry)),
            ..Reaction::default()
        })
    }

    /// What it says when asked whether it is hungry.
    pub fn says_if_hungry(&mut self) -> String {
        let is_hungry = self.state.needs.levels.food >= PECKISH;
        self.words(if is_hungry {
            Topic::FeelHungry
        } else {
            Topic::NotHungry
        })
    }

    /// What it says when asked what it needs.
    pub fn says_what_it_needs(&mut self) -> String {
        let need = self.state.needs.felt(self.temperament(), self.strict);
        self.words(need.map_or(Topic::NeedNothing, Need::topic))
    }

    /// It ate a snack from the user.
    pub fn fed(&mut self, now: Now, food: Food) -> Reaction {
        self.user_active(now);
        let taste = self.tastes(food, now);
        self.state.meals.push(food);
        let old = self.state.meals.len().saturating_sub(needs::SAME_FOOD);
        self.state.meals.drain(..old);
        self.state.snacks.push(Snack {
            food,
            at_ms: now.ms,
            day: now.day,
            taste,
        });
        let old = self.state.snacks.len().saturating_sub(needs::MOST_SNACKS);
        self.state.snacks.drain(..old);
        let favorite = taste == Taste::Favorite;
        let softens = self.fed_while_sulking(favorite);
        self.care(now, if favorite { Care::Treat } else { Care::Feed });
        let was_starving = std::mem::take(&mut self.state.starving_ms) > 0;
        self.state.needs.happened(now, Happening::Fed);
        self.pleased(now, Pleasure::Ate, Wish::Snack(food));
        self.first(now, First::Fed);
        self.postpone_idle(now);
        let (stimulus, expression, gesture) = match taste {
            Taste::Favorite => (
                Some(Stimulus::UserPraised),
                Expression::Love,
                Some(Gesture::Cheer),
            ),
            Taste::Fine => (Some(Stimulus::Petted), Expression::Happy, None),
            Taste::Again => (None, Expression::Relaxed, None),
            Taste::Disliked => (None, Expression::Pout, None),
        };
        Reaction {
            stimulus,
            face: Some((expression, 2500)),
            gesture,
            line: Some(if was_starving {
                self.words(Topic::Revived)
            } else if softens {
                self.gives_in()
            } else {
                let line = self.lines().eaten(taste, &mut self.speaker);
                self.flavored(line)
            }),
        }
    }

    /// The user lifted it off the ground.
    pub fn picked_up(&mut self, now: Now) -> Reaction {
        self.user_active(now);
        self.postpone_idle(now);
        // Carried away from its prank.
        if let Some(answer) = self.answers_prank(now, false) {
            return answer;
        }
        Reaction {
            stimulus: None,
            face: Some((Expression::Surprised, 1500)),
            gesture: None,
            line: (self.rng.next_f32() < CHATTY_SHARE)
                .then(|| self.lines().picked_up(&mut self.speaker)),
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
            // The view is different here.
            self.state.needs.happened(now, Happening::Surprised);
            return Reaction::default();
        }
        self.state.needs.happened(now, Happening::Dropped);
        self.learns(Lesson::Dropped, now);
        let line = self.lines().dizzy(&mut self.speaker);
        Reaction {
            stimulus: Some(Stimulus::Startled),
            face: Some((Expression::Dizzy, 3000)),
            gesture: None,
            line: Some(self.in_character(Moment::Dropped, line)),
        }
    }

    /// The user talked with it.
    pub fn talked(&mut self, now: Now) {
        self.user_active(now);
        // They are talking already, a late "hello" would be odd.
        self.greeting = None;
        if self.is_led_elsewhere {
            return;
        }
        self.care(now, Care::Talk);
        self.first(now, First::Talked);
        self.state.needs.happened(now, Happening::Talked);
        self.learns(Lesson::Company, now);
        self.pleased(now, Pleasure::Talked, Wish::Talk);
        self.postpone_idle(now);
    }

    /// They did something together (it moved a window for the user, danced ...).
    pub fn played(&mut self, now: Now) {
        self.played_together(now, Wish::Play);
    }

    fn played_together(&mut self, now: Now, deed: Wish) {
        if self.is_led_elsewhere {
            return;
        }
        self.care(now, Care::Play);
        self.first(now, First::Played);
        self.state.needs.happened(now, Happening::Played);
        self.learns(Lesson::Played, now);
        self.pleased(now, Pleasure::Played, deed);
        self.postpone_idle(now);
    }

    /// Somebody gave it something for its favourite place. `false` if it has
    /// one already.
    pub fn give_keepsake(&mut self, gift: Keepsake) -> bool {
        let is_new = self.state.keepsakes.add(gift);
        self.dirty |= is_new;
        is_new
    }

    /// The user said something nice about it.
    pub fn praised(&mut self, now: Now) -> Reaction {
        if let Some(answer) = self.answers_prank(now, true) {
            self.pleased(now, Pleasure::Talked, Wish::Talk);
            return answer;
        }
        self.learns(Lesson::Praised, now);
        self.made_happy(now, Topic::Praised)
    }

    /// They made up again; what it says to that.
    pub fn reconciled(&mut self, now: Now) -> Reaction {
        self.grudge = None;
        self.made_happy(now, Topic::Forgiven)
    }

    fn made_happy(&mut self, now: Now, topic: Topic) -> Reaction {
        self.pleased(now, Pleasure::Talked, Wish::Talk);
        Reaction {
            stimulus: Some(Stimulus::UserPraised),
            face: Some((Expression::Happy, 3000)),
            gesture: None,
            line: Some(self.words(topic)),
        }
    }

    /// The user was rude to it.
    pub fn scolded(&mut self, now: Now) -> Reaction {
        // About a prank it is not hurt, it knew what it did.
        if let Some(answer) = self.answers_prank(now, false) {
            return answer;
        }
        self.learns(Lesson::Scolded, now);
        self.offended_ms = Some(now.ms);
        self.sulks(now);
        Reaction {
            stimulus: Some(Stimulus::UserScolded),
            face: Some((Expression::Sad, 3000)),
            gesture: None,
            line: Some(self.words(Topic::Scolded)),
        }
    }

    /// Something nice happened; maybe it is what it wished for.
    fn pleased(&mut self, now: Now, pleasure: Pleasure, deed: Wish) {
        self.offended_ms = None;
        if self.state.wishes.grant(now.ms, deed) {
            self.care(now, Care::Wish);
            self.first(now, First::Wish);
            self.granted = true;
        }
        self.pleased = Some(if self.granted {
            (Pleasure::Wish, now.ms)
        } else {
            (pleasure, now.ms)
        });
    }

    // --- Wishes, sleep, strict needs --------------------------------------------

    /// What it wishes for.
    #[must_use]
    pub fn wish(&self, now: Now) -> Option<Wish> {
        self.state.wishes.current(now.ms)
    }

    /// It thinks of a wish and tells the user, if it is time for one.
    pub fn take_wish(&mut self, now: Now) -> Option<Reaction> {
        if !self.user_present(now) || self.asleep_since.is_some() {
            return None;
        }
        let levels = self.state.needs.levels;
        let temperament = self.temperament();
        let wish = self
            .state
            .wishes
            .think(now.ms, levels, temperament, &mut self.rng)?;
        let wish = if self.is_on_phone {
            self.state.wishes.wants(now.ms, wish.on_phone());
            wish.on_phone()
        } else {
            wish
        };
        self.dirty = true;
        Some(Reaction {
            face: Some((Expression::Happy, 4000)),
            line: {
                let line = self.words(wish.topic());
                Some(self.flavored(line))
            },
            ..Reaction::default()
        })
    }

    /// It says what it misses and what the user can do about it, if a need is
    /// strong and it has not spoken of it for a while.
    pub fn take_need(&mut self, now: Now) -> Option<Reaction> {
        if now.ms < self.next_need_ms
            || !self.user_present(now)
            || self.asleep_since.is_some()
            || self.wish(now).is_some()
        {
            return None;
        }
        let need = self.state.needs.felt(self.temperament(), self.strict)?;
        // Strict needs have words of their own, see `take_complaint`.
        if self.strict && matches!(need, Need::Food | Need::Closeness) {
            return None;
        }
        self.told_needs
            .retain(|(_, at)| (0..SAME_NEED_MS).contains(&(now.ms - at)));
        if self.told_needs.iter().any(|(told, _)| *told == need) {
            return None;
        }
        self.told_needs.push((need, now.ms));
        self.next_need_ms = now.ms + NEEDS_EVERY_MS;
        let line = self.words(need.topic());
        Some(Reaction {
            face: Some((Expression::Relaxed, 4000)),
            line: Some(self.flavored(line)),
            ..Reaction::default()
        })
    }

    /// It has something new to wear.
    pub fn dressed(&mut self, now: Now) -> Reaction {
        self.first(now, First::Dressed);
        self.looks_different(now);
        self.remarks(Topic::WearsNew)
    }

    /// It wears something else than before, which is a change.
    pub fn looks_different(&mut self, now: Now) {
        self.state.needs.happened(now, Happening::Surprised);
        self.dirty = true;
    }

    /// Its joy about a wish that came true, once.
    pub fn take_granted(&mut self) -> Option<Reaction> {
        std::mem::take(&mut self.granted).then(|| Reaction {
            stimulus: Some(Stimulus::UserPraised),
            face: Some((Expression::Sparkle, 3500)),
            gesture: Some(Gesture::Cheer),
            line: Some(self.words(Topic::WishGranted)),
        })
    }

    /// Sleeps because it is late, or because nobody is there.
    #[must_use]
    pub const fn is_asleep(&self) -> bool {
        self.asleep_since.is_some()
    }

    /// The user sent it to bed.
    pub fn lie_down(&mut self, now: Now) {
        self.asleep_since = Some(now.ms);
        self.sleeps_until_ms = now.ms + SENT_TO_BED_MS;
        self.awake_until_ms = now.ms;
    }

    /// Lies down for lack of food; only a snack helps (strict needs).
    #[must_use]
    pub const fn is_exhausted(&self) -> bool {
        self.strict && self.state.starving_ms >= COLLAPSES_AFTER_MS
    }

    /// Whether it falls asleep or wakes up now. `quiet`: these are the quiet
    /// hours; `idle_ms`: time without input of the user.
    pub fn take_slumber(&mut self, now: Now, quiet: bool, idle_ms: i64) -> Option<Slumber> {
        let exhausted = self.is_exhausted();
        let Some(since) = self.asleep_since else {
            let rest = self.state.needs.levels.rest;
            let alone = idle_ms >= ALONE_MS || (rest >= VERY_TIRED && idle_ms >= ALONE_TIRED_MS);
            if !exhausted && (now.ms < self.awake_until_ms || !(quiet || alone)) {
                return None;
            }
            self.asleep_since = Some(now.ms);
            let topic = if exhausted {
                Topic::Starving
            } else {
                Topic::Doze
            };
            // Nobody to tell, or it is time to be quiet.
            let speaks = !quiet && self.user_present(now);
            return Some(Slumber::Begins(speaks.then(|| Reaction {
                line: Some(self.words(topic)),
                ..Reaction::default()
            })));
        };
        let slept_enough = now.ms - since >= LEAST_SLEEP_MS && now.ms >= self.sleeps_until_ms;
        if exhausted || quiet || idle_ms > BACK_MS || !slept_enough {
            return None;
        }
        self.asleep_since = None;
        Some(Slumber::Ends(Reaction {
            face: Some((Expression::Relaxed, 2600)),
            gesture: Some(Gesture::Stretch),
            ..Reaction::default()
        }))
    }

    /// Woken, by the user or by something it has to tell; it stays up a while.
    pub fn rouse(&mut self, now: Now) {
        self.awake_until_ms = self.awake_until_ms.max(now.ms + AWAKE_MS);
        self.sleeps_until_ms = 0;
        if !self.is_exhausted() {
            self.asleep_since = None;
        }
    }

    /// Strict needs: it says what it misses, and the bond suffers.
    pub fn take_complaint(&mut self, now: Now) -> Option<Reaction> {
        if !self.strict || self.is_asleep() || now.ms < self.next_complaint_ms {
            return None;
        }
        let levels = self.state.needs.levels;
        let topic = if levels.food >= STARVING {
            Topic::Starving
        } else if levels.food >= COMPLAINS && levels.food >= levels.closeness {
            Topic::Hungry
        } else if levels.closeness >= COMPLAINS {
            Topic::Neglected
        } else {
            return None;
        };
        self.next_complaint_ms = now.ms + COMPLAINS_EVERY_MS;
        self.state.bond.fade(FADES_PER_COMPLAINT);
        self.dirty = true;
        Some(Reaction {
            stimulus: Some(Stimulus::UserIgnored { minutes: 30.0 }),
            face: Some(if topic == Topic::Starving {
                (Expression::Weep, 5000)
            } else {
                (Expression::Sad, 5000)
            }),
            gesture: Some(Gesture::Sigh),
            line: Some(self.words(topic)),
        })
    }

    // --- How it feels -------------------------------------------------------------

    /// How it feels and why. `doing`: what it is busy with.
    #[must_use]
    pub fn feeling(&self, now: Now, mood: MoodLabel, doing: Option<Activity>) -> Feeling {
        let fresh = |at: i64| (0..FRESH_MS).contains(&(now.ms - at));
        if self.is_exhausted() {
            return Feeling::Exhausted;
        }
        if let Some(activity) = doing {
            return Feeling::Busy(activity);
        }
        if self.offended_ms.is_some_and(fresh) || self.is_sulking(now) {
            return Feeling::Offended;
        }
        if let Some((pleasure, _)) = self.pleased.filter(|(_, at)| fresh(*at)) {
            return Feeling::Pleased(pleasure);
        }
        self.state
            .needs
            .felt(self.temperament(), self.strict)
            .map_or(Feeling::Mood(mood), Feeling::Lacks)
    }

    /// How well its needs are met.
    #[must_use]
    pub fn need_bars(&self) -> NeedBars {
        self.state.needs.bars()
    }

    /// Where its needs draw the mood within `minutes`: tired it gets sleepy,
    /// without company bored, hungry grumpy.
    #[must_use]
    pub fn pull(&self, minutes: f32) -> Stimulus {
        // The mood engine draws it back by about 8 % a minute.
        const SPEED: f32 = 0.08;
        let l = self.state.needs.levels;
        let over = |level: f32| ((level - 0.4) / 0.6).clamp(0.0, 1.0);
        let (tired, bored) = (over(l.rest), over(l.play));
        let (lonely, hungry) = (over(l.closeness), over(l.food));
        let hunger = if self.strict { 0.9 } else { 0.2 };
        let step = SPEED * minutes.clamp(0.0, 5.0);
        Stimulus::Custom {
            energy: -step * (0.55 * tired + 0.2 * bored),
            valence: -step * (0.2 * tired + 0.7 * bored + 0.4 * lonely + hunger * hungry),
            playfulness: -step * (0.45 * tired + 0.5 * bored + 0.2 * hungry),
        }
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
            self.lines().at_the_edge(descent, high, &mut self.speaker),
        )
    }

    /// Hide and seek went on.
    pub fn hid(&mut self, now: Now, state: HideState) -> Reaction {
        self.user_active(now);
        // It counts once, however it ends.
        if state != HideState::Counting {
            self.played_together(now, Wish::Hide);
            self.first(now, First::Hid);
            self.practised(Skill::Games);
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
            line: Some(self.lines().hiding(state, &mut self.speaker)),
        }
    }

    /// A game on the board is over.
    pub fn finished_board(&mut self, now: Now, result: BoardResult) -> Reaction {
        let line = self.lines().board(result, &mut self.speaker);
        self.finished_game(now, result, line)
    }

    /// The same with cards: here it depends on its character how it loses.
    pub fn finished_cards(&mut self, now: Now, result: BoardResult) -> Reaction {
        let line = self.visit_words(match result {
            BoardResult::AvatarWon => Say::Winner,
            BoardResult::UserWon => Say::Loser,
            BoardResult::Draw => Say::Draw,
        });
        let mut reaction = self.finished_game(now, result, line);
        if result == BoardResult::UserWon {
            let traits = self.traits();
            let sulks = traits.of(Trait::Moody) + traits.of(Trait::Proud);
            if self.roll() < 0.15 + 0.6 * sulks {
                reaction.gesture = Some(Gesture::Sulk);
                reaction.face = Some((Expression::Pout, 3500));
            }
        }
        reaction
    }

    fn finished_game(&mut self, now: Now, result: BoardResult, line: String) -> Reaction {
        self.user_active(now);
        self.played(now);
        self.practised(Skill::Games);
        if result == BoardResult::AvatarWon {
            self.first(now, First::Won);
        }
        let line = match result {
            BoardResult::AvatarWon => self.match_over(now, false, line),
            BoardResult::UserWon => self.match_over(now, true, line),
            BoardResult::Draw => line,
        };
        let (stimulus, gesture, face) = match result {
            BoardResult::UserWon => match self.takes_it_badly() {
                Some(face) => (None, None, face),
                None => (None, Some(Gesture::Bow), Expression::Surprised),
            },
            BoardResult::AvatarWon => (
                Some(Stimulus::UserPraised),
                Some(self.antic(Cue::Gloats).unwrap_or(Gesture::Cheer)),
                Expression::Happy,
            ),
            BoardResult::Draw => (None, None, Expression::Happy),
        };
        Reaction {
            stimulus,
            face: Some((face, 2500)),
            gesture,
            line: Some(line),
        }
    }

    /// Lets time pass for its needs.
    pub fn drift(&mut self, now: Now) {
        self.clears_topics(now);
        let before = self.state.needs.at_ms;
        let asleep = self.is_asleep();
        let temperament = self.temperament();
        self.state
            .needs
            .drift(now, temperament, self.strict, asleep);
        let food = self.state.needs.levels.food;
        // Time without the program does not count, and neither does sleep.
        let passed = now.ms - before;
        if self.strict && food >= STARVING {
            if !asleep && (0..ALONE_TIRED_MS).contains(&passed) {
                self.state.starving_ms += passed;
            }
        } else {
            self.state.starving_ms = 0;
        }
    }

    fn postpone_idle(&mut self, now: Now) {
        self.rouse(now);
        self.next_idle_ms = self.next_idle_ms.max(now.ms + 30_000);
    }

    /// Something it does by itself now, if it is time. `drive` (0..1, from the
    /// mood engine) makes it more or less busy.
    pub fn take_idle(&mut self, now: Now, drive: f32) -> Option<Idea> {
        /// Rare enough to stay a surprise.
        const CORNER_CHANCE: f32 = 0.08;
        if now.ms < self.next_idle_ms {
            return None;
        }
        let pause_s = (45.0 + 90.0 * self.rng.next_f32()) * self.temperament().pause()
            / (0.5 + drive.clamp(0.0, 1.0));
        #[allow(clippy::cast_possible_truncation)]
        let pause_ms = (pause_s * 1000.0) as i64;
        self.next_idle_ms = now.ms + pause_ms;
        if let Some(prank) = self.wants_prank(now) {
            return Some(Idea {
                action: IdleAction::Prank(prank),
                need: Need::Play,
            });
        }
        if let Some(idea) = self.practises(now) {
            return Some(idea);
        }
        if now.ms >= self.next_corner_ms && self.rng.next_f32() < CORNER_CHANCE {
            return Some(Idea {
                action: IdleAction::PeekFromCorner,
                need: Need::Play,
            });
        }
        if let Some(gesture) = self.antic(Cue::Idle) {
            return Some(Idea {
                action: IdleAction::Gesture(gesture),
                need: Need::Play,
            });
        }
        let (temperament, likings) = (self.temperament(), self.likings());
        Some(self.state.needs.choose(
            self.state.favorite_spot(),
            self.state.bond.level(),
            (temperament, likings),
            &mut self.rng,
        ))
    }

    /// It really did what [`Self::take_idle`] suggested.
    pub fn did(&mut self, idea: Idea) {
        const CORNER_PAUSE_MS: i64 = 40 * 60_000;
        if idea.action == IdleAction::PeekFromCorner {
            self.next_corner_ms = self.next_idle_ms + CORNER_PAUSE_MS;
        }
        self.state.needs.did(idea);
    }

    /// It stops doing `activity` after this share of the planned time.
    fn pastime_over(&mut self, activity: Activity, share: f32) {
        let pastime = Pastime::of(activity);
        let share = share.clamp(0.0, 1.0);
        self.state.needs.eased(pastime.need, pastime.ease * share);
        self.enjoyed(activity, share);
        if activity == Activity::Tea {
            self.state.needs.eased(Need::Food, 0.1 * share);
        }
        if activity == Activity::Television {
            self.state.needs.eased(Need::Curiosity, 0.5 * share);
        }
    }

    /// How long it wants to do `activity` this time, in seconds.
    pub fn pastime_length(&mut self, activity: Activity) -> u16 {
        Pastime::of(activity).duration(&mut self.rng)
    }

    /// Removes all alarms; `false` if there were none.
    pub fn cancel_all_alarms(&mut self) -> bool {
        let ids: Vec<u32> = self.state.alarms.iter().map(|a| a.id).collect();
        for id in &ids {
            self.cancel_alarm(*id);
        }
        !ids.is_empty()
    }

    // --- Alarms ---------------------------------------------------------------

    /// Sets an alarm.
    ///
    /// # Errors
    /// [`AlarmError`] if the list is full or the time makes no sense.
    pub fn add_alarm(
        &mut self,
        wish: AlarmWish,
        text: &str,
        now: &ZonedDateTime,
    ) -> Result<Alarm, AlarmError> {
        let alarm = self.state.alarms.add(wish, text, now)?;
        self.dirty = true;
        Ok(alarm)
    }

    /// Whether an alarm has words of the user, the one with this id or any.
    #[must_use]
    pub fn alarm_has_words(&self, id: Option<u32>) -> bool {
        let mut alarms = self.state.alarms.iter();
        alarms.any(|a| id.is_none_or(|id| a.id == id) && !a.text.is_empty())
    }

    /// Removes an alarm by id; `false` if there is none.
    pub fn cancel_alarm(&mut self, id: u32) -> bool {
        let removed = self.state.alarms.cancel(id);
        self.dirty |= removed;
        removed
    }

    /// The alarm that is due, if any (one per call). `quiet`: these are the
    /// quiet hours, see [`AlarmList::take_due`].
    pub fn take_due_alarm(&mut self, now: &ZonedDateTime, quiet: bool) -> Option<Alarm> {
        let next = self.state.alarms.iter().next()?.at_ms;
        // Even if none of them rings they moved on.
        self.dirty |= next <= now.timestamp().as_millisecond();
        self.state.alarms.take_due(now, quiet)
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
                self.learns(Lesson::Company, now);
                self.first(now, First::Worked);
                Reaction {
                    stimulus: Some(Stimulus::TaskSucceeded),
                    face: Some((Expression::Happy, 2500)),
                    gesture: Some(Gesture::Cheer),
                    line: Some(lines.pomodoro(true, &mut self.speaker)),
                }
            }
            Phase::Break => Reaction {
                stimulus: None,
                face: Some((Expression::Happy, 1500)),
                gesture: Some(Gesture::Wave),
                line: Some(lines.pomodoro(false, &mut self.speaker)),
            },
        })
    }

    // --- For the language model -------------------------------------------------

    /// Its state in a few sentences for the per-turn context note, in the
    /// language of the prompts.
    #[must_use]
    pub fn prompt_note(&self, now: &ZonedDateTime) -> String {
        let language = self.language.of_prompts();
        let german = language == PromptLanguage::De;
        let at = Now::at(now);
        let local = now.datetime();
        let time = local.strftime("%Y-%m-%d, %H:%M");
        let (title, days) = (
            self.state.bond.title(language.shown()),
            self.state.bond.days.max(1),
        );
        let weekday = crate::dates::weekday_name(local.weekday(), language.shown());
        let mut note = if german {
            format!("Es ist {weekday}, {time} Uhr. Ihr seid {title} (Tag {days} zusammen).")
        } else {
            format!("It is {weekday}, {time}. You two are {title} (day {days} together).")
        };
        if self.is_on_phone {
            note.push_str(language.pick(
                " Du bist gerade auf dem Handy des Nutzers: Von dort siehst und bewegst du keine \
                 Fenster.",
                " You are on the user's phone right now: from there you neither see nor move \
                 windows.",
            ));
        }
        if let Some(needs) = self.state.needs.prompt_note(at, language) {
            note.push(' ');
            note.push_str(&needs);
        }
        if let Some(snacks) = needs::snacks_note(&self.state.snacks, at, language) {
            note.push(' ');
            note.push_str(&snacks);
        }
        if let Some(touch) = self.touch_note(at, language) {
            note.push(' ');
            note.push_str(&touch);
        }
        if let Some(wish) = self.wish(at) {
            let label = if german {
                "Du wünschst dir gerade"
            } else {
                "Right now you wish"
            };
            note.push_str(&format!(" {label}: {}.", wish.name(language.shown())));
        }
        if self.is_sulking(at) {
            note.push(' ');
            note.push_str(language.pick(
                "Du bist noch beleidigt und schmollst, bis der Nutzer es wiedergutmacht.",
                "You are still hurt and sulk until the user makes up for it.",
            ));
        }
        if let Some(character) = self.character_note(language) {
            note.push(' ');
            note.push_str(&character);
        }
        if let Some(goal) = self.goal_note(language) {
            note.push(' ');
            note.push_str(&goal);
        }
        if self.discreet {
            note.push(' ');
            note.push_str(language.pick(
                "Andere schauen gerade zu: Sag nichts Privates über den Nutzer, auch nicht auf Nachfrage.",
                "Others are watching: say nothing private about the user, not even when asked.",
            ));
            return note;
        }
        if let Some(rhythm) = self.rhythm_note(at, language) {
            note.push(' ');
            note.push_str(&rhythm);
        }
        let about: Vec<String> = self
            .state
            .profile
            .iter()
            .map(|(about, text)| format!("{}: {text}", about.name(language.shown())))
            .collect();
        if !about.is_empty() {
            let label = if german {
                "Über den Nutzer weißt du"
            } else {
                "You know about the user"
            };
            note.push_str(&format!(" {label}: {}.", about.join("; ")));
        }
        let tasks: Vec<&str> = self.state.tasks.iter().map(|t| t.text.as_str()).collect();
        if !tasks.is_empty() {
            let label = if german {
                "Aufgaben des Nutzers"
            } else {
                "The user's tasks"
            };
            note.push_str(&format!(" {label}: {}.", tasks.join("; ")));
        }
        if let Some(plan) = self.plan_for(at.day) {
            let label = language.pick(
                "Das wollte der Nutzer heute als Erstes tun",
                "This is what the user wanted to do first today",
            );
            note.push_str(&format!(" {label}: {plan}."));
        }
        if let Some(topics) = self.topics_note(at, language) {
            note.push(' ');
            note.push_str(&topics);
        }
        let next: Vec<String> = (self.state.alarms.iter().take(TOLD_ALARMS))
            .map(|alarm| alarm.describe(now, language.shown()))
            .collect();
        if !next.is_empty() {
            let label = language.pick(
                "Wecker und Timer, die gerade laufen (die Restzeit ist genau, rechne oder schätze nicht selbst)",
                "Alarms and timers running now (the time left is exact, do not work it out or guess)",
            );
            note.push_str(&format!(" {label}: {}.", next.join("; ")));
        }
        if let Some(pomodoro) = &self.state.pomodoro {
            let left = pomodoro.minutes_left(at.ms);
            if !pomodoro.goal.is_empty() {
                let label = language.pick("Ziel des Pomodoros", "Goal of the pomodoro");
                note.push_str(&format!(" {label}: {}.", pomodoro.goal));
            }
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
    use super::hello::News;
    use super::*;
    use crate::dates::moment;
    use nudgeling_protocol::UiLanguage;

    fn time(day: u32, hour: u32, minute: u32) -> ZonedDateTime {
        moment(3, day, hour, minute)
    }

    fn companion(now: &ZonedDateTime) -> Companion {
        Companion::new(
            CompanionState::default(),
            Temperament::Curious,
            7,
            Now::at(now),
        )
    }

    #[test]
    fn on_the_phone_it_wishes_only_for_what_they_can_do_there() {
        let start = "2026-06-10T12:00[Europe/Berlin]".parse().expect("a time");
        let mut c = companion(&start);
        c.set_on_phone(true);
        c.set_discreet(true);
        let mut wishes = 0;
        for minute in 1..=1200_i64 {
            let now = Now::at(&(&start + jiff::ToSpan::minutes(minute)));
            c.user_active(now);
            if c.take_wish(now).is_some() {
                wishes += 1;
                let wish = c.wish(now).expect("the wish");
                assert!(!matches!(wish, Wish::Talk | Wish::Hide), "{wish:?}");
            }
            // It would ask, and nobody could answer.
            let thought = c.take_thought(now).and_then(|t| t.line).unwrap_or_default();
            assert!(!thought.contains("Mauszeiger") && !thought.contains("Taskleiste"));
        }
        assert!(wishes > 5, "{wishes}");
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
        assert_eq!(c.state.snacks.len(), needs::MOST_SNACKS);
    }

    #[test]
    fn full_it_turns_food_down_but_not_for_long() {
        let now = Now::at(&time(2, 14, 0));
        let later = |s: i64| Now::at(&(&time(2, 14, 0) + s.seconds()));
        let mut c = companion(&time(2, 14, 0));
        for _ in 0..50 {
            c.state.needs.levels.food = 0.5;
            assert_eq!(c.offered(now, Food::Cake), None, "hungry it eats");
        }
        c.state.needs.levels.food = 0.0;
        let mut declined = 0;
        for i in 0..100 {
            let at = i * 600;
            assert_eq!(c.offered(later(at), Food::Tea), None, "tea always fits in");
            if let Some(no) = c.offered(later(at), Food::Cake) {
                assert!(no.line.is_some() && no.gesture == Some(Gesture::ShakeHead));
                assert_eq!(c.offered(later(at + 5), Food::Cake), None, "gives in");
                declined += 1;
            }
        }
        assert!((60..100).contains(&declined), "{declined}");
        c.state.wishes.wants(now.ms, Wish::Snack(Food::Cake));
        for _ in 0..50 {
            assert_eq!(c.offered(now, Food::Cake), None, "it wished for it");
        }
    }

    #[test]
    fn comes_for_food_it_likes_or_when_hungry() {
        let now = Now::at(&time(2, 14, 0));
        let mut c = companion(&time(2, 14, 0));
        let foods = [Food::Apple, Food::Cake, Food::Onigiri, Food::Tea];
        let is_favorite = |c: &Companion, food| c.liking(food) == needs::Taste::Favorite;
        c.state.needs.levels.food = 0.0;
        for food in foods {
            let comes = c.sees_food(now, food);
            assert_eq!(comes.is_some(), is_favorite(&c, food), "full: {food:?}");
            assert!(comes.is_none_or(|r| r.line.is_some()));
        }
        assert!(foods.iter().any(|food| is_favorite(&c, *food)));
        assert!(foods.iter().any(|food| !is_favorite(&c, *food)));
        c.state.needs.levels.food = 0.5;
        for food in foods {
            let comes = c.sees_food(now, food).is_some();
            assert_eq!(comes, !food.is_drink() || is_favorite(&c, food), "hungry");
        }
        c.state.needs.levels.food = 0.0;
        for food in foods {
            c.state.wishes.wants(now.ms, Wish::Snack(food));
            assert!(c.sees_food(now, food).is_some(), "it wished for {food:?}");
        }
    }

    #[test]
    fn says_what_it_misses_now_and_then() {
        let start = time(2, 12, 0);
        let mut c = companion(&start);
        let mut told = Vec::new();
        for m in 0..180 {
            let now = Now::at(&(&start + m.minutes()));
            c.user_active(now);
            c.state.needs.levels = needs::Levels {
                rest: 0.1,
                curiosity: 1.0,
                closeness: 0.1,
                play: if m < 60 { 0.1 } else { 5.0 },
                food: 0.1,
            };
            if let Some(line) = c.take_need(now).and_then(|r| r.line) {
                let is_about = |topic| lines::of(Language::De).all_about(topic).contains(&line);
                assert!(
                    is_about(Topic::NeedCuriosity) || is_about(Topic::NeedPlay),
                    "{line}"
                );
                told.push(m);
            }
        }
        assert_eq!(told, [10, 60], "each of them once");
    }

    #[test]
    fn the_user_can_give_it_something_new() {
        let now = Now::at(&time(2, 14, 0));
        let mut c = companion(&time(2, 14, 0));
        let mut eased = |deed: &mut dyn FnMut(&mut Companion)| {
            c.state.needs.levels.curiosity = 1.0;
            deed(&mut c);
            assert!(c.state.needs.levels.curiosity < 0.9);
        };
        eased(&mut |c| drop(c.dressed(now)));
        eased(&mut |c| drop(c.landed(now, 0, None)));
        eased(&mut |c| c.talked(now));
        eased(&mut |c| c.played(now));
        eased(&mut |c| c.pastime_over(Activity::Television, 1.0));
        eased(&mut |c| c.pastime_over(Activity::Read, 1.0));
    }

    #[test]
    fn the_model_knows_what_the_user_gave_it() {
        let mut c = companion(&time(2, 14, 0));
        assert!(!c.prompt_note(&time(2, 14, 0)).contains("Vom Nutzer"));
        c.fed(Now::at(&time(2, 14, 0)), Food::Onigiri);
        c.fed(Now::at(&time(2, 14, 20)), Food::Cake);
        c.fed(Now::at(&time(2, 14, 30)), Food::Tea);
        let note = c.prompt_note(&time(2, 14, 32));
        let said = "Vom Nutzer hast du heute bekommen und schon aufgegessen oder ausgetrunken: \
                    vor 32 Minuten ein Onigiri (liebst du), vor 12 Minuten ein Stück Kuchen, vor 2 \
                    Minuten eine Tasse Tee (magst du nicht).";
        assert!(note.contains(said), "{note}");
        assert!(
            c.prompt_note(&time(2, 14, 30))
                .contains("gerade eben eine Tasse Tee")
        );
        assert!(
            c.prompt_note(&time(2, 17, 40))
                .contains("vor 3 Stunden eine Tasse Tee")
        );
        assert!(!c.prompt_note(&time(3, 14, 0)).contains("Tasse Tee"));
    }

    #[test]
    fn greets_once_per_arrival() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        let hello = c
            .take_greeting(Now::at(&start), &News::default())
            .expect("first greeting");
        assert!(hello.line.is_some());
        assert_eq!(c.take_greeting(Now::at(&start), &News::default()), None);

        // Working on: no greeting.
        for m in 1..30 {
            let now = &start + m.minutes();
            c.user_active(Now::at(&now));
            assert_eq!(c.take_greeting(Now::at(&now), &News::default()), None);
        }
        // Back after an hour.
        let back = &start + 95.minutes();
        c.user_active(Now::at(&back));
        assert!(c.take_greeting(Now::at(&back), &News::default()).is_some());
        assert_eq!(c.state().bond.days, 1);
    }

    #[test]
    fn a_restart_is_no_new_day() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        c.take_greeting(Now::at(&start), &News::default());
        let state = c.take_unsaved().expect("changed");
        assert_eq!(c.take_unsaved(), None);

        let later = start + 3.minutes();
        let mut again = Companion::new(state, Temperament::Curious, 7, Now::at(&later));
        again.user_active(Now::at(&later));
        assert!(
            again
                .take_greeting(Now::at(&later), &News::default())
                .is_some()
        );
        assert_eq!(again.state().bond.days, 1);
    }

    #[test]
    fn midnight_does_not_start_a_new_day() {
        let start = time(2, 23, 50);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        c.take_greeting(Now::at(&start), &News::default());
        let late = &start + 16.minutes();
        c.user_active(Now::at(&late));
        assert_eq!(c.state().bond.days, 1);
        assert_eq!(c.take_greeting(Now::at(&late), &News::default()), None);
    }

    #[test]
    fn stale_greetings_are_dropped() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        assert_eq!(
            c.take_greeting(Now::at(&(&start + 11.minutes())), &News::default()),
            None
        );
    }

    #[test]
    fn talking_first_replaces_the_greeting() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.talked(Now::at(&start));
        assert_eq!(c.take_greeting(Now::at(&start), &News::default()), None);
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
            let now = &start + (i * 10).seconds();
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
            if c.take_idle(Now::at(&(&start + s.seconds())), 0.5).is_some() {
                actions += 1;
            }
        }
        assert!((20..=80).contains(&actions), "{actions} per hour");
    }

    #[test]
    fn looks_in_from_a_corner_now_and_then() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        let mut minutes = Vec::new();
        for m in 0..8 * 60 {
            let idea = c.take_idle(Now::at(&(&start + m.minutes())), 0.5);
            if let Some(idea) = idea.filter(|i| i.action == IdleAction::PeekFromCorner) {
                c.did(idea);
                minutes.push(m);
            }
        }
        assert!(minutes[0] >= 10, "{minutes:?}");
        assert!(minutes.windows(2).all(|w| w[1] - w[0] >= 40));
        assert!((2..=11).contains(&minutes.len()), "{minutes:?}");
    }

    #[test]
    fn state_survives_json_and_missing_fields() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.talked(Now::at(&start));
        c.add_alarm(AlarmWish::in_minutes(5), "Tee", &start)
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
        c.add_alarm(AlarmWish::in_minutes(25), "Tee", &start)
            .expect("alarm");
        let note = c.prompt_note(&start);
        assert!(note.contains("Montag, 2026-03-02, 14:05 Uhr"), "{note}");
        assert!(note.contains("Tag 1"), "{note}");
        assert!(note.contains("14:30") && note.contains("Tee"), "{note}");
        c.set_language(Language::Fr);
        assert_eq!(
            c.prompt_note(&start),
            "It is Monday, 2026-03-02, 14:05. You two are new to each other (day 1 together). \
             Your needs in percent (100 = met): energy 80, hunger 80 (100 = full), closeness 70, \
             fun 60, novelty 50. \
             Alarms and timers running now (the time left is exact, do not work it out or \
             guess): No. 1, today at 14:30, „Tee“, 25 min left."
        );
        let hello = c
            .take_greeting(Now::at(&start), &News::default())
            .and_then(|r| r.line);
        assert_eq!(
            hello.as_deref(),
            Some("Salut ! Quel plaisir de te rencontrer.")
        );
    }

    #[test]
    fn a_granted_wish_makes_it_happy() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        c.user_active(Now::at(&start));
        let mut now = Now::at(&start);
        for m in 1..60 {
            now = Now::at(&(&start + m.minutes()));
            c.user_active(now);
            if let Some(asks) = c.take_wish(now) {
                assert!(asks.line.is_some());
                break;
            }
        }
        let wish = c.wish(now).expect("a wish");
        let before = c.state().bond.points;
        match wish {
            Wish::Petting => drop(c.touched(now, true, false, None)),
            Wish::Talk => c.talked(now),
            Wish::Play => c.played(now),
            Wish::Hide => drop(c.hid(now, HideState::Found)),
            Wish::Snack(food) => drop(c.fed(now, food)),
        }
        assert!(c.state().bond.points >= before + 6);
        assert!(c.take_granted().is_some());
        assert_eq!((c.take_granted(), c.wish(now)), (None, None));
        let feeling = c.feeling(now, MoodLabel::Calm, None);
        assert_eq!(feeling, Feeling::Pleased(Pleasure::Wish));
    }

    #[test]
    fn some_places_are_no_way_to_its_heart() {
        let start = time(2, 12, 0);
        let mut c = companion(&start);
        let at = |s: i64| Now::at(&(&start + s.seconds()));
        // The first contact of a day counts by itself.
        c.user_active(at(0));
        let points = c.state().bond.points;
        let first = c.touched_private(at(0), false, false);
        assert_eq!(first.stimulus, Some(Stimulus::Startled));
        let second = c.touched_private(at(3), false, false);
        assert_eq!(second.gesture, Some(Gesture::FlingAway));
        // Only embarrassed it is gentle: flinches, or pushes a little.
        let gentle: Vec<_> = (1..40)
            .filter_map(|i| c.touched_private(at(i * 600), false, false).gesture)
            .collect();
        for gesture in [Gesture::Flinch, Gesture::PushAway] {
            assert!(gentle.contains(&gesture), "{gesture:?}");
        }
        assert!(!gentle.contains(&Gesture::FlingAway));
        assert_eq!(second.stimulus, Some(Stimulus::Annoyed));
        assert!(first.line.is_some() && second.line.is_some(), "says so");
        assert_eq!(c.state().bond.points, points);
        assert_eq!(c.state().album.day(First::Petted), None);
    }

    #[test]
    fn sleeps_when_it_is_late_or_nobody_is_there() {
        let start = time(2, 23, 0);
        let mut c = companion(&start);
        let at = |m: i64| Now::at(&(&start + m.minutes()));
        c.user_active(at(0));
        assert_eq!(c.take_slumber(at(1), true, 0), None, "only just started");
        assert_eq!(c.take_slumber(at(4), false, 60_000), None);
        assert_eq!(c.take_slumber(at(4), true, 0), Some(Slumber::Begins(None)));
        assert!(c.is_asleep());
        assert_eq!(c.take_slumber(at(30), true, 0), None, "still late");
        c.touched(at(31), true, true, None);
        assert!(!c.is_asleep());
        assert_eq!(c.take_slumber(at(35), true, 0), None, "you woke it");
        assert!(c.take_slumber(at(42), true, 0).is_some());
        assert!(matches!(
            c.take_slumber(at(600), false, 500),
            Some(Slumber::Ends(_))
        ));
        let alone = c.take_slumber(at(700), false, 25 * 60_000);
        assert_eq!(alone, Some(Slumber::Begins(None)));
    }

    #[test]
    fn neglect_only_hurts_with_strict_needs() {
        let start = time(2, 8, 0);
        let run = |strict: bool| {
            let mut c = companion(&start);
            c.set_strict(strict);
            let mut said = 0;
            for m in 0..600 {
                let now = Now::at(&(&start + m.minutes()));
                c.user_active(now);
                c.drift(now);
                said += usize::from(c.take_complaint(now).is_some());
            }
            (c, said)
        };
        let (kind, said) = run(false);
        assert_eq!((said, kind.is_exhausted()), (0, false));
        assert_eq!(kind.state().bond.points, 10);
        let (mut harsh, said) = run(true);
        assert!(said > 5, "{said}");
        assert!(harsh.state().bond.points < 10 && harsh.is_exhausted());
        let now = Now::at(&(&start + 600.minutes()));
        harsh.fed(now, Food::Onigiri);
        assert!(!harsh.is_exhausted() && !harsh.is_asleep());
        harsh.set_strict(false);
        assert!(harsh.state().needs.levels.closeness <= 0.5);
    }

    #[test]
    fn needs_draw_the_mood() {
        use crate::mood::{DefaultMoodEngine, MoodEngine as _, Personality};
        let mut c = companion(&time(2, 14, 0));
        let mut settle = |rest: f32, play: f32| {
            c.state.needs.levels.rest = rest;
            c.state.needs.levels.play = play;
            let personality = Personality {
                volatility: 0.0,
                ..Personality::default()
            };
            let mut mood = DefaultMoodEngine::new(personality, 1);
            for _ in 0..240 {
                mood.tick(std::time::Duration::from_secs(15));
                mood.apply(c.pull(0.25));
            }
            mood.snapshot().label
        };
        assert!(matches!(
            settle(0.1, 0.1),
            MoodLabel::Cheerful | MoodLabel::Playful
        ));
        assert_eq!(settle(1.0, 0.1), MoodLabel::Sleepy);
        assert_eq!(settle(0.2, 0.9), MoodLabel::Bored);
    }

    #[test]
    fn says_why_it_feels_like_that() {
        let start = time(2, 14, 0);
        let mut c = companion(&start);
        let now = Now::at(&start);
        c.state.needs.levels.play = 0.65;
        let feeling = c.feeling(now, MoodLabel::Bored, None);
        assert_eq!(feeling, Feeling::Lacks(Need::Play));
        assert!(feeling.text(UiLanguage::De).contains("weil keiner spielt"));
        let busy = c.feeling(now, MoodLabel::Bored, Some(Activity::Read));
        assert_eq!(busy.text(UiLanguage::En), "is reading");
        c.scolded(now);
        assert_eq!(c.feeling(now, MoodLabel::Calm, None), Feeling::Offended);
    }
}

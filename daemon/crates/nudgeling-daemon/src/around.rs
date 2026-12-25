//! What it notices of the computer: music that is playing, the battery and how
//! busy the processor is. Only decides; [`crate::life`] asks the system and
//! acts on it.

use std::time::Duration;

use nudgeling_brain::companion::lines::Topic;
use nudgeling_desktop::{Power, ProcessorTime};
use nudgeling_protocol::MusicBeat;
use nudgeling_voice::beat::Beat;
use tokio::time::Instant;

/// Quieter is silence.
const AUDIBLE: f32 = 0.004;
/// It listens for a beat after this much sound: a chime is no music.
const LISTENS_AFTER: Duration = Duration::from_secs(3);
/// ... and stops after this much silence. While somebody listens to the sound
/// the computer does not go to standby.
const SILENT_AFTER: Duration = Duration::from_secs(6);
/// Speech has a beat for a moment as well.
const STEADY: Duration = Duration::from_secs(6);
/// It goes on through a part without a beat.
const LOST_AFTER: Duration = Duration::from_secs(8);
/// The stage hears about the beat this often.
const TELLS_EVERY: Duration = Duration::from_secs(2);
/// Without any beat it takes a rest from listening: this is no music.
const GIVES_UP_AFTER: Duration = Duration::from_secs(40);
const RESTS_FOR: Duration = Duration::from_secs(90);

/// What to do about the music.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Nothing.
    Wait,
    /// Start to listen for the beat.
    Open,
    /// Stop listening; `danced`: tell the stage as well.
    Close { danced: bool },
    /// Tell the stage about the beat. `begins`: it starts to dance.
    Tell { beat: MusicBeat, begins: bool },
    /// The beat is gone, but not the sound.
    Pause,
}

/// Follows the music.
#[derive(Debug, Default)]
pub struct Music {
    loud_since: Option<Instant>,
    heard: Option<Instant>,
    is_open: bool,
    /// Since when it listens without a beat.
    searches_since: Option<Instant>,
    beat_since: Option<Instant>,
    beat_seen: Option<Instant>,
    told: Option<Instant>,
    rests_until: Option<Instant>,
}

impl Music {
    /// `level`: how loud the computer is, `None` if unknown or not wanted;
    /// `beat`: what the open listener found.
    pub fn goes_on(&mut self, now: Instant, level: Option<f32>, beat: Option<Beat>) -> Step {
        let Some(level) = level else {
            return self.close(None);
        };
        if level > AUDIBLE {
            self.heard = Some(now);
            self.loud_since.get_or_insert(now);
        }
        let is_silent = self.heard.is_none_or(|at| now - at > SILENT_AFTER);
        if is_silent {
            self.loud_since = None;
            return self.close(None);
        }
        if !self.is_open {
            let rests = self.rests_until.is_some_and(|until| now < until);
            let long = self
                .loud_since
                .zip(self.heard)
                .is_some_and(|(from, to)| to - from >= LISTENS_AFTER);
            if rests || !long {
                return Step::Wait;
            }
            self.is_open = true;
            self.searches_since = Some(now);
            return Step::Open;
        }
        self.follow(now, beat)
    }

    /// It hears a steady beat.
    #[must_use]
    pub const fn has_beat(&self) -> bool {
        self.told.is_some()
    }

    fn follow(&mut self, now: Instant, beat: Option<Beat>) -> Step {
        if let Some(beat) = beat {
            self.beat_seen = Some(now);
            let since = *self.beat_since.get_or_insert(now);
            let due = self.told.is_none_or(|told| now - told >= TELLS_EVERY);
            if now - since < STEADY || !due {
                return Step::Wait;
            }
            let begins = self.told.replace(now).is_none();
            self.searches_since = None;
            return Step::Tell {
                beat: next_beat(&beat),
                begins,
            };
        }
        if self.beat_seen.is_some_and(|at| now - at > LOST_AFTER) {
            self.beat_seen = None;
            self.beat_since = None;
            self.searches_since = Some(now);
            if self.told.take().is_some() {
                return Step::Pause;
            }
        } else if self.told.is_none() {
            // A beat for a moment was none.
            self.beat_since = None;
        }
        if self
            .searches_since
            .is_some_and(|at| now - at > GIVES_UP_AFTER)
        {
            return self.close(Some(now + RESTS_FOR));
        }
        Step::Wait
    }

    fn close(&mut self, rests_until: Option<Instant>) -> Step {
        let danced = self.told.is_some();
        let was_open = std::mem::take(&mut self.is_open);
        *self = Self {
            loud_since: self.loud_since,
            heard: self.heard,
            rests_until: rests_until.or(self.rests_until),
            ..Self::default()
        };
        if was_open {
            Step::Close { danced }
        } else {
            Step::Wait
        }
    }

    /// Listening did not work: not again soon.
    pub fn failed(&mut self, now: Instant) {
        self.close(Some(now + RESTS_FOR * 10));
    }
}

/// The beat as the stage wants it: how long until the next one.
fn next_beat(beat: &Beat) -> MusicBeat {
    let millis = |d: Duration| u32::try_from(d.as_millis()).unwrap_or(u32::MAX);
    let period = millis(beat.period).max(1);
    MusicBeat {
        period_ms: period,
        next_ms: period - millis(beat.at.elapsed()) % period,
    }
}

const MINUTE_MS: i64 = 60_000;
/// Percent.
const LOW: u8 = 15;
const FULL: u8 = 98;
/// The processor is busy from here on ...
const BUSY: f32 = 0.85;
/// ... for this long.
const BUSY_MS: i64 = 3 * MINUTE_MS;
/// It looks this often.
const LOOKS_EVERY_MS: i64 = 5000;
const LOAD_AGAIN_MS: i64 = 3 * 60 * MINUTE_MS;
const PLUG_AGAIN_MS: i64 = 60 * MINUTE_MS;

/// Watches battery and processor.
#[derive(Debug, Default)]
pub struct Computer {
    looked_ms: Option<i64>,
    power: Option<Power>,
    time: Option<ProcessorTime>,
    busy_since: Option<i64>,
    /// Said for this charge.
    said_low: bool,
    said_full: bool,
    said_plug_ms: Option<i64>,
    said_load_ms: Option<i64>,
}

impl Computer {
    /// Whether it is time to look again.
    pub fn is_due(&mut self, now_ms: i64) -> bool {
        let due = self
            .looked_ms
            .is_none_or(|at| !(0..LOOKS_EVERY_MS).contains(&(now_ms - at)));
        if due {
            self.looked_ms = Some(now_ms);
        }
        due
    }

    /// What it says about it, if anything. `power`: `None` without a battery.
    pub fn sees(
        &mut self,
        now_ms: i64,
        power: Option<Power>,
        time: Option<ProcessorTime>,
    ) -> Option<Topic> {
        let load = self.sees_time(now_ms, time);
        self.sees_power(now_ms, power).or(load)
    }

    fn sees_power(&mut self, now_ms: i64, power: Option<Power>) -> Option<Topic> {
        let before = std::mem::replace(&mut self.power, power);
        let power = power?;
        if power.is_plugged_in {
            self.said_low = false;
            let was_plugged = before.is_none_or(|b| b.is_plugged_in);
            let again = self
                .said_plug_ms
                .is_none_or(|at| now_ms - at >= PLUG_AGAIN_MS);
            if !was_plugged && power.percent < FULL && again {
                self.said_plug_ms = Some(now_ms);
                return Some(Topic::BatteryCharging);
            }
            // Only if it saw the battery fill up.
            let fills = before.is_some_and(|b| b.percent < FULL);
            if fills && power.percent >= FULL && !self.said_full {
                self.said_full = true;
                return Some(Topic::BatteryFull);
            }
            return None;
        }
        if power.percent < FULL - 20 {
            self.said_full = false;
        }
        if power.percent <= LOW && !self.said_low {
            self.said_low = true;
            return Some(Topic::BatteryLow);
        }
        None
    }

    fn sees_time(&mut self, now_ms: i64, time: Option<ProcessorTime>) -> Option<Topic> {
        let before = std::mem::replace(&mut self.time, time);
        let load = time?.load_since(before?);
        if load < BUSY {
            self.busy_since = None;
            return None;
        }
        let since = *self.busy_since.get_or_insert(now_ms);
        let again = self
            .said_load_ms
            .is_none_or(|at| now_ms - at >= LOAD_AGAIN_MS);
        if now_ms - since < BUSY_MS || !again {
            return None;
        }
        self.said_load_ms = Some(now_ms);
        Some(Topic::LoadHigh)
    }
}

/// It types along after the user typed for this long.
const JOINS_MS: i64 = 4 * MINUTE_MS;
/// It leaves the user alone with their work for this long afterwards.
const JOINS_AGAIN_MS: i64 = 25 * MINUTE_MS;

/// Whether it gets its laptop because the user types.
#[derive(Debug, Default)]
pub struct TypesAlong {
    is_on: bool,
    ended_ms: Option<i64>,
}

impl TypesAlong {
    /// `stretch_ms`: how long the user has been typing. `true`: get the laptop.
    pub fn joins(&mut self, now_ms: i64, stretch_ms: Option<i64>) -> bool {
        let again = self.ended_ms.is_none_or(|at| now_ms - at >= JOINS_AGAIN_MS);
        let joins = !self.is_on && again && stretch_ms.is_some_and(|ms| ms >= JOINS_MS);
        self.is_on |= joins;
        joins
    }

    /// `true`: the user stopped typing, put the laptop away. `works`: it has
    /// the laptop.
    pub fn leaves(&mut self, now_ms: i64, stretch_ms: Option<i64>, works: bool) -> bool {
        if !self.is_on || (works && stretch_ms.is_some()) {
            return false;
        }
        self.is_on = false;
        self.ended_ms = Some(now_ms);
        works
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn beat() -> Option<Beat> {
        Some(Beat {
            period: Duration::from_millis(500),
            at: std::time::Instant::now(),
            clarity: 0.8,
        })
    }

    #[test]
    fn dances_to_music_only() {
        let start = Instant::now();
        let mut music = Music::default();
        let mut steps = Vec::new();
        // Silence, a chime, then a song that ends.
        for second in 0..80_u32 {
            let level = match second {
                5 | 20..60 => 0.2,
                _ => 0.0,
            };
            let step = music.goes_on(start + SECOND * second, Some(level), beat());
            if step != Step::Wait {
                steps.push((second, step));
            }
        }
        assert_eq!(steps[0], (23, Step::Open));
        assert!(
            matches!(steps[1], (30, Step::Tell { begins: true, beat }) if beat.period_ms == 500
                && (1..=500).contains(&beat.next_ms)),
            "{steps:?}"
        );
        assert!(matches!(steps[2].1, Step::Tell { begins: false, .. }));
        let last = steps.last().expect("steps");
        assert_eq!(*last, (66, Step::Close { danced: true }));
    }

    #[test]
    fn does_not_listen_to_speech_for_long() {
        let start = Instant::now();
        let mut music = Music::default();
        let mut opened = Vec::new();
        for second in 0..200_u32 {
            // Now and then it seems to have a beat.
            let heard = beat().filter(|_| second % 5 == 0);
            match music.goes_on(start + SECOND * second, Some(0.2), heard) {
                Step::Open => opened.push(second),
                Step::Tell { .. } => panic!("that is no music"),
                _ => {}
            }
        }
        assert_eq!(opened.len(), 2, "{opened:?}");
        // The user does not want it any more.
        let now = start + SECOND * 200;
        music.goes_on(now + RESTS_FOR, Some(0.2), None);
        assert_eq!(
            music.goes_on(now + RESTS_FOR, None, None),
            Step::Close { danced: false }
        );
    }

    #[test]
    fn talks_about_the_battery_once() {
        let mut computer = Computer::default();
        let mut said = Vec::new();
        let states = [
            (50, false),
            (15, false),
            (14, false),
            (14, true),
            (60, true),
            (98, true),
            (100, true),
            (99, false),
            (99, true),
        ];
        for (minute, (percent, is_plugged_in)) in (0..).zip(states) {
            let power = Some(Power {
                percent,
                is_plugged_in,
            });
            said.extend(computer.sees(minute * MINUTE_MS, power, None));
        }
        assert_eq!(
            said,
            [
                Topic::BatteryLow,
                Topic::BatteryCharging,
                Topic::BatteryFull
            ]
        );
        // Without a battery there is nothing to say.
        assert_eq!(Computer::default().sees(0, None, None), None);
    }

    #[test]
    fn notices_a_busy_computer() {
        let mut computer = Computer::default();
        let mut said = 0;
        for minute in 0..20_u64 {
            let time = ProcessorTime {
                busy: minute * 95,
                total: minute * 100,
            };
            let now = i64::try_from(minute).expect("small") * MINUTE_MS;
            said += usize::from(computer.sees(now, None, Some(time)) == Some(Topic::LoadHigh));
        }
        assert_eq!(said, 1);
        assert!(computer.is_due(0) && !computer.is_due(4000) && computer.is_due(5000));
    }

    #[test]
    fn types_along_for_a_while() {
        let mut along = TypesAlong::default();
        assert!(!along.joins(0, Some(MINUTE_MS)));
        assert!(along.joins(MINUTE_MS, Some(JOINS_MS)));
        assert!(!along.leaves(2 * MINUTE_MS, Some(JOINS_MS), true));
        assert!(along.leaves(3 * MINUTE_MS, None, true));
        assert!(!along.joins(4 * MINUTE_MS, Some(JOINS_MS)), "not again yet");
        assert!(along.joins(40 * MINUTE_MS, Some(JOINS_MS)));
        // Something else came up: the laptop is gone already.
        assert!(!along.leaves(41 * MINUTE_MS, Some(JOINS_MS), false));
    }
}

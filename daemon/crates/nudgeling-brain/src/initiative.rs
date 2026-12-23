//! When the buddy may do something to the user's windows without being asked.
//!
//! Only if every gate is open; [`Initiative::check`] names the first closed
//! one.

use std::time::Duration;

/// Silence before it wants attention.
pub const SILENCE: Duration = Duration::from_secs(30 * 60);
/// Shortest time between two actions.
pub const PAUSE: Duration = Duration::from_secs(25 * 60);
/// Most actions within an hour.
pub const PER_HOUR: usize = 2;
/// Mood drive it takes (0..1).
pub const DRIVE: f32 = 0.45;
/// Hands off keyboard and mouse for at least this long.
pub const HANDS_OFF: Duration = Duration::from_secs(8);
/// After this long without input nobody is there to notice.
pub const AWAY: Duration = Duration::from_secs(5 * 60);

const HOUR_MS: i64 = 3_600_000;

/// What stands in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Gate {
    /// The user has not allowed it.
    #[error("not allowed by the user")]
    SwitchedOff,
    /// Quiet hours.
    #[error("quiet hours")]
    QuietHours,
    /// A fullscreen program is in front.
    #[error("a fullscreen program is in front")]
    Fullscreen,
    /// It talks or does something else.
    #[error("busy with something else")]
    Busy,
    /// The system does not tell whether the user is there.
    #[error("cannot tell whether the user is typing")]
    BlindToInput,
    /// The user types or moves the mouse.
    #[error("the user is typing or using the mouse")]
    HandsOn,
    /// Nobody is there.
    #[error("the user is away")]
    Away,
    /// The user had to do with it a short while ago.
    #[error("the user paid attention lately")]
    NotLonely,
    /// It did something a short while ago.
    #[error("it did something lately")]
    TooOften,
    /// Not in the mood.
    #[error("not in the mood")]
    NoDrive,
}

/// The situation the gates look at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Situation {
    /// Milliseconds since the epoch.
    pub now_ms: i64,
    /// Local minute of the day.
    pub minute: u16,
    /// The user allowed it.
    pub allowed: bool,
    /// Quiet hours as minutes of the day, `from` to `to`; equal means none.
    pub quiet: (u16, u16),
    /// A fullscreen program is in front.
    pub fullscreen: bool,
    /// It talks, moves or sits.
    pub busy: bool,
    /// Time since the last input, if known.
    pub idle: Option<Duration>,
    /// From [`crate::mood::MoodEngine::initiative_drive`].
    pub drive: f32,
}

/// `true` within the quiet hours, which may go past midnight.
#[must_use]
pub const fn is_quiet(minute: u16, (from, to): (u16, u16)) -> bool {
    if from <= to {
        from <= minute && minute < to
    } else {
        minute >= from || minute < to
    }
}

/// Remembers attention and its own actions.
#[derive(Debug, Clone)]
pub struct Initiative {
    attention_ms: i64,
    acted_ms: Vec<i64>,
}

fn since(now_ms: i64, then_ms: i64) -> Duration {
    Duration::from_millis(u64::try_from(now_ms - then_ms).unwrap_or(0))
}

impl Initiative {
    /// Starts as if the user had just looked after it.
    #[must_use]
    pub const fn new(now_ms: i64) -> Self {
        Self {
            attention_ms: now_ms,
            acted_ms: Vec::new(),
        }
    }

    /// The user touched it or talked to it.
    pub const fn attention(&mut self, now_ms: i64) {
        self.attention_ms = now_ms;
    }

    /// It did something, or tried to.
    pub fn acted(&mut self, now_ms: i64) {
        self.acted_ms.retain(|at| now_ms - at < HOUR_MS);
        self.acted_ms.push(now_ms);
    }

    /// `Ok` if it may act now.
    ///
    /// # Errors
    /// The first gate that is closed.
    pub fn check(&self, s: &Situation) -> Result<(), Gate> {
        if !s.allowed {
            return Err(Gate::SwitchedOff);
        }
        if is_quiet(s.minute, s.quiet) {
            return Err(Gate::QuietHours);
        }
        if s.fullscreen {
            return Err(Gate::Fullscreen);
        }
        if s.busy {
            return Err(Gate::Busy);
        }
        match s.idle {
            None => return Err(Gate::BlindToInput),
            Some(idle) if idle < HANDS_OFF => return Err(Gate::HandsOn),
            Some(idle) if idle > AWAY => return Err(Gate::Away),
            Some(_) => {}
        }
        if since(s.now_ms, self.attention_ms) < SILENCE {
            return Err(Gate::NotLonely);
        }
        let lately = self
            .acted_ms
            .iter()
            .filter(|at| s.now_ms - **at < HOUR_MS)
            .count();
        let last = self.acted_ms.last();
        if lately >= PER_HOUR || last.is_some_and(|at| since(s.now_ms, *at) < PAUSE) {
            return Err(Gate::TooOften);
        }
        // Also closed for NaN.
        if s.drive >= DRIVE {
            Ok(())
        } else {
            Err(Gate::NoDrive)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    fn open() -> Situation {
        Situation {
            now_ms: 31 * MINUTE,
            minute: 15 * 60,
            allowed: true,
            quiet: (22 * 60, 8 * 60),
            fullscreen: false,
            busy: false,
            idle: Some(Duration::from_secs(20)),
            drive: 0.6,
        }
    }

    #[test]
    fn every_gate_alone_keeps_it_from_acting() {
        let engine = Initiative::new(0);
        assert_eq!(engine.check(&open()), Ok(()));
        let closed = |change: fn(&mut Situation)| {
            let mut s = open();
            change(&mut s);
            engine.check(&s).expect_err("closed")
        };
        assert_eq!(closed(|s| s.allowed = false), Gate::SwitchedOff);
        assert_eq!(closed(|s| s.minute = 23 * 60), Gate::QuietHours);
        assert_eq!(closed(|s| s.fullscreen = true), Gate::Fullscreen);
        assert_eq!(closed(|s| s.busy = true), Gate::Busy);
        assert_eq!(closed(|s| s.idle = None), Gate::BlindToInput);
        assert_eq!(closed(|s| s.idle = Some(Duration::ZERO)), Gate::HandsOn);
        assert_eq!(closed(|s| s.idle = Some(AWAY * 2)), Gate::Away);
        assert_eq!(closed(|s| s.now_ms = 29 * MINUTE), Gate::NotLonely);
        assert_eq!(closed(|s| s.drive = 0.1), Gate::NoDrive);
        assert_eq!(closed(|s| s.drive = f32::NAN), Gate::NoDrive);
    }

    #[test]
    fn acts_at_most_twice_an_hour() {
        let mut engine = Initiative::new(0);
        let mut times = Vec::new();
        for minute in 0..240 {
            let s = Situation {
                now_ms: minute * MINUTE,
                ..open()
            };
            if engine.check(&s).is_ok() {
                engine.acted(s.now_ms);
                times.push(minute);
            }
        }
        assert_eq!(times, [30, 55, 90, 115, 150, 175, 210, 235]);
        engine.attention(240 * MINUTE);
        let s = Situation {
            now_ms: 269 * MINUTE,
            ..open()
        };
        assert_eq!(engine.check(&s), Err(Gate::NotLonely));
    }

    #[test]
    fn quiet_hours_may_cross_midnight() {
        assert!(is_quiet(0, (1320, 480)) && is_quiet(1320, (1320, 480)));
        assert!(!is_quiet(480, (1320, 480)));
        assert!(is_quiet(800, (780, 840)) && !is_quiet(840, (780, 840)));
        assert!(!is_quiet(600, (600, 600)));
    }
}

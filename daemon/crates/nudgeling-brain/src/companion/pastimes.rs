//! What it does for minutes at a time. [`PASTIMES`] is the one list: what a
//! pastime is good for, who likes it, how long it takes and what is said about
//! it. The stage only knows how each one looks.

use nudgeling_protocol::Activity;

use super::lines::Topic;
use super::needs::{Need, Temperament};
use crate::mood::XorShift;

/// Something it does for minutes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pastime {
    /// How it looks.
    pub activity: Activity,
    /// The need it is good for.
    pub need: Need,
    /// How much of that need is gone afterwards.
    pub ease: f32,
    /// Shortest and longest time, in seconds.
    seconds: (u16, u16),
    /// Only from the upper edge of a window.
    pub needs_window: bool,
    /// How much a temperament likes it, in the order of [`Temperament::ALL`].
    /// 0: only together with the user.
    liked: [f32; Temperament::ALL.len()],
    /// Said at the beginning.
    pub begins: Topic,
    /// Said at the end.
    pub ends: Topic,
}

/// All of them.
#[rustfmt::skip]
pub const PASTIMES: [Pastime; 8] = [
    Pastime {
        activity: Activity::Read, need: Need::Curiosity, ease: 0.7, seconds: (120, 300),
        needs_window: false, liked: [1.0, 0.6, 0.3, 0.6, 1.6],
        begins: Topic::Read, ends: Topic::ReadDone,
    },
    Pastime {
        activity: Activity::Tea, need: Need::Rest, ease: 0.35, seconds: (60, 150),
        needs_window: false, liked: [0.6, 1.0, 0.4, 1.0, 1.4],
        begins: Topic::Tea, ends: Topic::TeaDone,
    },
    Pastime {
        activity: Activity::Fish, need: Need::Play, ease: 0.5, seconds: (120, 300),
        needs_window: true, liked: [1.0, 0.8, 1.0, 0.4, 0.8],
        begins: Topic::Fish, ends: Topic::FishDone,
    },
    Pastime {
        activity: Activity::Sleep, need: Need::Rest, ease: 1.0, seconds: (300, 1200),
        needs_window: false, liked: [0.3, 1.6, 0.2, 0.6, 0.5],
        begins: Topic::Doze, ends: Topic::Hello,
    },
    Pastime {
        activity: Activity::Work, need: Need::Closeness, ease: 0.5, seconds: (300, 1500),
        needs_window: false, liked: [0.0; 5],
        begins: Topic::WorkAlong, ends: Topic::WorkDone,
    },
    // Without a word: whoever plays must not be disturbed.
    Pastime {
        activity: Activity::Watch, need: Need::Closeness, ease: 0.5, seconds: (1500, 1800),
        needs_window: false, liked: [0.0; 5],
        begins: Topic::SeeGame, ends: Topic::SeeGame,
    },
    Pastime {
        activity: Activity::Television, need: Need::Rest, ease: 0.5, seconds: (150, 360),
        needs_window: false, liked: [0.8, 1.6, 0.8, 1.0, 0.8],
        begins: Topic::Television, ends: Topic::TelevisionDone,
    },
    // Lasts as long as the game.
    Pastime {
        activity: Activity::Cards, need: Need::Play, ease: 0.6, seconds: (1500, 1800),
        needs_window: false, liked: [0.0; 5],
        begins: Topic::Cards, ends: Topic::CardsDone,
    },
];

impl Pastime {
    /// The entry for an activity.
    #[must_use]
    pub fn of(activity: Activity) -> &'static Self {
        let index = match activity {
            Activity::Read => 0,
            Activity::Tea => 1,
            Activity::Fish => 2,
            Activity::Sleep => 3,
            Activity::Work => 4,
            Activity::Watch => 5,
            Activity::Television => 6,
            Activity::Cards => 7,
        };
        &PASTIMES[index]
    }

    /// How much this temperament likes it (1 = as usual).
    #[must_use]
    pub fn liked_by(&self, temperament: Temperament) -> f32 {
        self.liked[temperament as usize]
    }

    /// How long it takes this time, in seconds.
    pub(super) fn duration(&self, rng: &mut XorShift) -> u16 {
        let (from, to) = self.seconds;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let more = (f32::from(to - from) * rng.next_f32()) as u16;
        from + more
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_activity_finds_its_entry() {
        for pastime in &PASTIMES {
            assert_eq!(Pastime::of(pastime.activity), pastime);
            assert!(pastime.seconds.0 < pastime.seconds.1);
        }
        let likes = |t| Pastime::of(Activity::Sleep).liked_by(t);
        assert!(likes(Temperament::Lazy) > likes(Temperament::Playful));
    }
}

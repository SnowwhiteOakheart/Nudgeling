//! The rules of what the two play.

use nudgeling_protocol::{Gesture, Language, MusicBeat};

use crate::rps::{self, Round};
use std::time::Duration;

/// The number is between 1 and this.
pub(super) const HIGHEST: u32 = 20;
/// A clever player needs up to five.
pub(super) const TRIES: usize = 4;
/// Rounds of rock-paper-scissors somebody has to win.
pub(super) const WINS: u32 = 2;
/// They stop after so many.
pub(super) const MOST_ROUNDS: usize = 6;
/// Handstands that differ by less are a draw (s).
const AS_LONG: f32 = 0.3;

/// Guesses a number and narrows it down.
#[derive(Debug, Clone, Copy)]
pub(super) struct Guesser {
    from: u32,
    to: u32,
}

impl Guesser {
    pub(super) const fn new() -> Self {
        Self {
            from: 1,
            to: HIGHEST,
        }
    }

    /// Somewhere around the middle; `roll` (0..1) decides where.
    pub(super) fn guess(self, roll: f32) -> u32 {
        let quarter = (self.to - self.from) / 4;
        self.from + quarter + part(roll, self.to - self.from + 1 - 2 * quarter)
    }

    /// The number is higher (or lower) than `guess`.
    pub(super) const fn learns(&mut self, guess: u32, is_higher: bool) {
        if is_higher {
            self.from = guess + 1;
        } else {
            self.to = guess - 1;
        }
    }
}

/// `roll` (0..1) as a number below `of`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(super) fn part(roll: f32, of: u32) -> u32 {
    ((roll * of as f32) as u32).min(of.saturating_sub(1))
}

/// Both show a hand: the visitor is the user of [`Round`].
pub(super) fn hands(guest: f32, host: f32) -> Round {
    use nudgeling_protocol::Hand::{Paper, Rock, Scissors};
    let hand = |roll| [Rock, Paper, Scissors][part(roll, 3) as usize];
    Round {
        user: hand(guest),
        buddy: hand(host),
    }
}

/// How a hand is shown, and its name for a bubble.
pub(super) fn shows(hand: nudgeling_protocol::Hand, language: Language) -> (Gesture, String) {
    use nudgeling_protocol::Hand::{Paper, Rock, Scissors};
    let gesture = match hand {
        Rock => Gesture::Rock,
        Paper => Gesture::Paper,
        Scissors => Gesture::Scissors,
    };
    let name = rps::hand_name(hand, language);
    let mut rest = name.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    (
        gesture,
        format!("{}{}!", first.collect::<String>(), rest.as_str()),
    )
}

/// Whether the visitor stood on its hands for longer; `None` = a draw.
pub(super) fn held_longer(guest_s: f32, host_s: f32) -> Option<bool> {
    ((guest_s - host_s).abs() > AS_LONG).then_some(guest_s > host_s)
}

/// The same beat, told `later`.
pub(super) fn beat_later(beat: MusicBeat, later: Duration) -> MusicBeat {
    let period = beat.period_ms.max(1);
    let passed = u32::try_from(later.as_millis() % u128::from(period)).unwrap_or(0);
    MusicBeat {
        period_ms: beat.period_ms,
        next_ms: (beat.next_ms % period + period - passed) % period,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_within_what_is_left() {
        for secret in 1..=HIGHEST {
            for roll in [0.0, 0.3, 0.7, 0.999] {
                let mut guesser = Guesser::new();
                let mut tries = 0;
                loop {
                    let guess = guesser.guess(roll);
                    tries += 1;
                    assert!((guesser.from..=guesser.to).contains(&guess));
                    if guess == secret {
                        break;
                    }
                    guesser.learns(guess, secret > guess);
                }
                assert!(tries <= 10, "{secret} {roll}");
            }
        }
    }

    #[test]
    fn hands_and_handstands_have_winners() {
        assert_eq!(hands(0.0, 0.5).user_won(), Some(false), "paper wraps rock");
        assert_eq!(hands(0.9, 0.5).user_won(), Some(true));
        assert_eq!(hands(0.1, 0.1).user_won(), None);
        assert_eq!(held_longer(5.0, 2.0), Some(true));
        assert_eq!(held_longer(0.0, 0.1), None);
        let (gesture, name) = shows(hands(0.0, 0.0).user, Language::De);
        assert_eq!((gesture, name.as_str()), (Gesture::Rock, "Stein!"));
    }

    #[test]
    fn the_beat_stays_the_same() {
        let beat = MusicBeat {
            period_ms: 500,
            next_ms: 200,
        };
        let next = |ms| beat_later(beat, Duration::from_millis(ms)).next_ms;
        assert_eq!((next(0), next(150), next(200)), (200, 50, 0));
        assert_eq!((next(300), next(1300)), (400, 400));
    }
}

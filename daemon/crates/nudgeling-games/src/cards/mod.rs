//! Card games for two or three. Seats have numbers; who sits there is up to
//! the daemon, which deals and lets everybody play.

pub mod blackjack;
pub mod shed;

use nudgeling_protocol::{Card, Paint, Rank, Suit};

/// Chance for shuffling and for what the figures do; the same seed gives the
/// same game.
#[derive(Debug, Clone)]
pub struct Chance(u64);

impl Chance {
    /// `seed` may be anything.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        // Zero would stay zero for ever.
        Self(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32
    }

    /// Below `count`; 0 if that is 0.
    pub fn below(&mut self, count: usize) -> usize {
        usize::try_from(self.next())
            .unwrap_or(0)
            .checked_rem(count)
            .unwrap_or(0)
    }

    /// Happens `percent` times in a hundred.
    pub fn happens(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    /// Shuffles `cards`.
    pub fn shuffle<T>(&mut self, cards: &mut [T]) {
        for last in (1..cards.len()).rev() {
            cards.swap(last, self.below(last + 1));
        }
    }
}

/// French cards from `lowest` to the ace.
fn french(lowest: Rank) -> Vec<Card> {
    let ranks = || Rank::ALL.into_iter().filter(move |rank| *rank >= lowest);
    Suit::ALL
        .into_iter()
        .flat_map(|suit| ranks().map(move |rank| Card::Suited { suit, rank }))
        .collect()
}

/// The cards in four colors: a zero and two of all others in each color, and
/// eight for wishes.
fn colors() -> Vec<Card> {
    let mut cards = Vec::with_capacity(108);
    for paint in Paint::ALL {
        cards.push(Card::Number { paint, number: 0 });
        for _ in 0..2 {
            cards.extend((1..=9).map(|number| Card::Number { paint, number }));
            cards.extend([
                Card::Skip { paint },
                Card::Reverse { paint },
                Card::DrawTwo { paint },
            ]);
        }
    }
    cards.extend([Card::Wild; 4]);
    cards.extend([Card::WildFour; 4]);
    cards
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn decks_are_complete() {
        assert_eq!(french(Rank::Seven).len(), 32);
        assert_eq!(french(Rank::Two).len(), 52);
        let all: HashSet<Card> = french(Rank::Two).into_iter().collect();
        assert_eq!(all.len(), 52);
        assert_eq!(colors().len(), 108);
    }

    #[test]
    fn shuffles_without_losing_a_card() {
        let mut chance = Chance::new(0);
        let mut cards = french(Rank::Two);
        chance.shuffle(&mut cards);
        assert_ne!(cards, french(Rank::Two));
        let all: HashSet<Card> = cards.into_iter().collect();
        assert_eq!(all.len(), 52);
        assert_eq!(chance.below(0), 0);
        let hits = (0..1000).filter(|_| chance.happens(25)).count();
        assert!((150..350).contains(&hits), "{hits}");
    }
}

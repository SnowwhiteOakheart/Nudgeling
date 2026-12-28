//! What somebody says about what happens in a game of cards, with the user as
//! well as between two figures.

use nudgeling_protocol::CardGame;

use super::board::talkative;
use super::words::Say;
use crate::companion::Companion;
use crate::companion::character::Trait;

/// Of something that is nothing special it speaks that much less.
const PLAIN: f32 = 0.2;

/// What was special about something at the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardMoment {
    /// Nothing much.
    Plain,
    /// A single card is left.
    LastCard,
    /// The card makes the next one draw.
    MakesDraw,
    /// Has to draw several cards.
    Draws,
    /// The card makes the next one miss a turn.
    Skips,
    /// More than 21.
    Bust,
    /// 21.
    TwentyOne,
}

impl CardMoment {
    /// Worth more than a fixed line, if there is a language model.
    #[must_use]
    pub const fn is_big(self) -> bool {
        matches!(
            self,
            Self::LastCard | Self::Draws | Self::Bust | Self::TwentyOne
        )
    }
}

/// Whoever plays the last but one card has to call the name of the game.
#[must_use]
pub fn must_call(game: CardGame, moment: CardMoment) -> bool {
    game == CardGame::Colors && moment == CardMoment::LastCard
}

/// The words for it; `None` if there is nothing to say.
#[must_use]
pub fn about(game: CardGame, moment: CardMoment, is_own: bool) -> Option<Say> {
    Some(match (moment, is_own) {
        (CardMoment::LastCard, true) if must_call(game, moment) => Say::CallsLastCard,
        (CardMoment::LastCard, true) => Say::OwnLastCard,
        (CardMoment::LastCard, false) => Say::TheirLastCard,
        (CardMoment::MakesDraw, true) => Say::OwnMakesDraw,
        (CardMoment::Draws, true) => Say::OwnDraws,
        (CardMoment::Draws, false) => Say::TheirDraws,
        (CardMoment::Skips, true) => Say::OwnSkips,
        (CardMoment::Bust, true) => Say::OwnBust,
        (CardMoment::Bust, false) => Say::TheirBust,
        (CardMoment::TwentyOne, true) => Say::OwnTwentyOne,
        (CardMoment::TwentyOne, false) => Say::TheirTwentyOne,
        (CardMoment::Plain, false) => Say::TheirPlain,
        (CardMoment::Plain, true) | (CardMoment::MakesDraw | CardMoment::Skips, false) => {
            return None;
        }
    })
}

impl Companion {
    /// What it says about something at the table, if anything: that depends on
    /// its character. Who is cheeky gloats, who is moody complains.
    pub fn comments_on_cards(
        &mut self,
        game: CardGame,
        moment: CardMoment,
        is_own: bool,
    ) -> Option<String> {
        let what = about(game, moment, is_own)?;
        if is_own && must_call(game, moment) {
            return Some(self.visit_words(what));
        }
        let traits = self.traits();
        let of = |what| traits.of(what);
        let more = match (moment, is_own) {
            (CardMoment::MakesDraw | CardMoment::Skips, true)
            | (CardMoment::Draws | CardMoment::Bust, false) => {
                0.4 * of(Trait::Cheeky) - 0.2 * of(Trait::Affectionate)
            }
            (CardMoment::Draws | CardMoment::Bust, true) => 0.4 * of(Trait::Moody),
            (CardMoment::TwentyOne | CardMoment::LastCard, true) => 0.4 * of(Trait::Cocky),
            _ => 0.0,
        };
        let mut chance = (talkative(&traits) + 0.15 + more).clamp(0.1, 0.95);
        if moment == CardMoment::Plain {
            chance *= PLAIN;
        }
        (self.roll() < chance).then(|| self.visit_words(what))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_moments_always_have_words() {
        for moment in [
            CardMoment::LastCard,
            CardMoment::Draws,
            CardMoment::Bust,
            CardMoment::TwentyOne,
        ] {
            assert!(moment.is_big());
            assert!(CardGame::ALL.iter().all(|game| {
                about(*game, moment, true).is_some() && about(*game, moment, false).is_some()
            }));
        }
        assert_eq!(about(CardGame::MauMau, CardMoment::Plain, true), None);
        assert!(!CardMoment::Skips.is_big());
    }

    #[test]
    fn always_calls_its_last_card() {
        let last = CardMoment::LastCard;
        assert_eq!(
            about(CardGame::Colors, last, true),
            Some(Say::CallsLastCard)
        );
        assert_eq!(about(CardGame::MauMau, last, true), Some(Say::OwnLastCard));
        let mut shy = Companion::new(
            crate::companion::CompanionState::default(),
            crate::companion::needs::Temperament::default(),
            3,
            crate::companion::Now::at(&jiff::ZonedDateTime::now()),
        );
        for _ in 0..50 {
            let line = shy.comments_on_cards(CardGame::Colors, last, true);
            assert!(line.is_some_and(|line| line.contains("Last Card")));
        }
    }
}

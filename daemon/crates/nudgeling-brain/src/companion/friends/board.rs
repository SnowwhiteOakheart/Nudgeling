//! What somebody says about a move on a board, in a game with the user as well
//! as between two figures.

use nudgeling_protocol::BoardMoment;

use super::words::Say;
use crate::companion::Companion;
use crate::companion::character::{Trait, Traits};

/// Of a move that was nothing special it speaks that much less.
const PLAIN: f32 = 0.35;

/// The words for a move; `None` if there is nothing to say: who overlooked
/// something does not know it.
#[must_use]
pub const fn about(moment: BoardMoment, is_own: bool) -> Option<Say> {
    Some(match (moment, is_own) {
        (BoardMoment::Plain, true) => Say::OwnPlain,
        (BoardMoment::Threatens, true) => Say::OwnThreatens,
        (BoardMoment::Traps, true) => Say::OwnTraps,
        (BoardMoment::Blocks, true) => Say::OwnBlocks,
        (BoardMoment::Overlooks, true) => return None,
        (BoardMoment::Plain, false) => Say::TheirPlain,
        (BoardMoment::Threatens, false) => Say::TheirThreatens,
        (BoardMoment::Traps, false) => Say::TheirTraps,
        (BoardMoment::Blocks, false) => Say::TheirBlocks,
        (BoardMoment::Overlooks, false) => Say::TheirOverlooks,
    })
}

/// How likely it says something about a move, 0..1.
pub(super) fn talkative(traits: &Traits) -> f32 {
    let of = |what| traits.of(what);
    let more = 0.35 * of(Trait::Cheeky) + 0.3 * of(Trait::Cocky) + 0.15 * of(Trait::Proud);
    (0.4 + more - 0.4 * of(Trait::Shy)).clamp(0.08, 0.9)
}

impl Companion {
    /// What it says about a move in a game with the user, if anything: that
    /// depends on its character.
    pub fn comments_on_move(&mut self, moment: BoardMoment, by_user: bool) -> Option<String> {
        let what = about(moment, !by_user)?;
        let mut chance = talkative(&self.traits());
        if moment == BoardMoment::Plain {
            chance *= PLAIN;
        }
        (self.roll() < chance).then(|| self.visit_words(what))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_is_cheeky_says_more_than_who_is_shy() {
        let with = |what: Trait| {
            let mut traits = Traits::default();
            traits.0[what as usize] = 1.0;
            talkative(&traits)
        };
        let usual = talkative(&Traits::default());
        assert!(with(Trait::Cheeky) > usual && usual > with(Trait::Shy));
        assert!(with(Trait::Shy) > 0.0, "now and then");
        assert_eq!(about(BoardMoment::Overlooks, true), None);
    }
}

//! Rules of the board games and the [`cards`]. The menu plays the board games
//! with the user, the daemon lets two figures play them, and both know what
//! there is to say about a move. Cards are always dealt by the daemon.

pub mod cards;
pub mod four;
pub mod tictactoe;

use nudgeling_protocol::{BoardMoment, BoardResult};

/// Owner of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sign {
    /// Still free.
    #[default]
    Nobody,
    /// The cross of the user, or of a visitor.
    User,
    /// The ring of the figure that lives here.
    Avatar,
}

impl Sign {
    /// The other player.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Nobody => Self::Nobody,
            Self::User => Self::Avatar,
            Self::Avatar => Self::User,
        }
    }
}

/// What a game on a board needs. Fields have numbers; what they mean is up to
/// the game.
pub trait Rules: Clone {
    /// `None` while the game is open.
    fn result(&self) -> Option<BoardResult>;

    /// Puts the sign of `who` on `field`; false if that is not possible.
    fn put(&mut self, field: usize, who: Sign) -> bool;

    /// Where the figure wants to go. `luck` and `pick` are chance in `0..1`:
    /// whether it pays attention and which field it takes otherwise.
    fn choose(&self, luck: f32, pick: f32) -> Option<usize>;

    /// Fields with which `who` wins at once.
    fn winning(&self, who: Sign) -> Vec<usize>;

    /// The same with both players exchanged.
    #[must_use]
    fn exchanged(&self) -> Self;

    /// Where `who` wants to go, see [`Self::choose`].
    fn choose_for(&self, who: Sign, luck: f32, pick: f32) -> Option<usize> {
        if who == Sign::Avatar {
            self.choose(luck, pick)
        } else {
            self.exchanged().choose(luck, pick)
        }
    }
}

/// What was special about the move of `who` that led from `before` to `after`.
/// `None`: the game is over, which says enough.
pub fn moment<R: Rules>(before: &R, after: &R, who: Sign) -> Option<BoardMoment> {
    if after.result().is_some() {
        return None;
    }
    let was_in_danger = !before.winning(who.other()).is_empty();
    let chances = after.winning(who).len();
    Some(if !after.winning(who.other()).is_empty() {
        BoardMoment::Overlooks
    } else if chances > 1 {
        BoardMoment::Traps
    } else if was_in_danger {
        BoardMoment::Blocks
    } else if chances == 1 && before.winning(who).is_empty() {
        BoardMoment::Threatens
    } else {
        BoardMoment::Plain
    })
}

#[cfg(test)]
mod tests {
    use super::four::Four;
    use super::tictactoe::Board;
    use super::*;

    fn plays<R: Rules + Default>(moves: &[usize]) -> Vec<Option<BoardMoment>> {
        let mut board = R::default();
        let mut who = Sign::User;
        let mut told = Vec::new();
        for field in moves {
            let before = board.clone();
            assert!(board.put(*field, who));
            told.push(moment(&before, &board, who));
            who = who.other();
        }
        told
    }

    #[test]
    fn knows_what_a_move_was_like() {
        use BoardMoment::{Blocks, Overlooks, Plain, Threatens, Traps};
        assert_eq!(
            plays::<Board>(&[0, 4, 1, 2, 6, 3, 5]),
            [
                Some(Plain),
                Some(Plain),
                Some(Threatens),
                Some(Blocks),
                Some(Blocks),
                Some(Blocks),
                Some(Blocks),
            ]
        );
        assert_eq!(plays::<Board>(&[0, 1, 3, 4, 6]).last(), Some(&None), "over");
        // Three corners: two ways to win.
        assert_eq!(plays::<Board>(&[0, 1, 6, 3, 8])[4], Some(Traps));
        assert_eq!(plays::<Board>(&[0, 4, 1, 8])[3], Some(Overlooks));
        // Three in a row with room on both sides.
        assert_eq!(plays::<Four>(&[2, 2, 3, 3, 4])[4], Some(Traps));
        assert_eq!(plays::<Four>(&[2, 2, 3, 3, 4, 6])[5], Some(Overlooks));
        assert_eq!(plays::<Four>(&[2, 3, 2, 3, 2, 2])[4], Some(Threatens));
        assert_eq!(plays::<Four>(&[2, 3, 2, 3, 2, 2])[5], Some(Blocks));
    }

    #[test]
    fn both_play_by_the_same_rules() {
        fn game<R: Rules + Default>(luck: f32) {
            let mut board = R::default();
            let mut who = Sign::User;
            while board.result().is_none() {
                let field = board.choose_for(who, luck, 0.3).expect("a move");
                assert!(board.put(field, who));
                who = who.other();
            }
        }
        for luck in [0.05, 0.5, 0.9] {
            game::<Board>(luck);
            game::<Four>(luck);
        }
    }
}

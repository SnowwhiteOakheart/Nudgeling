//! Four in a row against the user. Like in [`crate::tictactoe`] the figure
//! only sees what is in front of it and sometimes overlooks even that.

use nudgeling_protocol::BoardResult;

use crate::{Rules, Sign};

/// Columns and rows of the board.
pub const COLUMNS: usize = 7;
/// See [`COLUMNS`].
pub const ROWS: usize = 6;
const LINE: usize = 4;
/// How often it overlooks that the user is about to win.
const OVERLOOKS: f32 = 0.12;
/// Columns by how good they usually are.
const FROM_THE_MIDDLE: [usize; COLUMNS] = [3, 2, 4, 1, 5, 0, 6];
/// To the right, up, and both ways across.
const WAYS: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];

/// The board; row 0 is the lowest one.
#[derive(Debug, Clone, Default)]
pub struct Four {
    /// Owners, `[column][row]`.
    pub fields: [[Sign; ROWS]; COLUMNS],
}

impl Four {
    fn owner(&self, column: isize, row: isize) -> Sign {
        let get = || {
            let column = self.fields.get(usize::try_from(column).ok()?)?;
            column.get(usize::try_from(row).ok()?).copied()
        };
        get().unwrap_or_default()
    }

    /// The row a new piece falls to.
    fn free_row(&self, column: usize) -> Option<usize> {
        self.fields
            .get(column)?
            .iter()
            .position(|s| *s == Sign::Nobody)
    }

    /// The four fields that won, `(column, row)`.
    #[must_use]
    pub fn line(&self) -> Option<[(usize, usize); LINE]> {
        for column in 0..COLUMNS {
            for row in 0..ROWS {
                let owner = self.fields[column][row];
                if owner == Sign::Nobody {
                    continue;
                }
                for (dx, dy) in WAYS {
                    let at = |i: usize| {
                        let step = |from: usize, way: isize| {
                            from.checked_add_signed(way * isize::try_from(i).ok()?)
                        };
                        Some((step(column, dx)?, step(row, dy)?))
                    };
                    let line = [at(0), at(1), at(2), at(3)];
                    let owns = |field: &Option<(usize, usize)>| {
                        field.is_some_and(|(c, r)| {
                            self.fields.get(c).and_then(|column| column.get(r)) == Some(&owner)
                        })
                    };
                    if line.iter().all(owns) {
                        return Some(line.map(Option::unwrap_or_default));
                    }
                }
            }
        }
        None
    }

    fn with(&self, column: usize, who: Sign) -> Option<Self> {
        let row = self.free_row(column)?;
        let mut next = self.clone();
        next.fields[column][row] = who;
        Some(next)
    }

    /// The column that wins at once for `who`.
    fn wins(&self, who: Sign) -> Option<usize> {
        (0..COLUMNS).find(|&c| self.with(c, who).is_some_and(|next| next.line().is_some()))
    }

    /// Own pieces around the field where the next one in `column` lands.
    fn company(&self, column: usize) -> usize {
        let (Some(row), Ok(x)) = (self.free_row(column), isize::try_from(column)) else {
            return 0;
        };
        let y = isize::try_from(row).unwrap_or_default();
        let around = [(-1, -1), (-1, 0), (-1, 1), (0, -1), (1, -1), (1, 0), (1, 1)];
        around
            .iter()
            .filter(|(dx, dy)| self.owner(x + dx, y + dy) == Sign::Avatar)
            .count()
    }
}

impl Rules for Four {
    fn result(&self) -> Option<BoardResult> {
        if let Some([(column, row), ..]) = self.line() {
            return Some(if self.fields[column][row] == Sign::User {
                BoardResult::UserWon
            } else {
                BoardResult::AvatarWon
            });
        }
        let is_full = (0..COLUMNS).all(|c| self.free_row(c).is_none());
        is_full.then_some(BoardResult::Draw)
    }

    fn put(&mut self, column: usize, who: Sign) -> bool {
        if self.result().is_some() {
            return false;
        }
        let Some(row) = self.free_row(column) else {
            return false;
        };
        self.fields[column][row] = who;
        true
    }

    fn choose(&self, luck: f32, pick: f32) -> Option<usize> {
        if let Some(win) = self.wins(Sign::Avatar) {
            return Some(win);
        }
        if luck >= OVERLOOKS
            && let Some(threat) = self.wins(Sign::User)
        {
            return Some(threat);
        }
        let mut free: Vec<usize> = FROM_THE_MIDDLE
            .into_iter()
            .filter(|&c| self.free_row(c).is_some())
            .collect();
        // Not where the user wins on top of it, if there is another way.
        let is_safe = |c: &usize| {
            self.with(*c, Sign::Avatar)
                .is_some_and(|next| next.wins(Sign::User).is_none())
        };
        if luck >= OVERLOOKS && free.iter().any(is_safe) {
            free.retain(is_safe);
        }
        // The best ones first; mostly it takes one of those.
        free.sort_by_key(|&c| std::cmp::Reverse(self.company(c)));
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let index = (pick * pick * free.len() as f32) as usize;
        free.get(index.min(free.len().checked_sub(1)?)).copied()
    }

    fn winning(&self, who: Sign) -> Vec<usize> {
        let wins = |c: &usize| self.with(*c, who).is_some_and(|next| next.line().is_some());
        (0..COLUMNS).filter(wins).collect()
    }

    fn exchanged(&self) -> Self {
        Self {
            fields: self.fields.map(|column| column.map(Sign::other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Columns from left to right, each from the bottom up.
    fn board(columns: [&str; COLUMNS]) -> Four {
        let mut four = Four::default();
        for (column, signs) in four.fields.iter_mut().zip(columns) {
            for (field, sign) in column.iter_mut().zip(signs.chars()) {
                *field = if sign == 'x' {
                    Sign::User
                } else {
                    Sign::Avatar
                };
            }
        }
        four
    }

    #[test]
    fn four_in_a_row_win_in_every_way() {
        let won = |columns| board(columns).result();
        assert_eq!(won(["x", "x", "x", "", "", "", ""]), None);
        let user = Some(BoardResult::UserWon);
        assert_eq!(won(["", "", "", "x", "x", "x", "x"]), user);
        assert_eq!(won(["oxxxx", "", "", "", "", "", ""]), user);
        assert_eq!(won(["x", "ox", "oox", "ooox", "", "", ""]), user);
        let avatar = Some(BoardResult::AvatarWon);
        assert_eq!(won(["", "", "", "xxxo", "xxo", "xo", "o"]), avatar);
        let full = board([
            "xxooxx", "ooxxoo", "xxooxx", "ooxxoo", "xxooxx", "ooxxoo", "xxooxx",
        ]);
        assert!(full.free_row(0).is_none());
    }

    #[test]
    fn pieces_fall_and_columns_fill_up() {
        let mut four = Four::default();
        for _ in 0..ROWS / 2 {
            assert!(four.put(2, Sign::User) && four.put(2, Sign::Avatar));
        }
        assert_eq!(four.fields[2][0], Sign::User);
        assert!(!four.put(2, Sign::User) && !four.put(COLUMNS, Sign::User));
    }

    #[test]
    fn wins_blocks_and_sometimes_overlooks() {
        let both = board(["xxx", "ooo", "", "", "", "", ""]);
        assert_eq!(both.choose(0.0, 0.5), Some(1));
        let threat = board(["xxx", "oo", "", "", "", "", ""]);
        assert_eq!(threat.choose(0.9, 0.0), Some(0));
        assert_ne!(threat.choose(0.0, 0.0), Some(0));
        // Column 3 would let the user win in the second row.
        let trap = board(["ox", "ox", "xx", "", "", "", ""]);
        for pick in [0.0, 0.3, 0.6, 0.9] {
            assert_ne!(trap.choose(0.9, pick), Some(3));
        }
    }

    #[test]
    fn a_whole_game_ends() {
        let mut four = Four::default();
        let mut turn = 0_u8;
        while four.result().is_none() {
            let who = if turn.is_multiple_of(2) {
                Sign::User
            } else {
                Sign::Avatar
            };
            let column = match who {
                Sign::Avatar => four.choose(0.5, 0.4),
                _ => (0..COLUMNS).find(|&c| four.free_row(c).is_some()),
            };
            assert!(column.is_some_and(|c| four.put(c, who)));
            turn += 1;
        }
        assert!(turn >= 7);
    }
}

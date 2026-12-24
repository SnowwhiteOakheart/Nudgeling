//! A game against the user. The figure sees what is in front of it, but not
//! further, and sometimes overlooks even that: it can be beaten.

use nudgeling_protocol::BoardResult;

/// Owner of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sign {
    /// Still free.
    #[default]
    Nobody,
    /// The user's cross.
    User,
    /// The figure's ring.
    Avatar,
}

/// What a game on a board needs. Fields have numbers; what they mean is up to
/// the game.
pub trait Rules {
    /// `None` while the game is open.
    fn result(&self) -> Option<BoardResult>;

    /// Puts the sign of `who` on `field`; false if that is not possible.
    fn put(&mut self, field: usize, who: Sign) -> bool;

    /// Where the figure wants to go. `luck` and `pick` are chance in `0..1`:
    /// whether it pays attention and which field it takes otherwise.
    fn choose(&self, luck: f32, pick: f32) -> Option<usize>;
}

const LINES: [[usize; 3]; 8] = [
    [0, 1, 2],
    [3, 4, 5],
    [6, 7, 8],
    [0, 3, 6],
    [1, 4, 7],
    [2, 5, 8],
    [0, 4, 8],
    [2, 4, 6],
];
/// How often it overlooks that the user is about to win.
const OVERLOOKS: f32 = 0.2;

/// The nine fields, row by row.
#[derive(Debug, Clone, Default)]
pub struct Board {
    /// Owners.
    pub fields: [Sign; 9],
}

impl Rules for Board {
    fn result(&self) -> Option<BoardResult> {
        for [a, b, c] in LINES {
            let owner = self.fields[a];
            if owner != Sign::Nobody && owner == self.fields[b] && owner == self.fields[c] {
                return Some(if owner == Sign::User {
                    BoardResult::UserWon
                } else {
                    BoardResult::AvatarWon
                });
            }
        }
        (!self.fields.contains(&Sign::Nobody)).then_some(BoardResult::Draw)
    }

    fn put(&mut self, field: usize, who: Sign) -> bool {
        if self.result().is_some() || self.fields.get(field) != Some(&Sign::Nobody) {
            return false;
        }
        self.fields[field] = who;
        true
    }

    fn choose(&self, luck: f32, pick: f32) -> Option<usize> {
        if let Some(win) = self.third(Sign::Avatar) {
            return Some(win);
        }
        let threat = self.third(Sign::User);
        if threat.is_some() && luck >= OVERLOOKS {
            return threat;
        }
        let free: Vec<usize> = (0..9)
            .filter(|&i| self.fields[i] == Sign::Nobody && Some(i) != threat)
            .collect();
        if free.is_empty() {
            return threat;
        }
        if free.contains(&4) && luck >= 0.5 {
            return Some(4);
        }
        let index = (pick * free.len() as f32) as usize;
        Some(free[index.min(free.len() - 1)])
    }
}

impl Board {
    /// The free field that completes a line of `who`.
    fn third(&self, who: Sign) -> Option<usize> {
        LINES.iter().find_map(|line| {
            let own = line.iter().filter(|&&i| self.fields[i] == who).count();
            let free = line.iter().find(|&&i| self.fields[i] == Sign::Nobody);
            (own == 2).then(|| free.copied()).flatten()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(user: &[usize], avatar: &[usize]) -> Board {
        let mut board = Board::default();
        for &field in user {
            board.fields[field] = Sign::User;
        }
        for &field in avatar {
            board.fields[field] = Sign::Avatar;
        }
        board
    }

    #[test]
    fn results() {
        assert_eq!(board(&[], &[]).result(), None);
        assert_eq!(board(&[0, 1, 2], &[]).result(), Some(BoardResult::UserWon));
        assert_eq!(
            board(&[], &[2, 4, 6]).result(),
            Some(BoardResult::AvatarWon)
        );
        let full = board(&[0, 1, 5, 6, 8], &[2, 3, 4, 7]);
        assert_eq!(full.result(), Some(BoardResult::Draw));
    }

    #[test]
    fn nothing_on_taken_fields_or_after_the_end() {
        let mut game = board(&[0], &[]);
        assert!(!game.put(0, Sign::Avatar));
        assert!(!game.put(9, Sign::Avatar));
        let mut over = board(&[0, 1, 2], &[]);
        assert!(!over.put(5, Sign::Avatar));
    }

    #[test]
    fn wins_before_it_blocks_and_sometimes_overlooks() {
        let both = board(&[0, 1], &[3, 4]);
        assert_eq!(both.choose(0.9, 0.0), Some(5));
        let threat = board(&[0, 1], &[8]);
        assert_eq!(threat.choose(0.9, 0.0), Some(2));
        assert_ne!(threat.choose(0.1, 0.0), Some(2));
        assert_eq!(board(&[0], &[]).choose(0.9, 0.0), Some(4));
        assert_eq!(board(&[0], &[]).choose(0.1, 0.999), Some(8));
        // The only free field is the threatening one.
        let last = board(&[0, 1, 5, 6], &[3, 4, 7, 8]);
        assert!(last.choose(0.1, 0.5).is_some());
    }

    #[test]
    fn a_whole_game_ends() {
        let mut game = Board::default();
        let mut who = Sign::User;
        while game.result().is_none() {
            let field = match who {
                Sign::Avatar => game.choose(0.5, 0.5),
                _ => game.fields.iter().position(|&s| s == Sign::Nobody),
            };
            assert!(field.is_some_and(|f| game.put(f, who)));
            who = if who == Sign::User {
                Sign::Avatar
            } else {
                Sign::User
            };
        }
    }
}

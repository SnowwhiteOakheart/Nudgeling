//! Its own place on the desktop, which the two furnish together. Finds become
//! pieces for it. Nothing is used up and nothing can be bought.

use jiff::civil::Date;
use nudgeling_protocol::{Expression, Find, Gesture, Keepsake};
use serde::{Deserialize, Serialize};

use super::lines::{self, Topic, fill};
use super::{Companion, CompanionState, Now, Reaction, keepsakes};

/// Places from left to right, and the last one flat on the floor.
pub const SPOTS: usize = 5;
/// Where only the rug lies.
const FLOOR: usize = SPOTS - 1;
/// They fill in this order as long as nobody arranged them.
const ORDER: [usize; FLOOR] = [1, 2, 3, 0];
/// It says something about the place at most this often.
const SAYS_EVERY_MS: i64 = 40_000;

/// What stands where, and what became of finds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Nook {
    /// Arranged by the user; empty until then.
    spots: Vec<Option<Keepsake>>,
    /// Made of finds, oldest first.
    made: Vec<Keepsake>,
    /// The day of the last one, as more than one a day would be a flood.
    last: Option<Date>,
    /// Where the place is, in thousandths of the way from left to right;
    /// without it where it likes to be.
    home: Option<u16>,
}

/// The finds a piece takes; none: it comes in another way.
#[must_use]
pub const fn needs(piece: Keepsake) -> &'static [(Find, u32)] {
    match piece {
        Keepsake::Rug => &[(Find::Button, 3)],
        Keepsake::Oak => &[(Find::Acorn, 2)],
        Keepsake::Dreamcatcher => &[(Find::Feather, 2)],
        Keepsake::Terrarium => &[(Find::Pebble, 1), (Find::Snail, 1)],
        Keepsake::Marbles => &[(Find::Marble, 2)],
        Keepsake::Picture => &[(Find::Leaf, 1), (Find::Clover, 1)],
        Keepsake::Chest => &[(Find::Coin, 1)],
        Keepsake::Crystal => &[(Find::Gem, 1)],
        Keepsake::Starlight => &[(Find::Star, 1)],
        Keepsake::Cushion
        | Keepsake::Plant
        | Keepsake::Cup
        | Keepsake::Shell
        | Keepsake::Lantern => &[],
    }
}

/// Whether `piece` can stand in `spot`.
#[must_use]
pub const fn fits(piece: Keepsake, spot: usize) -> bool {
    matches!(piece, Keepsake::Rug) == (spot == FLOOR) && spot < SPOTS
}

/// All it has for the place, the latest first.
#[must_use]
pub fn owned(state: &CompanionState) -> Vec<Keepsake> {
    let made = state.nook.made.iter().rev().copied();
    let mut all: Vec<Keepsake> = made.collect();
    for piece in keepsakes::of(state) {
        if !all.contains(&piece) {
            all.push(piece);
        }
    }
    all
}

/// What stands where: as the user arranged it, else the latest pieces.
#[must_use]
pub fn arranged(state: &CompanionState) -> Vec<Option<Keepsake>> {
    let nook = &state.nook;
    let mut spots = vec![None; SPOTS];
    if !nook.spots.is_empty() {
        for (to, from) in spots.iter_mut().zip(&nook.spots) {
            *to = *from;
        }
        return spots;
    }
    let owned = owned(state);
    let (flat, standing): (Vec<_>, Vec<_>) = owned.into_iter().partition(|p| fits(*p, FLOOR));
    if let Some(spot) = spots.get_mut(FLOOR) {
        *spot = flat.first().copied();
    }
    for (spot, piece) in ORDER.into_iter().zip(standing) {
        if let Some(spot) = spots.get_mut(spot) {
            *spot = Some(piece);
        }
    }
    spots
}

impl CompanionState {
    /// Where its place is, 0 left .. 1 right.
    #[must_use]
    pub fn favorite_spot(&self) -> Option<f32> {
        let home = self.nook.home.map(|home| f32::from(home) / 1000.0);
        home.or_else(|| self.habits.favorite_spot())
    }
}

impl Companion {
    /// Makes a piece of what it found, one a day.
    pub fn take_piece(&mut self, now: Now) -> Option<Reaction> {
        let is_there = self.user_present(now) && !self.is_asleep() && !self.is_sulking(now);
        if !is_there || self.state.nook.last == Some(now.day) {
            return None;
        }
        let state = &self.state;
        let index = Keepsake::ALL.into_iter().position(|piece| {
            let needs = needs(piece);
            !needs.is_empty()
                && !state.nook.made.contains(&piece)
                && needs.iter().all(|(find, n)| state.finds.count(*find) >= *n)
        })?;
        let piece = Keepsake::ALL.get(index).copied()?;
        let nook = &mut self.state.nook;
        nook.made.push(piece);
        nook.last = Some(now.day);
        // It finds a free place for it, but moves nothing of the user's.
        let free = (nook.spots.iter())
            .enumerate()
            .find_map(|(spot, there)| (there.is_none() && fits(piece, spot)).then_some(spot));
        if let Some(spot) = free.and_then(|spot| nook.spots.get_mut(spot)) {
            *spot = Some(piece);
        }
        self.dirty = true;
        let name = lines::of(self.language).pieces.get(index)?;
        let line = fill(&self.words(Topic::NookNew), &[("{thing}", name)]);
        Some(Reaction {
            face: Some((Expression::Sparkle, 5000)),
            gesture: Some(Gesture::Clap),
            line: Some(line),
            ..Reaction::default()
        })
    }

    /// The user puts `piece` into `spot`, or takes away what stands there. What
    /// stood elsewhere is moved.
    pub fn arranges(&mut self, now: Now, spot: usize, piece: Option<Keepsake>) -> Option<Reaction> {
        let is_possible =
            piece.is_none_or(|piece| fits(piece, spot) && owned(&self.state).contains(&piece));
        if !is_possible || spot >= SPOTS {
            return None;
        }
        let mut spots = arranged(&self.state);
        for there in &mut spots {
            there.take_if(|there| Some(*there) == piece);
        }
        *spots.get_mut(spot)? = piece;
        self.state.nook.spots = spots;
        self.dirty = true;
        piece?;
        self.likes_place(now)
    }

    /// The place is here from now on, `None`: where it likes to be.
    pub fn settles(&mut self, now: Now, share: Option<f32>) -> Option<Reaction> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let home = share.map(|share| (share.clamp(0.0, 1.0) * 1000.0).round() as u16);
        self.state.nook.home = home;
        self.dirty = true;
        home?;
        self.likes_place(now)
    }

    /// Whether the user chose where the place is.
    #[must_use]
    pub const fn is_settled(&self) -> bool {
        self.state.nook.home.is_some()
    }

    fn likes_place(&mut self, now: Now) -> Option<Reaction> {
        let is_soon = |at: i64| (0..SAYS_EVERY_MS).contains(&(now.ms - at));
        if self.arranged_ms.replace(now.ms).is_some_and(is_soon) {
            return None;
        }
        Some(Reaction {
            face: Some((Expression::Happy, 4000)),
            line: Some(self.words(Topic::NookMoved)),
            ..Reaction::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::needs::Temperament;
    use super::*;
    use crate::dates::moment;

    fn at(day: u32) -> Now {
        Now::at(&moment(3, day, 12, 0))
    }

    fn with(finds: &[(Find, u32)]) -> Companion {
        let mut state = CompanionState::default();
        for (find, count) in finds {
            for _ in 0..*count {
                state.finds.add(*find, at(1).day);
            }
        }
        let mut c = Companion::new(state, Temperament::Curious, 7, at(2));
        c.user_active(at(2));
        c
    }

    fn piece_of(c: &mut Companion, day: u32) -> Option<String> {
        c.user_active(at(day));
        c.take_piece(at(day)).and_then(|says| says.line)
    }

    #[test]
    fn finds_become_pieces_one_a_day() {
        let mut c = with(&[(Find::Button, 3), (Find::Acorn, 1), (Find::Coin, 1)]);
        let line = piece_of(&mut c, 2).expect("a rug");
        assert!(line.contains("Teppich"), "{line}");
        assert_eq!(piece_of(&mut c, 2), None, "one a day");
        assert!(piece_of(&mut c, 3).is_some_and(|line| line.contains("Schatztruhe")));
        assert_eq!(piece_of(&mut c, 4), None, "one acorn is not enough");
        assert_eq!(c.state().finds.count(Find::Button), 3, "keeps them");
        let spots = [None, Some(Keepsake::Chest), None, None, Some(Keepsake::Rug)];
        assert_eq!(arranged(c.state()), spots);
    }

    #[test]
    fn every_piece_can_be_had() {
        for piece in Keepsake::ALL {
            assert!((0..SPOTS).any(|spot| fits(piece, spot)));
            let given = keepsakes_only(piece);
            assert_eq!(needs(piece).is_empty(), given, "{piece:?}");
        }
    }

    fn keepsakes_only(piece: Keepsake) -> bool {
        Keepsake::ALL.iter().position(|p| *p == piece) < Some(5)
    }

    #[test]
    fn the_user_arranges_them() {
        let mut c = with(&[(Find::Coin, 1), (Find::Gem, 1)]);
        assert!(piece_of(&mut c, 2).is_some() && piece_of(&mut c, 3).is_some());
        assert!(c.arranges(at(3), 0, Some(Keepsake::Chest)).is_some());
        let spots = [
            Some(Keepsake::Chest),
            Some(Keepsake::Crystal),
            None,
            None,
            None,
        ];
        assert_eq!(arranged(c.state()), spots, "moved, not doubled");
        assert_eq!(c.arranges(at(3), 1, None), None);
        assert_eq!(arranged(c.state())[1], None);
        for (spot, piece) in [
            (4, Keepsake::Chest),
            (0, Keepsake::Rug),
            (9, Keepsake::Chest),
        ] {
            assert_eq!(c.arranges(at(4), spot, Some(piece)), None);
        }
        assert_eq!(arranged(c.state())[0], Some(Keepsake::Chest));
        assert_eq!(c.state().favorite_spot(), None);
        c.settles(at(4), Some(0.25));
        assert_eq!(c.state().favorite_spot(), Some(0.25));
        let json = serde_json::to_string(c.state()).expect("json");
        let read: CompanionState = serde_json::from_str(&json).expect("state");
        assert_eq!(read.nook, c.state().nook);
        c.settles(at(4), None);
        assert_eq!(c.state().favorite_spot(), None);
    }
}

//! Games in which whoever gets rid of all cards first wins: Mau-Mau and the
//! one with the colors. Five cards each, and it goes on until somebody has none
//! left.

use nudgeling_protocol::{Card, CardGame, CardWish, Paint, Rank, Suit};

use super::{Chance, colors, french};

/// Cards everybody gets.
pub const DEALT: usize = 5;
/// How often a figure plays any card that fits instead of the best one
/// (percent).
const CARELESS: usize = 18;

/// What came of a card that was played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    /// The card.
    pub card: Card,
    /// The seat that misses its turn.
    pub skips: Option<usize>,
}

/// What a figure does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Plays the card at this place of its hand.
    Play(usize, Option<CardWish>),
    /// Draws.
    Draw,
    /// Keeps the drawn card.
    Pass,
}

/// How it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// This seat has no card left, or the fewest points if nobody could go on.
    Won(usize),
    /// Nobody could go on, and two have the same number of points.
    Draw,
}

/// A round.
#[derive(Debug, Clone)]
pub struct Shed {
    has_colors: bool,
    hands: Vec<Vec<Card>>,
    stock: Vec<Card>,
    pile: Vec<Card>,
    wish: Option<CardWish>,
    turn: usize,
    is_backwards: bool,
    /// Cards that the one whose turn it is has to draw.
    due: u8,
    has_drawn: bool,
    end: Option<End>,
    chance: Chance,
}

impl Shed {
    /// Shuffles and deals to `seats` players; `first` begins. Everything but
    /// [`CardGame::Colors`] is Mau-Mau.
    #[must_use]
    pub fn deal(game: CardGame, seats: usize, first: usize, mut chance: Chance) -> Self {
        let has_colors = game == CardGame::Colors;
        let mut stock = if has_colors {
            colors()
        } else {
            french(Rank::Seven)
        };
        chance.shuffle(&mut stock);
        let seats = seats.clamp(2, 4);
        let hands = (0..seats)
            .map(|_| stock.split_off(stock.len() - DEALT))
            .collect();
        // A card that does nothing lies open first.
        let plain = stock.iter().rposition(|card| is_plain(*card));
        let top = stock.remove(plain.unwrap_or(stock.len() - 1));
        Self {
            has_colors,
            hands,
            stock,
            pile: vec![top],
            wish: None,
            turn: first % seats,
            is_backwards: false,
            due: 0,
            has_drawn: false,
            end: None,
            chance,
        }
    }

    /// The cards of a seat.
    #[must_use]
    pub fn hand(&self, seat: usize) -> &[Card] {
        self.hands.get(seat).map_or(&[], Vec::as_slice)
    }

    /// The upper card of the pile.
    #[must_use]
    pub fn top(&self) -> Option<Card> {
        self.pile.last().copied()
    }

    /// What the next card has to be.
    #[must_use]
    pub const fn wish(&self) -> Option<CardWish> {
        self.wish
    }

    /// Cards left in the stock.
    #[must_use]
    pub const fn stock(&self) -> usize {
        self.stock.len()
    }

    /// Whose turn it is, `None` when it is over.
    #[must_use]
    pub fn turn(&self) -> Option<usize> {
        self.end.is_none().then_some(self.turn)
    }

    /// How it ended.
    #[must_use]
    pub const fn end(&self) -> Option<End> {
        self.end
    }

    /// How many cards the one whose turn it is could draw; 0: none.
    #[must_use]
    pub const fn may_draw(&self) -> u8 {
        if self.end.is_some() || self.has_drawn {
            0
        } else if self.due > 0 {
            self.due
        } else {
            1
        }
    }

    /// The one whose turn it is has drawn and may leave it at that.
    #[must_use]
    pub const fn may_pass(&self) -> bool {
        self.end.is_none() && self.has_drawn
    }

    /// Whether the one whose turn it is may play `card`.
    #[must_use]
    pub fn fits(&self, card: Card) -> bool {
        let Some(top) = self.top().filter(|_| self.end.is_none()) else {
            return false;
        };
        if self.due > 0 {
            // Only another seven passes the cards on.
            return !self.has_colors && rank(card) == Some(Rank::Seven);
        }
        if let Some(CardWish::Suit { suit: wished }) = self.wish {
            // No jack on a jack.
            return suit(card) == Some(wished) && rank(card) != Some(Rank::Jack);
        }
        if let Some(CardWish::Paint { paint: wished }) = self.wish {
            return paint(card).is_none_or(|paint| paint == wished);
        }
        match card {
            Card::Wild | Card::WildFour => true,
            Card::Suited { suit: s, rank: r } => {
                r == Rank::Jack || suit(top) == Some(s) || rank(top) == Some(r)
            }
            _ => paint(card) == paint(top) || sign(card) == sign(top),
        }
    }

    /// Plays the card at `index` of the hand whose turn it is. `None`: that is
    /// not allowed, and nothing happens.
    pub fn play(&mut self, index: usize, wish: Option<CardWish>) -> Option<Played> {
        let seat = self.turn;
        let card = *self.hands[seat].get(index)?;
        let has_wish = match wish {
            Some(CardWish::Suit { .. }) => !self.has_colors,
            Some(CardWish::Paint { .. }) => self.has_colors,
            None => false,
        };
        if !self.fits(card) || (card.has_wish() && !has_wish) {
            return None;
        }
        self.hands[seat].remove(index);
        self.pile.push(card);
        self.wish = wish.filter(|_| card.has_wish());
        if self.hands[seat].is_empty() {
            self.end = Some(End::Won(seat));
            return Some(Played { card, skips: None });
        }
        let mut is_skipped = false;
        match card {
            Card::Suited {
                rank: Rank::Seven, ..
            }
            | Card::DrawTwo { .. } => self.due += 2,
            Card::WildFour => self.due += 4,
            Card::Suited {
                rank: Rank::Eight, ..
            }
            | Card::Skip { .. } => is_skipped = true,
            // With two it is the other one's turn both ways.
            Card::Reverse { .. } if self.hands.len() == 2 => is_skipped = true,
            Card::Reverse { .. } => self.is_backwards = !self.is_backwards,
            _ => {}
        }
        let skips = is_skipped.then(|| self.after(seat));
        self.goes_on(skips.unwrap_or(seat));
        Some(Played { card, skips })
    }

    /// Draws what [`Self::may_draw`] says and returns how many cards there
    /// were. Whoever has to draw misses the turn; after a single card it may
    /// still be played.
    pub fn draw(&mut self) -> Option<u8> {
        let count = self.may_draw();
        if count == 0 {
            return None;
        }
        let mut drawn = 0;
        for _ in 0..count {
            let Some(card) = self.takes() else { break };
            self.hands[self.turn].push(card);
            drawn += 1;
        }
        let was_due = std::mem::take(&mut self.due) > 0;
        let last = self.hands[self.turn].last().copied();
        if was_due || drawn == 0 || !last.is_some_and(|card| self.fits(card)) {
            self.goes_on(self.turn);
        } else {
            self.has_drawn = true;
        }
        Some(drawn)
    }

    /// Keeps the drawn card.
    pub fn pass(&mut self) -> bool {
        let may = self.may_pass();
        if may {
            self.goes_on(self.turn);
        }
        may
    }

    /// Somebody gets up; the cards go under the stock. A single one left over
    /// has won.
    pub fn leaves(&mut self, seat: usize) {
        if seat >= self.hands.len() || self.end.is_some() {
            return;
        }
        if self.turn == seat {
            self.turn = self.after(seat);
            self.has_drawn = false;
        }
        let cards = self.hands.remove(seat);
        self.stock.splice(0..0, cards);
        if self.turn > seat {
            self.turn -= 1;
        }
        if self.hands.len() < 2 {
            self.end = Some(End::Won(0));
        }
    }

    /// What a figure does whose turn it is.
    pub fn choose(&mut self) -> Choice {
        let hand = self.hands[self.turn].clone();
        let fitting: Vec<usize> = (0..hand.len())
            // After drawing only the new card is of interest.
            .filter(|index| !self.has_drawn || index + 1 == hand.len())
            .filter(|index| self.fits(hand[*index]))
            .collect();
        if fitting.is_empty() {
            return if self.has_drawn {
                Choice::Pass
            } else {
                Choice::Draw
            };
        }
        let index = if self.chance.happens(CARELESS) {
            fitting[self.chance.below(fitting.len())]
        } else {
            let is_close = self.hands[self.after(self.turn)].len() <= 2;
            let worth = |index: &usize| worth(&hand, *index, is_close);
            fitting.iter().copied().max_by_key(worth).unwrap_or(0)
        };
        let mut rest = hand;
        let card = rest.remove(index);
        Choice::Play(
            index,
            card.has_wish()
                .then(|| favorite(&rest, self.has_colors, &mut self.chance)),
        )
    }

    /// Points that count when nobody can go on.
    #[must_use]
    pub fn points(&self, seat: usize) -> u32 {
        self.hand(seat).iter().map(|card| points(*card)).sum()
    }

    fn after(&self, seat: usize) -> usize {
        let step = if self.is_backwards {
            self.hands.len() - 1
        } else {
            1
        };
        (seat + step) % self.hands.len()
    }

    /// The one after `seat` is next, unless nobody can do anything any more.
    fn goes_on(&mut self, seat: usize) {
        self.turn = self.after(seat);
        self.has_drawn = false;
        if self.is_stuck() {
            let points: Vec<u32> = (0..self.hands.len()).map(|s| self.points(s)).collect();
            let least = points.iter().min().copied().unwrap_or(0);
            let mut best = (0..points.len()).filter(|seat| points[*seat] == least);
            self.end = Some(match (best.next(), best.next()) {
                (Some(seat), None) => End::Won(seat),
                _ => End::Draw,
            });
        }
    }

    /// No card is left to draw, not even below the upper one of the pile, and
    /// none in the hands fits.
    fn is_stuck(&self) -> bool {
        let fits = |hand: &Vec<Card>| hand.iter().any(|card| self.fits(*card));
        self.due == 0
            && self.stock.is_empty()
            && self.pile.len() < 2
            && !self.hands.iter().any(fits)
    }

    /// The upper card of the stock; the pile is shuffled when it is empty.
    fn takes(&mut self) -> Option<Card> {
        if self.stock.is_empty() {
            let top = self.pile.pop()?;
            self.stock = std::mem::replace(&mut self.pile, vec![top]);
            self.chance.shuffle(&mut self.stock);
        }
        self.stock.pop()
    }
}

const fn suit(card: Card) -> Option<Suit> {
    match card {
        Card::Suited { suit, .. } => Some(suit),
        _ => None,
    }
}

const fn rank(card: Card) -> Option<Rank> {
    match card {
        Card::Suited { rank, .. } => Some(rank),
        _ => None,
    }
}

/// `None` for the cards without a color.
const fn paint(card: Card) -> Option<Paint> {
    match card {
        Card::Number { paint, .. }
        | Card::Skip { paint }
        | Card::Reverse { paint }
        | Card::DrawTwo { paint } => Some(paint),
        Card::Suited { .. } | Card::Wild | Card::WildFour => None,
    }
}

/// What a card shows besides its color.
const fn sign(card: Card) -> u8 {
    match card {
        Card::Number { number, .. } => number,
        Card::Skip { .. } => 10,
        Card::Reverse { .. } => 11,
        Card::DrawTwo { .. } => 12,
        Card::Wild => 13,
        Card::WildFour => 14,
        Card::Suited { .. } => 15,
    }
}

/// Does nothing to the next player.
const fn is_plain(card: Card) -> bool {
    match card {
        Card::Number { .. } => true,
        Card::Suited { rank, .. } => !matches!(rank, Rank::Seven | Rank::Eight | Rank::Jack),
        _ => false,
    }
}

const fn points(card: Card) -> u32 {
    match card {
        Card::Suited { rank, .. } => match rank {
            Rank::Seven => 7,
            Rank::Eight => 8,
            Rank::Nine => 9,
            Rank::Jack => 20,
            Rank::Ace => 11,
            _ => 10,
        },
        Card::Number { number, .. } => number as u32,
        Card::Skip { .. } | Card::Reverse { .. } | Card::DrawTwo { .. } => 20,
        Card::Wild | Card::WildFour => 50,
    }
}

/// How much a figure wants to play this card now.
fn worth(hand: &[Card], index: usize, next_is_close: bool) -> usize {
    let card = hand[index];
    if card.has_wish() {
        // Kept for later, but it stops somebody who is about to win.
        return usize::from(next_is_close && card == Card::WildFour) * 60;
    }
    let same = hand
        .iter()
        .filter(|other| suit(**other) == suit(card) && paint(**other) == paint(card))
        .count();
    let hurts = if is_plain(card) {
        0
    } else if next_is_close {
        50
    } else {
        3
    };
    same * 2 + hurts + 1
}

/// The color or suit it has most of.
fn favorite(rest: &[Card], has_colors: bool, chance: &mut Chance) -> CardWish {
    let start = chance.below(4);
    let kinds = (0..4).map(|i| (start + i) % 4);
    if has_colors {
        let count = |p: Paint| rest.iter().filter(|card| paint(**card) == Some(p)).count();
        let best = kinds.max_by_key(|kind| count(Paint::ALL[*kind]));
        CardWish::Paint {
            paint: Paint::ALL[best.unwrap_or(start)],
        }
    } else {
        let count = |s: Suit| rest.iter().filter(|card| suit(**card) == Some(s)).count();
        let best = kinds.max_by_key(|kind| count(Suit::ALL[*kind]));
        CardWish::Suit {
            suit: Suit::ALL[best.unwrap_or(start)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn french_card(suit: Suit, rank: Rank) -> Card {
        Card::Suited { suit, rank }
    }

    const fn number(paint: Paint, number: u8) -> Card {
        Card::Number { paint, number }
    }

    fn round(game: CardGame, hands: Vec<Vec<Card>>, top: Card) -> Shed {
        let mut shed = Shed::deal(game, hands.len(), 0, Chance::new(3));
        shed.hands = hands;
        shed.pile = vec![top];
        shed
    }

    #[test]
    fn deals_five_cards_to_everybody() {
        for (game, all) in [(CardGame::MauMau, 32), (CardGame::Colors, 108)] {
            for seats in 2..=3 {
                for seed in 0..50 {
                    let shed = Shed::deal(game, seats, 1, Chance::new(seed));
                    assert!((0..seats).all(|seat| shed.hand(seat).len() == DEALT));
                    assert_eq!(shed.stock(), all - seats * DEALT - 1);
                    assert!(shed.top().is_some_and(is_plain));
                    assert_eq!(shed.turn(), Some(1));
                }
            }
        }
    }

    #[test]
    fn a_seven_is_passed_on() {
        let seven = |suit| french_card(suit, Rank::Seven);
        let king = french_card(Suit::Hearts, Rank::King);
        let mut shed = round(
            CardGame::MauMau,
            vec![
                vec![seven(Suit::Hearts), king],
                vec![seven(Suit::Clubs), king],
                vec![king, king],
            ],
            french_card(Suit::Hearts, Rank::Ten),
        );
        assert!(shed.play(0, None).is_some());
        assert_eq!(shed.may_draw(), 2);
        assert!(!shed.fits(king), "same suit, but it has to draw");
        assert!(shed.play(0, None).is_some());
        assert_eq!(shed.turn(), Some(2));
        assert_eq!(shed.draw(), Some(4));
        assert_eq!(shed.hand(2).len(), 6);
        assert_eq!(shed.turn(), Some(0), "that was its turn");
        assert_eq!(shed.may_draw(), 1);
    }

    #[test]
    fn a_jack_wishes_and_an_eight_skips() {
        let jack = french_card(Suit::Clubs, Rank::Jack);
        let ace = french_card(Suit::Spades, Rank::Ace);
        let mut shed = round(
            CardGame::MauMau,
            vec![
                vec![jack, ace],
                vec![
                    french_card(Suit::Hearts, Rank::Jack),
                    french_card(Suit::Diamonds, Rank::Eight),
                    ace,
                ],
            ],
            french_card(Suit::Hearts, Rank::Ten),
        );
        assert!(shed.play(0, None).is_none(), "it has to wish for something");
        let paint = CardWish::Paint { paint: Paint::Red };
        assert!(shed.play(0, Some(paint)).is_none());
        let wish = CardWish::Suit {
            suit: Suit::Diamonds,
        };
        assert!(shed.play(0, Some(wish)).is_some());
        assert_eq!(shed.wish(), Some(wish));
        assert!(!shed.fits(shed.hand(1)[0]), "no jack on a jack");
        let played = shed.play(1, Some(wish)).expect("the wished suit");
        assert_eq!(played.skips, Some(0));
        assert_eq!(shed.turn(), Some(1));
        assert_eq!(shed.wish(), None);
    }

    #[test]
    fn colors_fit_by_color_or_sign() {
        let rest = vec![number(Paint::Blue, 1), number(Paint::Blue, 2)];
        let mut shed = round(
            CardGame::Colors,
            vec![
                vec![Card::Reverse { paint: Paint::Red }, Card::WildFour, rest[0]],
                rest.clone(),
                rest.clone(),
            ],
            number(Paint::Red, 5),
        );
        assert!(shed.fits(number(Paint::Red, 1)) && shed.fits(number(Paint::Green, 5)));
        assert!(!shed.fits(number(Paint::Green, 1)));
        assert!(shed.play(0, None).is_some());
        assert_eq!(shed.turn(), Some(2), "the other way round");
        assert_eq!(shed.draw(), Some(1));
        if shed.may_pass() {
            assert!(shed.pass());
        }
        assert_eq!(shed.turn(), Some(1));
        shed.draw();
        shed.pass();
        let wish = CardWish::Paint { paint: Paint::Blue };
        assert!(shed.play(0, Some(wish)).is_some());
        assert_eq!(shed.may_draw(), 4);
        assert!(!shed.fits(Card::DrawTwo { paint: Paint::Blue }));
        let before = shed.hand(2).len();
        assert_eq!(shed.draw(), Some(4));
        assert_eq!(shed.hand(2).len(), before + 4);
        assert!(shed.fits(number(Paint::Blue, 1)) && !shed.fits(number(Paint::Red, 1)));
    }

    #[test]
    fn for_two_the_other_way_round_is_a_skip() {
        let card = Card::Reverse { paint: Paint::Red };
        let mut shed = round(
            CardGame::Colors,
            vec![vec![card, card], vec![card, card]],
            number(Paint::Red, 5),
        );
        let played = shed.play(0, None).expect("fits");
        assert_eq!((played.skips, shed.turn()), (Some(1), Some(0)));
        assert!(shed.play(0, None).is_some());
        assert_eq!(shed.end(), Some(End::Won(0)));
        assert_eq!(shed.turn(), None);
        assert!(!shed.fits(card) && shed.draw().is_none() && !shed.pass());
    }

    #[test]
    fn figures_always_come_to_an_end() {
        for game in [CardGame::MauMau, CardGame::Colors] {
            let mut turns = 0;
            for seed in 0..400 {
                let seats = 2 + usize::try_from(seed % 2).expect("small");
                let mut shed = Shed::deal(game, seats, 0, Chance::new(seed));
                let all = |shed: &Shed| {
                    shed.stock.len()
                        + shed.pile.len()
                        + shed.hands.iter().map(Vec::len).sum::<usize>()
                };
                let cards = all(&shed);
                let mut steps = 0;
                while shed.end().is_none() {
                    match shed.choose() {
                        Choice::Play(index, wish) => {
                            assert!(shed.play(index, wish).is_some());
                        }
                        Choice::Draw => assert!(shed.draw().is_some()),
                        Choice::Pass => assert!(shed.pass()),
                    }
                    assert_eq!(all(&shed), cards, "no card is lost");
                    steps += 1;
                    assert!(steps < 1500, "{game:?} {seed}");
                }
                turns += steps;
                let Some(End::Won(seat)) = shed.end() else {
                    panic!("{game:?} {seed}: nobody won");
                };
                assert!(shed.hand(seat).is_empty(), "{game:?} {seed}");
            }
            assert!(turns / 400 < 60, "{game:?} takes {} turns", turns / 400);
        }
    }

    #[test]
    fn an_empty_stock_does_not_end_it() {
        let red = |n| number(Paint::Red, n);
        let blue = |n| number(Paint::Blue, n);
        let mut shed = round(
            CardGame::Colors,
            vec![vec![blue(1), blue(2)], vec![blue(3), blue(4)]],
            red(5),
        );
        shed.stock.clear();
        shed.pile = vec![red(7), red(8), red(5)];
        assert_eq!(shed.draw(), Some(1), "the pile is shuffled");
        assert_eq!((shed.end(), shed.stock()), (None, 1));
        // Nothing to draw either, but somebody can play.
        shed.stock.clear();
        shed.has_drawn = false;
        shed.turn = 0;
        shed.hands = vec![vec![blue(1)], vec![red(3), blue(4)]];
        assert_eq!(shed.draw(), Some(0));
        assert_eq!((shed.end(), shed.turn()), (None, Some(1)));
    }

    #[test]
    fn counts_the_cards_only_when_nobody_can_go_on() {
        let low = number(Paint::Blue, 1);
        for (other, end) in [(2, End::Won(0)), (1, End::Draw)] {
            let mut shed = round(
                CardGame::Colors,
                vec![vec![low], vec![number(Paint::Green, other)]],
                number(Paint::Red, 5),
            );
            shed.stock.clear();
            assert_eq!(shed.draw(), Some(0));
            assert_eq!(shed.end(), Some(end));
        }
    }

    #[test]
    fn who_leaves_takes_nothing_along() {
        for (first, leaving, next) in [(2, 2, 0), (1, 0, 0), (0, 2, 0), (1, 1, 1)] {
            let mut game = Shed::deal(CardGame::MauMau, 3, first, Chance::new(4));
            let all = |game: &Shed| {
                game.stock() + game.pile.len() + game.hands.iter().map(Vec::len).sum::<usize>()
            };
            let before = all(&game);
            game.leaves(leaving);
            assert_eq!((game.turn(), all(&game)), (Some(next), before));
            game.leaves(1);
            assert_eq!(game.end(), Some(End::Won(0)));
        }
    }
}

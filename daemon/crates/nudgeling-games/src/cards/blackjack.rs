//! Up to 21 against the dealer, for cookies. A few quick rounds; whoever has
//! the most cookies in the end wins.

use nudgeling_protocol::{Card, CardOutcome, Rank};

use super::{Chance, french};

/// Seat of the dealer.
pub const DEALER: usize = 0;
/// Rounds of a game.
pub const ROUNDS: u8 = 5;
/// Cookies everybody has in the beginning.
const COOKIES: u16 = 10;
/// Of a round, and for 21 with two cards.
const STAKE: u16 = 2;
const BLACKJACK_STAKE: u16 = 3;
/// What counts at most.
const GOAL: u8 = 21;
/// The dealer takes cards below this.
const DEALER_STANDS: u8 = 17;
/// How often a figure does the opposite of what is wise (percent).
const DARING: usize = 12;

/// What the dealer does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dealer {
    /// Turned over the hidden card.
    Reveals,
    /// Took a card.
    Draws,
    /// Has enough; the round is over.
    Stands,
}

/// A game.
#[derive(Debug, Clone)]
pub struct Blackjack {
    hands: Vec<Vec<Card>>,
    cookies: Vec<u16>,
    outcomes: Vec<Option<CardOutcome>>,
    shoe: Vec<Card>,
    turn: usize,
    is_revealed: bool,
    is_settled: bool,
    round: u8,
    chance: Chance,
}

impl Blackjack {
    /// Deals the first round for the dealer and `players` others.
    #[must_use]
    pub fn deal(players: usize, chance: Chance) -> Self {
        let seats = players.clamp(1, 3) + 1;
        let mut game = Self {
            hands: vec![Vec::new(); seats],
            cookies: vec![COOKIES; seats],
            outcomes: vec![None; seats],
            shoe: Vec::new(),
            turn: 1,
            is_revealed: false,
            is_settled: false,
            round: 0,
            chance,
        };
        game.next_round();
        game
    }

    /// Deals once more; false after the last round or in the middle of one.
    pub fn next_round(&mut self) -> bool {
        if self.round >= ROUNDS || (self.round > 0 && !self.is_settled) {
            return false;
        }
        self.round += 1;
        self.shoe = french(Rank::Two);
        self.chance.shuffle(&mut self.shoe);
        for hand in &mut self.hands {
            *hand = self.shoe.split_off(self.shoe.len() - 2);
        }
        self.outcomes.fill(None);
        self.is_revealed = false;
        self.is_settled = false;
        self.turn = 0;
        self.goes_on();
        true
    }

    /// The round that is played, from 1.
    #[must_use]
    pub const fn round(&self) -> u8 {
        self.round
    }

    /// The round is over.
    #[must_use]
    pub const fn is_settled(&self) -> bool {
        self.is_settled
    }

    /// All rounds are.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        self.is_settled && self.round >= ROUNDS
    }

    /// Whose turn it is, [`DEALER`] at last; `None` after the round.
    #[must_use]
    pub fn turn(&self) -> Option<usize> {
        (!self.is_settled).then_some(self.turn)
    }

    /// Cards of a seat, the hidden one too.
    #[must_use]
    pub fn cards(&self, seat: usize) -> usize {
        self.hands.get(seat).map_or(0, Vec::len)
    }

    /// The cards of a seat that everybody sees.
    #[must_use]
    pub fn open(&self, seat: usize) -> &[Card] {
        let hand = self.hands.get(seat).map_or(&[][..], Vec::as_slice);
        if seat == DEALER && !self.is_revealed {
            &hand[..hand.len().min(1)]
        } else {
            hand
        }
    }

    /// Cards left.
    #[must_use]
    pub const fn stock(&self) -> usize {
        self.shoe.len()
    }

    /// Cookies of a seat.
    #[must_use]
    pub fn cookies(&self, seat: usize) -> u16 {
        self.cookies.get(seat).copied().unwrap_or(0)
    }

    /// How the round went for a seat; never for the dealer.
    #[must_use]
    pub fn outcome(&self, seat: usize) -> Option<CardOutcome> {
        self.outcomes.get(seat).copied().flatten()
    }

    /// Another card for the player whose turn it is. Returns what the hand
    /// counts now; above 21, and with exactly 21, the turn is over.
    pub fn hit(&mut self) -> Option<u8> {
        let seat = self.turn().filter(|seat| *seat != DEALER)?;
        let card = self.shoe.pop()?;
        self.hands[seat].push(card);
        let total = total(&self.hands[seat]).0;
        if total >= GOAL {
            self.goes_on();
        }
        Some(total)
    }

    /// The player whose turn it is has enough.
    pub fn stand(&mut self) -> bool {
        let may = self.turn().is_some_and(|seat| seat != DEALER);
        if may {
            self.goes_on();
        }
        may
    }

    /// The dealer does the next thing. `None`: it is not the dealer's turn.
    pub fn deals_on(&mut self) -> Option<Dealer> {
        self.turn().filter(|seat| *seat == DEALER)?;
        if !self.is_revealed {
            self.is_revealed = true;
            return Some(Dealer::Reveals);
        }
        let somebody_waits = (1..self.hands.len())
            .any(|seat| total(&self.hands[seat]).0 <= GOAL && !is_blackjack(&self.hands[seat]));
        if somebody_waits
            && total(&self.hands[DEALER]).0 < DEALER_STANDS
            && let Some(card) = self.shoe.pop()
        {
            self.hands[DEALER].push(card);
            return Some(Dealer::Draws);
        }
        self.settles();
        Some(Dealer::Stands)
    }

    /// A player gets up. Without any the game is over.
    pub fn leaves(&mut self, seat: usize) {
        if seat == DEALER || seat >= self.hands.len() {
            return;
        }
        self.hands.remove(seat);
        self.cookies.remove(seat);
        self.outcomes.remove(seat);
        if self.hands.len() < 2 {
            self.round = ROUNDS;
            self.is_settled = true;
        } else if self.turn == seat {
            self.turn = seat - 1;
            self.goes_on();
        } else if self.turn > seat {
            self.turn -= 1;
        }
    }

    /// Whether a figure whose turn it is takes another card.
    pub fn wants_card(&mut self) -> bool {
        let (count, is_soft) = total(&self.hands[self.turn]);
        let dealer = total(self.open(DEALER)).0;
        let enough = match (is_soft, dealer) {
            (true, _) => 18,
            (false, 7..) => 17,
            (false, _) => 13,
        };
        let wise = count < enough;
        // Nobody takes a card with 20.
        let is_open = (12..=18).contains(&count);
        wise != (is_open && self.chance.happens(DARING))
    }

    /// Seats with the most cookies.
    #[must_use]
    pub fn leaders(&self) -> Vec<usize> {
        let most = self.cookies.iter().max().copied().unwrap_or(0);
        (0..self.cookies.len())
            .filter(|seat| self.cookies[*seat] == most)
            .collect()
    }

    /// The next player who still has something to decide.
    fn goes_on(&mut self) {
        self.turn = (self.turn + 1..self.hands.len())
            .find(|seat| !is_blackjack(&self.hands[*seat]))
            .unwrap_or(DEALER);
    }

    fn settles(&mut self) {
        self.is_settled = true;
        let dealer = &self.hands[DEALER];
        let (dealt, has_blackjack) = (total(dealer).0, is_blackjack(dealer));
        for seat in 1..self.hands.len() {
            let own = total(&self.hands[seat]).0;
            let outcome = match (is_blackjack(&self.hands[seat]), has_blackjack) {
                (true, true) => CardOutcome::Even,
                (true, false) => CardOutcome::Blackjack,
                _ if own > GOAL => CardOutcome::Bust,
                (false, true) => CardOutcome::Lost,
                _ if dealt > GOAL || own > dealt => CardOutcome::Won,
                _ if own == dealt => CardOutcome::Even,
                _ => CardOutcome::Lost,
            };
            self.outcomes[seat] = Some(outcome);
            let (from, to, stake) = match outcome {
                CardOutcome::Won => (DEALER, seat, STAKE),
                CardOutcome::Blackjack => (DEALER, seat, BLACKJACK_STAKE),
                CardOutcome::Lost | CardOutcome::Bust => (seat, DEALER, STAKE),
                CardOutcome::Even => continue,
            };
            let paid = stake.min(self.cookies[from]);
            self.cookies[from] -= paid;
            self.cookies[to] += paid;
        }
    }
}

/// What the cards count, and whether an ace counts eleven in it.
#[must_use]
pub fn total(cards: &[Card]) -> (u8, bool) {
    let mut sum: u8 = 0;
    let mut has_ace = false;
    for card in cards {
        if let Card::Suited { rank, .. } = card {
            has_ace |= *rank == Rank::Ace;
            sum = sum.saturating_add(count(*rank));
        }
    }
    if has_ace && sum + 10 <= GOAL {
        (sum + 10, true)
    } else {
        (sum, false)
    }
}

/// 21 with two cards.
#[must_use]
pub fn is_blackjack(cards: &[Card]) -> bool {
    cards.len() == 2 && total(cards).0 == GOAL
}

/// An ace counts one here.
const fn count(rank: Rank) -> u8 {
    match rank {
        Rank::Ace => 1,
        Rank::Two => 2,
        Rank::Three => 3,
        Rank::Four => 4,
        Rank::Five => 5,
        Rank::Six => 6,
        Rank::Seven => 7,
        Rank::Eight => 8,
        Rank::Nine => 9,
        Rank::Ten | Rank::Jack | Rank::Queen | Rank::King => 10,
    }
}

#[cfg(test)]
mod tests {
    use nudgeling_protocol::Suit;

    use super::*;

    fn hand(ranks: &[Rank]) -> Vec<Card> {
        let card = |rank: &Rank| Card::Suited {
            suit: Suit::Spades,
            rank: *rank,
        };
        ranks.iter().map(card).collect()
    }

    fn ends(dealer: &[Rank], player: &[Rank]) -> (CardOutcome, u16, u16) {
        let mut game = Blackjack::deal(1, Chance::new(1));
        game.hands = vec![hand(dealer), hand(player)];
        game.settles();
        (
            game.outcome(1).expect("settled"),
            game.cookies(DEALER),
            game.cookies(1),
        )
    }

    #[test]
    fn an_ace_counts_what_suits_best() {
        use Rank::{Ace, King, Nine, Six};
        assert_eq!(total(&hand(&[Ace, King])), (21, true));
        assert_eq!(total(&hand(&[Ace, Ace, Nine])), (21, true));
        assert_eq!(total(&hand(&[Ace, Six, King])), (17, false));
        assert!(is_blackjack(&hand(&[King, Ace])));
        assert!(!is_blackjack(&hand(&[Ace, Ace, Nine])));
    }

    #[test]
    fn pays_in_cookies() {
        use Rank::{Ace, Eight, King, Seven, Six};
        let seventeen = [King, Seven];
        assert_eq!(ends(&seventeen, &[King, Eight]), (CardOutcome::Won, 8, 12));
        assert_eq!(
            ends(&seventeen, &[King, Ace]),
            (CardOutcome::Blackjack, 7, 13)
        );
        assert_eq!(ends(&seventeen, &seventeen), (CardOutcome::Even, 10, 10));
        assert_eq!(ends(&seventeen, &[King, Six]), (CardOutcome::Lost, 12, 8));
        assert_eq!(
            ends(&seventeen, &[King, Six, Six]),
            (CardOutcome::Bust, 12, 8)
        );
        assert_eq!(
            ends(&[King, Six, Six], &[King, Six, Six]).0,
            CardOutcome::Bust
        );
        assert_eq!(ends(&[Ace, King], &[King, Ace]).0, CardOutcome::Even);
        assert_eq!(ends(&[Ace, King], &[Seven; 3]).0, CardOutcome::Lost);
    }

    #[test]
    fn hides_the_second_card_of_the_dealer() {
        let mut game = Blackjack::deal(2, Chance::new(5));
        assert_eq!((game.cards(DEALER), game.open(DEALER).len()), (2, 1));
        assert_eq!(game.deals_on(), None, "the players first");
        while game.turn().is_some_and(|seat| seat != DEALER) {
            assert!(game.stand());
        }
        assert_eq!(game.deals_on(), Some(Dealer::Reveals));
        assert_eq!(game.open(DEALER).len(), 2);
        assert!(!game.next_round(), "in the middle of a round");
    }

    #[test]
    fn plays_five_rounds() {
        let (mut dealer, mut player) = (0, 0);
        for seed in 0..300 {
            let mut game = Blackjack::deal(2, Chance::new(seed));
            let mut steps = 0;
            loop {
                while let Some(seat) = game.turn() {
                    steps += 1;
                    if seat == DEALER {
                        assert!(game.deals_on().is_some());
                    } else if game.wants_card() {
                        assert!(game.hit().is_some());
                    } else {
                        assert!(game.stand());
                    }
                }
                assert!(game.outcome(1).is_some() && game.outcome(DEALER).is_none());
                if !game.next_round() {
                    break;
                }
            }
            assert!(game.is_over());
            assert_eq!(game.round(), ROUNDS);
            assert!(steps < 100);
            let sum: u16 = (0..3).map(|seat| game.cookies(seat)).sum();
            assert_eq!(sum, 3 * COOKIES, "no cookie is lost");
            let leaders = game.leaders();
            dealer += usize::from(leaders.contains(&DEALER));
            player += usize::from(leaders.contains(&1));
        }
        assert!(dealer > 60 && player > 60, "{dealer} to {player}");
    }

    #[test]
    fn goes_on_without_who_leaves() {
        for seed in 0..40 {
            let mut game = Blackjack::deal(2, Chance::new(seed));
            let turn = game.turn();
            game.leaves(2);
            assert_eq!((game.cards(2), game.cards(1)), (0, 2));
            assert!(game.turn() == turn || game.turn() == Some(DEALER));
            assert!(!game.is_over());
            game.leaves(DEALER);
            game.leaves(1);
            assert!(game.is_over());
        }
    }
}

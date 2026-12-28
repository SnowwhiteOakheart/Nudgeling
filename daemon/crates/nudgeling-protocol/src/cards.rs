//! Playing cards: what lies on the table and what the user may do. The daemon
//! deals and knows all hands, the stages only show what everybody sees; the
//! user's own hand goes to the stage of the avatar alone.

use serde::{Deserialize, Serialize};

/// A game with cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardGame {
    /// Same suit or same rank; whoever gets rid of all cards first wins.
    MauMau,
    /// Up to 21 against the avatar, who deals. They play for cookies.
    Blackjack,
    /// Cards in four colors, with cards that make others draw or wait.
    Colors,
}

impl CardGame {
    /// Every game.
    pub const ALL: [Self; 3] = [Self::MauMau, Self::Blackjack, Self::Colors];
}

/// Suit of a French card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Suit {
    /// Black, like clover.
    Clubs,
    /// Black.
    Spades,
    /// Red.
    Hearts,
    /// Red.
    Diamonds,
}

impl Suit {
    /// Every suit.
    pub const ALL: [Self; 4] = [Self::Clubs, Self::Spades, Self::Hearts, Self::Diamonds];
}

/// Rank of a French card, the lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Rank {
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
    Ace,
}

impl Rank {
    /// Every rank.
    pub const ALL: [Self; 13] = [
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Five,
        Self::Six,
        Self::Seven,
        Self::Eight,
        Self::Nine,
        Self::Ten,
        Self::Jack,
        Self::Queen,
        Self::King,
        Self::Ace,
    ];
}

/// Color of a card in [`CardGame::Colors`]. Each has a sign as well, so that
/// nobody has to tell them apart by color alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paint {
    /// With a sun.
    Yellow,
    /// With a leaf.
    Green,
    /// With a drop.
    Blue,
    /// With a flame.
    Red,
}

impl Paint {
    /// Every color.
    pub const ALL: [Self; 4] = [Self::Yellow, Self::Green, Self::Blue, Self::Red];
}

/// One card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Card {
    /// A French card.
    Suited {
        /// Its suit.
        suit: Suit,
        /// Its rank.
        rank: Rank,
    },
    /// A number in a color.
    Number {
        /// Its color.
        paint: Paint,
        /// `0..=9`
        number: u8,
    },
    /// The next one misses a turn.
    Skip {
        /// Its color.
        paint: Paint,
    },
    /// The game goes the other way round.
    Reverse {
        /// Its color.
        paint: Paint,
    },
    /// The next one draws two cards.
    DrawTwo {
        /// Its color.
        paint: Paint,
    },
    /// Goes on everything and wishes for a color.
    Wild,
    /// The same, and the next one draws four cards.
    WildFour,
}

impl Card {
    /// Whoever plays it says what comes next, see [`CardPick::Play`].
    #[must_use]
    pub const fn has_wish(self) -> bool {
        matches!(
            self,
            Self::Wild
                | Self::WildFour
                | Self::Suited {
                    rank: Rank::Jack,
                    ..
                }
        )
    }
}

/// What the next card has to be after a card with a wish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CardWish {
    /// In Mau-Mau.
    Suit {
        /// This one.
        suit: Suit,
    },
    /// In the game with the colors.
    Paint {
        /// This one.
        paint: Paint,
    },
}

/// Who sits at the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardPlayer {
    /// The avatar that lives here.
    Host,
    /// The visitor.
    Guest,
    /// The user.
    User,
}

/// How a round of blackjack went for a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardOutcome {
    /// Closer to 21 than the dealer.
    Won,
    /// 21 with two cards.
    Blackjack,
    /// As much as the dealer.
    Even,
    /// Less than the dealer.
    Lost,
    /// More than 21.
    Bust,
}

/// Somebody at the table, as everybody sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSeat {
    /// Who.
    pub who: CardPlayer,
    /// What the figure is called; never for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// How many cards they have.
    pub cards: u8,
    /// Those that lie open, in blackjack.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<Card>,
    /// What the open cards count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u8>,
    /// Their cookies, in blackjack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookies: Option<u16>,
    /// How the round went, once it is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<CardOutcome>,
}

/// Something somebody did with the cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CardAct {
    /// Shuffles and deals.
    Deals,
    /// Plays a card onto the pile.
    Plays {
        /// This one.
        card: Card,
        /// Who misses a turn because of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skips: Option<CardPlayer>,
    },
    /// Takes cards from the stock.
    Draws {
        /// So many.
        count: u8,
    },
    /// Keeps the card it drew.
    Passes,
    /// Wants no more cards.
    Stands,
    /// The dealer turns over the hidden card.
    Reveals,
}

/// The last thing that happened at the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardMove {
    /// Who did it.
    pub by: CardPlayer,
    /// What.
    pub act: CardAct,
}

/// A card in the user's hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandCard {
    /// Which.
    pub card: Card,
    /// It may be played now.
    pub fits: bool,
}

/// What the user holds and may do. Only the stage of the avatar gets it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardHand {
    /// The cards; the number in [`CardPick::Play`] is the place in this list.
    pub cards: Vec<HandCard>,
    /// So many cards can be drawn; 0: none.
    pub may_draw: u8,
    /// The drawn card may be kept.
    pub may_pass: bool,
    /// Another card or none, in blackjack.
    pub may_hit: bool,
}

/// The table with the cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardTable {
    /// What is played.
    pub game: CardGame,
    /// Everybody who plays, in turn. In blackjack the dealer is the first.
    pub seats: Vec<CardSeat>,
    /// Whose turn it is; `None` when the round is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<CardPlayer>,
    /// The upper card of the pile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Card>,
    /// What the next card has to be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wish: Option<CardWish>,
    /// Cards left in the stock.
    pub stock: u8,
    /// Grows with everything that happens; the stage moves a card once for
    /// each.
    pub step: u32,
    /// What happened last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<CardMove>,
    /// The round that is played, from 1.
    pub round: u8,
    /// How many there are.
    pub rounds: u8,
    /// The game is over.
    pub is_over: bool,
    /// Who won it; `None` is a draw as long as [`Self::is_over`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<CardPlayer>,
    /// The hand of the user, if they play and this stage may show it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<CardHand>,
}

impl CardTable {
    /// A card is on its way for so long.
    pub const MOVE_MS: u16 = 650;

    /// The seat of `who`, if they play.
    #[must_use]
    pub fn seat(&self, who: CardPlayer) -> Option<&CardSeat> {
        self.seats.iter().find(|seat| seat.who == who)
    }

    /// The user can take a card from the stock now.
    #[must_use]
    pub fn user_may_draw(&self) -> bool {
        let may = |hand: &CardHand| hand.may_hit || (hand.may_draw > 0 && !hand.may_pass);
        self.turn == Some(CardPlayer::User) && self.hand.as_ref().is_some_and(may)
    }
}

/// What the user does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CardPick {
    /// Plays a card.
    Play {
        /// Its place in [`CardHand::cards`].
        index: u8,
        /// Needed if [`Card::has_wish`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wish: Option<CardWish>,
    },
    /// Draws, also another card in blackjack.
    Draw,
    /// Keeps the drawn card, or stands in blackjack.
    Pass,
    /// Plays the same game once more.
    Again,
    /// Has enough of it.
    Leave,
}

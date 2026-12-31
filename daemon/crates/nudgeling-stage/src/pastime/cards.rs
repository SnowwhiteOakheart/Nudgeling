//! Playing cards on the sofa: a low table with a tray for the stock and the
//! pile, the cards in the hand of the figure and the ones on their way. Whoever
//! lives here shuffles, deals and carries every card with its hands, see
//! [`hands`]; how it all looks is in [`look`].

mod hands;
mod look;

use std::sync::Arc;

use glam::{Affine3A, Mat3A, Quat, Vec3, Vec3A, vec3};
use nudgeling_figure::rig::{Grip, Prop, PropMesh, PropShape};
use nudgeling_protocol::{
    Card, CardAct, CardGame, CardPlayer, CardSeat, CardTable, CardWish, FoleySound, Paint, Suit,
    UiLanguage,
};

use super::sofa::in_lap;
use super::{BRASS, Body, Pose, blend, part};
use crate::geom::smoothstep;
use hands::Hands;
pub(super) use hands::holds;

/// The times of the protocol in seconds.
const fn seconds(ms: u16) -> f32 {
    ms as f32 / 1000.0
}
const GATHERS_S: f32 = seconds(CardTable::GATHERS_MS);
const RIFFLE_S: f32 = seconds(CardTable::RIFFLE_MS);
const DEALS_EACH_S: f32 = seconds(CardTable::DEALS_EACH_MS);
const DEALT_S: f32 = seconds(CardTable::DEALT_WITHIN_MS);
const TAKES_UP_S: f32 = seconds(CardTable::TAKES_UP_MS);
/// A hand is back in the lap so long after everything lies where it belongs (s).
const RETURNS_S: f32 = 0.4;
/// A card leaves the hand and lies on the pile (s).
const PLAYED_S: [f32; 2] = [0.2, 0.62];

/// All that follows is in units of the sofa from the foot of its middle.
/// Half of the table, how high its top is and where it stands.
const HALF: f32 = 0.37;
const TOP: f32 = 0.17;
const DEEP: f32 = 0.2;
const TABLE_Z: f32 = 0.42;
/// How far the tray leans back.
const LEANS: f32 = 0.42;
/// A card on the table, a card in the hand.
const LYING: Vec3 = vec3(0.098, 0.14, 0.004);
const HELD: Vec3 = vec3(0.066, 0.094, 0.003);
/// Cards of a seat in blackjack are a little smaller than on the pile.
const SMALLER: f32 = 0.8;
/// Middle of the stock and of the pile, to both sides of the middle.
const APART: f32 = 0.062;
/// More cards than these are not seen in a hand.
const MOST_HELD: u8 = 9;
/// Of the pile only so many are seen.
const MOST_ON_PILE: usize = 4;
/// So many cards are seen while they are shuffled, all together so thick.
const SHUFFLED: u8 = 14;
const PACK: f32 = 0.034;

const WOOD: [f32; 4] = [0.44, 0.23, 0.18, 1.];
const DARK_WOOD: [f32; 4] = [0.32, 0.15, 0.14, 1.];
const FELT: [f32; 4] = [0.13, 0.36, 0.33, 1.];

/// The game as it is shown.
#[derive(Debug, Default)]
pub(super) struct Cards {
    table: Option<Arc<CardTable>>,
    /// What lay there before the last thing happened.
    old: Option<Arc<CardTable>>,
    /// The upper cards of the pile, the last one on top, and at which step each
    /// came; before the last thing happened and now.
    old_pile: Vec<(Card, u32)>,
    pile: Vec<(Card, u32)>,
    /// Since the last thing happened (s).
    since: f32,
    /// For the letters of jack and queen.
    language: UiLanguage,
    /// Where the hands are, and where they were when it happened.
    hands: Option<Hands>,
    from: Option<Hands>,
}

/// From where the table is seen.
pub(super) struct Seat {
    pub(super) me: CardPlayer,
    /// Side of the middle seen from the figure, 1 is its left.
    pub(super) inner: f32,
    /// From the space of the body to that of the sofa.
    body: Affine3A,
}

/// A card, or several on each other, in units of the sofa.
#[derive(Debug, Clone, Copy)]
struct Lying {
    place: Affine3A,
    size: Vec3,
    /// What looks along its z; `None`: it is a back.
    face: Option<Card>,
}

impl Seat {
    pub(super) fn new(me: CardPlayer, inner: f32, body: &Body, frame: Affine3A) -> Self {
        Self {
            me,
            inner,
            body: frame.inverse() * body.frame,
        }
    }

    /// Side of the middle on which somebody sits.
    fn side(&self, who: CardPlayer) -> f32 {
        if who == self.me {
            -self.inner
        } else {
            self.inner
        }
    }

    /// The body of a figure; the friend sits as it does, the other way round.
    fn body_of(&self, who: CardPlayer) -> Affine3A {
        if who == self.me {
            return self.body;
        }
        let mirror = Mat3A::from_diagonal(vec3(-1.0, 1.0, 1.0));
        Affine3A {
            matrix3: mirror * self.body.matrix3 * mirror,
            translation: self.body.translation * Vec3A::new(-1.0, 1.0, 1.0),
        }
    }

    /// The `i`-th of about `count` cards somebody holds.
    fn held(&self, who: CardPlayer, i: u8, count: f32) -> Affine3A {
        if who == CardPlayer::User {
            // In front of the screen.
            let at = vec3(0.012 * f32::from(i), -0.02, 0.62);
            return part(Vec3::ONE, Quat::from_rotation_x(-0.2), at);
        }
        let place = self.body_of(who) * in_fan(-self.side(who), i, count);
        let (_, turn, at) = place.to_scale_rotation_translation();
        part(Vec3::ONE, turn, at)
    }

    /// Something in the space of the body of the one who deals.
    fn dealer(&self, place: Affine3A) -> Affine3A {
        let (_, turn, at) =
            (self.body_of(CardPlayer::Host) * place).to_scale_rotation_translation();
        part(Vec3::ONE, turn, at)
    }
}

impl Cards {
    pub(super) fn set(&mut self, table: Option<Arc<CardTable>>, language: UiLanguage) {
        self.language = language;
        let old = self.table.as_ref();
        let is_new = match (&table, old) {
            (Some(new), Some(old)) => new.step != old.step,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if is_new {
            self.old_pile.clone_from(&self.pile);
            self.old = self.table.take();
            self.since = 0.0;
            self.from = self.hands;
        }
        self.table = table;
        if is_new {
            self.piles_up();
        }
        if self.table.is_none() {
            *self = Self {
                language,
                hands: self.hands,
                from: self.from,
                ..Self::default()
            };
        }
    }

    /// Lays the upper card onto the ones that are there.
    fn piles_up(&mut self) {
        let Some(table) = &self.table else { return };
        let act = table.last.map(|last| last.act);
        if act == Some(CardAct::Deals) {
            self.pile.clear();
        }
        let is_played = matches!(act, Some(CardAct::Plays { .. }));
        if let Some(top) = table.top
            && (is_played || self.pile.last().is_none_or(|(card, _)| *card != top))
        {
            self.pile.push((top, table.step));
            if self.pile.len() > MOST_ON_PILE {
                self.pile.remove(0);
            }
        }
    }

    pub(super) fn update(&mut self, delta: f32) {
        self.since += delta;
    }

    /// What is heard within the last `delta` seconds; the friend is silent, or
    /// everything would be heard twice.
    pub(super) fn sounds(&self, me: CardPlayer, delta: f32) -> Option<FoleySound> {
        let table = self.table.as_ref().filter(|_| me != CardPlayer::Guest)?;
        let now = |at: f32| self.since >= at && self.since - delta < at;
        let slides = match table.last?.act {
            CardAct::Deals => {
                let riffles =
                    (0..table.riffles()).any(|i| now(GATHERS_S + (f32::from(i) + 0.2) * RIFFLE_S));
                if riffles {
                    return Some(FoleySound::CardShuffle);
                }
                let mut dealt = (table.seats.iter().enumerate())
                    .flat_map(|(seat, at)| (0..at.cards).map(move |card| (seat, card)));
                dealt.any(|(seat, card)| now(dealt_at(table, seat, card)))
                    || now(taken_up(table) + 0.5)
            }
            CardAct::Plays { .. } => now(PLAYED_S[1] - 0.1),
            CardAct::Draws { count } => (0..count).any(|i| now(draw_way(count, i)[0])),
            CardAct::Reveals => now(TURNED_S[0]),
            CardAct::Passes | CardAct::Stands => false,
        };
        slides.then_some(FoleySound::CardSlide)
    }

    /// Everything that happened last lies where it belongs.
    fn is_settled(&self) -> bool {
        (self.table.as_ref()).is_none_or(|table| self.since >= settles(table))
    }

    /// The step at which the user may take a card from the stock; not while the
    /// last one is still on its way.
    pub(super) fn waits_for_draw(&self) -> Option<u32> {
        let table = self.table.as_ref().filter(|table| table.user_may_draw())?;
        self.is_settled().then_some(table.step)
    }

    /// Whom it looks at, if not at the cards.
    pub(super) fn looks(&self, me: CardPlayer, time: f32) -> Looks {
        let Some(table) = &self.table else {
            return Looks::Friend;
        };
        if table.last.is_some() && self.since < settles(table) + RETURNS_S {
            return Looks::Table;
        }
        let glances = time % 5.3 < 1.7;
        match table.turn {
            Some(who) if who == me => {
                if glances || table.game == CardGame::Blackjack {
                    Looks::Table
                } else {
                    Looks::Hand
                }
            }
            Some(CardPlayer::User) => Looks::User,
            Some(_) if glances => Looks::Friend,
            Some(_) => Looks::Table,
            None if table.seat(CardPlayer::User).is_some() => Looks::User,
            None => Looks::Friend,
        }
    }

    /// How many cards `who` holds in the hand, those on their way left out.
    fn held(&self, who: CardPlayer) -> u8 {
        let Some(table) = &self.table else { return 0 };
        if table.game == CardGame::Blackjack {
            return 0;
        }
        let count = table.seat(who).map_or(0, |seat| seat.cards);
        match table.last {
            Some(last) if last.act == CardAct::Deals && !self.is_settled() => 0,
            Some(last) if last.by == who => match last.act {
                CardAct::Draws { count: drawn } => {
                    let coming = (0..drawn).filter(|&i| self.since < draw_way(drawn, i)[1]);
                    let coming = u8::try_from(coming.count()).unwrap_or(u8::MAX);
                    count.saturating_sub(coming)
                }
                CardAct::Plays { .. } if self.since < PLAYED_S[0] => count.saturating_add(1),
                _ => count,
            },
            _ => count,
        }
    }

    /// The cards somebody holds spread as if there were so many of them. It
    /// changes little by little.
    fn spread(&self, who: CardPlayer) -> f32 {
        let held = f32::from(self.held(who).min(MOST_HELD));
        let Some(last) = self.table.as_ref().and_then(|table| table.last) else {
            return held;
        };
        let (at, more) = match last.act {
            _ if last.by != who => return held,
            CardAct::Plays { .. } if self.since >= PLAYED_S[0] => (PLAYED_S[0], 1.0),
            CardAct::Draws { count } => {
                let mut ways = (0..count).map(|i| draw_way(count, i)[1]);
                match ways.rfind(|end| self.since >= *end) {
                    Some(end) => (end, -1.0),
                    None => return held,
                }
            }
            _ => return held,
        };
        let old = (held + more).min(f32::from(MOST_HELD));
        old + (held - old) * smoothstep(0.0, 0.25, self.since - at)
    }

    /// So many cards are in this hand; in blackjack they lie on the table.
    pub(super) fn held_by(&self, who: CardPlayer) -> u8 {
        self.held(who)
    }

    /// How long ago it did something with its own cards itself (s).
    pub(super) fn since_own_turn(&self) -> f32 {
        let last = self.table.as_ref().and_then(|table| table.last);
        let is_own = last.is_some_and(|last| {
            last.by == CardPlayer::Host
                && matches!(last.act, CardAct::Plays { .. } | CardAct::Draws { .. })
        });
        if is_own { self.since } else { f32::MAX }
    }

    /// The cards in its hand.
    pub(super) fn fan(&self, body: &Body, me: CardPlayer, inner: f32, out: f32) -> Vec<Prop> {
        let mut props = Vec::new();
        for i in 0..self.held(me).min(MOST_HELD) {
            let place = body.frame * in_fan(inner, i, self.spread(me));
            // The viewer sees the backs.
            look::card(place, HELD * out, None, self.language, &mut props);
        }
        props
    }

    /// Table, tray and all cards on it or on their way. `frame`: the sofa.
    ///
    /// The sofa of the other window hides what this one draws beyond the
    /// middle, so with a friend each stage draws what is on its own half; what
    /// lies across the middle both draw at the same place.
    pub(super) fn draw(
        &self,
        frame: Affine3A,
        seat: &Seat,
        is_shared: bool,
        props: &mut Vec<Prop>,
    ) {
        let inner = seat.inner;
        let halves: &[f32] = if is_shared { &[-inner] } else { &[-1.0, 1.0] };
        for &side in halves {
            look::half_table(frame, side, props);
            look::half_tray(frame, side, props);
        }
        let Some(table) = &self.table else { return };
        for card in self.lying(table, seat) {
            let is_here = !is_shared || card.place.translation.x * -inner > -0.5 * card.size.y;
            if is_here {
                look::card(
                    frame * card.place,
                    card.size,
                    card.face,
                    self.language,
                    props,
                );
            }
        }
        // Beside the pile, which is on the right.
        let is_here = !is_shared || inner < 0.0;
        if let Some(wish) = table.wish.filter(|_| is_here && !self.is_coming(table)) {
            look::chip(frame, wish, props);
        }
    }

    /// All cards that are not in the hand of a figure.
    fn lying(&self, table: &CardTable, seat: &Seat) -> Vec<Lying> {
        let mut all = Vec::new();
        let last = table.last.map(|last| (last.by, last.act));
        if matches!(last, Some((_, CardAct::Deals))) && !self.is_settled() {
            self.gathers(table, seat, &mut all);
            self.shuffles(table, seat, &mut all);
            self.deals(table, seat, &mut all);
            return all;
        }
        all.extend(stock(table));
        let is_coming = self.is_coming(table);
        on_pile(
            if is_coming {
                &self.old_pile
            } else {
                &self.pile
            },
            &mut all,
        );
        if table.game == CardGame::Blackjack {
            for at in &table.seats {
                self.open_cards(table, at, seat, &mut all);
            }
            return all;
        }
        match last {
            Some((by, CardAct::Plays { card, .. })) if is_coming => {
                let begins = if by == CardPlayer::User {
                    0.0
                } else {
                    PLAYED_S[0]
                };
                let way = smoothstep(begins, PLAYED_S[1], self.since);
                if way > 0.0 || by == CardPlayer::User {
                    let i = self.held(by).min(MOST_HELD - 1);
                    let from = seat.held(by, i, f32::from(i) + 1.0);
                    let turn = if by == CardPlayer::User { 1.0 } else { way };
                    all.push(Lying {
                        place: flies(from, in_tray(1.0, 0.016), way, 0.05) * turned(turn),
                        size: HELD.lerp(LYING, way),
                        face: Some(card),
                    });
                }
            }
            Some((by, CardAct::Draws { count })) => {
                for i in 0..count {
                    let [from, to] = draw_way(count, i);
                    if (from..to).contains(&self.since) {
                        let way = smoothstep(from, to, self.since);
                        let n = self.held(by).min(MOST_HELD - 1);
                        let hand = seat.held(by, n, f32::from(n) + 1.0);
                        all.push(Lying {
                            place: flies(on_stock(table.stock), hand, way, 0.05),
                            size: LYING.lerp(HELD, way),
                            face: None,
                        });
                    }
                }
            }
            _ => {}
        }
        all
    }

    /// The cards of the last round fly to whoever deals.
    fn gathers(&self, table: &CardTable, seat: &Seat, all: &mut Vec<Lying>) {
        if self.since >= GATHERS_S {
            return;
        }
        let pack = seat.dealer(in_pack());
        let way = smoothstep(GATHERS_S * 0.35, GATHERS_S, self.since);
        let mut old = Vec::new();
        if let Some(before) = &self.old {
            old.extend(stock(before));
            on_pile(&self.old_pile, &mut old);
            for at in &before.seats {
                if before.game == CardGame::Blackjack {
                    for i in 0..at.cards {
                        old.push(Lying {
                            place: on_table(at.who, seat.side(at.who), i, f32::from(at.cards)),
                            size: LYING * SMALLER,
                            face: at.open.get(usize::from(i)).copied(),
                        });
                    }
                } else {
                    let count = at.cards.min(MOST_HELD);
                    old.extend((0..count).map(|i| Lying {
                        place: seat.held(at.who, i, f32::from(count)),
                        size: HELD,
                        face: None,
                    }));
                }
            }
        } else {
            // It takes the pack out of the tray.
            let grows = smoothstep(0.0, 0.15, self.since);
            old.extend(stock(table).map(|stock| Lying {
                size: stock.size * grows,
                ..stock
            }));
        }
        for card in old {
            let to = card.size.with_z(card.size.z.min(PACK));
            let size = card.size.lerp(HELD.with_z(to.z), way);
            // What lies open is turned over.
            let turn = if card.face.is_some() { 1.0 - way } else { 1.0 };
            all.push(Lying {
                place: flies(card.place, pack, way, 0.03) * turned(turn),
                size,
                face: card.face,
            });
        }
    }

    /// Two halves of the pack fall into each other, card by card.
    fn shuffles(&self, table: &CardTable, seat: &Seat, all: &mut Vec<Lying>) {
        let shuffled = shuffled_at(table);
        if !(GATHERS_S..shuffled).contains(&self.since) {
            return;
        }
        let whole = in_pack();
        let thin = PACK / f32::from(SHUFFLED);
        let share = self.riffle();
        for i in 0..SHUFFLED {
            let (side, apart, up) = riffled(i, share);
            // The inner edges are bent up.
            let place = whole
                * part(
                    Vec3::ONE,
                    Quat::from_rotation_y(side * 0.55 * apart),
                    vec3(
                        side * OPENS * apart,
                        0.0,
                        thin * (up + 0.5) - PACK * 0.5 + 0.02 * apart,
                    ),
                );
            all.push(Lying {
                place: seat.dealer(place),
                size: HELD.with_z(thin),
                face: None,
            });
        }
    }

    /// How far the present riffle is.
    fn riffle(&self) -> f32 {
        ((self.since - GATHERS_S).max(0.0) / RIFFLE_S).fract()
    }

    /// One card after the other flies from the pack to the seats, then the pack
    /// goes to the tray and everybody takes up the cards.
    fn deals(&self, table: &CardTable, seat: &Seat, all: &mut Vec<Lying>) {
        let shuffled = shuffled_at(table);
        if self.since < shuffled {
            return;
        }
        let is_blackjack = table.game == CardGame::Blackjack;
        let up = self.since - taken_up(table);
        let deck = seat.dealer(self.deck(seat, shuffled));
        // The pack itself.
        let down = smoothstep(0.0, DOWN_S, up);
        if let Some(stock) = stock(table) {
            let gone = smoothstep(shuffled, taken_up(table), self.since);
            let thick = PACK + (stock.size.z - PACK) * gone;
            all.push(Lying {
                place: flies(deck, stock.place, down, 0.03),
                size: HELD.lerp(LYING, down).with_z(thick),
                face: None,
            });
        }
        if let Some(top) = table.top
            && up > DOWN_S
        {
            let way = smoothstep(DOWN_S, DOWN_S + 0.35, up);
            let from = on_stock(table.stock);
            all.push(Lying {
                place: flies(from, in_tray(1.0, LYING.z * 0.5), way, 0.06) * turned(way),
                size: LYING,
                face: Some(top),
            });
        }
        for (index, at) in table.seats.iter().enumerate() {
            let side = seat.side(at.who);
            for card in 0..at.cards {
                let way = (self.since - dealt_at(table, index, card)) / DEALT_S;
                if way <= 0.0 {
                    continue;
                }
                let way = smoothstep(0.0, 1.0, way);
                let from = deck * Affine3A::from_translation(Vec3::Z * PACK * 0.5);
                if is_blackjack {
                    let face = at.open.get(usize::from(card)).copied();
                    let to = on_table(at.who, side, card, f32::from(at.cards));
                    let turn = if face.is_some() { way } else { 1.0 };
                    all.push(Lying {
                        place: flies(from, to, way, 0.05) * turned(turn),
                        size: HELD.lerp(LYING * SMALLER, way),
                        face,
                    });
                    continue;
                }
                let taken = smoothstep(TAKES_UP_S * 0.35, TAKES_UP_S * 0.95, up);
                if at.who == CardPlayer::User && taken >= 1.0 {
                    continue;
                }
                let count = at.cards.min(MOST_HELD);
                let hand = seat.held(at.who, card.min(count.saturating_sub(1)), count.into());
                let heap = on_table(at.who, side, 0, 1.0)
                    * part(
                        Vec3::ONE,
                        Quat::from_rotation_z(askew(u32::from(card)) * 1.6),
                        Vec3::Z * 0.003 * f32::from(card),
                    );
                let place = if taken > 0.0 {
                    flies(heap, hand, taken, 0.04)
                } else {
                    flies(from, heap, way, 0.05)
                };
                all.push(Lying {
                    place,
                    size: HELD,
                    face: None,
                });
            }
        }
    }

    /// The pack while it is dealt, in the body of the dealer: it goes over from
    /// both hands to the outer one.
    fn deck(&self, seat: &Seat, shuffled: f32) -> Affine3A {
        let outer = seat.side(CardPlayer::Host);
        let share = smoothstep(shuffled - 0.02, shuffled + 0.2, self.since);
        Affine3A::from_translation(Vec3::X * outer * 0.05 * share) * in_pack()
    }

    /// What a seat has lying open in blackjack.
    fn open_cards(&self, table: &CardTable, at: &CardSeat, seat: &Seat, all: &mut Vec<Lying>) {
        let count = (at.cards).max(u8::try_from(at.open.len()).unwrap_or(u8::MAX));
        let last = table.last.filter(|last| last.by == at.who);
        let act = last.map(|last| last.act);
        let draws = matches!(act, Some(CardAct::Draws { .. }));
        let [from, to] = draw_way(1, 0);
        // The others make room for it.
        let mut spread = f32::from(count);
        if draws {
            spread -= 1.0 - smoothstep(0.0, to, self.since);
        }
        for i in 0..count {
            let face = at.open.get(usize::from(i)).copied();
            let mut card = Lying {
                place: on_table(at.who, seat.side(at.who), i, spread),
                size: LYING * SMALLER,
                face,
            };
            let is_last = i + 1 == count;
            if draws && is_last {
                if self.since < from {
                    continue;
                }
                let way = smoothstep(from, to, self.since);
                card.place = flies(on_stock(table.stock), card.place, way, 0.05) * turned(way);
                card.size = LYING * (1.0 + (SMALLER - 1.0) * way);
            } else if act == Some(CardAct::Reveals) && is_last {
                let way = smoothstep(TURNED_S[0], TURNED_S[1], self.since);
                let lifted = Vec3::Z * 0.05 * (way * std::f32::consts::PI).sin();
                card.place = card.place * Affine3A::from_translation(lifted) * turned(way);
            }
            all.push(card);
        }
    }

    /// A card is on its way to the pile.
    fn is_coming(&self, table: &CardTable) -> bool {
        let plays = (table.last).is_some_and(|last| matches!(last.act, CardAct::Plays { .. }));
        plays && self.since < PLAYED_S[1]
    }
}

/// When everything that happened last lies where it belongs (s).
#[allow(clippy::cast_precision_loss)]
fn settles(table: &CardTable) -> f32 {
    table.settles_ms() as f32 / 1000.0
}

#[allow(clippy::cast_precision_loss)]
fn shuffled_at(table: &CardTable) -> f32 {
    table.shuffled_ms() as f32 / 1000.0
}

#[allow(clippy::cast_precision_loss)]
fn dealt_at(table: &CardTable, seat: usize, card: u8) -> f32 {
    table.deals_ms(seat, card) as f32 / 1000.0
}

/// When all cards are dealt and everybody takes them up (s).
#[allow(clippy::cast_precision_loss)]
fn taken_up(table: &CardTable) -> f32 {
    table.dealt_ms() as f32 / 1000.0
}

/// The pack is put down within this time after that.
const DOWN_S: f32 = 0.3;
/// The dealer turns the hidden card over from when to when.
const TURNED_S: [f32; 2] = [0.25, 0.6];
/// The halves of the pack are so far from the middle.
const OPENS: f32 = 0.045;

/// When the `i`-th of `count` cards leaves the stock and when it has arrived.
fn draw_way(count: u8, i: u8) -> [f32; 2] {
    let each = seconds(CardTable::draws_each_ms(count));
    let begins = each * f32::from(i);
    [begins + each * 0.42, begins + each * 0.97]
}

/// Where the `i`-th card of the pack is within a riffle: its side, how far
/// from the middle, and how many cards lie below it.
fn riffled(i: u8, share: f32) -> (f32, f32, f32) {
    let half = SHUFFLED / 2;
    // The lower half goes to the left; from below they fall in turn.
    let is_left = i < half;
    let nth = i % half;
    let falls = nth * 2 + u8::from(!is_left);
    let begins = 0.3 + 0.45 * f32::from(falls) / f32::from(SHUFFLED);
    let opens = smoothstep(0.0, 0.24, share);
    let fallen = smoothstep(begins, begins + 0.1, share);
    // They stay a little askew until both hands push them together.
    let rest = 0.2 * (1.0 - smoothstep(0.84, 0.97, share));
    let apart = opens * (1.0 - fallen * (1.0 - rest));
    let up = f32::from(i) + (f32::from(nth) - f32::from(i)) * opens;
    let up = up + (f32::from(falls) - up) * fallen;
    (if is_left { -1.0 } else { 1.0 }, apart, up)
}

/// What it looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Looks {
    Table,
    Hand,
    Friend,
    User,
}

/// The middle of the tray, for the eyes.
pub(super) fn middle() -> Vec3 {
    in_tray(0.0, 0.0).translation.into()
}

/// Where it holds its cards, in body heights from between the eyes.
pub(super) fn fan(outer: f32) -> Vec3 {
    vec3(outer * 0.105, -0.2, 0.17)
}

/// Where the pack is shuffled, in the body; the backs are seen from above.
fn in_pack() -> Affine3A {
    part(
        Vec3::ONE,
        Quat::from_rotation_x(-0.55),
        vec3(0.0, -0.235, 0.21),
    )
}

/// The `i`-th of about `count` cards in the hand, in body space; its front is on
/// the side of the figure.
fn in_fan(inner: f32, i: u8, count: f32) -> Affine3A {
    let gaps = (count - 1.0).max(1.0);
    let step = 0.17_f32.min(1.05 / gaps);
    let whole = part(
        Vec3::ONE,
        // Turned to its eyes, and so that the backs are seen.
        Quat::from_rotation_y(inner * 0.35) * Quat::from_rotation_x(0.25),
        fan(-inner) - Vec3::Y * 0.045,
    );
    let depth = 0.0035 * f32::from(i);
    whole
        * Affine3A::from_rotation_z(step * (f32::from(i) - (count - 1.0) * 0.5))
        * Affine3A::from_translation(vec3(0.0, 0.055, depth))
}

/// On the tray, its middle `up` above it; -1: the stock, 1: the pile.
fn in_tray(side: f32, up: f32) -> Affine3A {
    let board = part(
        Vec3::ONE,
        Quat::from_rotation_x(-LEANS),
        vec3(0.0, TOP + 0.012, TABLE_Z + 0.03),
    );
    let at = vec3(side * APART, LYING.y * 0.5 + 0.008, 0.006 + up);
    board * Affine3A::from_translation(at)
}

/// How high so many cards are.
fn thick(cards: u8) -> f32 {
    LYING.z + 0.0006 * f32::from(cards.saturating_sub(1))
}

/// The stock in the tray, if there is any.
fn stock(table: &CardTable) -> Option<Lying> {
    let high = thick(table.stock);
    (table.stock > 0).then(|| Lying {
        place: in_tray(-1.0, high * 0.5),
        size: LYING.with_z(high),
        face: None,
    })
}

/// The next card of the stock.
fn on_stock(cards: u8) -> Affine3A {
    in_tray(-1.0, thick(cards) + LYING.z)
}

fn on_pile(pile: &[(Card, u32)], all: &mut Vec<Lying>) {
    let mut up = LYING.z * 0.5;
    for (i, &(card, step)) in pile.iter().enumerate() {
        // The upper one is easy to read.
        let is_top = i + 1 == pile.len();
        let turn = askew(step) * if is_top { 0.35 } else { 1.0 };
        all.push(Lying {
            place: in_tray(1.0, up) * Affine3A::from_rotation_z(turn),
            size: LYING,
            face: Some(card),
        });
        up += LYING.z;
    }
}

/// Nobody lays cards exactly on each other; the same for the same `n` (radians).
fn askew(n: u32) -> f32 {
    const TURNS: [f32; 7] = [0.05, -0.08, 0.02, 0.1, -0.04, -0.1, 0.07];
    TURNS[n as usize % TURNS.len()]
}

/// Around its long middle: 0 shows the other side.
fn turned(share: f32) -> Affine3A {
    Affine3A::from_rotation_y(std::f32::consts::PI * (1.0 - share))
}

/// Corners of the stock.
pub(super) fn stock_corners() -> [Vec3; 4] {
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .map(|(x, y)| in_tray(-1.0, 0.006).transform_point3(vec3(x, y, 0.0) * LYING))
}

/// The `i`-th of about `count` cards that lie in front of somebody on this
/// `side` of the sofa; those of the user lie before the table.
fn on_table(who: CardPlayer, side: f32, i: u8, count: f32) -> Affine3A {
    let step = 0.05_f32.min(0.16 / (count - 1.0).max(1.0));
    let x = step * (f32::from(i) - (count - 1.0) * 0.5);
    let (x, y, z) = if who == CardPlayer::User {
        (x, TOP - 0.075, TABLE_Z + DEEP * 0.5 + 0.03)
    } else {
        (x + side * 0.245, TOP + 0.004, TABLE_Z + 0.05)
    };
    part(
        Vec3::ONE,
        Quat::from_rotation_x(-LEANS),
        vec3(x, y + LYING.y * SMALLER * 0.5, z + 0.005 * f32::from(i)),
    )
}

/// Between two places, in a bow.
fn flies(from: Affine3A, to: Affine3A, way: f32, high: f32) -> Affine3A {
    let (_, a, p) = from.to_scale_rotation_translation();
    let (_, b, q) = to.to_scale_rotation_translation();
    let bow = high * 4.0 * way * (1.0 - way);
    part(
        Vec3::ONE,
        a.slerp(b, way),
        p.lerp(q, way) + vec3(0.0, bow, bow * 0.6),
    )
}

#[cfg(test)]
mod tests;

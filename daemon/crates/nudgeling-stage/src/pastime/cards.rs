//! Playing cards on the sofa: a low table with a tray for the stock and the
//! pile, the cards in the hand of the figure and the ones on their way.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use glam::{Affine3A, Quat, Vec3, vec3};
use nudgeling_figure::rig::{Grip, Prop, PropMesh, PropShape};
use nudgeling_protocol::{
    Card, CardAct, CardGame, CardMove, CardPlayer, CardSeat, CardTable, CardWish, Paint, Suit,
    UiLanguage,
};
use nudgeling_stage_ui::card_art::{self, Mark};

use super::sofa::in_lap;
use super::{BRASS, Body, Pose, blend, part};
use crate::geom::smoothstep;

/// A card is on its way for so long (s).
const MOVE_S: f32 = CardTable::MOVE_MS as f32 / 1000.0;
/// The hand goes there and back within this time (s).
const REACHES_S: f32 = 1.15;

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
/// Middle of the stock and of the pile, to both sides of the middle.
const APART: f32 = 0.062;
/// More cards than these are not seen in a hand.
const MOST_HELD: u8 = 9;

const WOOD: [f32; 4] = [0.44, 0.23, 0.18, 1.];
const DARK_WOOD: [f32; 4] = [0.32, 0.15, 0.14, 1.];
const FELT: [f32; 4] = [0.13, 0.36, 0.33, 1.];

/// The game as it is shown.
#[derive(Debug, Default)]
pub(super) struct Cards {
    table: Option<Arc<CardTable>>,
    /// Since the last thing happened (s).
    since: f32,
    /// The upper card before that.
    before: Option<Card>,
    /// For the letters of jack and queen.
    language: UiLanguage,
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
            self.before = old.and_then(|old| old.top);
            self.since = 0.0;
        }
        self.table = table;
    }

    pub(super) fn update(&mut self, delta: f32) {
        self.since += delta;
    }

    /// A card touches the table within the last `delta` seconds.
    pub(super) fn sounds(&self, delta: f32) -> bool {
        let moves = self.moving().is_some_and(|(_, act)| {
            matches!(
                act,
                CardAct::Deals | CardAct::Plays { .. } | CardAct::Draws { .. } | CardAct::Reveals
            )
        });
        let at = MOVE_S * 0.5;
        moves && self.since >= at && self.since - delta < at
    }

    /// The step at which the user may take a card from the stock; not while the
    /// last one is still on its way.
    pub(super) fn waits_for_draw(&self) -> Option<u32> {
        let table = self.table.as_ref().filter(|table| table.user_may_draw())?;
        (self.since >= MOVE_S).then_some(table.step)
    }

    /// Who does something just now, and what.
    fn moving(&self) -> Option<(CardPlayer, CardAct)> {
        let last = self.table.as_ref()?.last?;
        (self.since < REACHES_S).then_some((last.by, last.act))
    }

    /// How far a card is on its way, the `i`-th of those that go one by one.
    fn way(&self, i: u8) -> f32 {
        smoothstep(0.0, 1.0, self.since / MOVE_S * 1.3 - 0.12 * f32::from(i))
    }

    /// Whom it looks at, if not at the cards.
    pub(super) fn looks(&self, me: CardPlayer, time: f32) -> Looks {
        let Some(table) = &self.table else {
            return Looks::Friend;
        };
        if self.moving().is_some() {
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

    /// How many cards `me` holds in the hand, those on their way left out.
    fn held(&self, me: CardPlayer) -> u8 {
        let Some(table) = &self.table else { return 0 };
        if table.game == CardGame::Blackjack {
            return 0;
        }
        let count = table.seat(me).map_or(0, |seat| seat.cards);
        let coming = match table.last {
            Some(last) if last.by == me => match last.act {
                CardAct::Draws { count } => (0..count).filter(|&i| self.way(i) < 1.0).count(),
                _ => 0,
            },
            _ => 0,
        };
        // Never more than 255 are drawn.
        count.saturating_sub(u8::try_from(coming).unwrap_or(u8::MAX))
    }

    /// The outer hand has the cards, the inner one takes and plays them.
    /// `inner`: side of the middle, 1 is the figure's left.
    pub(super) fn pose(&self, me: CardPlayer, inner: f32, time: f32) -> Pose {
        let outer = -inner;
        let breath = 0.004 * (time * 1.1).sin();
        let mut holds = in_lap(outer);
        if self.held(me) > 0 {
            let at = fan(outer) + vec3(0.0, breath, 0.0);
            let grip = Grip {
                fingers: vec3(-0.25 * outer, 1.0, 0.1).normalize(),
                palm: vec3(-0.35 * outer, 0.0, -1.0).normalize(),
                weight: 1.0,
                curl: 0.45,
            };
            holds = (at + vec3(outer * 0.016, -0.075, 0.012), grip);
        }
        let mut plays = in_lap(inner);
        if let Some((by, act)) = self.moving()
            && by == me
        {
            let there = smoothstep(0.0, 0.42, self.since)
                * (1.0 - smoothstep(MOVE_S, REACHES_S, self.since));
            let grip = Grip {
                fingers: vec3(0.35 * inner, -0.25, 1.0).normalize(),
                palm: Vec3::NEG_Y,
                weight: 1.0,
                curl: if matches!(act, CardAct::Stands | CardAct::Passes) {
                    0.8
                } else {
                    0.3
                },
            };
            // A knock on the table, else to the tray.
            let knock = match act {
                CardAct::Stands | CardAct::Passes => 0.02 * (self.since * 19.0).sin().abs(),
                _ => 0.0,
            };
            let at = vec3(inner * 0.15, -0.27 + knock, 0.27);
            plays = blend(plays, (at, grip), there);
        }
        let (left, right) = if inner > 0.0 {
            (plays, holds)
        } else {
            (holds, plays)
        };
        Pose {
            left: left.0,
            right: right.0,
            looks_at: None,
            lean: 0.05,
            grips: [Some(right.1), Some(left.1)],
        }
    }

    /// The cards in its hand.
    pub(super) fn fan(&self, body: &Body, me: CardPlayer, inner: f32, out: f32) -> Vec<Prop> {
        let mut props = Vec::new();
        let count = self.held(me).min(MOST_HELD);
        for i in 0..count {
            let place = body.frame * in_fan(inner, i, count) * Affine3A::from_scale(HELD * out);
            // The viewer sees the backs.
            card(place, None, self.language, &mut props);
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
        me: CardPlayer,
        // Side of the middle seen from the figure, and whether a friend is there.
        (inner, is_shared): (f32, bool),
        body: &Body,
        props: &mut Vec<Prop>,
    ) {
        let halves: &[f32] = if is_shared { &[-inner] } else { &[-1.0, 1.0] };
        for &side in halves {
            half_table(frame, side, props);
            half_tray(frame, side, props);
        }
        let Some(table) = &self.table else { return };
        // The hand of the figure, seen from the sofa; the friend sits as it does.
        let hand =
            (frame.inverse() * body.frame * in_fan(inner, 0, 1)).to_scale_rotation_translation();
        let hand_of = |who: CardPlayer| {
            if who == CardPlayer::User {
                // In front of the screen.
                return part(Vec3::ONE, Quat::from_rotation_x(-0.2), vec3(0.0, 0.0, 0.62));
            }
            let (_, turn, at) = hand;
            if who == me {
                part(Vec3::ONE, turn, at)
            } else {
                let turn = Quat::from_xyzw(turn.x, -turn.y, -turn.z, turn.w);
                part(Vec3::ONE, turn, at * vec3(-1.0, 1.0, 1.0))
            }
        };
        let mut put = |place: Affine3A, size: Vec3, face: Option<Card>| {
            let is_here = !is_shared || place.translation.x * -inner > -0.5 * size.y;
            if is_here {
                card(
                    frame * place * Affine3A::from_scale(size),
                    face,
                    self.language,
                    props,
                );
            }
        };
        self.stock_and_pile(table, &mut put);
        if table.game == CardGame::Blackjack {
            for seat in &table.seats {
                let side = if seat.who == me { -inner } else { inner };
                self.open_cards(table, seat, side, &mut put);
            }
        } else if let Some(last) = table.last {
            self.flights(last, hand_of(last.by), &mut put);
        }
        // Beside the pile, which is on the right.
        let is_here = !is_shared || inner < 0.0;
        if let Some(wish) = table.wish.filter(|_| is_here && !self.is_coming(table)) {
            chip(frame, wish, props);
        }
    }

    /// What a seat has lying open in blackjack.
    fn open_cards(
        &self,
        table: &CardTable,
        seat: &CardSeat,
        side: f32,
        put: &mut dyn FnMut(Affine3A, Vec3, Option<Card>),
    ) {
        let count = (seat.cards).max(u8::try_from(seat.open.len()).unwrap_or(u8::MAX));
        for i in 0..count {
            let way = match table.last {
                // The last one comes from the stock.
                Some(last) if matches!(last.act, CardAct::Draws { .. }) => {
                    if last.by == seat.who && i + 1 == count {
                        self.way(0)
                    } else {
                        1.0
                    }
                }
                Some(last) if last.act == CardAct::Deals => self.way(i),
                _ => 1.0,
            };
            let lies = on_table(seat.who == CardPlayer::User, side, i, count);
            let place = flies(in_tray(-1.0, 1.0), lies, way, 0.08);
            let face = seat.open.get(usize::from(i)).copied();
            put(place, LYING * SMALLER, face.filter(|_| way > 0.5));
        }
    }

    /// Cards on their way from and to a hand.
    fn flights(
        &self,
        last: CardMove,
        hand: Affine3A,
        put: &mut dyn FnMut(Affine3A, Vec3, Option<Card>),
    ) {
        match last.act {
            CardAct::Plays { card, .. } => {
                let way = self.way(0);
                if way < 1.0 {
                    let place = flies(hand, in_tray(1.0, 2.0), way, 0.07);
                    let is_open = last.by == CardPlayer::User || way > 0.35;
                    put(place, HELD.lerp(LYING, way), is_open.then_some(card));
                }
            }
            CardAct::Draws { count } => {
                for i in 0..count.min(MOST_HELD) {
                    let way = self.way(i);
                    if way > 0.0 && way < 1.0 {
                        let place = flies(in_tray(-1.0, 1.0), hand, way, 0.07);
                        put(place, LYING.lerp(HELD, way), None);
                    }
                }
            }
            CardAct::Deals | CardAct::Passes | CardAct::Stands | CardAct::Reveals => {}
        }
    }

    /// A card is on its way to the pile.
    fn is_coming(&self, table: &CardTable) -> bool {
        let plays = (table.last).is_some_and(|last| matches!(last.act, CardAct::Plays { .. }));
        plays && self.way(0) < 1.0
    }

    fn stock_and_pile(&self, table: &CardTable, put: &mut dyn FnMut(Affine3A, Vec3, Option<Card>)) {
        if table.stock > 0 {
            for i in 0..=(table.stock / 12).min(3) {
                put(in_tray(-1.0, f32::from(i)), LYING, None);
            }
        }
        // The new one lies there once it has arrived.
        let top = if self.is_coming(table) {
            self.before
        } else {
            table.top
        };
        if let Some(top) = top {
            // One below it, a little askew.
            let under = in_tray(1.0, 0.0) * Affine3A::from_rotation_z(0.09);
            put(under, LYING, None);
            put(in_tray(1.0, 1.0), LYING, Some(top));
        }
    }
}

/// A round chip with what the next card has to be, at the corner of the pile.
fn chip(frame: Affine3A, wish: CardWish, props: &mut Vec<Prop>) {
    let (mark, color, ground) = match wish {
        CardWish::Suit { suit } => (Mark::Suit(suit), card_art::suit_color(suit), PAPER),
        CardWish::Paint { paint } => {
            let ground = rgba(card_art::paint_color(paint));
            (Mark::Paint(paint), card_art::PAPER, ground)
        }
    };
    let at = frame * in_tray(1.0, 2.0) * Affine3A::from_translation(vec3(0.05, 0.085, 0.004));
    let upright = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    props.push(Prop {
        shape: PropShape::Cylinder,
        transform: at * part(vec3(0.07, 0.006, 0.07), upright, Vec3::ZERO),
        color: ground,
    });
    let size = Vec3::splat(0.046);
    let place = at * part(size, Quat::IDENTITY, Vec3::Z * 0.005);
    props.push(sign(place, mark, rgba(color)));
}

/// What it looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Looks {
    Table,
    Hand,
    Friend,
    User,
}

/// Cards of a seat in blackjack are a little smaller than on the pile.
const SMALLER: f32 = 0.8;

/// The middle of the tray, for the eyes.
pub(super) fn middle() -> Vec3 {
    in_tray(0.0, 0.0).translation.into()
}

/// Where it holds its cards, in body heights from between the eyes.
pub(super) fn fan(outer: f32) -> Vec3 {
    vec3(outer * 0.105, -0.2, 0.17)
}

/// The `i`-th of `count` cards in the hand, in body space; its front is on the
/// side of the figure.
fn in_fan(inner: f32, i: u8, count: u8) -> Affine3A {
    let spread = (0.17 * f32::from(count.saturating_sub(1))).min(1.05);
    let t = if count > 1 {
        f32::from(i) / f32::from(count - 1) - 0.5
    } else {
        0.0
    };
    let whole = part(
        Vec3::ONE,
        // Turned to its eyes, and so that the backs are seen.
        Quat::from_rotation_y(inner * 0.35) * Quat::from_rotation_x(0.25),
        fan(-inner) - Vec3::Y * 0.045,
    );
    let depth = 0.0035 * f32::from(i);
    whole
        * Affine3A::from_rotation_z(spread * t)
        * Affine3A::from_translation(vec3(0.0, 0.055, depth))
}

/// On the tray; -1: the stock, 1: the pile; `level` cards lie below.
fn in_tray(side: f32, level: f32) -> Affine3A {
    let board = part(
        Vec3::ONE,
        Quat::from_rotation_x(-LEANS),
        vec3(0.0, TOP + 0.012, TABLE_Z + 0.03),
    );
    let at = vec3(side * APART, LYING.y * 0.5 + 0.008, 0.008 + 0.0045 * level);
    board * Affine3A::from_translation(at)
}

/// Corners of the stock.
pub(super) fn stock_corners() -> [Vec3; 4] {
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .map(|(x, y)| in_tray(-1.0, 1.0).transform_point3(vec3(x, y, 0.0) * LYING))
}

/// The `i`-th open card of a seat in blackjack: `side` of the sofa, or in front
/// of the table, where the user is.
fn on_table(is_user: bool, side: f32, i: u8, count: u8) -> Affine3A {
    let step = if count > 4 { 0.036 } else { 0.05 };
    let x = step * (f32::from(i) - f32::from(count.saturating_sub(1)) * 0.5);
    let (x, y, z) = if is_user {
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

const PAPER: [f32; 4] = [0.98, 0.96, 0.9, 1.0];

fn rgba(color: egui::Color32) -> [f32; 4] {
    let [r, g, b, _] = color.to_array().map(|v| f32::from(v) / 255.0);
    [r, g, b, 1.0]
}

fn half_table(frame: Affine3A, side: f32, props: &mut Vec<Prop>) {
    let mut add = |shape, size, at: Vec3, color| {
        props.push(Prop {
            shape,
            transform: frame * part(size, Quat::IDENTITY, at * vec3(side, 1.0, 1.0)),
            color,
        });
    };
    let cube = || PropShape::Cube;
    let x = HALF * 0.5;
    add(
        cube(),
        vec3(HALF, 0.018, DEEP),
        vec3(x, TOP - 0.009, TABLE_Z),
        WOOD,
    );
    let edge = vec3(x, TOP - 0.02, TABLE_Z);
    add(cube(), vec3(HALF - 0.012, 0.006, DEEP - 0.01), edge, BRASS);
    let below = vec3(x, TOP - 0.037, TABLE_Z);
    add(
        cube(),
        vec3(HALF - 0.03, 0.03, DEEP - 0.04),
        below,
        DARK_WOOD,
    );
    for z in [-0.07, 0.07] {
        let high = TOP - 0.05;
        let leg = vec3(HALF - 0.04, FLOOR + (high - FLOOR) * 0.5, TABLE_Z + z);
        add(
            PropShape::Cylinder,
            vec3(0.024, high - FLOOR, 0.024),
            leg,
            DARK_WOOD,
        );
        let shoe = vec3(0.028, 0.014, 0.028);
        add(PropShape::Cylinder, shoe, leg.with_y(FLOOR + 0.007), BRASS);
    }
}

/// Seen from above the front of the room is lower on the screen; the table
/// stands as low as the feet all the same.
const FLOOR: f32 = 0.045;

/// `side`: -1 has the stock, 1 the pile.
fn half_tray(frame: Affine3A, side: f32, props: &mut Vec<Prop>) {
    let board = in_tray(0.0, 0.0);
    let mut add = |size: Vec3, at: Vec3, color| {
        props.push(Prop {
            shape: PropShape::Cube,
            transform: frame * board * part(size, Quat::IDENTITY, at.with_x(side * size.x * 0.5)),
            color,
        });
    };
    let back = vec3(0.0, 0.0, -0.014);
    add(vec3(0.131, 0.166, 0.01), back, DARK_WOOD);
    add(vec3(0.123, 0.152, 0.012), back, FELT);
    let ledge = vec3(0.0, -LYING.y * 0.5 - 0.009, 0.006);
    add(vec3(0.131, 0.012, 0.034), ledge, WOOD);
}

/// What the viewer sees of a card, a unit cube large; `None`: its back.
fn card(place: Affine3A, face: Option<Card>, language: UiLanguage, props: &mut Vec<Prop>) {
    let mut add = |shape, size, at, color| {
        props.push(Prop {
            shape,
            transform: place * part(size, Quat::IDENTITY, at),
            color,
        });
    };
    let cube = || PropShape::Cube;
    add(cube(), Vec3::ONE, Vec3::ZERO, PAPER);
    // As wide as high in the end.
    let sign_size = |wide: f32| vec3(wide, wide * LYING.x / LYING.y, 1.0);
    let front = |z: f32| Vec3::Z * (0.5 + z);
    let ground = match face {
        None => card_art::BACK,
        Some(Card::Wild | Card::WildFour) => card_art::DARK,
        Some(card) => match card_art::paint_of(card) {
            Some(paint) => card_art::paint_color(paint),
            None => card_art::PAPER,
        },
    };
    add(cube(), vec3(0.9, 0.93, 0.5), front(-0.05), rgba(ground));
    match face {
        None => {
            for (width, depth, color) in [(0.62, 0.35, card_art::GOLD), (0.54, 0.5, card_art::DARK)]
            {
                add(
                    PropShape::Mesh(Arc::clone(&DISC)),
                    sign_size(width),
                    front(depth),
                    rgba(color),
                );
            }
            let place = place * part(sign_size(0.36), Quat::IDENTITY, front(0.7));
            props.push(sign(place, Mark::Suit(Suit::Hearts), rgba(card_art::GOLD)));
        }
        Some(card @ Card::Suited { suit, .. }) => {
            // Large, as the cards are small: the rank above, the suit below.
            let color = rgba(card_art::suit_color(suit));
            let label = card_art::label(card, language);
            let left = if label.len() > 1 { -0.17 } else { -0.2 };
            write(place, &label, 0.6, vec3(left, 0.22, 0.95), color, props);
            let at = vec3(0.12, -0.2, 0.95);
            let place = place * part(sign_size(0.56), Quat::IDENTITY, at);
            props.push(sign(place, Mark::Suit(suit), color));
        }
        Some(Card::Wild | Card::WildFour) => {
            for (paint, (x, y)) in
                Paint::ALL
                    .into_iter()
                    .zip([(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)])
            {
                let at = vec3(x * 0.21, y * 0.16, 0.0) + front(0.0);
                let color = rgba(card_art::paint_color(paint));
                let size = sign_size(0.38).with_z(0.9);
                props.push(Prop {
                    shape: PropShape::Cube,
                    transform: place * part(size, Quat::IDENTITY, at),
                    color,
                });
            }
            if face == Some(Card::WildFour) {
                let size = sign_size(0.56);
                props.push(Prop {
                    shape: PropShape::Mesh(Arc::clone(&DISC)),
                    transform: place * part(size, Quat::IDENTITY, front(0.6)),
                    color: rgba(card_art::DARK),
                });
                write(place, "+4", 0.44, front(0.9), PAPER, props);
            }
        }
        Some(card) => {
            let round = sign_size(0.74);
            props.push(Prop {
                shape: PropShape::Mesh(Arc::clone(&DISC)),
                transform: place * part(round, Quat::IDENTITY, front(0.4)),
                color: PAPER,
            });
            let label = card_art::label(card, language);
            if !label.is_empty() {
                write(place, &label, 0.62, front(0.8), rgba(ground), props);
            } else if let Some(mark) = card_art::mark_of(card) {
                let place = place * part(sign_size(0.54), Quat::IDENTITY, front(0.8));
                props.push(sign(place, mark, rgba(ground)));
            }
            if let Some(paint) = card_art::paint_of(card) {
                for side in [-1.0, 1.0] {
                    let at = vec3(0.3 * side, -0.36 * side, 0.0) + front(0.45);
                    let place = place * part(sign_size(0.22), Quat::IDENTITY, at);
                    props.push(sign(place, Mark::Paint(paint), PAPER));
                }
            }
        }
    }
}

/// Writes a word on a card, `high` card widths high, around `at`.
fn write(place: Affine3A, word: &str, high: f32, at: Vec3, color: [f32; 4], props: &mut Vec<Prop>) {
    // Two of them have to share the room.
    let is_long = word.len() > 1;
    let wide = high * if is_long { 0.78 } else { 1.0 };
    let step = wide * 0.62;
    let mut x = if is_long { -step * 0.5 } else { 0.0 };
    for letter in word.chars() {
        let size = vec3(wide, high * LYING.x / LYING.y, 1.0);
        let place = place * part(size, Quat::IDENTITY, at + Vec3::X * x);
        props.push(sign(place, Mark::Letter(letter), color));
        x += step;
    }
}

fn sign(transform: Affine3A, mark: Mark, color: [f32; 4]) -> Prop {
    let mesh = SIGNS.get(&mark).unwrap_or(&DISC);
    Prop {
        shape: PropShape::Mesh(Arc::clone(mesh)),
        transform,
        color,
    }
}

static SIGNS: LazyLock<HashMap<Mark, Arc<PropMesh>>> = LazyLock::new(|| {
    (Suit::ALL.map(Mark::Suit).into_iter())
        .chain(Paint::ALL.map(Mark::Paint))
        .chain([Mark::Skip, Mark::Reverse, Mark::Draws(2), Mark::Draws(4)])
        .chain(card_art::LETTERS.chars().map(Mark::Letter))
        .map(|mark| (mark, Arc::new(flat(card_art::pieces(mark)))))
        .collect()
});

static DISC: LazyLock<Arc<PropMesh>> = LazyLock::new(|| {
    let round = (0..28_u8).map(|i| egui::Vec2::angled(f32::from(i) / 28.0 * std::f32::consts::TAU));
    Arc::new(flat(vec![round.map(|v| v * 0.5).collect()]))
});

/// Convex pieces as triangles that look along +z.
fn flat(pieces: Vec<Vec<egui::Vec2>>) -> PropMesh {
    let mut mesh = PropMesh::default();
    for piece in pieces {
        let first = u32::try_from(mesh.positions.len()).unwrap_or(0);
        let count = u32::try_from(piece.len()).unwrap_or(0);
        for v in piece {
            mesh.positions.push(vec3(v.x, v.y, 0.0));
            mesh.normals.push(Vec3::Z);
        }
        for i in 1..count.saturating_sub(1) {
            mesh.indices.extend([first, first + i, first + i + 1]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_protocol::Rank;

    fn table(step: u32, top: Card, act: CardAct) -> Arc<CardTable> {
        let seat = |who| CardSeat {
            who,
            name: None,
            cards: 5,
            open: Vec::new(),
            total: None,
            cookies: None,
            outcome: None,
        };
        let by = CardPlayer::Host;
        Arc::new(CardTable {
            game: CardGame::Colors,
            seats: vec![seat(CardPlayer::Host), seat(CardPlayer::Guest)],
            turn: Some(CardPlayer::Guest),
            top: Some(top),
            wish: None,
            stock: 20,
            step,
            last: Some(CardMove { by, act }),
            round: 1,
            rounds: 1,
            is_over: false,
            winner: None,
            hand: None,
        })
    }

    const BLUE: Card = Card::Number {
        paint: Paint::Blue,
        number: 3,
    };

    /// All cards that are put somewhere.
    fn faces(cards: &Cards) -> Vec<Option<Card>> {
        let table = cards.table.clone().expect("a table");
        let mut all = Vec::new();
        let mut put = |_: Affine3A, _: Vec3, face| all.push(face);
        cards.stock_and_pile(&table, &mut put);
        if let Some(last) = table.last {
            cards.flights(last, Affine3A::IDENTITY, &mut put);
        }
        all
    }

    #[test]
    fn a_card_lies_on_the_pile_once_it_has_arrived() {
        let mut cards = Cards::default();
        cards.set(Some(table(1, BLUE, CardAct::Deals)), UiLanguage::En);
        cards.update(5.0);
        let act = CardAct::Plays {
            card: Card::Wild,
            skips: None,
        };
        cards.set(Some(table(2, Card::Wild, act)), UiLanguage::En);
        cards.update(0.4);
        let seen = faces(&cards);
        assert!(seen.contains(&Some(BLUE)) && seen.contains(&Some(Card::Wild)));
        // The same step again does not move it once more.
        cards.set(Some(table(2, Card::Wild, act)), UiLanguage::En);
        cards.update(0.4);
        let seen = faces(&cards);
        assert!(!seen.contains(&Some(BLUE)));
        assert_eq!(seen.iter().filter(|f| **f == Some(Card::Wild)).count(), 1);
        cards.set(None, UiLanguage::En);
        assert_eq!(cards.held(CardPlayer::Host), 0);
    }

    #[test]
    fn drawn_cards_come_into_the_hand_one_by_one() {
        let mut cards = Cards::default();
        cards.set(
            Some(table(1, BLUE, CardAct::Draws { count: 2 })),
            UiLanguage::En,
        );
        assert_eq!(cards.held(CardPlayer::Host), 3);
        assert_eq!(cards.held(CardPlayer::Guest), 5);
        let mut last = 3;
        for _ in 0..20 {
            cards.update(0.05);
            let held = cards.held(CardPlayer::Host);
            assert!(held >= last);
            last = held;
        }
        assert_eq!(last, 5);
    }

    #[test]
    fn makes_one_sound_for_each_move() {
        let mut cards = Cards::default();
        let sounds = |cards: &mut Cards| {
            (0..100)
                .filter(|_| {
                    cards.update(0.016);
                    cards.sounds(0.016)
                })
                .count()
        };
        cards.set(
            Some(table(1, BLUE, CardAct::Draws { count: 1 })),
            UiLanguage::En,
        );
        assert_eq!(sounds(&mut cards), 1);
        cards.set(Some(table(2, BLUE, CardAct::Passes)), UiLanguage::En);
        assert_eq!(sounds(&mut cards), 0);
    }

    #[test]
    fn the_hands_never_jump() {
        for inner in [-1.0, 1.0] {
            let mut cards = Cards::default();
            cards.set(
                Some(table(1, BLUE, CardAct::Draws { count: 1 })),
                UiLanguage::En,
            );
            cards.update(3.0);
            let mut last = cards.pose(CardPlayer::Host, inner, 0.0);
            let act = CardAct::Plays {
                card: BLUE,
                skips: None,
            };
            cards.set(Some(table(2, BLUE, act)), UiLanguage::En);
            for i in 0..150_u8 {
                cards.update(0.01);
                let pose = cards.pose(CardPlayer::Host, inner, f32::from(i) * 0.01);
                assert!(pose.left.distance(last.left) < 0.012);
                assert!(pose.right.distance(last.right) < 0.012);
                last = pose;
            }
        }
    }

    #[test]
    fn different_cards_look_different_on_the_table() {
        let look = |face: Card, language| {
            let mut props = Vec::new();
            card(Affine3A::IDENTITY, Some(face), language, &mut props);
            let shape = |prop: &Prop| match &prop.shape {
                PropShape::Mesh(mesh) => Arc::as_ptr(mesh) as usize,
                _ => 0,
            };
            let all = props.iter().map(|p| (shape(p), p.color.map(f32::to_bits)));
            all.collect::<Vec<_>>()
        };
        let suited = |suit, rank| Card::Suited { suit, rank };
        let mut all = vec![Card::Wild, Card::WildFour];
        for suit in Suit::ALL {
            all.extend(Rank::ALL.map(|rank| suited(suit, rank)));
        }
        for paint in Paint::ALL {
            all.extend((0..=9).map(|number| Card::Number { paint, number }));
            all.push(Card::Skip { paint });
            all.push(Card::Reverse { paint });
            all.push(Card::DrawTwo { paint });
        }
        let mut seen = std::collections::HashSet::new();
        for face in all {
            assert!(seen.insert(look(face, UiLanguage::De)), "{face:?}");
        }
        let jack = suited(Suit::Clubs, Rank::Jack);
        assert_ne!(look(jack, UiLanguage::De), look(jack, UiLanguage::En));
    }

    #[test]
    fn signs_look_at_the_viewer() {
        for mesh in SIGNS.values().chain([&*DISC]) {
            for corners in mesh.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corners[i] as usize]);
                assert!((b - a).cross(c - a).z >= -1e-6);
            }
        }
    }
}

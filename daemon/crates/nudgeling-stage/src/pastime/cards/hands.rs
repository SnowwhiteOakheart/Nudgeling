//! What the hands do with the cards: they shuffle, deal, take and lay them.

use super::{
    Affine3A, CardAct, CardGame, CardPlayer, CardTable, Cards, DOWN_S, GATHERS_S, Grip, MOST_HELD,
    OPENS, PLAYED_S, Pose, RETURNS_S, Seat, TAKES_UP_S, TURNED_S, Vec3, blend, dealt_at, draw_way,
    fan, in_lap, in_tray, on_stock, on_table, riffled, settles, shuffled_at, smoothstep, stock,
    taken_up, vec3,
};

/// Where a hand is and how it holds.
type Hand = (Vec3, Grip);

/// The inner hand takes and plays the cards, the outer one holds them.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hands {
    inner: Hand,
    outer: Hand,
    lean: f32,
}

/// It leans so far when it reaches for the table, and otherwise.
const REACHES: f32 = 1.2;
const SITS: f32 = 0.05;
/// It goes over so gently from one thing to the next (s).
const GOES_OVER_S: f32 = 0.22;

impl Hands {
    fn towards(self, to: Self, share: f32) -> Self {
        Self {
            inner: blend(self.inner, to.inner, share),
            outer: blend(self.outer, to.outer, share),
            lean: self.lean + (to.lean - self.lean) * share,
        }
    }
}

impl Cards {
    /// The outer hand has the cards, the inner one takes and plays them.
    pub(in super::super) fn pose(&mut self, seat: &Seat, time: f32) -> Pose {
        let mut now = self.wants(seat, time);
        if let Some(from) = self.from {
            now = from.towards(now, smoothstep(0.0, GOES_OVER_S, self.since));
        }
        self.hands = Some(now);
        let (left, right) = if seat.inner > 0.0 {
            (now.inner, now.outer)
        } else {
            (now.outer, now.inner)
        };
        Pose {
            left: left.0,
            right: right.0,
            looks_at: None,
            lean: now.lean,
            grips: [Some(right.1), Some(left.1)],
        }
    }

    fn wants(&self, seat: &Seat, time: f32) -> Hands {
        let inner = seat.inner;
        let rest = Hands {
            inner: in_lap(inner),
            outer: if self.held(seat.me) > 0 {
                holds(-inner, time)
            } else {
                in_lap(-inner)
            },
            lean: SITS,
        };
        let Some(table) = &self.table else {
            return rest;
        };
        let Some(last) = table.last else { return rest };
        // In blackjack one of them hands out all cards.
        let deals = table.game == CardGame::Blackjack && matches!(last.act, CardAct::Draws { .. });
        let by = if deals { CardPlayer::Host } else { last.by };
        if last.act == CardAct::Deals {
            return if seat.me == CardPlayer::Host {
                self.deals_out(table, seat, rest, time)
            } else {
                self.takes_up(table, seat, rest, time)
            };
        }
        if by != seat.me {
            return rest;
        }
        let ends = settles(table);
        let there = 1.0 - smoothstep(ends, ends + RETURNS_S, self.since);
        let (at, lean) = match last.act {
            CardAct::Plays { .. } => self.lays(seat),
            CardAct::Draws { .. } if deals => self.gives(table, seat, last.by),
            CardAct::Draws { count } => self.draws(table, seat, count),
            CardAct::Reveals => {
                let count = (table.seat(by)).map_or(2, |at| at.cards);
                let at = on_table(by, seat.side(by), count.saturating_sub(1), count.into());
                let up = smoothstep(TURNED_S[0], TURNED_S[1], self.since);
                let lifts = Vec3::Y * 0.035 * (up * std::f32::consts::PI).sin();
                (seat.to_body(at) + lifts, REACHES)
            }
            _ => {
                // A knock on the table.
                let at = in_tray(-seat.inner * 2.6, 0.0);
                let knocks = 0.02 * (self.since * 19.0).sin().abs();
                let hand = reaches(inner, seat.to_body(at) + Vec3::Y * (knocks - 0.03));
                let fist = Grip {
                    curl: 0.8,
                    ..hand.1
                };
                let share = there * smoothstep(0.0, 0.25, self.since);
                return Hands {
                    inner: blend(rest.inner, (hand.0, fist), share),
                    lean: SITS + (REACHES * 0.4 - SITS) * share,
                    ..rest
                };
            }
        };
        let to = Hands {
            inner: reaches(inner, at),
            lean,
            ..rest
        };
        rest.towards(to, there)
    }

    /// Takes a card out of the hand and lays it onto the pile.
    fn lays(&self, seat: &Seat) -> (Vec3, f32) {
        let way = smoothstep(PLAYED_S[0], PLAYED_S[1], self.since);
        let from = in_hand(self, seat);
        let to = seat.to_body(in_tray(1.0, 0.016));
        let lean = SITS + (REACHES - SITS) * way;
        (bow(from, to, way), lean)
    }

    /// Reaches for the stock and comes back with a card, for each once.
    fn draws(&self, table: &CardTable, seat: &Seat, count: u8) -> (Vec3, f32) {
        let hand = in_hand(self, seat);
        let there = seat.to_body(on_stock(table.stock));
        let mut near = 1.0;
        for i in 0..count {
            let [takes, comes] = draw_way(count, i);
            let begins = takes - (comes - takes) * 0.76;
            if self.since >= begins {
                near = if self.since < takes {
                    1.0 - smoothstep(begins, takes, self.since)
                } else {
                    smoothstep(takes, comes, self.since)
                };
            }
        }
        let lean = REACHES + (SITS - REACHES) * near * 0.6;
        (bow(there, hand, near), lean)
    }

    /// Gives somebody a card from the stock.
    fn gives(&self, table: &CardTable, seat: &Seat, to: CardPlayer) -> (Vec3, f32) {
        let count = table.seat(to).map_or(1, |at| at.cards);
        let at = on_table(to, seat.side(to), count.saturating_sub(1), count.into());
        let [takes, comes] = draw_way(1, 0);
        // It throws it to a friend, as its arm is not that long.
        let far = if to == CardPlayer::Guest { 0.45 } else { 1.0 };
        let way = smoothstep(takes, comes, self.since).min(far);
        let there = seat.to_body(on_stock(table.stock));
        (bow(there, seat.to_body(at), way), REACHES)
    }

    /// Whoever is dealt cards takes them up in the end.
    fn takes_up(&self, table: &CardTable, seat: &Seat, rest: Hands, time: f32) -> Hands {
        if table.game == CardGame::Blackjack {
            return rest;
        }
        let up = self.since - taken_up(table);
        let share = smoothstep(TAKES_UP_S * 0.3, TAKES_UP_S * 0.9, up);
        Hands {
            outer: blend(in_lap(-seat.inner), holds(-seat.inner, time), share),
            ..rest
        }
    }

    /// Gathers, shuffles, deals and puts the rest down.
    fn deals_out(&self, table: &CardTable, seat: &Seat, rest: Hands, time: f32) -> Hands {
        let inner = seat.inner;
        let shuffled = shuffled_at(table);
        let up = self.since - taken_up(table);
        let pack = |x: f32| super::in_pack().transform_point3(vec3(x, 0.0, 0.0));
        // Both hands at the edges of the halves.
        let share = self.riffle();
        let (_, open, _) = riffled(0, share.min(0.3));
        let open = open * (1.0 - smoothstep(0.7, 0.95, share));
        let wide = OPENS * open;
        let riffles = Hands {
            inner: grasps(inner, pack(inner * wide)),
            outer: grasps(-inner, pack(-inner * wide)),
            lean: 0.12,
        };
        if self.since < GATHERS_S {
            // It fetches the pack from the tray.
            let begins = GATHERS_S * 0.35;
            let way = smoothstep(begins, GATHERS_S, self.since);
            let there = stock(table).map_or(in_tray(-1.0, 0.0), |stock| stock.place);
            let fetches = Hands {
                inner: reaches(inner, seat.to_body(there)),
                outer: riffles.outer,
                lean: REACHES,
            };
            return fetches.towards(riffles, way);
        }
        if self.since < shuffled {
            return riffles;
        }
        // The outer hand has the pack, the inner one throws the cards.
        let deck = self.deck(seat, shuffled).translation.into();
        let mut dealing = Hands {
            inner: flicks(inner, deck),
            outer: carries(-inner, deck),
            lean: 0.12,
        };
        for (index, at) in table.seats.iter().enumerate() {
            for card in 0..at.cards {
                let since = self.since - dealt_at(table, index, card);
                let half = super::DEALS_EACH_S * 0.5;
                if since.abs() < half {
                    let to = on_table(at.who, seat.side(at.who), 0, 1.0);
                    let way = (seat.to_body(to) - deck).normalize_or(Vec3::Z);
                    let out = (since / half * std::f32::consts::FRAC_PI_2).cos().powi(2);
                    dealing.inner.0 += way * 0.045 * out;
                }
            }
        }
        let begins = smoothstep(shuffled, shuffled + 0.1, self.since);
        let dealing = riffles.towards(dealing, begins);
        if up <= 0.0 {
            return dealing;
        }
        // Puts the pack down and turns the first card over.
        let ends = settles(table);
        let down = smoothstep(0.0, DOWN_S, up);
        let over = smoothstep(DOWN_S, DOWN_S + 0.35, up);
        let there = seat.to_body(on_stock(table.stock));
        let there = if table.top.is_some() {
            bow(there, seat.to_body(in_tray(1.0, 0.0)), over)
        } else {
            there
        };
        let back = smoothstep(ends - 0.05, ends + RETURNS_S, self.since);
        let puts = dealing.inner.0.lerp(reaches(inner, there).0, down);
        let taken = self.takes_up(table, seat, rest, time);
        let taken = blend(dealing.outer, taken.outer, smoothstep(0.1, TAKES_UP_S, up));
        Hands {
            inner: blend(
                (puts, blend(dealing.inner, reaches(inner, there), down).1),
                rest.inner,
                back,
            ),
            outer: taken,
            lean: 0.12 + (REACHES - 0.12) * down + (SITS - REACHES) * back,
        }
    }
}

impl Seat {
    /// The middle of something on the table, in the space of the body.
    fn to_body(&self, place: Affine3A) -> Vec3 {
        (self.body.inverse() * place).translation.into()
    }
}

/// The last card in its own hand.
fn in_hand(cards: &Cards, seat: &Seat) -> Vec3 {
    let count = cards.held(seat.me).clamp(1, MOST_HELD);
    seat.to_body(seat.held(seat.me, count - 1, count.into()))
}

fn bow(from: Vec3, to: Vec3, way: f32) -> Vec3 {
    from.lerp(to, way) + Vec3::Y * 0.12 * way * (1.0 - way)
}

/// Holds up its cards.
pub(in super::super) fn holds(outer: f32, time: f32) -> Hand {
    let breath = 0.004 * (time * 1.1).sin();
    let grip = Grip {
        fingers: vec3(-0.25 * outer, 1.0, 0.1).normalize(),
        palm: vec3(-0.35 * outer, 0.0, -1.0).normalize(),
        weight: 1.0,
        curl: 0.45,
    };
    let at = fan(outer) + vec3(outer * 0.016, -0.075 + breath, 0.012);
    (at, grip)
}

/// The finger tips on something at `at`.
fn reaches(side: f32, at: Vec3) -> Hand {
    let grip = Grip {
        fingers: vec3(-0.2 * side, -0.4, 1.0).normalize(),
        palm: Vec3::NEG_Y,
        weight: 1.0,
        curl: 0.3,
    };
    (at + vec3(0.025 * side, 0.05, -0.075), grip)
}

/// Half of the pack between the fingers and the thumb.
fn grasps(side: f32, at: Vec3) -> Hand {
    let grip = Grip {
        fingers: vec3(-0.55 * side, 0.1, 0.8).normalize(),
        palm: vec3(-0.9 * side, 0.35, 0.3).normalize(),
        weight: 1.0,
        curl: 0.4,
    };
    (at + vec3(0.062 * side, -0.02, -0.05), grip)
}

/// The whole pack on the palm.
fn carries(side: f32, at: Vec3) -> Hand {
    let grip = Grip {
        fingers: vec3(-0.5 * side, 0.1, 0.85).normalize(),
        palm: vec3(-0.3 * side, 1.0, 0.1).normalize(),
        weight: 1.0,
        curl: 0.4,
    };
    (at + vec3(0.045 * side, -0.04, -0.055), grip)
}

/// About to push the upper card away.
fn flicks(side: f32, at: Vec3) -> Hand {
    let grip = Grip {
        fingers: vec3(-0.55 * side, -0.2, 0.85).normalize(),
        palm: vec3(-0.2 * side, -1.0, 0.0).normalize(),
        weight: 1.0,
        curl: 0.25,
    };
    (at + vec3(0.06 * side, 0.045, -0.045), grip)
}

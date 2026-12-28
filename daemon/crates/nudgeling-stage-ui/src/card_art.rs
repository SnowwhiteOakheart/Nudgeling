//! What is on the playing cards. The signs are made of convex pieces, once for
//! the panel of the user and for the small cards on the table of the figure.

use std::f32::consts::{PI, TAU};

use egui::epaint::Shape;
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2,
    vec2,
};
use nudgeling_protocol::{Card, CardWish, Paint, Rank, Suit, UiLanguage};

/// Paper of the cards.
pub const PAPER: Color32 = Color32::from_rgb(0xfb, 0xf6, 0xea);
/// Black suits, and the cards that wish for a color.
pub const DARK: Color32 = Color32::from_rgb(0x2b, 0x27, 0x3d);
/// Their backs.
pub const BACK: Color32 = Color32::from_rgb(0x5a, 0x46, 0xb4);
const BACK_LIGHT: Color32 = Color32::from_rgb(0xb7, 0xa8, 0xff);
const RED: Color32 = Color32::from_rgb(0xd5, 0x2f, 0x4a);

/// A sign on a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mark {
    /// Of a French card.
    Suit(Suit),
    /// The sign that goes with a color.
    Paint(Paint),
    /// Somebody misses a turn.
    Skip,
    /// The other way round.
    Reverse,
    /// So many cards to draw, as little cards.
    Draws(u8),
}

/// Color of a [`Paint`].
#[must_use]
pub const fn paint_color(paint: Paint) -> Color32 {
    match paint {
        Paint::Yellow => Color32::from_rgb(0xe9, 0xa8, 0x1e),
        Paint::Green => Color32::from_rgb(0x2f, 0x9d, 0x62),
        Paint::Blue => Color32::from_rgb(0x2f, 0x7f, 0xd0),
        Paint::Red => Color32::from_rgb(0xd9, 0x45, 0x3f),
    }
}

/// Color of a [`Suit`].
#[must_use]
pub const fn suit_color(suit: Suit) -> Color32 {
    match suit {
        Suit::Hearts | Suit::Diamonds => RED,
        Suit::Clubs | Suit::Spades => DARK,
    }
}

/// The paint of a card, if it has one.
#[must_use]
pub const fn paint_of(card: Card) -> Option<Paint> {
    match card {
        Card::Number { paint, .. }
        | Card::Skip { paint }
        | Card::Reverse { paint }
        | Card::DrawTwo { paint } => Some(paint),
        Card::Suited { .. } | Card::Wild | Card::WildFour => None,
    }
}

/// The large sign in the middle of a card; the ones that wish have four fields
/// in all colors instead.
#[must_use]
pub const fn mark_of(card: Card) -> Option<Mark> {
    Some(match card {
        Card::Suited { suit, .. } => Mark::Suit(suit),
        Card::Number { paint, .. } => Mark::Paint(paint),
        Card::Skip { .. } => Mark::Skip,
        Card::Reverse { .. } => Mark::Reverse,
        Card::DrawTwo { .. } => Mark::Draws(2),
        Card::WildFour => Mark::Draws(4),
        Card::Wild => return None,
    })
}

/// Convex pieces of a sign, each against the clock, within -0.5..=0.5 with y
/// upwards. They overlap.
#[must_use]
pub fn pieces(mark: Mark) -> Vec<Vec<Vec2>> {
    let heart = || {
        [-1.0_f32, 1.0].map(|side| {
            let mut points = disc(vec2(side * 0.225, 0.17), 0.245, 20);
            points.push(vec2(0.0, -0.47));
            hull(points)
        })
    };
    let stem = || vec![vec2(-0.15, -0.5), vec2(0.15, -0.5), vec2(0.0, 0.05)];
    match mark {
        Mark::Suit(Suit::Diamonds) => vec![vec![
            vec2(0.0, -0.5),
            vec2(0.36, 0.0),
            vec2(0.0, 0.5),
            vec2(-0.36, 0.0),
        ]],
        Mark::Suit(Suit::Hearts) => heart().to_vec(),
        Mark::Suit(Suit::Spades) => {
            let mut all: Vec<_> = heart()
                .into_iter()
                .map(|piece| {
                    // Upside down is a turn: it stays against the clock.
                    piece.into_iter().map(|p| -p + vec2(0.0, 0.03)).collect()
                })
                .collect();
            all.push(stem());
            all
        }
        Mark::Suit(Suit::Clubs) => vec![
            disc(vec2(0.0, 0.25), 0.22, 20),
            disc(vec2(-0.235, -0.08), 0.22, 20),
            disc(vec2(0.235, -0.08), 0.22, 20),
            disc(vec2(0.0, 0.02), 0.13, 12),
            stem(),
        ],
        Mark::Paint(Paint::Yellow) => {
            let mut all = vec![disc(Vec2::ZERO, 0.27, 24)];
            for i in 0..8_u8 {
                let a = f32::from(i) * TAU / 8.0;
                all.push(vec![
                    Vec2::angled(a - 0.24) * 0.32,
                    Vec2::angled(a) * 0.5,
                    Vec2::angled(a + 0.24) * 0.32,
                ]);
            }
            all
        }
        Mark::Paint(Paint::Green) => {
            // Two arcs, leaning to the right, and a stalk.
            let way = Vec2::angled(PI * 0.28);
            let across = way.rot90();
            let bow = |side: f32, i: u8| {
                let t = f32::from(i) / 12.0;
                let along = if side > 0.0 { 0.5 - t } else { t - 0.5 };
                way * (along * 0.92 + 0.04) + across * side * 0.25 * (1.0 - 4.0 * along * along)
            };
            let leaf = (0..12)
                .map(|i| bow(1.0, i))
                .chain((0..12).map(|i| bow(-1.0, i)))
                .collect();
            let end = way * -0.56;
            vec![
                hull(leaf),
                hull(vec![
                    end - across * 0.035,
                    end + across * 0.035,
                    way * -0.3 + across * 0.035,
                    way * -0.3 - across * 0.035,
                ]),
            ]
        }
        Mark::Paint(Paint::Blue) => {
            let mut points = disc(vec2(0.0, -0.17), 0.32, 28);
            points.push(vec2(0.0, 0.5));
            vec![hull(points)]
        }
        Mark::Paint(Paint::Red) => [
            (vec2(0.0, -0.19), 0.3, vec2(0.05, 0.5)),
            (vec2(-0.13, -0.2), 0.23, vec2(-0.3, 0.24)),
            (vec2(0.15, -0.2), 0.21, vec2(0.34, 0.16)),
        ]
        .into_iter()
        .map(|(at, r, tip)| {
            let mut points = disc(at, r, 24);
            points.push(tip);
            hull(points)
        })
        .collect(),
        Mark::Skip => {
            let mut all: Vec<_> = (0..24_u8)
                .map(|i| {
                    let [a, b] = [i, i + 1].map(|i| Vec2::angled(f32::from(i) * TAU / 24.0));
                    vec![a * 0.34, a * 0.47, b * 0.47, b * 0.34]
                })
                .collect();
            let way = Vec2::angled(PI / 4.0);
            all.push(bar(way * -0.4, way * 0.4, 0.13));
            all
        }
        Mark::Reverse => {
            let mut all = Vec::new();
            for side in [-1.0, 1.0] {
                let at = |x: f32, y: f32| vec2(x, y) * side;
                all.push(hull(vec![
                    at(0.12, -0.42),
                    at(0.26, -0.42),
                    at(0.26, 0.15),
                    at(0.12, 0.15),
                ]));
                all.push(hull(vec![at(0.0, 0.12), at(0.38, 0.12), at(0.19, 0.46)]));
            }
            all
        }
        Mark::Draws(count) => {
            let count = count.clamp(1, 6);
            let step = 0.36 / f32::from(count).max(2.0);
            (0..count)
                .map(|i| {
                    let x = step * (f32::from(i) - f32::from(count - 1) * 0.5) * 1.5;
                    let (w, h) = (step * 0.6, 0.3);
                    // Leaning cards with a gap between them.
                    hull(vec![
                        vec2(x - w - 0.06, -h),
                        vec2(x + w - 0.06, -h),
                        vec2(x + w + 0.06, h),
                        vec2(x - w + 0.06, h),
                    ])
                })
                .collect()
        }
    }
}

fn disc(at: Vec2, r: f32, points: u8) -> Vec<Vec2> {
    (0..points)
        .map(|i| at + Vec2::angled(TAU * f32::from(i) / f32::from(points)) * r)
        .collect()
}

fn bar(from: Vec2, to: Vec2, wide: f32) -> Vec<Vec2> {
    let side = (to - from).normalized().rot90() * wide * 0.5;
    hull(vec![from - side, from + side, to + side, to - side])
}

/// The smallest convex outline around `points`, against the clock.
fn hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for p in points {
            while let [.., a, b] = out[..] {
                let (u, v) = (b - a, p - b);
                if u.x * v.y - u.y * v.x > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut around = half(&mut points.iter().copied());
    around.extend(half(&mut points.iter().rev().copied()));
    around
}

/// Paints a sign, `size` from edge to edge.
pub(crate) fn mark(p: &Painter, at: Pos2, size: f32, mark: Mark, color: Color32) {
    for piece in pieces(mark) {
        let points = (piece.into_iter())
            .map(|v| at + vec2(v.x, -v.y) * size)
            .collect();
        p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

/// The letter or number of a rank.
const fn letter(rank: Rank, language: UiLanguage) -> &'static str {
    match rank {
        Rank::Two => "2",
        Rank::Three => "3",
        Rank::Four => "4",
        Rank::Five => "5",
        Rank::Six => "6",
        Rank::Seven => "7",
        Rank::Eight => "8",
        Rank::Nine => "9",
        Rank::Ten => "10",
        Rank::Jack => language.pick("B", "J"),
        Rank::Queen => language.pick("D", "Q"),
        Rank::King => "K",
        Rank::Ace => "A",
    }
}

/// What a suit is called.
pub(crate) const fn suit_name(suit: Suit, language: UiLanguage) -> &'static str {
    match suit {
        Suit::Clubs => language.pick("Kreuz", "Clubs"),
        Suit::Spades => language.pick("Pik", "Spades"),
        Suit::Hearts => language.pick("Herz", "Hearts"),
        Suit::Diamonds => language.pick("Karo", "Diamonds"),
    }
}

/// What a color is called.
pub(crate) const fn paint_name(paint: Paint, language: UiLanguage) -> &'static str {
    match paint {
        Paint::Yellow => language.pick("Gelb", "Yellow"),
        Paint::Green => language.pick("Grün", "Green"),
        Paint::Blue => language.pick("Blau", "Blue"),
        Paint::Red => language.pick("Rot", "Red"),
    }
}

/// What a wish is called.
pub(crate) const fn wish_name(wish: CardWish, language: UiLanguage) -> &'static str {
    match wish {
        CardWish::Suit { suit } => suit_name(suit, language),
        CardWish::Paint { paint } => paint_name(paint, language),
    }
}

/// What a card is called, for screen readers.
pub(crate) fn name(card: Card, language: UiLanguage) -> String {
    match card {
        Card::Suited { suit, rank } => {
            let rank = match rank {
                Rank::Jack => language.pick("Bube", "Jack"),
                Rank::Queen => language.pick("Dame", "Queen"),
                Rank::King => language.pick("König", "King"),
                Rank::Ace => language.pick("Ass", "Ace"),
                other => letter(other, language),
            };
            format!("{} {rank}", suit_name(suit, language))
        }
        Card::Number { paint, number } => format!("{} {number}", paint_name(paint, language)),
        Card::Skip { paint } => {
            let what = language.pick("Aussetzen", "Skip");
            format!("{} {what}", paint_name(paint, language))
        }
        Card::Reverse { paint } => {
            let what = language.pick("Richtungswechsel", "Reverse");
            format!("{} {what}", paint_name(paint, language))
        }
        Card::DrawTwo { paint } => {
            let what = language.pick("Zwei ziehen", "Draw two");
            format!("{} {what}", paint_name(paint, language))
        }
        Card::Wild => language.pick("Farbwahl", "Any color").to_owned(),
        Card::WildFour => language
            .pick("Farbwahl, vier ziehen", "Any color, draw four")
            .to_owned(),
    }
}

/// Paints a card. `faint` from 0 to 1: it cannot be played.
pub(crate) fn card(p: &Painter, rect: Rect, card: Card, language: UiLanguage, faint: f32) {
    let unit = rect.width();
    let round = corner(unit);
    let tone = |color: Color32| color.lerp_to_gamma(crate::style::CARD, faint);
    let text = |at: Pos2, align: Align2, words: &str, size: f32, color: Color32| {
        p.text(at, align, words, FontId::proportional(size), tone(color));
    };
    let near = rect.min + vec2(unit * 0.18, unit * 0.2);
    let far = rect.max - vec2(unit * 0.18, unit * 0.2);
    let middle = rect.center();
    match card {
        Card::Suited { suit, rank } => {
            let color = suit_color(suit);
            p.rect_filled(rect, round, tone(PAPER));
            let words = letter(rank, language);
            text(near, Align2::CENTER_CENTER, words, unit * 0.31, color);
            let small = near + vec2(0.0, unit * 0.27);
            mark(p, small, unit * 0.2, Mark::Suit(suit), tone(color));
            if matches!(rank, Rank::Jack | Rank::Queen | Rank::King) {
                // A small portrait frame with a crown over the letter.
                let frame = Rect::from_center_size(
                    middle + vec2(unit * 0.1, unit * 0.08),
                    vec2(unit * 0.56, unit * 0.86),
                );
                p.rect_filled(frame, corner(unit * 0.8), tone(color.gamma_multiply(0.13)));
                let pen = Stroke::new(unit * 0.02, tone(color));
                p.rect_stroke(frame, corner(unit * 0.8), pen, StrokeKind::Inside);
                crown(p, frame.center() - vec2(0.0, unit * 0.22), unit, tone(GOLD));
                let at = frame.center() + vec2(0.0, unit * 0.08);
                mark(p, at, unit * 0.36, Mark::Suit(suit), tone(color));
            } else {
                let at = middle + vec2(unit * 0.1, unit * 0.1);
                mark(p, at, unit * 0.58, Mark::Suit(suit), tone(color));
            }
        }
        Card::Wild | Card::WildFour => {
            p.rect_filled(rect, round, tone(PAPER));
            p.rect_filled(rect.shrink(unit * 0.05), corner(unit * 0.8), tone(DARK));
            let four = card == Card::WildFour;
            fields(p, middle, unit * 0.68, &tone);
            if four {
                p.circle_filled(middle, unit * 0.23, tone(DARK));
                text(middle, Align2::CENTER_CENTER, "+4", unit * 0.29, PAPER);
                text(near, Align2::CENTER_CENTER, "+4", unit * 0.2, PAPER);
            }
        }
        Card::Number { .. } | Card::Skip { .. } | Card::Reverse { .. } | Card::DrawTwo { .. } => {
            let Some(paint) = paint_of(card) else {
                return;
            };
            let color = paint_color(paint);
            p.rect_filled(rect, round, tone(color));
            for at in [near, far] {
                mark(p, at, unit * 0.23, Mark::Paint(paint), tone(PAPER));
            }
            p.circle_filled(middle, unit * 0.36, tone(PAPER));
            // Dark enough on the paper, also the yellow.
            let ink = color.lerp_to_gamma(DARK, 0.35);
            match card {
                Card::Number { number, .. } => {
                    let words = number.to_string();
                    text(middle, Align2::CENTER_CENTER, &words, unit * 0.56, ink);
                }
                Card::DrawTwo { .. } => {
                    text(middle, Align2::CENTER_CENTER, "+2", unit * 0.42, ink);
                }
                _ => {
                    if let Some(sign) = mark_of(card) {
                        mark(p, middle, unit * 0.48, sign, tone(ink));
                    }
                }
            }
        }
    }
    let edge = Color32::from_black_alpha(70);
    p.rect_stroke(rect, round, Stroke::new(1.0, edge), StrokeKind::Inside);
}

const GOLD: Color32 = Color32::from_rgb(0xe2, 0xa8, 0x32);

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn corner(unit: f32) -> CornerRadius {
    CornerRadius::same((unit * 0.13).clamp(1.0, 40.0) as u8)
}

fn crown(p: &Painter, c: Pos2, unit: f32, color: Color32) {
    let at = |x: f32, y: f32| pos2(c.x + x * unit, c.y + y * unit);
    for x in [-0.12, 0.0, 0.12] {
        let points = vec![at(x - 0.07, 0.06), at(x, -0.09), at(x + 0.07, 0.06)];
        p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

/// Four fields with all colors and their signs.
fn fields(p: &Painter, c: Pos2, size: f32, tone: &dyn Fn(Color32) -> Color32) {
    for (paint, (x, y)) in
        Paint::ALL
            .into_iter()
            .zip([(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)])
    {
        let at = c + vec2(x, y) * size * 0.26;
        let rect = Rect::from_center_size(at, Vec2::splat(size * 0.48));
        p.rect_filled(rect, corner(size), tone(paint_color(paint)));
        mark(p, at, size * 0.3, Mark::Paint(paint), tone(PAPER));
    }
}

/// Paints the back of a card.
pub(crate) fn back(p: &Painter, rect: Rect) {
    let unit = rect.width();
    p.rect_filled(rect, corner(unit), PAPER);
    let inner = rect.shrink(unit * 0.07);
    p.rect_filled(inner, corner(unit * 0.8), BACK);
    let at = inner.center();
    p.circle_stroke(at, unit * 0.26, Stroke::new(unit * 0.03, BACK_LIGHT));
    mark(p, at, unit * 0.32, Mark::Suit(Suit::Hearts), BACK_LIGHT);
    let edge = Stroke::new(1.0, Color32::from_black_alpha(70));
    p.rect_stroke(rect, corner(unit), edge, StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_is_made_of_convex_pieces() {
        let marks = (Suit::ALL.map(Mark::Suit).into_iter())
            .chain(Paint::ALL.map(Mark::Paint))
            .chain([Mark::Skip, Mark::Reverse, Mark::Draws(2), Mark::Draws(4)]);
        for mark in marks {
            let all = pieces(mark);
            assert!(!all.is_empty());
            for piece in all {
                let n = piece.len();
                assert!(n >= 3, "{mark:?}");
                for i in 0..n {
                    let [a, b, c] = [i, i + 1, i + 2].map(|i| piece[i % n]);
                    let (u, v) = (b - a, c - b);
                    assert!(u.x * v.y - u.y * v.x > -1e-5, "{mark:?} {piece:?}");
                    assert!(a.x.abs() < 0.56 && a.y.abs() < 0.56, "{mark:?} {a:?}");
                }
            }
        }
    }

    #[test]
    fn no_two_cards_have_the_same_name() {
        let mut names = std::collections::HashSet::new();
        for language in [UiLanguage::De, UiLanguage::En] {
            names.clear();
            for suit in Suit::ALL {
                for rank in Rank::ALL {
                    assert!(names.insert(name(Card::Suited { suit, rank }, language)));
                }
            }
            for paint in Paint::ALL {
                for card in [
                    Card::Number { paint, number: 7 },
                    Card::Skip { paint },
                    Card::Reverse { paint },
                    Card::DrawTwo { paint },
                ] {
                    assert!(names.insert(name(card, language)));
                }
            }
            assert!(names.insert(name(Card::Wild, language)));
            assert!(names.insert(name(Card::WildFour, language)));
        }
    }
}

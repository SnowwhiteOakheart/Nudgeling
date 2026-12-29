//! What is on the playing cards. The signs are made of convex pieces. The panel
//! of the user paints the cards, and [`flat`] turns the same painting into
//! triangles for the small cards on the table of the figure.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

use egui::epaint::{Shape, TessellationOptions, Tessellator, TextShape};
use egui::{
    Align2, Color32, Context, CornerRadius, FontId, LayerId, Mesh, Painter, Pos2, RawInput, Rect,
    Stroke, StrokeKind, Vec2, vec2,
};
use nudgeling_protocol::{Card, CardWish, Paint, Rank, Suit, UiLanguage};

/// Paper of the cards.
pub const PAPER: Color32 = Color32::from_rgb(0xfb, 0xf6, 0xea);
/// Black suits, and the cards that wish for a color.
pub const DARK: Color32 = Color32::from_rgb(0x2b, 0x27, 0x3d);
/// Their backs.
pub const BACK: Color32 = Color32::from_rgb(0x48, 0x37, 0x99);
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
    /// A number or a letter that stands on a card, without a font.
    Letter(char),
}

/// Everything there is a [`Mark::Letter`] for.
#[cfg(test)]
const LETTERS: &str = "0123456789+ABDJKQ";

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
        Mark::Letter(letter) => (strokes(letter).iter())
            .flat_map(|line| pen(line))
            .collect(),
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

/// The lines of a number or a letter.
fn strokes(letter: char) -> Vec<Vec<Vec2>> {
    let line = |points: &[(f32, f32)]| points.iter().map(|&(x, y)| vec2(x, y)).collect();
    // Part of an ellipse, from one angle to another in degrees.
    let bow = |(x, y): (f32, f32), (w, h): (f32, f32), from: f32, to: f32| -> Vec<Vec2> {
        (0..=12_u8)
            .map(|i| {
                let a = (from + (to - from) * f32::from(i) / 12.0).to_radians();
                vec2(x + w * a.cos(), y + h * a.sin())
            })
            .collect()
    };
    let round = |at, size| bow(at, size, 0.0, 360.0);
    let six = || {
        vec![
            round((0.0, -0.15), (0.22, 0.22)),
            line(&[(0.13, 0.37), (-0.08, 0.17), (-0.2, -0.06)]),
        ]
    };
    match letter {
        '0' => vec![round((0.0, 0.0), (0.22, 0.37))],
        '1' => vec![line(&[(-0.16, 0.21), (0.04, 0.37), (0.04, -0.37)])],
        '2' => vec![
            [
                bow((0.0, 0.16), (0.21, 0.21), 165.0, -35.0),
                line(&[(-0.22, -0.37), (0.23, -0.37)]),
            ]
            .concat(),
        ],
        '3' => vec![
            bow((0.0, 0.19), (0.19, 0.18), 150.0, -90.0),
            bow((0.0, -0.18), (0.22, 0.19), 90.0, -150.0),
        ],
        '4' => vec![line(&[
            (0.09, -0.37),
            (0.09, 0.37),
            (-0.24, -0.14),
            (0.25, -0.14),
        ])],
        '5' => vec![
            [
                line(&[(0.2, 0.37), (-0.16, 0.37), (-0.18, 0.05)]),
                bow((0.0, -0.14), (0.22, 0.23), 125.0, -145.0),
            ]
            .concat(),
        ],
        '6' => six(),
        '7' => vec![line(&[(-0.22, 0.37), (0.22, 0.37), (-0.06, -0.37)])],
        '8' => vec![
            round((0.0, 0.19), (0.18, 0.18)),
            round((0.0, -0.18), (0.22, 0.19)),
        ],
        '9' => (six().into_iter())
            .map(|points| points.into_iter().map(|p| -p).collect())
            .collect(),
        '+' => vec![
            line(&[(-0.24, 0.0), (0.24, 0.0)]),
            line(&[(0.0, -0.24), (0.0, 0.24)]),
        ],
        'A' => vec![
            line(&[(-0.25, -0.37), (0.0, 0.37), (0.25, -0.37)]),
            line(&[(-0.16, -0.13), (0.16, -0.13)]),
        ],
        'B' => vec![
            [
                line(&[(-0.19, 0.01), (-0.19, 0.37)]),
                bow((0.0, 0.19), (0.18, 0.18), 90.0, -90.0),
                line(&[(-0.19, 0.01)]),
            ]
            .concat(),
            [
                line(&[(-0.19, 0.01)]),
                bow((0.0, -0.18), (0.21, 0.19), 90.0, -90.0),
                line(&[(-0.19, -0.37), (-0.19, 0.01)]),
            ]
            .concat(),
        ],
        'D' => vec![
            [
                line(&[(-0.2, 0.37), (-0.2, -0.37)]),
                bow((-0.02, 0.0), (0.24, 0.37), -90.0, 90.0),
                line(&[(-0.2, 0.37)]),
            ]
            .concat(),
        ],
        'J' => vec![
            [
                line(&[(0.15, 0.37)]),
                bow((-0.03, -0.17), (0.18, 0.2), 0.0, -160.0),
            ]
            .concat(),
        ],
        'K' => vec![
            line(&[(-0.19, 0.37), (-0.19, -0.37)]),
            line(&[(0.21, 0.37), (-0.18, -0.04)]),
            line(&[(-0.04, 0.1), (0.23, -0.37)]),
        ],
        'Q' => vec![
            round((0.0, 0.0), (0.24, 0.37)),
            line(&[(0.06, -0.18), (0.25, -0.4)]),
        ],
        _ => Vec::new(),
    }
}

/// A line with round ends and corners.
fn pen(line: &[Vec2]) -> Vec<Vec<Vec2>> {
    const WIDE: f32 = 0.135;
    let joints = line.iter().map(|&at| disc(at, WIDE * 0.5, 10));
    let bars = (line.windows(2))
        .filter(|w| (w[1] - w[0]).length() > 1e-4)
        .map(|w| bar(w[0], w[1], WIDE));
    joints.chain(bars).collect()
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
        Rank::Jack => language.pick("B", "J", "J"),
        Rank::Queen => language.pick("D", "Q", "Q"),
        Rank::King => "K",
        Rank::Ace => "A",
    }
}

/// What a suit is called.
pub(crate) const fn suit_name(suit: Suit, language: UiLanguage) -> &'static str {
    match suit {
        Suit::Clubs => language.pick("Kreuz", "Clubs", "梅花"),
        Suit::Spades => language.pick("Pik", "Spades", "黑桃"),
        Suit::Hearts => language.pick("Herz", "Hearts", "红桃"),
        Suit::Diamonds => language.pick("Karo", "Diamonds", "方块"),
    }
}

/// What a color is called.
pub(crate) const fn paint_name(paint: Paint, language: UiLanguage) -> &'static str {
    match paint {
        Paint::Yellow => language.pick("Gelb", "Yellow", "黄色"),
        Paint::Green => language.pick("Grün", "Green", "绿色"),
        Paint::Blue => language.pick("Blau", "Blue", "蓝色"),
        Paint::Red => language.pick("Rot", "Red", "红色"),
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
                Rank::Jack => language.pick("Bube", "Jack", "J"),
                Rank::Queen => language.pick("Dame", "Queen", "Q"),
                Rank::King => language.pick("König", "King", "K"),
                Rank::Ace => language.pick("Ass", "Ace", "A"),
                other => letter(other, language),
            };
            format!("{} {rank}", suit_name(suit, language))
        }
        Card::Number { paint, number } => format!("{} {number}", paint_name(paint, language)),
        Card::Skip { paint } => {
            let what = language.pick("Aussetzen", "Skip", "跳过");
            format!("{} {what}", paint_name(paint, language))
        }
        Card::Reverse { paint } => {
            let what = language.pick("Richtungswechsel", "Reverse", "反转");
            format!("{} {what}", paint_name(paint, language))
        }
        Card::DrawTwo { paint } => {
            let what = language.pick("Zwei ziehen", "Draw two", "摸两张");
            format!("{} {what}", paint_name(paint, language))
        }
        Card::Wild => language
            .pick("Farbwahl", "Any color", "任选颜色")
            .to_owned(),
        Card::WildFour => language
            .pick(
                "Farbwahl, vier ziehen",
                "Any color, draw four",
                "任选颜色，摸四张",
            )
            .to_owned(),
    }
}

/// Paints a card. `faint` from 0 to 1: it cannot be played.
pub(crate) fn card(p: &Painter, rect: Rect, card: Card, language: UiLanguage, faint: f32) {
    let unit = rect.width();
    let round = corner(unit);
    let middle = rect.center();
    let tone = |color: Color32| color.lerp_to_gamma(crate::style::CARD, faint);
    let text = |at: Pos2, words: &str, size: f32, color: Color32| {
        p.text(
            at,
            Align2::CENTER_CENTER,
            words,
            FontId::proportional(unit * size),
            tone(color),
        );
    };
    let corners = [
        rect.min + vec2(0.17, 0.19) * unit,
        rect.max - vec2(0.17, 0.19) * unit,
    ];
    p.rect_filled(rect, round, tone(PAPER));
    let inner = rect.shrink(unit * 0.05);
    let ring = |radius, color| {
        p.circle_stroke(
            middle,
            unit * radius,
            Stroke::new(unit * 0.018, tone(color)),
        );
    };
    match card {
        Card::Suited { suit, rank } => {
            let color = suit_color(suit);
            for (at, side) in corners.into_iter().zip([1.0, -1.0]) {
                text(
                    at,
                    letter(rank, language),
                    if rank == Rank::Ten { 0.235 } else { 0.29 },
                    color,
                );
                mark(
                    p,
                    at + vec2(0.0, side * unit * 0.22),
                    unit * 0.17 * side,
                    Mark::Suit(suit),
                    tone(color),
                );
            }
            match rank {
                Rank::Jack | Rank::Queen | Rank::King => {
                    portrait(p, middle, unit, rank, suit, &tone)
                }
                Rank::Ace => {
                    ring(0.32, GOLD);
                    for side in [-1.0, 1.0] {
                        sparkle(
                            p,
                            middle + vec2(0.0, side * unit * 0.42),
                            unit * 0.075,
                            tone(GOLD),
                        );
                    }
                    mark(p, middle, unit * 0.49, Mark::Suit(suit), tone(color));
                }
                _ => pips(rank, |x, y| {
                    let size = match rank {
                        Rank::Two | Rank::Three => 0.26,
                        Rank::Nine | Rank::Ten => 0.146,
                        _ => 0.17,
                    };
                    mark(
                        p,
                        middle + vec2(x, y) * unit,
                        unit * size * if y > 0.0 { -1.0 } else { 1.0 },
                        Mark::Suit(suit),
                        tone(color),
                    );
                }),
            }
        }
        Card::Wild | Card::WildFour => {
            p.rect_filled(inner, corner(unit * 0.8), tone(DARK));
            fields(p, middle, unit * 0.76, &tone);
            if card == Card::Wild {
                fields(p, corners[0] + vec2(0.04, 0.02) * unit, unit * 0.20, &tone);
            }
            if card == Card::WildFour {
                p.circle_filled(middle, unit * 0.238, tone(DARK));
                ring(0.23, GOLD);
                text(middle, "+4", 0.30, PAPER);
                for at in corners {
                    text(at + (middle - at) * 0.08, "+4", 0.22, PAPER);
                }
            }
            for y in [-0.52, 0.52] {
                sparkle(p, middle + vec2(0.0, y) * unit, unit * 0.075, tone(GOLD));
            }
        }
        Card::Number { paint, .. }
        | Card::Skip { paint }
        | Card::Reverse { paint }
        | Card::DrawTwo { paint } => {
            let color = paint_color(paint);
            let ink = color.lerp_to_gamma(DARK, 0.42);
            p.rect_filled(inner, corner(unit * 0.8), tone(ink));
            p.rect_filled(inner.shrink(unit * 0.023), corner(unit * 0.65), tone(color));
            let index = rect.min + vec2(0.21, 0.205) * unit;
            match card {
                Card::Number { number, .. } => text(index, &number.to_string(), 0.265, PAPER),
                Card::DrawTwo { .. } => text(index, "+2", 0.213, PAPER),
                _ => {
                    if let Some(sign) = mark_of(card) {
                        mark(p, index, unit * 0.20, sign, tone(PAPER));
                    }
                }
            }
            for (at, side) in corners.into_iter().zip([1.0, -1.0]) {
                mark(
                    p,
                    if side > 0.0 {
                        at + vec2(0.008, 0.215) * unit
                    } else {
                        at - vec2(0.045, 0.035) * unit
                    },
                    unit * 0.147,
                    Mark::Paint(paint),
                    tone(PAPER),
                );
                for i in [0.0_f32, 0.12, 0.24] {
                    p.circle_filled(
                        middle + vec2(0.04 + i, -0.49) * unit * side,
                        unit * 0.027,
                        tone(PAPER),
                    );
                }
            }
            p.circle_filled(middle + vec2(0.0, unit * 0.035), unit * 0.37, tone(ink));
            p.circle_filled(middle, unit * 0.37, tone(PAPER));
            ring(0.325, color);
            match card {
                Card::Number { number, .. } => text(middle, &number.to_string(), 0.54, ink),
                Card::DrawTwo { .. } => text(middle, "+2", 0.36, ink),
                _ => {
                    if let Some(sign) = mark_of(card) {
                        mark(p, middle, unit * 0.47, sign, tone(ink));
                    }
                }
            }
        }
    }
    p.rect_stroke(
        rect,
        round,
        Stroke::new(1.0, Color32::from_black_alpha(70)),
        StrokeKind::Inside,
    );
}

/// Coordinates in card widths, with the bottom half turned over by the caller.
fn pips(rank: Rank, mut put: impl FnMut(f32, f32)) {
    let rows: &[f32] = match rank {
        Rank::Four | Rank::Five => &[-0.37, 0.37],
        Rank::Six | Rank::Seven | Rank::Eight => &[-0.42, 0.0, 0.42],
        Rank::Nine | Rank::Ten => &[-0.45, -0.15, 0.15, 0.45],
        Rank::Two | Rank::Three => {
            put(0.0, -0.38);
            put(0.0, 0.38);
            &[]
        }
        _ => &[],
    };
    for &y in rows {
        for x in [-0.127, 0.127] {
            put(x, y);
        }
    }
    match rank {
        Rank::Three | Rank::Five | Rank::Nine => put(0.0, 0.0),
        Rank::Seven => put(0.0, -0.21),
        Rank::Eight | Rank::Ten => {
            let y = if rank == Rank::Eight { 0.21 } else { 0.30 };
            put(0.0, -y);
            put(0.0, y);
        }
        _ => {}
    }
}

/// Gold foil on the court cards and backs.
pub const GOLD: Color32 = Color32::from_rgb(0xf4, 0xbf, 0x52);

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn corner(unit: f32) -> CornerRadius {
    CornerRadius::same((unit * 0.11).clamp(1.0, 40.0) as u8)
}

fn sparkle(p: &Painter, c: Pos2, r: f32, color: Color32) {
    for axis in [Vec2::X, Vec2::Y] {
        let a = axis * r;
        let b = a.rot90() * 0.28;
        p.add(Shape::convex_polygon(
            vec![c - a, c + b, c + a, c - b],
            color,
            Stroke::NONE,
        ));
    }
}

/// A miniature bust with a feathered cap, tiara or crown.
fn portrait(
    p: &Painter,
    c: Pos2,
    u: f32,
    rank: Rank,
    suit: Suit,
    tone: &dyn Fn(Color32) -> Color32,
) {
    let at = |x, y| c + vec2(x, y) * u;
    let dot = |x, y, r: f32, color| {
        p.circle_filled(at(x, y), r * u, tone(color));
    };
    let poly = |points: &[(f32, f32)], color| {
        p.add(Shape::convex_polygon(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            tone(color),
            Stroke::NONE,
        ));
    };
    let robe = suit_color(suit);
    let hair = if rank == Rank::Queen {
        Color32::from_rgb(164, 76, 46)
    } else {
        DARK
    };
    let skin = Color32::from_rgb(255, 207, 160);
    dot(0.0, 0.0, 0.302, GOLD);
    dot(0.0, 0.0, 0.278, robe.lerp_to_gamma(PAPER, 0.76));
    dot(0.0, -0.06, 0.212, hair);
    for s in [-1.0, 1.0] {
        dot(0.154 * s, 0.025, 0.078, hair);
        if rank == Rank::Queen {
            dot(0.172 * s, 0.115, 0.083, hair);
            dot(0.174 * s, 0.067, 0.029, GOLD);
        }
    }
    poly(
        &[
            (-0.23, 0.31),
            (-0.2, 0.19),
            (0.0, 0.1),
            (0.2, 0.19),
            (0.23, 0.31),
            (0.0, 0.425),
        ],
        GOLD,
    );
    poly(
        &[
            (-0.21, 0.30),
            (-0.18, 0.2),
            (0.0, 0.13),
            (0.18, 0.2),
            (0.21, 0.30),
            (0.0, 0.395),
        ],
        robe,
    );
    mark(p, at(0.0, 0.29), u * 0.145, Mark::Suit(suit), tone(PAPER));
    dot(0.0, -0.026, 0.159, skin);
    for x in [-0.067, 0.067] {
        dot(x, -0.025, 0.023, DARK);
    }
    if rank == Rank::King {
        poly(
            &[
                (-0.15, 0.035),
                (0.15, 0.035),
                (0.10, 0.14),
                (0.0, 0.20),
                (-0.10, 0.14),
            ],
            hair,
        );
        dot(0.0, 0.07, 0.033, skin);
    } else {
        dot(0.0, 0.065, 0.028, RED);
        dot(0.0, 0.046, 0.03, skin);
    }
    if rank == Rank::Jack {
        dot(-0.082, -0.215, 0.127, robe);
        poly(
            &[(-0.20, -0.16), (0.13, -0.29), (0.21, -0.15), (-0.15, -0.11)],
            robe,
        );
        poly(
            &[(0.06, -0.17), (0.11, -0.35), (0.21, -0.43), (0.20, -0.29)],
            GOLD,
        );
    } else {
        let peak = if rank == Rank::King { 0.36 } else { 0.29 };
        for s in [-1.0, 1.0] {
            poly(&[(0.16 * s, -0.14), (0.21 * s, -peak), (0.0, -0.16)], GOLD);
        }
        poly(&[(-0.155, -0.15), (0.0, -0.445), (0.155, -0.15)], GOLD);
        dot(0.0, -0.265, 0.044, robe);
    }
    poly(
        &[
            (-0.18, -0.18),
            (0.18, -0.18),
            (0.16, -0.125),
            (-0.16, -0.125),
        ],
        GOLD,
    );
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
    let u = rect.width();
    let c = rect.center();
    p.rect_filled(rect, corner(u), PAPER);
    p.rect_filled(rect.shrink(u * 0.052), corner(u * 0.75), BACK);
    let pen = Stroke::new(u * 0.016, GOLD);
    p.rect_stroke(
        rect.shrink(u * 0.09),
        corner(u * 0.5),
        pen,
        StrokeKind::Inside,
    );
    if u >= 32.0 {
        for s in [-1.0, 1.0] {
            sparkle(p, c + vec2(0.0, s * 0.47) * u, u * 0.095, GOLD);
            for x in [-1.0_f32, 1.0] {
                let at = |a, b| c + vec2(x * a, s * b) * u;
                p.line_segment(
                    [at(0.0, 0.59), at(0.39, 0.0)],
                    Stroke::new(u * 0.012, BACK_LIGHT),
                );
                sparkle(p, at(0.29, 0.51), u * 0.068, PAPER);
                for (a, b) in [(0.16, 0.51), (0.30, 0.32), (0.12, 0.32)] {
                    p.circle_filled(at(a, b), u * 0.019, BACK_LIGHT);
                }
            }
        }
    }
    p.circle_filled(c, u * 0.276, DARK);
    p.circle_stroke(c, u * 0.276, pen);
    p.circle_stroke(c, u * 0.23, Stroke::new(u * 0.012, BACK_LIGHT));
    mark(p, c, u * 0.32, Mark::Suit(Suit::Hearts), GOLD);
    p.rect_stroke(
        rect,
        corner(u),
        Stroke::new(1.0, Color32::from_black_alpha(70)),
        StrokeKind::Inside,
    );
}

/// A card as triangles in many colors, 1 wide and 1 high around the middle, with
/// y upwards.
#[derive(Debug, Clone, Default)]
pub struct Flat {
    /// Corners; the third number is the layer. What lies on something else has a
    /// higher one, from 0 on.
    pub positions: Vec<[f32; 3]>,
    /// sRGB, as many as `positions`.
    pub colors: Vec<[f32; 3]>,
    /// Three for each triangle, against the clock.
    pub indices: Vec<u32>,
}

/// Width and height of the painting that [`flat`] cuts into triangles.
const PAINTED: Vec2 = vec2(100.0, 143.0);

/// Fonts only have a size inside of a context.
static EASEL: LazyLock<Context> = LazyLock::new(Context::default);

/// What [`card`] or, without a `face`, [`back`] paints.
#[must_use]
pub fn flat(face: Option<Card>, language: UiLanguage) -> Flat {
    let rect = Rect::from_min_size(Pos2::ZERO, PAINTED);
    let input = RawInput {
        screen_rect: Some(rect),
        ..RawInput::default()
    };
    let mut painted = EASEL.run_ui(input, |ui| {
        let painter = ui.ctx().layer_painter(LayerId::background());
        match face {
            Some(face) => card(&painter, rect, face, language, 0.0),
            None => back(&painter, rect),
        }
    });
    // Nothing is shown of the font.
    painted.textures_delta.clear();
    let options = TessellationOptions {
        feathering: false,
        coarse_tessellation_culling: false,
        prerasterized_discs: false,
        round_line_segments_to_pixels: false,
        round_rects_to_pixels: false,
        ..TessellationOptions::default()
    };
    let mut cutter = Tessellator::new(1.0, options, [1, 1], Vec::new());
    let mut flat = Flat::default();
    // Where something lies already: its color and its layer.
    let mut below: Vec<(Rect, Color32, u16)> = Vec::new();
    for shape in painted.shapes {
        let mut mesh = Mesh::default();
        match shape.shape {
            Shape::Text(text) => write(&text, &mut mesh),
            shape => cutter.tessellate_shape(shape, &mut mesh),
        }
        let Some(color) = mesh.vertices.first().map(|v| over_paper(v.color)) else {
            continue;
        };
        let area = mesh.calc_bounds();
        let layer = (below.iter())
            .filter(|(other, painted, _)| *painted != color && other.intersects(area))
            .map(|(_, _, layer)| layer + 1)
            .max()
            .unwrap_or(0);
        below.push((area, color, layer));
        flat.add(&mesh, color, layer);
    }
    flat
}

/// A color that lets something through, as it looks on the edge of a card.
fn over_paper(color: Color32) -> Color32 {
    if color.is_opaque() {
        color
    } else {
        PAPER.blend(color)
    }
}

/// Glyphs are pictures; here the same words are written with strokes.
fn write(text: &TextShape, mesh: &mut Mesh) {
    let job = &text.galley.job;
    let Some(format) = job.sections.first().map(|section| &section.format) else {
        return;
    };
    // As high as the capitals of the font.
    let size = format.font_id.size * 0.82;
    let step = size * 0.66;
    let count = job.text.chars().count();
    #[allow(clippy::cast_precision_loss)]
    let first = -0.5 * step * count.saturating_sub(1) as f32;
    let mut at = text.pos + text.galley.rect.center().to_vec2() + vec2(first, 0.0);
    for letter in job.text.chars() {
        for piece in pieces(Mark::Letter(letter)) {
            let from = u32::try_from(mesh.vertices.len()).unwrap_or(0);
            let count = u32::try_from(piece.len()).unwrap_or(0);
            for v in piece {
                mesh.colored_vertex(at + vec2(v.x, -v.y) * size, format.color);
            }
            for i in 1..count.saturating_sub(1) {
                mesh.add_triangle(from, from + i, from + i + 1);
            }
        }
        at.x += step;
    }
}

impl Flat {
    fn add(&mut self, mesh: &Mesh, color: Color32, layer: u16) {
        let from = u32::try_from(self.positions.len()).unwrap_or(0);
        let [r, g, b, _] = color.to_array().map(|v| f32::from(v) / 255.0);
        for v in &mesh.vertices {
            let at = v.pos.to_vec2() / PAINTED;
            self.positions
                .push([at.x - 0.5, 0.5 - at.y, f32::from(layer)]);
            self.colors.push([r, g, b]);
        }
        for corners in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|i| mesh.vertices[i as usize].pos);
            let (u, v) = (b - a, c - a);
            // Down is up here.
            let turns = v.x * u.y - v.y * u.x;
            let [a, b, c] = corners.map(|i| from + i);
            if turns > 1e-6 {
                self.indices.extend([a, b, c]);
            } else if turns < -1e-6 {
                self.indices.extend([a, c, b]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_cards_have_the_right_count_of_distinct_pips() {
        for rank in Rank::ALL {
            let Ok(count) = letter(rank, UiLanguage::En).parse::<usize>() else {
                continue;
            };
            let mut positions = Vec::new();
            pips(rank, |x, y| {
                let at = vec2(x, y);
                assert!(!positions.contains(&at), "{rank:?}");
                positions.push(at);
            });
            assert_eq!(positions.len(), count, "{rank:?}");
        }
    }

    #[test]
    fn every_sign_is_made_of_convex_pieces() {
        let marks = (Suit::ALL.map(Mark::Suit).into_iter())
            .chain(Paint::ALL.map(Mark::Paint))
            .chain([Mark::Skip, Mark::Reverse, Mark::Draws(2), Mark::Draws(4)])
            .chain(LETTERS.chars().map(Mark::Letter));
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

    /// Every card there is.
    fn all_cards() -> Vec<Card> {
        let mut all = vec![Card::Wild, Card::WildFour];
        for suit in Suit::ALL {
            all.extend(Rank::ALL.map(|rank| Card::Suited { suit, rank }));
        }
        for paint in Paint::ALL {
            all.extend((0..=9).map(|number| Card::Number { paint, number }));
            all.push(Card::Skip { paint });
            all.push(Card::Reverse { paint });
            all.push(Card::DrawTwo { paint });
        }
        all
    }

    #[test]
    fn everything_on_a_card_can_be_written_with_strokes() {
        for rank in Rank::ALL {
            for language in UiLanguage::ALL {
                let word = letter(rank, language);
                assert!(word.chars().all(|c| LETTERS.contains(c)), "{word}");
            }
        }
    }

    #[test]
    fn the_table_shows_the_cards_of_the_panel() {
        let mut seen = std::collections::HashSet::new();
        let faces = all_cards().into_iter().map(Some).chain([None]);
        for face in faces {
            let flat = flat(face, UiLanguage::De);
            assert_eq!(flat.positions.len(), flat.colors.len());
            assert!((300..9000).contains(&flat.indices.len()), "{face:?}");
            let bits: Vec<_> = (flat.positions.iter().chain(&flat.colors))
                .map(|v| v.map(f32::to_bits))
                .collect();
            assert!(seen.insert(bits), "{face:?} looks like another one");
            for [x, y, layer] in &flat.positions {
                assert!(x.abs() < 0.51 && y.abs() < 0.51, "{face:?}: {x} {y}");
                assert!(*layer < 20.0, "{face:?}: {layer}");
            }
            for corners in flat.indices.as_chunks::<3>().0 {
                let [a, b, c] = corners.map(|i| flat.positions[i as usize]);
                let turns = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                assert!(turns > 0.0, "{face:?}");
            }
        }
        let jack = Card::Suited {
            suit: Suit::Clubs,
            rank: Rank::Jack,
        };
        let [de, en] = [UiLanguage::De, UiLanguage::En].map(|l| flat(Some(jack), l).positions);
        assert_ne!(de, en, "B and J");
    }

    #[test]
    fn no_two_cards_have_the_same_name() {
        let mut names = std::collections::HashSet::new();
        for language in UiLanguage::ALL {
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

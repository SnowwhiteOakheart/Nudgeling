//! Small signs as in a comic: hearts where the figure is petted, notes while
//! it dances, sweat, a question mark, steam, a vein of anger. Never clickable,
//! limited in number, no work while none is visible.

use egui::{Align2, Color32, Context, FontId, Id, LayerId, Order, Painter, Pos2, Stroke, vec2};

use crate::draw;
use crate::random::Random;
use crate::style;

const MAX_SIGNS: usize = 12;

/// A sign that shows how the figure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    /// Rises from where it is petted.
    Heart,
    /// Splashes away from its forehead.
    Sweat,
    /// Sways upwards while it dances.
    Note,
    /// Stands above its head while it thinks.
    Question,
    /// Puffs out at the sides of its head.
    Steam,
    /// Throbs at its forehead while it is angry.
    Vein,
    /// One large drop slides down beside its head: how embarrassing.
    Drop,
    /// Dark lines hang above it when it is sad.
    Gloom,
    /// Grows and shrinks at its nose with a breath of its sleep.
    Bubble,
    /// Lights up above its head: an idea.
    Bulb,
    /// Jumps up above its head: a fright.
    Exclaim,
}

impl Effect {
    /// How long one lives (s).
    const fn life(self) -> f32 {
        match self {
            Self::Heart => 1.3,
            Self::Sweat => 0.8,
            Self::Note => 1.7,
            Self::Question => 2.4,
            Self::Steam => 1.1,
            Self::Vein => 1.3,
            Self::Drop | Self::Gloom => 2.4,
            Self::Bubble => 3.3,
            Self::Bulb => 1.9,
            Self::Exclaim => 1.1,
        }
    }

    /// Around the place it comes from.
    const fn spread(self) -> (f32, f32) {
        match self {
            Self::Heart => (28.0, 10.0),
            Self::Note => (6.0, 6.0),
            Self::Sweat => (3.0, 4.0),
            Self::Question | Self::Steam => (0.0, 2.0),
            _ => (0.0, 0.0),
        }
    }
}

#[derive(Debug)]
struct Sign {
    what: Effect,
    at: Pos2,
    age: f32,
    phase: f32,
    scale: f32,
    /// Where it flies: -1 left, 1 right.
    side: f32,
    /// How large its head is.
    head: f32,
}

#[derive(Debug, Default)]
pub(crate) struct Effects {
    signs: Vec<Sign>,
}

impl Effects {
    /// `side`: -1 for those that fly to the left, 1 to the right; `head`: how
    /// large its head is.
    pub(crate) fn burst(
        &mut self,
        what: Effect,
        at: Pos2,
        side: f32,
        head: f32,
        amount: usize,
        random: &mut Random,
    ) {
        let (x, y) = what.spread();
        for i in 0..amount {
            if self.signs.len() >= MAX_SIGNS {
                break;
            }
            self.signs.push(Sign {
                what,
                at: at + vec2(random.between(-x, x), random.between(-y, y)),
                // Not all at once.
                age: -0.12 * i as f32,
                phase: random.between(0.0, std::f32::consts::TAU),
                scale: random.between(0.7, 1.2),
                side,
                head,
            });
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.signs.len()
    }

    pub(crate) fn show(&mut self, ctx: &Context, dt: f32) {
        for sign in &mut self.signs {
            sign.age += dt;
        }
        self.signs.retain(|sign| sign.age < sign.what.life());
        if self.signs.is_empty() {
            return;
        }
        let layer = LayerId::new(Order::Tooltip, Id::unique("nudgeling-effects"));
        let painter = ctx.layer_painter(layer);
        for sign in &self.signs {
            let t = sign.age / sign.what.life();
            if t >= 0.0 {
                sign.paint(&painter, t);
            }
        }
        ctx.request_repaint();
    }
}

impl Sign {
    /// `t`: share of its life, `0.0..1.0`.
    fn paint(&self, painter: &Painter, t: f32) {
        // Pops up quickly, fades at the end.
        let grown = (t * 6.0).min(1.0) * self.scale;
        let alpha = ((1.0 - t) * 2.5).clamp(0.0, 1.0);
        let edge = Color32::WHITE.gamma_multiply(alpha * 0.9);
        match self.what {
            Effect::Heart => {
                let at = self.at + vec2((self.phase + t * 5.0).sin() * 7.0, -85.0 * t);
                let fill = Color32::from_rgb(255, 107, 143).gamma_multiply(alpha);
                draw::heart(painter, at, 11.0 * grown, fill, Stroke::new(1.5, edge));
            }
            Effect::Sweat => {
                // Up a little and to the side, then it falls.
                let way = vec2(self.side * 30.0 * t, -20.0 * t + 44.0 * t * t);
                let speed = vec2(self.side * 30.0, -20.0 + 88.0 * t);
                let fill = Color32::from_rgb(92, 178, 245).gamma_multiply(alpha);
                draw::drop(
                    painter,
                    self.at + way,
                    7.5 * grown,
                    -speed.normalized(),
                    fill,
                    Stroke::new(1.3, edge),
                );
            }
            Effect::Note => {
                let sway = (self.phase + t * 6.0).sin();
                let at = self.at + vec2(self.side * 26.0 * t + sway * 6.0, -70.0 * t);
                let color = if self.phase > std::f32::consts::PI {
                    style::ACCENT
                } else {
                    Color32::from_rgb(0xe8, 0x6a, 0xa6)
                };
                let color = color.gamma_multiply(alpha);
                let pair = self.scale > 0.95;
                draw::note(painter, at, 9.5 * grown, sway * 0.25, pair, color, edge);
            }
            Effect::Question => {
                let bounce = 1.0 + 0.25 * (1.0 - t * 5.0).max(0.0);
                let at = self.at + vec2(0.0, -4.0 * (t * 9.0).sin().abs());
                let size = 34.0 * (t * 8.0).min(1.0) * bounce;
                let font = FontId::new(size, style::title_font(painter.ctx()).family);
                for i in 0..8 {
                    let (sin, cos) = (std::f32::consts::TAU * i as f32 / 8.0).sin_cos();
                    let place = at + vec2(cos, sin) * 1.8;
                    painter.text(place, Align2::CENTER_BOTTOM, "?", font.clone(), edge);
                }
                let color = style::ACCENT.gamma_multiply(alpha);
                painter.text(at, Align2::CENTER_BOTTOM, "?", font, color);
            }
            Effect::Bubble => {
                let breath = (t * std::f32::consts::PI).sin();
                let size = (0.05 + 0.2 * breath) * self.head.max(30.0);
                let at = self.at + vec2(0.75, 0.35).normalized() * size;
                let fill = Color32::from_rgb(170, 220, 255).gamma_multiply(0.5);
                let rim = Color32::from_rgb(235, 248, 255).gamma_multiply(0.95);
                painter.circle(at, size, fill, Stroke::new(1.5, rim));
                let shine = at - vec2(0.38, 0.42) * size;
                painter.circle_filled(shine, 0.17 * size, rim);
            }
            Effect::Bulb => {
                let size = (0.24 * self.head).clamp(13.0, 46.0) * (t * 9.0).min(1.0);
                let at = self.at - vec2(0.0, size * 1.4);
                draw::bulb(painter, at, size, alpha);
            }
            Effect::Exclaim => {
                let jumps = 1.0 + 0.5 * (1.0 - t * 6.0).max(0.0);
                let size = (0.42 * self.head).clamp(24.0, 90.0) * (t * 14.0).min(1.0) * jumps;
                let red = Color32::from_rgb(232, 62, 54).gamma_multiply(alpha);
                draw::exclamation(painter, self.at, size, red, edge);
            }
            Effect::Vein => {
                let throbs = 1.0 + 0.12 * (t * 25.0).sin();
                let size = (0.17 * self.head).max(6.0) * (t * 8.0).min(1.0) * throbs;
                let color = Color32::from_rgb(226, 40, 52).gamma_multiply(alpha);
                draw::vein(painter, self.at, size, color, edge);
            }
            Effect::Drop => {
                let full = (0.095 * self.head).max(5.0);
                let slides = 2.2 * full * t * t;
                let fill = Color32::from_rgb(126, 200, 250).gamma_multiply(alpha);
                let at = self.at + vec2(0.0, slides);
                let size = full * (t * 8.0).min(1.0);
                draw::drop(
                    painter,
                    at,
                    size,
                    vec2(0.0, -1.0),
                    fill,
                    Stroke::new(1.5, edge),
                );
            }
            Effect::Gloom => {
                let unit = (0.12 * self.head).max(5.0);
                for i in 0..6_u8 {
                    let i = f32::from(i);
                    let long =
                        unit * (3.6 + 1.5 * (i * 2.4).sin()) * (t * 5.0 - i * 0.12).clamp(0.0, 1.0);
                    let from = self.at + vec2((i - 2.5) * unit, -2.4 * unit);
                    let dark = Color32::from_rgb(52, 58, 122);
                    // Fading downwards.
                    for part in 0..5_u8 {
                        let part = f32::from(part);
                        let color = dark.gamma_multiply(alpha * (0.95 - 0.17 * part));
                        let y = |share: f32| vec2(0.0, long * share / 5.0);
                        painter.line_segment(
                            [from + y(part), from + y(part + 1.0)],
                            Stroke::new((0.25 * unit).max(1.6), color),
                        );
                    }
                }
            }
            Effect::Steam => {
                let out = 1.0 - (1.0 - t) * (1.0 - t);
                let at = self.at + vec2(self.side * 26.0 * out, -12.0 * out);
                let size = (4.0 + 6.0 * out) * self.scale;
                let gray = Color32::from_rgb(120, 122, 140).gamma_multiply(alpha * 0.55);
                let white = Color32::from_rgb(246, 246, 250).gamma_multiply(alpha * 0.92);
                let puffs = [(0.0, 0.0, 1.0), (-0.8, 0.3, 0.7), (0.8, 0.15, 0.75)];
                for (grow, color) in [(1.2, gray), (0.0, white)] {
                    for (x, y, r) in puffs {
                        painter.circle_filled(at + vec2(x, y) * size, size * r + grow, color);
                    }
                }
            }
        }
    }
}

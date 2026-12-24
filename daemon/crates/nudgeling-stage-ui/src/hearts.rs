//! Small hearts that rise from where the figure is petted. Never clickable,
//! limited in number, no work while none is visible.

use egui::{Color32, Context, Id, LayerId, Order, Pos2, Stroke, vec2};

use crate::draw;
use crate::random::Random;

const LIFE_S: f32 = 1.3;
const MAX_HEARTS: usize = 12;
const RISE: f32 = 85.0;
const SIZE: f32 = 11.0;

#[derive(Debug)]
struct Heart {
    at: Pos2,
    age: f32,
    phase: f32,
    scale: f32,
}

#[derive(Debug, Default)]
pub(crate) struct Hearts {
    hearts: Vec<Heart>,
}

impl Hearts {
    pub(crate) fn burst(&mut self, at: Pos2, amount: usize, random: &mut Random) {
        for i in 0..amount {
            if self.hearts.len() >= MAX_HEARTS {
                break;
            }
            self.hearts.push(Heart {
                at: at + vec2(random.between(-28.0, 28.0), random.between(-12.0, 8.0)),
                // Not all at once.
                age: -0.12 * i as f32,
                phase: random.between(0.0, std::f32::consts::TAU),
                scale: random.between(0.7, 1.2),
            });
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.hearts.len()
    }

    pub(crate) fn show(&mut self, ctx: &Context, dt: f32) {
        for heart in &mut self.hearts {
            heart.age += dt;
        }
        self.hearts.retain(|heart| heart.age < LIFE_S);
        if self.hearts.is_empty() {
            return;
        }
        let layer = LayerId::new(Order::Tooltip, Id::unique("nudgeling-hearts"));
        let painter = ctx.layer_painter(layer);
        for heart in &self.hearts {
            let t = heart.age / LIFE_S;
            if t < 0.0 {
                continue;
            }
            let at = heart.at + vec2((heart.phase + t * 5.0).sin() * 7.0, -RISE * t);
            // Pops up quickly, fades at the end.
            let size = SIZE * heart.scale * (t * 6.0).min(1.0);
            let alpha = ((1.0 - t) * 2.5).clamp(0.0, 1.0);
            let fill = Color32::from_rgb(255, 107, 143).gamma_multiply(alpha);
            let edge = Stroke::new(1.5, Color32::WHITE.gamma_multiply(alpha * 0.9));
            draw::heart(&painter, at, size, fill, edge);
        }
        ctx.request_repaint();
    }
}

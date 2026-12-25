//! The hand that strokes the figure, in place of the mouse pointer. It is
//! painted once per pose into a small picture, so that it stays smooth at every
//! angle.

use egui::emath::Rot2;
use egui::{
    Color32, ColorImage, Context, CursorIcon, Id, LayerId, Mesh, Order, Rect, Shape, TextureHandle,
    TextureOptions, Vec2, pos2, vec2,
};

use crate::model::HandView;

/// Half its length, compared to the figure's height.
const SHARE: f32 = 0.07;
/// Pictures between closed and spread fingers, and the fist behind them.
const SPREADS: usize = 6;
const FIST: usize = SPREADS;
/// Pixels of the picture per pixel of the screen.
const FINER: f32 = 1.5;
/// It grows to its size within this time (s).
const COMES_S: f32 = 0.1;

const GLOVE: [f32; 3] = [250.0, 248.0, 255.0];
const SHADE: [f32; 3] = [205.0, 198.0, 228.0];
const CUFF: [f32; 3] = [139.0, 123.0, 255.0];
const EDGE: [f32; 3] = [52.0, 46.0, 78.0];
/// Width of the outline.
const EDGE_WIDTH: f32 = 0.045;

#[derive(Default)]
pub(crate) struct Hand {
    view: Option<HandView>,
    age: f32,
    /// Side of the pictures in pixels.
    side: usize,
    pictures: [Option<TextureHandle>; SPREADS + 1],
}

impl std::fmt::Debug for Hand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hand")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Hand {
    pub(crate) fn set(&mut self, view: Option<HandView>) {
        if self.view.is_none() {
            self.age = 0.0;
        }
        self.view = view;
    }

    /// Still growing.
    pub(crate) fn is_coming(&self) -> bool {
        self.view.is_some() && self.age < COMES_S
    }

    pub(crate) fn show(&mut self, ctx: &Context, dt: f32) {
        let Some(view) = self.view else { return };
        ctx.set_cursor_icon(CursorIcon::None);
        self.age += dt;
        let half = (view.figure_height * SHARE).max(12.0);
        let pose = if view.is_closed {
            FIST
        } else {
            (view.spread.clamp(0.0, 1.0) * (SPREADS - 1) as f32).round() as usize
        };
        let picture = self.picture(ctx, pose, half * 2.0 * ctx.pixels_per_point());
        let grown = 0.6 + 0.4 * (self.age / COMES_S).min(1.0);
        let half = half * grown * if view.is_pressed { 0.92 } else { 1.0 };
        // In the picture the fingers point up.
        let turn = Rot2::from_angle(view.angle - std::f32::consts::FRAC_PI_2);
        let layer = LayerId::new(Order::Tooltip, Id::unique("nudgeling-hand"));
        let painter = ctx.layer_painter(layer);
        // Its shadow lies on her, closer when it presses.
        let away = half * if view.is_pressed { 0.05 } else { 0.1 };
        let shadow = Color32::from_black_alpha(70);
        for (offset, tint) in [
            (vec2(away, away * 1.6), shadow),
            (Vec2::ZERO, Color32::WHITE),
        ] {
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let mut mesh = Mesh::with_texture(picture.id());
            let at = view.at + offset;
            mesh.add_rect_with_uv(
                Rect::from_center_size(at, Vec2::splat(half * 2.0)),
                whole,
                tint,
            );
            mesh.rotate(turn, at);
            painter.add(Shape::mesh(mesh));
        }
    }

    fn picture(&mut self, ctx: &Context, pose: usize, pixels: f32) -> TextureHandle {
        let side = (pixels * FINER).clamp(32.0, 256.0) as usize;
        // Not for every step while she grows or shrinks.
        if self.side.abs_diff(side) * 8 > side {
            self.side = side;
            self.pictures = Default::default();
        }
        let side = self.side;
        self.pictures[pose]
            .get_or_insert_with(|| {
                let image = paint(side, pose);
                ctx.load_texture("hand", image, TextureOptions::LINEAR)
            })
            .clone()
    }
}

/// A line with a round end: from, to, radius. The hand reaches from -1 to 1.
type Limb = (Vec2, Vec2, f32);

fn distance(at: Vec2, (from, to, radius): Limb) -> f32 {
    let along = to - from;
    let share = ((at - from).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (at - from - along * share).length() - radius
}

/// Both as one, grown together over `soft`.
fn joined(a: f32, b: f32, soft: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / soft).clamp(0.0, 1.0);
    b + (a - b) * h - soft * h * (1.0 - h)
}

/// The back of a right hand, `spread` from 0 to 1. Fingers from the index on,
/// the thumb last.
fn open_hand(spread: f32) -> [Limb; 5] {
    let finger = |x: f32, y: f32, length: f32, degrees: f32, radius: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let from = vec2(x, y);
        (from, from + vec2(sin, -cos) * length, radius)
    };
    let s = spread;
    [
        finger(-0.21, 0.08, 0.68, -4.0 - 8.0 * s, 0.125),
        finger(0.0, 0.05, 0.78, -1.0 - 2.0 * s, 0.13),
        finger(0.21, 0.08, 0.68, 3.0 + 6.0 * s, 0.125),
        finger(0.38, 0.2, 0.5, 8.0 + 12.0 * s, 0.11),
        finger(-0.2, 0.42, 0.5, -38.0 - 14.0 * s, 0.13),
    ]
}

const PALM: [Limb; 2] = [
    (vec2(-0.09, 0.27), vec2(0.2, 0.27), 0.25),
    (vec2(-0.02, 0.45), vec2(0.13, 0.45), 0.24),
];
const WRIST: Limb = (vec2(-0.11, 0.78), vec2(0.22, 0.78), 0.12);
const KNUCKLES: [Limb; 4] = [
    (vec2(-0.27, 0.05), vec2(-0.27, 0.3), 0.15),
    (vec2(-0.04, 0.0), vec2(-0.04, 0.3), 0.155),
    (vec2(0.19, 0.02), vec2(0.19, 0.3), 0.15),
    (vec2(0.4, 0.1), vec2(0.4, 0.32), 0.13),
];
const THUMB_ON_FIST: Limb = (vec2(-0.36, 0.42), vec2(0.0, 0.34), 0.12);
/// The three seams on the back of a glove.
const SEAMS: [Limb; 3] = [
    (vec2(-0.1, 0.2), vec2(-0.07, 0.4), 0.012),
    (vec2(0.05, 0.18), vec2(0.05, 0.4), 0.012),
    (vec2(0.2, 0.2), vec2(0.17, 0.4), 0.012),
];

fn palm(at: Vec2) -> f32 {
    joined(distance(at, PALM[0]), distance(at, PALM[1]), 0.1)
}

/// The parts at `at` from the lowest to the uppermost: how far away and whether
/// it is the cuff.
fn parts(at: Vec2, pose: usize, limbs: &[Limb; 5]) -> Vec<(f32, bool)> {
    let cuff = (distance(at, WRIST), true);
    if pose == FIST {
        let mut parts = vec![cuff, (palm(at), false)];
        parts.extend(KNUCKLES.map(|k| (distance(at, k), false)));
        parts.push((distance(at, THUMB_ON_FIST), false));
        return parts;
    }
    let fingers = limbs.iter().map(|l| distance(at, *l));
    vec![
        cuff,
        (fingers.fold(palm(at), |all, f| joined(all, f, 0.05)), false),
    ]
}

fn paint(side: usize, pose: usize) -> ColorImage {
    let limbs = open_hand(pose.min(SPREADS - 1) as f32 / (SPREADS - 1) as f32);
    let pixel = 2.0 / side as f32;
    // 1 inside, 0 outside, in between on the edge.
    let inside = |distance: f32| (0.5 - distance / pixel).clamp(0.0, 1.0);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
    let mut pixels = Vec::with_capacity(side * side);
    for index in 0..side * side {
        let at = vec2((index % side) as f32, (index / side) as f32);
        let at = (at + Vec2::splat(0.5)) * pixel - Vec2::splat(1.0);
        let (mut color, mut alpha) = (EDGE, 0.0_f32);
        for (distance, is_cuff) in parts(at, pose, &limbs) {
            let covers = inside(distance);
            if covers <= 0.0 {
                continue;
            }
            // Darker towards its edge and away from the light.
            let depth = (-distance - EDGE_WIDTH) / 0.16;
            let light = (0.75 * depth.clamp(0.0, 1.0) + 0.45 - 0.3 * (at.x + at.y)).clamp(0.0, 1.0);
            let mut fill = if is_cuff {
                CUFF
            } else {
                mix(SHADE, GLOVE, light)
            };
            if !is_cuff && pose != FIST {
                let seam = SEAMS
                    .iter()
                    .map(|s| self::distance(at, *s))
                    .fold(1.0, f32::min);
                fill = mix(fill, SHADE, inside(seam));
            }
            let own = mix(EDGE, fill, inside(distance + EDGE_WIDTH));
            color = mix(color, own, covers);
            alpha = alpha.max(covers);
        }
        let [r, g, b] = color.map(|c| c.round() as u8);
        pixels.push(Color32::from_rgba_unmultiplied(
            r,
            g,
            b,
            (alpha * 255.0) as u8,
        ));
    }
    ColorImage::new([side; 2], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pose_fits_into_its_picture() {
        for pose in 0..=FIST {
            let side = 96;
            let image = paint(side, pose);
            let alpha = |x: usize, y: usize| image.pixels()[y * side + x].a();
            assert_eq!(alpha(side / 2, side * 6 / 10), 255, "the palm is solid");
            for i in 0..side {
                let edge = [
                    alpha(i, 0),
                    alpha(i, side - 1),
                    alpha(0, i),
                    alpha(side - 1, i),
                ];
                assert_eq!(edge, [0; 4], "pose {pose} is cut off at {i}");
            }
        }
        let finger_tip = |pose| paint(96, pose).pixels()[96 * 14 + 47].a();
        assert!(finger_tip(0) > 0 && finger_tip(FIST) == 0);
    }
}

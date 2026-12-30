//! The hand the mouse pointer turns into over the figure. It lies along her
//! head and her body, and closes when it carries her.

use glam::Vec2;

use crate::controller::Controller;
use crate::geom::Rect;
use crate::ui_model::HandOnFigure;

/// Which way the fingers point, in degrees from the left upwards: in the
/// middle of the head, and so much more or less at its right and left side.
const ON_HEAD: (f32, f32) = (12.0, 62.0);
/// The same on the body, whose sides are straight.
const ON_BODY: (f32, f32) = (52.0, 28.0);
const CLOSED: f32 = 80.0;
/// Half as wide the body is, in body heights.
const BODY_SHARE: f32 = 0.11;
/// Radius of a head, whatever its hair or hat says, in body heights.
const HEAD_SHARES: (f32, f32) = (0.06, 0.2);
/// It turns this fast (1/s).
const TURNS: f32 = 14.0;
/// The fingers open and close once while it strokes this far (body heights).
const STROKE_SHARE: f32 = 0.3;

#[derive(Debug, Default)]
pub struct Caress {
    /// Where it was a frame ago, and its angle; `None` while there is no hand.
    last: Option<(Vec2, f32)>,
    /// How far it has stroked, in body heights.
    way: f32,
}

impl Caress {
    /// `shows`: the pointer is on the figure and has nothing else to do there.
    pub fn update(
        &mut self,
        delta: f32,
        shows: bool,
        is_pressed: bool,
        c: &Controller,
    ) -> Option<HandOnFigure> {
        if !shows {
            self.last = None;
            return None;
        }
        let height = c.hand_scale_px().max(1.0);
        let is_closed = c.is_in_hand();
        let wanted = if is_closed {
            CLOSED
        } else {
            angle_at(c, c.pointer)
        };
        let (before, angle) = self.last.unwrap_or((c.pointer, wanted));
        let angle = angle + (wanted - angle) * (1.0 - (-TURNS * delta).exp());
        // Carried, or she walks below it: only the way over her counts.
        if !is_closed {
            self.way = (self.way + before.distance(c.pointer) / height) % STROKE_SHARE;
        }
        self.last = Some((c.pointer, angle));
        let phase = self.way / STROKE_SHARE * std::f32::consts::TAU;
        Some(HandOnFigure {
            at: c.space.to_local(c.pointer),
            figure_height: height,
            angle: angle.to_radians(),
            spread: 0.5 + 0.5 * phase.cos(),
            is_closed,
            is_pressed,
        })
    }
}

fn angle_at(c: &Controller, at: Vec2) -> f32 {
    let height = c.height_px();
    let eyes = c.space.world_to_screen(c.rig().eye_position());
    let top = Rect::from(c.screen_bounds()).min.y;
    let radius = (eyes.y - top).clamp(HEAD_SHARES.0 * height, HEAD_SHARES.1 * height);
    let lies = |(middle, side): (f32, f32), x: f32| middle + side * x.clamp(-1.0, 1.0);
    let head = lies(ON_HEAD, (at.x - eyes.x) / radius);
    let body = lies(ON_BODY, (at.x - c.anchor.x) / (BODY_SHARE * height));
    // From the head down the neck.
    let down = ((at.y - eyes.y) / radius - 0.6).clamp(0.0, 1.0);
    head + (body - head) * down
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::controller;
    use glam::vec2;

    #[test]
    fn lies_along_the_head() {
        let mut c = controller();
        let eyes = c.space.world_to_screen(c.rig().eye_position());
        let mut angle = |x: f32| {
            c.pointer = eyes + vec2(x, -5.0);
            let hand = Caress::default().update(0.01, true, false, &c);
            hand.expect("a hand").angle.to_degrees()
        };
        let (left, middle, right) = (angle(-60.0), angle(0.0), angle(60.0));
        assert!(left < -30.0, "fingers down the left side: {left}");
        assert!((0.0..30.0).contains(&middle), "across: {middle}");
        assert!(right > 60.0, "up the right side: {right}");
    }

    #[test]
    fn strokes_with_its_fingers_and_closes_to_carry() {
        let mut c = controller();
        let mut caress = Caress::default();
        c.pointer = c.anchor - vec2(0.0, 200.0);
        assert_eq!(caress.update(0.01, false, false, &c), None);
        let still = caress.update(0.01, true, false, &c).expect("a hand");
        assert_eq!(caress.update(0.01, true, false, &c), Some(still));
        c.pointer.x += c.height_px() * STROKE_SHARE * 0.5;
        let moved = caress.update(0.01, true, false, &c).expect("a hand");
        assert!(moved.spread < 0.1 && still.spread > 0.9);
        assert!(!moved.is_closed);
        c.pick_up(c.pointer);
        let carries = caress.update(0.01, true, true, &c).expect("a hand");
        assert!(carries.is_closed && carries.is_pressed);
    }
}

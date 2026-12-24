//! A rope in desktop pixels (y down): points that fall and pull on each other.
//! It hangs from a peg on a window, over the corner and down its side.

use glam::{Vec2, vec2};

pub const POINTS: usize = 40;
const GRAVITY: f32 = 2200.0;
const DRAG: f32 = 0.985;
/// Somebody hangs on it: it swings less.
const DRAG_HELD: f32 = 0.95;
const STEP_S: f32 = 1.0 / 60.0;
const MOST_STEPS: f32 = 3.0;
const PASSES: usize = 20;

#[derive(Debug, Clone)]
pub struct Rope {
    pub points: [Vec2; POINTS],
    /// The peg; `None` once it is loose.
    pub top: Option<Vec2>,
    /// Where hands hold it. While it is `coiled` the rest of it is a bundle in
    /// the hand.
    pub held: Option<Vec2>,
    pub coiled: bool,
    /// Corner of the window, which side of it is free (-1, 1), and the floor.
    pub corner: Vec2,
    pub side: f32,
    pub floor_y: f32,
    last: [Vec2; POINTS],
    link: f32,
    time: f32,
}

impl Rope {
    #[must_use]
    pub fn new(at: Vec2, length: f32) -> Self {
        Self {
            points: [at; POINTS],
            top: Some(at),
            held: None,
            coiled: true,
            corner: Vec2::ZERO,
            side: 1.0,
            floor_y: f32::INFINITY,
            last: [at; POINTS],
            link: length / (POINTS - 1) as f32,
            time: 0.0,
        }
    }

    /// The bundle leaves the hand; its end flies fastest.
    pub fn throw(&mut self, velocity: Vec2) {
        self.coiled = false;
        self.held = None;
        for (i, last) in self.last.iter_mut().enumerate() {
            *last = self.points[i] - velocity * STEP_S * (i as f32 / POINTS as f32);
        }
    }

    pub fn step(&mut self, delta: f32) {
        self.time = (self.time + delta).min(STEP_S * MOST_STEPS);
        while self.time >= STEP_S {
            self.time -= STEP_S;
            self.step_once();
        }
        if let Some(held) = self.held {
            self.hold(held);
        }
    }

    fn step_once(&mut self) {
        let drag = if self.held.is_some() { DRAG_HELD } else { DRAG };
        for (point, last) in self.points.iter_mut().zip(&mut self.last) {
            let at = *point;
            *point = at + (at - *last) * drag + vec2(0.0, GRAVITY * STEP_S * STEP_S);
            *last = at;
        }
        let first = self.held.map_or(0, |held| self.hold(held));
        let is_fixed = self.top.is_some() || self.held.is_some();
        for _ in 0..PASSES {
            if let (Some(top), None) = (self.top, self.held) {
                self.points[0] = top;
            }
            for i in first..POINTS - 1 {
                let way = self.points[i + 1] - self.points[i];
                let length = way.length();
                if length <= self.link {
                    continue;
                }
                let pull = way * (1.0 - self.link / length);
                if i == first && is_fixed {
                    self.points[i + 1] -= pull;
                } else {
                    self.points[i] += pull * 0.5;
                    self.points[i + 1] -= pull * 0.5;
                }
            }
        }
        for i in first..POINTS {
            if i > first && is_fixed {
                // Its own weight does not stretch it.
                let from = self.points[i - 1];
                self.points[i] = from + (self.points[i] - from).clamp_length_max(self.link);
            }
            self.points[i] = self.outside(self.points[i]);
        }
    }

    /// Taut from the peg over the corner to the hands. Returns the point there.
    fn hold(&mut self, held: Vec2) -> usize {
        let over = vec2(self.corner.x + self.side * 3.0, self.corner.y - 2.0);
        let top = self.top.unwrap_or(held);
        let is_over = held.y > self.corner.y && self.top.is_some();
        let (first_way, start) = if is_over {
            (top.distance(over), over)
        } else {
            (0.0, top)
        };
        let whole = first_way + start.distance(held);
        let hand = ((whole / self.link).ceil() as usize).clamp(1, POINTS - 1);
        for i in 0..=hand {
            let way = whole * i as f32 / hand as f32;
            self.points[i] = if way < first_way {
                top.lerp(over, way / first_way)
            } else {
                start.lerp(held, (way - first_way) / (whole - first_way).max(0.001))
            };
            self.last[i] = self.points[i];
        }
        if self.coiled {
            for i in hand + 1..POINTS {
                self.points[i] =
                    held + Vec2::from_angle(i as f32 * 0.9) * vec2(9.0, 15.0) + vec2(0.0, 13.0);
                self.last[i] = self.points[i];
            }
        }
        hand
    }

    /// Not through the window or the floor.
    fn outside(&self, mut at: Vec2) -> Vec2 {
        at.y = at.y.min(self.floor_y);
        if at.y > self.corner.y && (at.x - self.corner.x) * self.side < 2.0 && self.top.is_some() {
            if at.y - self.corner.y < 12.0 {
                at.y = self.corner.y;
            } else {
                at.x = self.corner.x + self.side * 2.0;
            }
        }
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hangs_over_the_corner_and_falls_down() {
        let mut rope = Rope::new(vec2(100.0, 200.0), 800.0);
        rope.corner = vec2(110.0, 210.0);
        rope.floor_y = 900.0;
        let hand = vec2(80.0, 150.0);
        rope.held = Some(hand);
        let run = |rope: &mut Rope, steps: usize| (0..steps).for_each(|_| rope.step(1.0 / 60.0));
        run(&mut rope, 30);
        assert!(
            rope.points[POINTS - 1].distance(hand) < 40.0,
            "is a bundle in the hand"
        );
        rope.throw(vec2(420.0, -420.0));
        run(&mut rope, 240);
        let end = rope.points[POINTS - 1];
        assert!(
            end.y > 880.0 && end.x > 110.0,
            "hangs down to the floor, ends at {end}"
        );
        let longest = rope
            .points
            .windows(2)
            .map(|p| p[0].distance(p[1]))
            .fold(0.0, f32::max);
        assert!(
            longest < 800.0 / (POINTS - 1) as f32 * 1.3,
            "hardly stretches ({longest})"
        );
        assert!(
            !rope.points.iter().any(|p| p.y > 225.0 && p.x < 110.0),
            "not through the window"
        );
        rope.held = Some(vec2(150.0, 500.0));
        rope.step(1.0 / 60.0);
        assert!(rope.points[0] == vec2(100.0, 200.0), "taut from the peg");
        assert!(
            rope.points
                .iter()
                .any(|p| p.distance(vec2(150.0, 500.0)) < 0.01),
            "to the hands"
        );
        rope.held = None;
        rope.top = None;
        run(&mut rope, 180);
        assert!(rope.points[0].y > 880.0, "falls down once it is loose");
    }
}

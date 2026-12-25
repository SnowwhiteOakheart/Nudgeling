//! Pushes the mouse pointer a little to the side with the hand. Whatever the
//! user does with the mouse meanwhile adds to it, and it never pulls at the
//! pointer while a button is down or while it is elsewhere.

use glam::{Vec2, vec2};

/// The hand needs this long to get there (s).
const REACHES: f32 = 0.2;
/// So long it pushes.
const PUSHES: f32 = 0.22;
/// How far, compared to the height of the figure.
const FAR: Vec2 = vec2(0.34, -0.05);

#[derive(Debug, Default)]
pub struct Shove {
    running: Option<Running>,
}

#[derive(Debug)]
struct Running {
    time: f32,
    /// Whole way in pixels.
    way: Vec2,
    done: Vec2,
}

impl Shove {
    /// `side`: -1 to the left, 1 to the right.
    pub fn start(&mut self, side: f32, height_px: f32) {
        self.running = Some(Running {
            time: 0.0,
            way: vec2(side, 1.0) * FAR * height_px,
            done: Vec2::ZERO,
        });
    }

    /// How far the pointer has to move in this frame, whole pixels. `free`:
    /// it is on the figure and no button is down; that counts until the hand
    /// has caught it.
    pub fn update(&mut self, delta: f32, free: bool) -> Option<Vec2> {
        let run = self.running.as_mut()?;
        run.time += delta;
        let share = ((run.time - REACHES) / PUSHES).clamp(0.0, 1.0);
        if share <= 0.0 {
            return None;
        }
        if !free && run.done == Vec2::ZERO {
            self.running = None;
            return None;
        }
        // Fast at first, then it rolls to a stop.
        let there = (run.way * (1.0 - (1.0 - share) * (1.0 - share))).round();
        let step = there - run.done;
        run.done = there;
        if share >= 1.0 {
            self.running = None;
        }
        (step != Vec2::ZERO).then_some(step)
    }

    pub fn stop(&mut self) {
        self.running = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pushed(side: f32, free: impl Fn(usize) -> bool) -> Vec2 {
        let mut shove = Shove::default();
        shove.start(side, 300.0);
        (0..60)
            .filter_map(|i| shove.update(1.0 / 60.0, free(i)))
            .sum()
    }

    #[test]
    fn pushes_to_its_side_and_stops() {
        assert_eq!(pushed(1.0, |_| true), vec2(102.0, -15.0));
        assert_eq!(pushed(-1.0, |_| true), vec2(-102.0, -15.0));
        // Once caught it slides off the figure.
        assert_eq!(pushed(1.0, |i| i < 15), vec2(102.0, -15.0));
        assert_eq!(pushed(1.0, |i| i < 5), Vec2::ZERO, "gone before");
    }
}

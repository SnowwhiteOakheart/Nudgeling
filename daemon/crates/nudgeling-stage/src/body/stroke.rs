//! Detects petting: the pointer wiggles back and forth (or circles) over the
//! figure without a button pressed. Time in seconds, positions in pixels.

use glam::Vec2;

const TURNS_NEEDED: usize = 3;
const WINDOW: f64 = 1.6;
const COOLDOWN: f64 = 2.5;
const IDLE_RESET: f64 = 0.5;
/// The same for a slow stroke.
const SLOW_WINDOW: f64 = 6.0;
const SLOW_IDLE_RESET: f64 = 1.0;

/// Course of the pointer along one axis.
#[derive(Debug, Clone)]
struct Axis {
    /// Current direction, 0 = not known yet.
    dir: f32,
    /// Extreme point of the current swing.
    extreme: f32,
    low: f32,
    high: f32,
    turns: Vec<f64>,
}

impl Default for Axis {
    fn default() -> Self {
        Self {
            dir: 0.0,
            extreme: 0.0,
            low: f32::INFINITY,
            high: f32::NEG_INFINITY,
            turns: Vec::new(),
        }
    }
}

impl Axis {
    fn track(&mut self, value: f32, now: f64, min_swing: f32, window: f64) {
        self.turns.retain(|t| now - t <= window);
        if self.dir == 0.0 {
            self.low = self.low.min(value);
            self.high = self.high.max(value);
            if self.high - self.low >= min_swing {
                self.dir = if value == self.high { 1.0 } else { -1.0 };
                self.extreme = value;
            }
        } else if (value - self.extreme) * self.dir >= 0.0 {
            self.extreme = value;
        } else if (value - self.extreme).abs() >= min_swing {
            self.dir = -self.dir;
            self.extreme = value;
            self.turns.push(now);
        }
    }
}

#[derive(Debug, Clone)]
pub struct StrokeDetector {
    /// Smallest swing in pixels that counts as one stroke direction.
    pub min_swing: f32,
    window: f64,
    idle_reset: f64,
    last_time: f64,
    cool_until: f64,
    axes: [Axis; 2],
}

impl StrokeDetector {
    #[must_use]
    pub fn new(min_swing: f32) -> Self {
        Self {
            min_swing,
            window: WINDOW,
            idle_reset: IDLE_RESET,
            last_time: f64::NEG_INFINITY,
            cool_until: f64::NEG_INFINITY,
            axes: [Axis::default(), Axis::default()],
        }
    }

    /// Hears slow strokes as well.
    #[must_use]
    pub fn slow(min_swing: f32) -> Self {
        Self {
            window: SLOW_WINDOW,
            idle_reset: SLOW_IDLE_RESET,
            ..Self::new(min_swing)
        }
    }

    /// Forgets the running stroke.
    pub fn reset(&mut self) {
        self.axes = [Axis::default(), Axis::default()];
    }

    /// It turned already and may become a stroke soon, or just was one.
    #[must_use]
    pub fn is_going_on(&self, now: f64) -> bool {
        now < self.cool_until || self.axes.iter().any(|axis| !axis.turns.is_empty())
    }

    /// Pointer moved to `at`; true when this movement completes a stroke.
    pub fn moved(&mut self, at: Vec2, now: f64) -> bool {
        if now - self.last_time > self.idle_reset {
            self.reset();
        }
        self.last_time = now;
        if now < self.cool_until {
            self.reset();
            return false;
        }
        for (axis, value) in self.axes.iter_mut().zip(at.to_array()) {
            axis.track(value, now, self.min_swing, self.window);
        }
        let [x, y] = [self.axes[0].turns.len(), self.axes[1].turns.len()];
        // Wiggling needs all turns on one axis; a circle gives a few on each.
        if x.max(y) < TURNS_NEEDED && x + y < TURNS_NEEDED + 2 {
            return false;
        }
        self.cool_until = now + COOLDOWN;
        self.reset();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moves along `path` (one point every 40 ms); number of strokes.
    fn strokes(
        detector: &mut StrokeDetector,
        path: impl IntoIterator<Item = Vec2>,
        start: f64,
    ) -> usize {
        path.into_iter()
            .enumerate()
            .filter(|(i, p)| detector.moved(*p, start + *i as f64 * 0.04))
            .count()
    }

    fn wiggle(count: usize, swing: f32, axis: Vec2) -> Vec<Vec2> {
        let ping_pong = |x: f32| 1.0 - (x.rem_euclid(2.0) - 1.0).abs();
        (0..count)
            .map(|i| Vec2::splat(100.0) + axis * swing * ping_pong(i as f32 * 0.25))
            .collect()
    }

    #[test]
    fn tells_strokes_from_other_movements() {
        let new = || StrokeDetector::new(36.0);
        assert_eq!(
            strokes(&mut new(), wiggle(24, 60.0, Vec2::X), 0.0),
            1,
            "sideways"
        );
        assert_eq!(
            strokes(&mut new(), wiggle(24, 60.0, Vec2::Y), 0.0),
            1,
            "vertical"
        );
        assert_eq!(
            strokes(&mut new(), wiggle(40, 20.0, Vec2::X), 0.0),
            0,
            "trembling"
        );
        let line = (0..40).map(|i| Vec2::new(i as f32 * 10.0, 100.0));
        assert_eq!(strokes(&mut new(), line, 0.0), 0, "crossing");
        let circle = (0..45).map(|i| Vec2::from_angle(i as f32 * 0.35) * 40.0);
        assert!(strokes(&mut new(), circle, 0.0) >= 1, "circling");
        let mut detector = new();
        let total = strokes(&mut detector, wiggle(24, 60.0, Vec2::X), 0.0)
            + strokes(&mut detector, wiggle(24, 60.0, Vec2::X), 1.0);
        assert_eq!(total, 1, "cooldown after a stroke");
    }
}

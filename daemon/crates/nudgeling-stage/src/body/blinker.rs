//! Natural blinking: the lid drops fast and lifts slowly, gaps are uneven and
//! a blink now and then comes twice.

use std::f32::consts::FRAC_PI_2;

use crate::geom::Rng;

const DURATION: f64 = 0.2;
/// Share of the blink the lid takes to close.
const CLOSE_SHARE: f32 = 0.35;
const DOUBLE_SHARE: f32 = 0.1;
const DOUBLE_GAP: f64 = 0.12;
/// `soon()` is ignored this long after the last blink (seconds).
const RECENT: f64 = 0.8;

#[derive(Debug, Clone)]
pub struct Blinker {
    rng: Rng,
    next: f64,
    start: Option<f64>,
    last: f64,
}

impl Blinker {
    #[must_use]
    pub fn new(rng: Rng) -> Self {
        Self {
            rng,
            next: 2.0,
            start: None,
            last: -10.0,
        }
    }

    /// Eyelid weight 0..1 at time `now` (seconds).
    pub fn update(&mut self, now: f64) -> f32 {
        if self.start.is_none() && now >= self.next {
            self.start = Some(now);
        }
        let Some(start) = self.start else { return 0.0 };
        let progress = ((now - start) / DURATION) as f32;
        if progress < CLOSE_SHARE {
            return (progress / CLOSE_SHARE * FRAC_PI_2).sin();
        }
        if progress < 1.0 {
            return ((progress - CLOSE_SHARE) / (1.0 - CLOSE_SHARE) * FRAC_PI_2).cos();
        }
        self.start = None;
        self.last = now;
        let r = self.rng.share();
        self.next = now
            + if r < DOUBLE_SHARE {
                DOUBLE_GAP
            } else {
                f64::from(1.8 + 4.5 * r * r)
            };
        0.0
    }

    /// Asks for a blink now (people blink with a large shift of gaze).
    pub fn soon(&mut self, now: f64) {
        if self.start.is_none() && now - self.last > RECENT {
            self.next = self.next.min(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blinks_like_people_do() {
        let mut blinker = Blinker::new(Rng::new(3));
        let (mut count, mut closed) = (0, false);
        for i in 0..6000 {
            let weight = blinker.update(f64::from(i) * 0.01);
            count += u32::from(weight > 0.5 && !closed);
            closed = weight > 0.5;
        }
        assert!(
            (12..=30).contains(&count),
            "12-30 blinks a minute, got {count}"
        );
        let mut blinker = Blinker::new(Rng::new(3));
        blinker.soon(0.1);
        blinker.update(0.1);
        assert!(blinker.update(0.17) > 0.9, "soon() blinks now");
    }
}

//! Measures how smoothly it runs.

use std::time::Duration;

/// So many frames make one report.
const FRAMES: u32 = 120;

/// Sums up the last frames.
#[derive(Debug, Default)]
pub struct Pace {
    frames: u32,
    between: Duration,
    longest: Duration,
    work: Duration,
    late: u32,
    last: Report,
}

/// Of the last full round of frames, milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Report {
    pub frames_per_second: f32,
    /// The longest time between two frames.
    pub longest_ms: f32,
    /// What the processor needs for a frame: movement and drawing commands,
    /// without waiting for the screen.
    pub work_ms: f32,
    /// Frames of the round that came more than half a 60 Hz frame too late.
    pub late: u32,
}

impl Pace {
    /// `between`: since the frame before; `work`: spent on this one.
    pub fn add(&mut self, between: Duration, work: Duration) {
        self.frames += 1;
        self.between += between;
        self.longest = self.longest.max(between);
        self.work += work;
        self.late += u32::from(between > Duration::from_millis(25));
        if self.frames < FRAMES {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let count = self.frames as f32;
        self.last = Report {
            frames_per_second: count / self.between.as_secs_f32().max(0.001),
            longest_ms: self.longest.as_secs_f32() * 1000.0,
            work_ms: self.work.as_secs_f32() * 1000.0 / count,
            late: self.late,
        };
        *self = Self {
            last: self.last,
            ..Self::default()
        };
    }

    /// Zeros until the first round is full.
    #[must_use]
    pub fn report(&self) -> Report {
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_full_rounds() {
        let mut pace = Pace::default();
        for i in 0..FRAMES {
            assert_eq!(pace.report(), Report::default());
            let between = if i == 7 { 40 } else { 10 };
            pace.add(Duration::from_millis(between), Duration::from_millis(3));
        }
        let report = pace.report();
        assert!((report.frames_per_second - 97.6).abs() < 0.1, "{report:?}");
        assert!((report.longest_ms - 40.0).abs() < 0.01);
        assert!((report.work_ms - 3.0).abs() < 0.01);
        assert_eq!(report.late, 1);
    }
}

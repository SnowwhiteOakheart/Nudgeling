//! How fast a walk or a flight is: it picks up speed, and it slows down before
//! it is there.

/// How a way of moving gets going and comes to rest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gait {
    /// From standing to full speed (s).
    pub ramp_s: f32,
    /// From full speed to standing (s).
    pub brake_s: f32,
}

/// On its feet.
pub const WALKING: Gait = Gait {
    ramp_s: 0.35,
    brake_s: 0.35,
};
/// In the air, softer.
pub const FLOATING: Gait = Gait {
    ramp_s: 0.6,
    brake_s: 0.5,
};

/// To stop before it goes the other way (s from full speed).
const REVERSE_S: f32 = 0.15;
/// It never gets slower than this share of full speed, so it always arrives.
const SLOWEST: f32 = 0.12;
/// Longest step of the calculation (s), so that the frame rate does not matter.
const SUBSTEP_S: f32 = 1.0 / 240.0;

/// The present speed (px/s). Negative: still going away from the target.
#[derive(Debug, Default, Clone, Copy)]
pub struct Stride {
    speed: f32,
}

impl Stride {
    #[must_use]
    pub fn speed(self) -> f32 {
        self.speed
    }

    /// Stands.
    pub fn halt(&mut self) {
        self.speed = 0.0;
    }

    /// The target is now on the other side.
    pub fn turn_around(&mut self) {
        self.speed = -self.speed;
    }

    /// `delta` seconds towards a target `rest` pixels away, with `top` pixels
    /// per second at most. Returns how far it got towards the target
    /// (negative while it still brakes the other way) and whether it is there;
    /// then the way is exactly `rest`.
    pub fn advance(&mut self, rest: f32, top: f32, gait: Gait, delta: f32) -> (f32, bool) {
        let accel = top / gait.ramp_s;
        let brake = top / gait.brake_s;
        let steps = (delta / SUBSTEP_S).ceil().max(1.0);
        let step = delta / steps;
        let mut moved = 0.0;
        for _ in 0..steps as u32 {
            let left = rest - moved;
            let before = self.speed;
            self.speed = if before < 0.0 {
                (before + top / REVERSE_S * step).min(0.0)
            } else {
                let wanted = if before > top {
                    (before - brake * step).max(top)
                } else {
                    (before + accel * step).min(top)
                };
                // Never faster than it can still stop from.
                let stops = (2.0 * brake * left.max(0.0)).sqrt();
                wanted.min(stops.max(top * SLOWEST))
            };
            let way = (before + self.speed) * 0.5 * step;
            if self.speed >= 0.0 && way >= left {
                self.speed = 0.0;
                return (rest, true);
            }
            moved += way;
        }
        (moved, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOP: f32 = 220.0;

    /// Goes `way` pixels at `fps`; the time it took, the fastest speed and the
    /// furthest it got.
    fn walk(way: f32, fps: f32) -> (f32, f32, f32) {
        let mut stride = Stride::default();
        let (mut at, mut time, mut fastest, mut furthest) = (0.0, 0.0, 0.0_f32, 0.0_f32);
        loop {
            let (moved, is_there) = stride.advance(way - at, TOP, WALKING, 1.0 / fps);
            at += moved;
            time += 1.0 / fps;
            fastest = fastest.max(stride.speed());
            furthest = furthest.max(at);
            if is_there {
                assert!((at - way).abs() < 0.001, "{at}");
                assert_eq!(stride.speed(), 0.0);
                return (time, fastest, furthest);
            }
            assert!(time < 60.0, "arrives");
        }
    }

    #[test]
    fn arrives_exactly_and_never_overshoots() {
        for way in [0.0, 0.3, 5.0, 40.0, 180.0, 2000.0] {
            for fps in [5.0, 20.0, 60.0, 144.0] {
                let (_, _, furthest) = walk(way, fps);
                assert!(furthest <= way + 0.001, "{furthest} of {way} at {fps}");
            }
        }
    }

    #[test]
    fn reaches_full_speed_after_its_ramp() {
        let mut stride = Stride::default();
        let (way, _) = stride.advance(1000.0, TOP, WALKING, WALKING.ramp_s * 0.5);
        assert!((stride.speed() - TOP * 0.5).abs() < 1.0);
        assert!(way < TOP * WALKING.ramp_s * 0.5 * 0.6);
        stride.advance(1000.0, TOP, WALKING, WALKING.ramp_s * 0.5 + 0.001);
        assert_eq!(stride.speed(), TOP);
    }

    #[test]
    fn takes_the_same_time_at_every_frame_rate() {
        let (slow, fast) = (walk(800.0, 20.0), walk(800.0, 144.0));
        assert!((slow.0 - fast.0).abs() < 0.08, "{slow:?} {fast:?}");
        // The same place after a second.
        let after = |fps: u16| {
            let (mut stride, mut at) = (Stride::default(), 0.0);
            for _ in 0..fps {
                at += stride
                    .advance(800.0 - at, TOP, WALKING, 1.0 / f32::from(fps))
                    .0;
            }
            at
        };
        assert!((after(20) - after(144)).abs() < 1.0);
    }

    #[test]
    fn a_short_way_never_gets_to_full_speed() {
        let (time, fastest, _) = walk(25.0, 60.0);
        assert!(fastest < TOP * 0.8, "{fastest}");
        assert!(time < 0.6, "{time}");
    }

    #[test]
    fn a_target_that_moves_on_every_frame_does_not_hold_it_back() {
        let mut stride = Stride::default();
        for _ in 0..60 {
            let (_, is_there) = stride.advance(300.0, TOP, WALKING, 1.0 / 60.0);
            assert!(!is_there);
        }
        assert_eq!(stride.speed(), TOP);
    }

    #[test]
    fn stops_quickly_before_it_goes_back() {
        let mut stride = Stride::default();
        stride.advance(1000.0, TOP, WALKING, 1.0);
        stride.turn_around();
        let (mut away, mut time) = (0.0, 0.0);
        while stride.speed() < 0.0 {
            away += stride.advance(1000.0, TOP, WALKING, 1.0 / 60.0).0;
            time += 1.0 / 60.0;
            assert!(time < 1.0);
        }
        assert!(time < REVERSE_S + 0.02, "{time}");
        assert!(away < 0.0 && away > -TOP * REVERSE_S, "{away}");
        assert!(stride.advance(1000.0, TOP, WALKING, 0.5).0 > 0.0);
    }

    #[test]
    fn slows_down_gently_when_told_to_go_slower() {
        let mut stride = Stride::default();
        stride.advance(1000.0, TOP, WALKING, 1.0);
        stride.advance(1000.0, TOP * 0.5, WALKING, 1.0 / 60.0);
        assert!(stride.speed() > TOP * 0.9);
        stride.advance(1000.0, TOP * 0.5, WALKING, 1.0);
        assert_eq!(stride.speed(), TOP * 0.5);
    }
}

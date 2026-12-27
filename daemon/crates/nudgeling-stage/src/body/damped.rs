//! A value that eases in and out on its way to a goal, also if that changes on
//! the way: a critically damped spring, exact for steps of any length.

use glam::Vec3;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Damped {
    pub at: Vec3,
    /// Per second.
    pub speed: Vec3,
}

impl Damped {
    #[must_use]
    pub const fn resting(at: Vec3) -> Self {
        Self {
            at,
            speed: Vec3::ZERO,
        }
    }

    /// `rate` (1/s): after `4.7 / rate` seconds 95 % of the way are done.
    pub fn follow(&mut self, goal: Vec3, rate: f32, delta: f32) {
        let away = self.at - goal;
        let pull = self.speed + away * rate;
        let left = (-rate * delta).exp();
        self.at = goal + (away + pull * delta) * left;
        self.speed = (self.speed - pull * rate * delta) * left;
    }
}

#[cfg(test)]
mod tests {
    use super::Damped;
    use glam::Vec3;

    #[test]
    fn eases_in_and_out_and_ends_there_whatever_the_frame_rate() {
        let after = |steps: u8| {
            let mut value = Damped::default();
            (0..steps).for_each(|_| value.follow(Vec3::X, 14.0, 0.3 / f32::from(steps)));
            value.at.x
        };
        assert!((after(3) - after(60)).abs() < 1e-4);
        assert!(after(60) > 0.9 && after(60) < 1.0, "never beyond it");
        let mut value = Damped::default();
        value.follow(Vec3::X, 14.0, 0.01);
        assert!(value.at.x < 0.02, "starts gently");
    }
}

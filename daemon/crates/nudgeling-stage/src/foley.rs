//! Notices when something the figure does makes a small sound. Whether it is
//! heard and what it sounds like is up to the daemon.

use glam::Vec3;
use nudgeling_protocol::FoleySound;

use crate::controller::Controller;
use crate::pastime::Pastime;

/// One foot has to be this much higher than the other to be the one in the air
/// (body heights).
const LIFTED: f32 = 0.012;

/// Whether `at` was passed within the last `delta` of something that repeats
/// every `period` (s).
#[must_use]
pub fn passes(time: f32, delta: f32, period: f32, at: f32) -> bool {
    let turns = |time: f32| ((time - at) / period).floor();
    turns(time) > turns(time - delta) && time >= at
}

/// Finds the steps: as soon as the other foot is the higher one, the first one
/// is down.
#[derive(Debug, Default)]
struct Steps {
    /// The left foot is in the air, or the right one.
    is_left_up: Option<bool>,
}

impl Steps {
    /// Where the feet are, `None` unless it walks on something.
    fn comes_down(&mut self, feet: Option<[Vec3; 2]>, height: f32) -> bool {
        let Some([left, right]) = feet else {
            self.is_left_up = None;
            return false;
        };
        let higher = left.y - right.y;
        if higher.abs() < LIFTED * height {
            return false;
        }
        let is_left_up = higher > 0.0;
        self.is_left_up.replace(is_left_up) == Some(!is_left_up)
    }
}

/// See the module.
#[derive(Debug, Default)]
pub struct Foley {
    steps: Steps,
}

impl Foley {
    /// What makes a sound in this frame.
    pub fn listen(&mut self, delta: f32, c: &Controller, pastime: &Pastime) -> Option<FoleySound> {
        let feet = c.is_stepping().then(|| c.rig().feet()).flatten();
        if self.steps.comes_down(feet, c.rig().height()) {
            return Some(FoleySound::Step);
        }
        if c.hammers(delta) {
            return Some(FoleySound::Hammer);
        }
        if crate::glass::knocks(delta, c) {
            return Some(FoleySound::Knock);
        }
        pastime.sound(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_once_in_a_period() {
        let frame = 1.0 / 60.0;
        let mut count = 0;
        let mut time = 0.0;
        while time < 20.0 {
            time += frame;
            count += u32::from(passes(time, frame, 8.0, 7.5));
        }
        assert_eq!(count, 2, "at 7.5 and 15.5");
    }

    #[test]
    fn two_steps_in_every_stride() {
        let mut steps = Steps::default();
        let mut count = 0;
        for frame in 0..600_u16 {
            // One stride in a second, 1.6 m tall.
            let swing = (f32::from(frame) / 60.0 * std::f32::consts::TAU).sin();
            let up = |swing: f32| Vec3::Y * (0.08 + 0.1 * swing.max(0.0));
            count += u32::from(steps.comes_down(Some([up(swing), up(-swing)]), 1.6));
        }
        assert_eq!(count, 19);
        assert!(!steps.comes_down(None, 1.6));
        let stands = Some([Vec3::ZERO, Vec3::Y * 0.01]);
        assert!(!steps.comes_down(stands, 1.6), "nothing moves");
    }
}

//! One figure takes over from the other: the old one waves and steps aside, the
//! new one steps in from the other side and waves too. If anything comes in
//! between, they just swap.

use glam::{Vec2, vec2};
use nudgeling_figure::Gesture;

use crate::controller::Controller;
use crate::geom::smoothstep;

/// The old one waves before it goes (s).
const WAVES_S: f32 = 1.3;
/// How long each of them takes for its steps (s).
const STEPS_S: f32 = 0.9;
/// How far they step, in body heights.
const STEPS: f32 = 0.7;
/// Room to the end of the floor, in body heights.
const MARGIN: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    None,
    Waves(f32),
    Goes(f32),
    Comes(f32),
}

#[derive(Debug, Default)]
pub struct Relay {
    phase: Phase,
    /// Where the old one stood.
    place: Vec2,
    /// Which way the old one goes: 1 right, -1 left.
    side: f32,
}

impl Relay {
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.phase != Phase::None
    }

    /// How much of the figure is to be seen.
    #[must_use]
    pub fn opacity(&self) -> f32 {
        match self.phase {
            Phase::None | Phase::Waves(_) => 1.0,
            Phase::Goes(time) => 1.0 - smoothstep(0.25, 1.0, time / STEPS_S),
            Phase::Comes(time) => smoothstep(0.0, 0.6, time / STEPS_S),
        }
    }

    /// The next figure is there. Whoever still waves is replaced later anyway.
    pub fn begin(&mut self, c: &mut Controller) {
        c.holds_model = true;
        if matches!(self.phase, Phase::Waves(_) | Phase::Goes(_)) {
            return;
        }
        c.stop_gesture();
        c.stop_moving();
        c.play(Gesture::Wave);
        self.phase = Phase::Waves(0.0);
        self.place = c.anchor;
        let room = |side: f32| (self.aside(side, c) - c.anchor.x).abs();
        self.side = if room(1.0) >= room(-1.0) { 1.0 } else { -1.0 };
    }

    /// Where steps to this side end.
    fn aside(&self, side: f32, c: &Controller) -> f32 {
        let height = c.height_px();
        let x = self.place.x + side * STEPS * height;
        (c.space.layout).walkable_x(self.place, x, MARGIN * height)
    }

    fn steps_to(x: f32, c: &mut Controller) {
        let speed = (x - c.anchor.x).abs() / STEPS_S;
        if speed > 1.0 {
            c.hurry_to(vec2(x, c.anchor.y), speed);
        }
    }

    pub fn update(&mut self, delta: f32, c: &mut Controller) {
        if self.phase == Phase::None {
            return;
        }
        if !c.is_free() || !c.visible {
            // It turns into the other one as soon as it can.
            c.holds_model = false;
            self.phase = Phase::None;
            return;
        }
        self.phase = match self.phase {
            Phase::None => return,
            Phase::Waves(time) if time < WAVES_S => Phase::Waves(time + delta),
            Phase::Waves(_) => {
                c.stop_gesture();
                Self::steps_to(self.aside(self.side, c), c);
                Phase::Goes(0.0)
            }
            Phase::Goes(time) if time < STEPS_S => Phase::Goes(time + delta),
            Phase::Goes(_) => {
                c.stop_moving();
                c.holds_model = false;
                c.update_model();
                c.teleport(vec2(self.aside(-self.side, c), self.place.y));
                Self::steps_to(self.place.x, c);
                Phase::Comes(0.0)
            }
            // A wave would stop it short of its place.
            Phase::Comes(time) if time < STEPS_S || c.is_walking() => Phase::Comes(time + delta),
            Phase::Comes(_) => {
                c.play(Gesture::Wave);
                Phase::None
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::test_rig::{DT, TestRig, controller, run};

    fn next(c: &mut Controller, relay: &mut Relay, name: &str) {
        let path = PathBuf::from(name);
        assert!(c.change_model(path.clone()));
        c.model_loaded(&path, Some(Box::new(TestRig::tall(1.5))));
        relay.begin(c);
    }

    fn play(c: &mut Controller, relay: &mut Relay, seconds: f32) -> f32 {
        let mut least = 1.0_f32;
        for _ in 0..(seconds / DT) as usize {
            run(c, DT);
            relay.update(DT, c);
            least = least.min(relay.opacity());
        }
        least
    }

    #[test]
    fn one_goes_and_the_other_comes() {
        let (mut c, mut relay) = (controller(), Relay::default());
        let place = c.anchor;
        next(&mut c, &mut relay, "other.glb");
        play(&mut c, &mut relay, 1.0);
        assert_ne!(c.model(), PathBuf::from("other.glb"), "still waves");
        let least = play(&mut c, &mut relay, 4.0);
        assert!(least < 0.05, "gone for a moment, {least}");
        assert_eq!(c.model(), PathBuf::from("other.glb"));
        assert!((c.anchor.x - place.x).abs() < 3.0, "at the same place");
        assert!(!relay.is_playing() && relay.opacity() == 1.0);
    }

    #[test]
    fn picked_up_they_just_swap() {
        let (mut c, mut relay) = (controller(), Relay::default());
        next(&mut c, &mut relay, "other.glb");
        play(&mut c, &mut relay, 0.5);
        c.pick_up(c.anchor);
        play(&mut c, &mut relay, 0.2);
        assert!(!relay.is_playing());
        c.let_go();
        play(&mut c, &mut relay, 4.0);
        assert_eq!(c.model(), PathBuf::from("other.glb"));
    }

    #[test]
    fn who_changes_their_mind_gets_the_last_one() {
        let (mut c, mut relay) = (controller(), Relay::default());
        next(&mut c, &mut relay, "other.glb");
        play(&mut c, &mut relay, 1.6);
        next(&mut c, &mut relay, "third.glb");
        play(&mut c, &mut relay, 4.0);
        assert_eq!(c.model(), PathBuf::from("third.glb"));
    }
}

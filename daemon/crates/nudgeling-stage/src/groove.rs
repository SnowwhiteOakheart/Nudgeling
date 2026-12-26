//! Moves to the music the computer plays. The daemon hears the beat, here the
//! figure bounces, sways and claps to it while it has nothing else to do.

use std::f32::consts::{PI, TAU};

use glam::{Vec3, vec3};
use nudgeling_protocol::MusicBeat;

use crate::controller::Controller;
use crate::geom::{lerp, move_toward, smoothstep};
use crate::pastime::Body;

/// Gets into it and out of it within this time (s).
const BLEND_S: f32 = 0.8;
/// Another move after this many beats.
const MOVE_BEATS: f32 = 16.0;
/// A new report shifts the beat by this share, unless it is far off.
const FOLLOWS: f32 = 0.35;
const FAR_OFF: f32 = 0.2;
/// Forgets the music if the daemon says nothing any more (s).
const PATIENCE_S: f32 = 12.0;

#[derive(Debug, Default)]
pub struct Groove {
    /// Seconds from beat to beat; `None` without music.
    period: Option<f32>,
    /// Beats since it began; whole numbers are on the beat.
    beats: f32,
    since_told: f32,
    weight: f32,
    /// It moves hands, knees or back right now.
    is_moving: bool,
}

impl Groove {
    pub fn set_beat(&mut self, beat: Option<MusicBeat>) {
        self.since_told = 0.0;
        let Some(beat) = beat.filter(|b| (200..=2000).contains(&b.period_ms)) else {
            self.period = None;
            return;
        };
        let period = beat.period_ms as f32 / 1000.0;
        let phase = 1.0 - (beat.next_ms as f32 / beat.period_ms as f32).fract();
        // From -0.5 to 0.5 beats.
        let off = (phase - self.beats + 0.5).rem_euclid(1.0) - 0.5;
        let is_new = self.period.is_none() || off.abs() > FAR_OFF;
        self.beats += if is_new { off } else { off * FOLLOWS };
        if self.beats < 0.0 {
            self.beats += 1.0;
        }
        self.period = Some(period);
    }

    /// Beats so far and seconds from one to the next.
    #[must_use]
    pub fn beat(&self) -> Option<(f32, f32)> {
        self.period.map(|period| (self.beats, period))
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.weight > 0.0
    }

    /// `is_blocked`: the figure does something else.
    pub fn update(&mut self, delta: f32, is_blocked: bool, c: &mut Controller) {
        self.since_told += delta;
        if self.since_told > PATIENCE_S {
            self.period = None;
        }
        let stands = c.is_free() && !c.is_walking();
        let sits = c.seated_on().is_some() && c.is_at_rest();
        let may = c.visible && !is_blocked && !c.is_gesturing() && !c.is_talking();
        let dances = self.period.is_some() && may && (stands || sits);
        let target = if dances { 1.0 } else { 0.0 };
        self.weight = move_toward(self.weight, target, delta / BLEND_S);
        if let Some(period) = self.period {
            self.beats += delta / period;
        }
        // Somebody else needs its body at once.
        if self.weight <= 0.0 || !(stands || sits) || is_blocked || c.is_gesturing() {
            self.weight = 0.0;
            self.stop(c, stands && !is_blocked);
            return;
        }
        self.is_moving = true;
        let share = smoothstep(0.0, 1.0, self.weight);
        // Lowest on the beat.
        let down = 0.5 + 0.5 * (TAU * self.beats).cos();
        let sway = (PI * self.beats).sin();
        if sits {
            c.rig_mut().set_effort(share * (0.05 + 0.13 * down), 0.0);
            return;
        }
        c.rig_mut().set_crouch(share * 0.12 * down);
        c.rig_mut().set_facing(share * 0.2 * sway);
        let body = Body::of(c);
        let (left, right) = hands((self.beats / MOVE_BEATS) as usize % 3, down, sway);
        c.rig_mut()
            .set_hand_targets(body.at(left), body.at(right), share);
    }

    fn stop(&mut self, c: &mut Controller, stands: bool) {
        if !std::mem::take(&mut self.is_moving) {
            return;
        }
        let at = c.rig().position();
        let rig = c.rig_mut();
        rig.set_hand_targets(at, at, 0.0);
        rig.set_effort(0.0, 0.0);
        if stands {
            rig.set_crouch(0.0);
            rig.set_facing(0.0);
        }
    }
}

/// Left and right hand, in body heights from between the eyes.
fn hands(kind: usize, down: f32, sway: f32) -> (Vec3, Vec3) {
    match kind {
        // Swings its arms.
        0 => (
            vec3(0.17, -0.31 + 0.04 * down, 0.13 + 0.06 * sway),
            vec3(-0.17, -0.31 + 0.04 * down, 0.13 - 0.06 * sway),
        ),
        // Claps on every beat.
        1 => {
            let apart = lerp(0.13, 0.022, down.powi(3));
            (vec3(apart, -0.2, 0.19), vec3(-apart, -0.2, 0.19))
        }
        // Arms up, from side to side.
        _ => (
            vec3(0.19 + 0.06 * sway, 0.09 - 0.03 * down, 0.07),
            vec3(-0.19 + 0.06 * sway, 0.09 - 0.03 * down, 0.07),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller_and_rig, run};
    use nudgeling_figure::Gesture;

    const BEAT: MusicBeat = MusicBeat {
        period_ms: 500,
        next_ms: 250,
    };

    #[test]
    fn bounces_on_the_beat_until_the_music_ends() {
        let (mut c, seen) = controller_and_rig();
        let mut groove = Groove::default();
        groove.set_beat(Some(BEAT));
        let mut play = |groove: &mut Groove, seconds: f32| {
            for _ in 0..(seconds / DT).round() as usize {
                run(&mut c, DT);
                groove.update(DT, false, &mut c);
            }
        };
        play(&mut groove, 2.25);
        let low = seen.borrow().crouch;
        play(&mut groove, 0.25);
        assert!(low > 0.11 && seen.borrow().crouch < 0.02, "{low}");
        assert!(seen.borrow().hands.2 > 0.9);
        groove.set_beat(None);
        play(&mut groove, 1.0);
        assert!(!groove.is_playing());
        assert_eq!((seen.borrow().crouch, seen.borrow().facing), (0.0, 0.0));
        assert_eq!(seen.borrow().hands.2, 0.0);
    }

    #[test]
    fn follows_the_daemon_gently_and_forgets_it() {
        let mut groove = Groove::default();
        groove.set_beat(Some(BEAT));
        assert!((groove.beats - 0.5).abs() < 1e-4);
        groove.set_beat(Some(MusicBeat {
            next_ms: 200,
            ..BEAT
        }));
        assert!((groove.beats - 0.535).abs() < 1e-3);
        let (mut c, _) = controller_and_rig();
        groove.update(PATIENCE_S + 1.0, false, &mut c);
        assert!(groove.period.is_none());
        groove.set_beat(Some(MusicBeat {
            period_ms: 3,
            next_ms: 0,
        }));
        assert!(groove.period.is_none(), "no music is that fast");
    }

    #[test]
    fn leaves_the_body_to_others() {
        let (mut c, seen) = controller_and_rig();
        let mut groove = Groove::default();
        groove.set_beat(Some(BEAT));
        for _ in 0..90 {
            run(&mut c, DT);
            groove.update(DT, false, &mut c);
        }
        assert!(groove.is_playing());
        c.play(Gesture::Wave);
        groove.update(DT, false, &mut c);
        assert!(!groove.is_playing() && seen.borrow().hands.2 == 0.0);
    }
}

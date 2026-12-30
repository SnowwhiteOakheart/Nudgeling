//! Moves to the music the computer plays. The daemon hears the beat, here the
//! figure is told to dance to it while it has nothing else to do; the steps are
//! in `nudgeling_figure::dancing`.

use nudgeling_figure::Gesture;
use nudgeling_figure::dancing::Beat;
use nudgeling_protocol::MusicBeat;

use crate::controller::Controller;
use crate::geom::move_toward;

/// Gets into it and out of it within this time (s).
const BLEND_S: f32 = 0.8;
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
        if let Some(period) = self.period {
            self.beats += delta / period;
        }
        // Told to dance it does so to the music, too.
        let is_told = c.gesture() == Some(Gesture::Dance);
        let stands = c.is_free() && !c.is_walking();
        let sits = c.seated_on().is_some() && c.is_at_rest();
        let is_idle = !is_blocked && !c.is_gesturing() && !c.is_talking();
        let may = c.visible && (stands || sits) && (is_idle || is_told);
        let beat = self.beat().filter(|_| may).map(|(beats, period)| Beat {
            beats,
            per_second: 1.0 / period,
        });
        let target = if beat.is_some() { 1.0 } else { 0.0 };
        self.weight = move_toward(self.weight, target, delta / BLEND_S);
        // Somebody else needs its body.
        if is_blocked || (c.is_gesturing() && !is_told) {
            self.weight = 0.0;
        }
        c.rig_mut().set_dancing(beat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::{DT, controller_and_rig, run};

    const BEAT: MusicBeat = MusicBeat {
        period_ms: 500,
        next_ms: 250,
    };

    #[test]
    fn dances_on_the_beat_until_the_music_ends() {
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
        let beat = seen.borrow().dancing.expect("it dances");
        assert!((beat.beats - 5.0).abs() < 0.05 && beat.per_second == 2.0);
        groove.set_beat(None);
        play(&mut groove, 1.0);
        assert!(!groove.is_playing() && seen.borrow().dancing.is_none());
    }

    #[test]
    fn dances_to_the_music_when_told_to() {
        let (mut c, seen) = controller_and_rig();
        let mut groove = Groove::default();
        c.play(Gesture::Dance);
        groove.update(DT, false, &mut c);
        assert!(seen.borrow().dancing.is_none(), "without music as it likes");
        groove.set_beat(Some(BEAT));
        groove.update(DT, false, &mut c);
        assert!(groove.is_playing() && seen.borrow().dancing.is_some());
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
        assert!(!groove.is_playing() && seen.borrow().dancing.is_none());
    }
}

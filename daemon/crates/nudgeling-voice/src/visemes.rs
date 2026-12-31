//! Lip-sync keyframes from synthesized audio alone.
//!
//! The mouth opens with the loudness of the voice (so it is exactly in sync
//! with what is heard) and takes the shape of the vowel that is heard, see
//! [`crate::formants`]. That works for every language, and for sounds without
//! words. Hisses hardly count: with an "s" the teeth are nearly closed.

use nudgeling_protocol::{Viseme, VisemeFrame};

use crate::formants::{Formants, STEP_MS, Sound};
use crate::wav::Pcm;

/// So many steps of [`Formants`] make a keyframe.
const STEPS: usize = 2;
#[allow(clippy::cast_possible_truncation)]
const HOP_MS: u32 = STEP_MS * STEPS as u32;
/// Envelope level (relative to the clip peak) below which the mouth closes.
const SILENCE_RATIO: f32 = 0.12;
/// Loudness (RMS) of quiet speech, until the clip shows how loud it is.
const QUIET: f32 = 0.05;
/// So much of the shape before stays: a mouth does not jump.
const LINGERS: f32 = 0.3;

/// In the order of [`Sound::vowels`].
const SHAPES: [Viseme; 5] = [Viseme::Aa, Viseme::Ih, Viseme::Ou, Viseme::Ee, Viseme::Oh];

/// Builds the keyframes for one clip, whose audio may come in pieces.
#[derive(Debug)]
pub struct LipSync {
    ears: Formants,
    /// Loudest hop so far.
    peak: f32,
    hops: u32,
    /// How much each shape fits, with what lingers.
    shape: [f32; 5],
    /// Heard, but no whole keyframe yet.
    rest: Vec<Sound>,
}

impl Default for LipSync {
    fn default() -> Self {
        Self::raised(1.0)
    }
}

impl LipSync {
    /// For a voice that was raised by this factor.
    #[must_use]
    pub fn raised(factor: f32) -> Self {
        Self {
            ears: Formants::new(factor),
            peak: QUIET,
            hops: 0,
            shape: [0.0; 5],
            rest: Vec::new(),
        }
    }

    /// Keyframes for the next piece of audio, timed from the start of the clip.
    /// The last few milliseconds wait for the piece after it.
    pub fn push(&mut self, pcm: &Pcm) -> Vec<VisemeFrame> {
        self.rest
            .extend(self.ears.push(&pcm.samples, pcm.sample_rate));
        let rest = self.rest.split_off(self.rest.len() / STEPS * STEPS);
        let heard = std::mem::replace(&mut self.rest, rest);
        self.peak = heard.iter().map(|s| s.level).fold(self.peak, f32::max);
        let mut frames: Vec<VisemeFrame> = heard.chunks(STEPS).map(|s| self.frame(s)).collect();
        // Merge consecutive silent frames to keep the message small.
        frames.dedup_by(|b, a| {
            let is_silent = a.viseme == Viseme::Sil && b.viseme == Viseme::Sil;
            if is_silent {
                a.duration_ms += b.duration_ms;
            }
            is_silent
        });
        frames
    }

    fn frame(&mut self, heard: &[Sound]) -> VisemeFrame {
        let start_ms = self.hops.saturating_mul(HOP_MS);
        self.hops += 1;
        let level = heard.iter().map(|s| s.level).fold(0.0, f32::max);
        let (viseme, weight) = if level <= self.peak * SILENCE_RATIO {
            self.shape = [0.0; 5];
            (Viseme::Sil, 0.0)
        } else {
            let all = heard.iter().map(|s| s.level).sum::<f32>().max(1e-6);
            let mut best = (0.0, Viseme::Aa);
            for (i, (fits, viseme)) in self.shape.iter_mut().zip(SHAPES).enumerate() {
                let now: f32 = heard.iter().map(|s| s.vowels[i] * s.level / all).sum();
                *fits = *fits * LINGERS + now * (1.0 - LINGERS);
                if *fits > best.0 {
                    best = (*fits, viseme);
                }
            }
            // Compress the dynamics a bit so quiet syllables still move the mouth.
            (best.1, (level / self.peak).sqrt().clamp(0.25, 1.0))
        };
        VisemeFrame {
            viseme,
            weight,
            start_ms,
            duration_ms: HOP_MS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formants::tests::says;

    #[test]
    fn the_mouth_takes_the_shape_of_what_is_heard() {
        let mut samples = vec![0.0f32; 4800]; // 200 ms silence @ 24 kHz
        samples.extend(says(&[0, 2, 3], 0.24, 200.0, 1.0));
        let mut lips = LipSync::default();
        // In pieces that end in the middle of a hop.
        let frames: Vec<_> = samples
            .chunks(5000)
            .flat_map(|piece| {
                lips.push(&Pcm {
                    sample_rate: 24_000,
                    samples: piece.to_vec(),
                })
            })
            .collect();
        assert_eq!((frames[0].viseme, frames[0].start_ms), (Viseme::Sil, 0));
        assert!(frames.is_sorted_by_key(|f| f.start_ms));
        for (at, viseme) in [(320, Viseme::Aa), (560, Viseme::Ou), (800, Viseme::Ee)] {
            let frame = frames
                .iter()
                .find(|f| (f.start_ms..f.start_ms + f.duration_ms).contains(&at))
                .expect("a frame");
            assert_eq!(frame.viseme, viseme, "at {at} ms");
            assert!(frame.weight > 0.5);
        }
    }

    #[test]
    fn the_mouth_stays_closed_in_silence() {
        let frames = LipSync::default().push(&Pcm {
            sample_rate: 16_000,
            samples: vec![0.0; 3200],
        });
        assert!(!frames.is_empty() && frames.iter().all(|f| f.viseme == Viseme::Sil));
    }
}

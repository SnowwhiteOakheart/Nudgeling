//! Lip-sync keyframes from synthesized audio and its text.
//!
//! Mouth opening follows the audio envelope (so it is exactly in sync with
//! what is heard); the mouth *shape* walks through the vowels of the text,
//! spread over the voiced frames. Phoneme timings from the TTS can replace
//! the shape heuristic later without changing the output format.

use nudgeling_protocol::{Viseme, VisemeFrame};

use crate::wav::Pcm;

/// Keyframe hop.
const HOP_MS: u32 = 50;
/// Envelope level (relative to the clip peak) below which the mouth closes.
const SILENCE_RATIO: f32 = 0.12;

/// Maps a character to a vowel viseme: Latin and Cyrillic letters. Characters
/// that stand for whole syllables get any shape, so that the mouth moves.
fn vowel(c: char) -> Option<Viseme> {
    Some(match c.to_lowercase().next().unwrap_or(c) {
        'a' | 'à' | 'á' | 'â' | 'ã' | 'а' | 'я' => Viseme::Aa,
        'e' | 'ä' | 'è' | 'é' | 'ê' | 'ë' | 'е' | 'ё' | 'э' => Viseme::Ee,
        'i' | 'y' | 'ì' | 'í' | 'î' | 'ï' | 'и' | 'ы' => Viseme::Ih,
        'o' | 'ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'о' => Viseme::Oh,
        'u' | 'ü' | 'ù' | 'ú' | 'û' | 'у' | 'ю' => Viseme::Ou,
        c if c >= '\u{3040}' && c.is_alphabetic() => match u32::from(c) % 5 {
            0 => Viseme::Aa,
            1 => Viseme::Ee,
            2 => Viseme::Ih,
            3 => Viseme::Oh,
            _ => Viseme::Ou,
        },
        _ => return None,
    })
}

/// A vowel and what follows it last about this many hops.
const HOPS_PER_VOWEL: usize = 4;
/// Loudness (RMS) of quiet speech, until the clip shows how loud it is.
const QUIET: f32 = 0.05;

/// Builds the keyframes for one clip, whose audio may come in pieces.
#[derive(Debug)]
pub struct LipSync {
    vowels: Vec<Viseme>,
    /// Loudest hop so far.
    peak: f32,
    voiced: usize,
    hops: u32,
    /// Audio that does not fill a hop yet.
    rest: Vec<f32>,
}

impl LipSync {
    /// For a clip that says `text`.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            vowels: text.chars().filter_map(vowel).collect(),
            peak: QUIET,
            voiced: 0,
            hops: 0,
            rest: Vec::new(),
        }
    }

    /// Keyframes for the next piece of audio, timed from the start of the clip.
    /// The last few milliseconds wait for the piece after it.
    pub fn push(&mut self, pcm: &Pcm) -> Vec<VisemeFrame> {
        let hop = (pcm.sample_rate * HOP_MS / 1000).max(1) as usize;
        self.rest.extend(&pcm.samples);
        let rest = self.rest.split_off(self.rest.len() / hop * hop);
        let samples = std::mem::replace(&mut self.rest, rest);
        let levels: Vec<f32> = samples
            .chunks(hop)
            .map(|c| {
                #[allow(clippy::cast_precision_loss)]
                let mean = c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32;
                mean.sqrt()
            })
            .collect();
        self.peak = levels.iter().copied().fold(self.peak, f32::max);
        let mut frames: Vec<VisemeFrame> = levels.iter().map(|l| self.frame(*l)).collect();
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

    fn frame(&mut self, level: f32) -> VisemeFrame {
        let start_ms = self.hops.saturating_mul(HOP_MS);
        self.hops += 1;
        let (viseme, weight) = if level <= self.peak * SILENCE_RATIO {
            (Viseme::Sil, 0.0)
        } else {
            let index = self.voiced / HOPS_PER_VOWEL % self.vowels.len().max(1);
            self.voiced += 1;
            // Compress the dynamics a bit so quiet syllables still move the mouth.
            let weight = (level / self.peak).sqrt().clamp(0.25, 1.0);
            (*self.vowels.get(index).unwrap_or(&Viseme::Aa), weight)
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

    #[test]
    fn silence_and_speech_alternate() {
        let mut samples = vec![0.0f32; 4800]; // 200 ms silence @ 24 kHz
        samples.extend((0..9600).map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f32 / 24_000.0;
            (t * 200.0 * std::f32::consts::TAU).sin() * 0.5
        }));
        let mut lips = LipSync::new("Hallo du");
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
        assert_eq!(frames[0].viseme, Viseme::Sil);
        assert_eq!(frames[0].duration_ms, 200);
        let voiced: Vec<_> = frames.iter().filter(|f| f.viseme != Viseme::Sil).collect();
        assert_eq!(voiced.len(), 8);
        assert_eq!(voiced[0].viseme, Viseme::Aa);
        assert_eq!(voiced[4].viseme, Viseme::Oh);
        assert!(voiced.is_sorted_by_key(|f| f.start_ms) && voiced[0].start_ms == 200);
    }

    #[test]
    fn the_mouth_stays_closed_in_silence() {
        let frames = LipSync::new("x").push(&Pcm {
            sample_rate: 16_000,
            samples: vec![0.0; 1600],
        });
        assert!(frames.iter().all(|f| f.viseme == Viseme::Sil));
    }
}

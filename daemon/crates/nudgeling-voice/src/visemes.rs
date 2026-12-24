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

/// Builds viseme keyframes for one spoken chunk.
#[must_use]
pub fn from_audio(pcm: &Pcm, text: &str) -> Vec<VisemeFrame> {
    let hop = (pcm.sample_rate * HOP_MS / 1000).max(1) as usize;
    let envelope: Vec<f32> = pcm
        .samples
        .chunks(hop)
        .map(|c| {
            #[allow(clippy::cast_precision_loss)]
            let mean = c.iter().map(|s| s * s).sum::<f32>() / c.len().max(1) as f32;
            mean.sqrt()
        })
        .collect();
    let peak = envelope.iter().copied().fold(0.0f32, f32::max);
    if peak <= f32::EPSILON {
        return Vec::new();
    }
    let vowels: Vec<Viseme> = text.chars().filter_map(vowel).collect();
    let voiced = envelope
        .iter()
        .filter(|e| **e > peak * SILENCE_RATIO)
        .count()
        .max(1);

    let mut frames = Vec::with_capacity(envelope.len());
    let mut voiced_index = 0usize;
    for (i, level) in envelope.iter().enumerate() {
        let start_ms = u32::try_from(i).unwrap_or(u32::MAX).saturating_mul(HOP_MS);
        if *level <= peak * SILENCE_RATIO {
            frames.push(VisemeFrame {
                viseme: Viseme::Sil,
                weight: 0.0,
                start_ms,
                duration_ms: HOP_MS,
            });
            continue;
        }
        let shape = if vowels.is_empty() {
            Viseme::Aa
        } else {
            vowels[(voiced_index * vowels.len() / voiced).min(vowels.len() - 1)]
        };
        voiced_index += 1;
        // Compress the dynamics a bit so quiet syllables still move the mouth.
        let weight = (level / peak).sqrt().clamp(0.25, 1.0);
        frames.push(VisemeFrame {
            viseme: shape,
            weight,
            start_ms,
            duration_ms: HOP_MS,
        });
    }
    // Merge consecutive silent frames to keep the message small.
    frames.dedup_by(|b, a| {
        if a.viseme == Viseme::Sil && b.viseme == Viseme::Sil {
            a.duration_ms += b.duration_ms;
            true
        } else {
            false
        }
    });
    frames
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
        let frames = from_audio(
            &Pcm {
                sample_rate: 24_000,
                samples,
            },
            "Hallo du",
        );
        assert_eq!(frames[0].viseme, Viseme::Sil);
        assert_eq!(frames[0].duration_ms, 200);
        let voiced: Vec<_> = frames.iter().filter(|f| f.viseme != Viseme::Sil).collect();
        assert_eq!(voiced.len(), 8);
        assert_eq!(voiced[0].viseme, Viseme::Aa);
        assert_eq!(voiced.last().map(|f| f.viseme), Some(Viseme::Ou));
    }

    #[test]
    fn silent_clip_has_no_frames() {
        assert!(
            from_audio(
                &Pcm {
                    sample_rate: 16_000,
                    samples: vec![0.0; 1600]
                },
                "x"
            )
            .is_empty()
        );
    }
}

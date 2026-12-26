//! Lets speech go faster or slower without changing its pitch. The speech
//! server has no pace of its own for the voices it is used with.
//!
//! WSOLA: overlapping pieces of the sound are laid closer together or further
//! apart, each one moved a little to where its wave goes on from the one
//! before. It works on a stream, piece by piece.

use crate::wav::Pcm;

/// Slowest and fastest, in percent. Beyond this it is no longer clean.
pub const PACES: std::ops::RangeInclusive<u8> = 75..=130;

/// Length of a piece, in seconds; the next one begins at its middle.
const PIECE_S: f32 = 0.03;
/// So far it may be moved to fit, in seconds: one wave of the deepest voices.
const MOVES_S: f32 = 0.0085;

/// Changes the pace of one utterance.
#[derive(Debug)]
pub struct Stretch {
    /// 1.0 = as it is.
    speed: f64,
    rate: u32,
    /// What came in and is still needed.
    input: Vec<f32>,
    /// Where `input` begins in the utterance.
    begins: usize,
    /// Where the last piece was taken from.
    last: Option<usize>,
    /// Pieces so far.
    count: u32,
}

impl Stretch {
    /// `percent`: 100 = as it is, more = faster.
    #[must_use]
    pub fn new(percent: u8) -> Self {
        Self {
            speed: f64::from(percent.clamp(*PACES.start(), *PACES.end())) / 100.0,
            rate: 0,
            input: Vec::new(),
            begins: 0,
            last: None,
            count: 0,
        }
    }

    fn changes(&self) -> bool {
        (self.speed - 1.0).abs() > 0.001
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn samples(&self, seconds: f32) -> usize {
        // The rate of a sound is far below what is exact here.
        (f64::from(self.rate) * f64::from(seconds)) as usize
    }

    /// Half a piece.
    fn half(&self) -> usize {
        self.samples(PIECE_S / 2.0).max(1)
    }

    /// The samples from `at` in the utterance on.
    fn from(&self, at: usize) -> &[f32] {
        self.input.get(at - self.begins..).unwrap_or_default()
    }

    /// Takes the next piece of the utterance; returns what is ready. All pieces
    /// have the same rate.
    pub fn push(&mut self, pcm: Pcm) -> Pcm {
        if !self.changes() || pcm.samples.is_empty() {
            return pcm;
        }
        self.rate = pcm.sample_rate;
        self.input.extend(pcm.samples);
        let (half, moves) = (self.half(), self.samples(MOVES_S));
        let mut out = Vec::new();
        loop {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let wanted = (f64::from(self.count) * half as f64 * self.speed) as usize;
            // The best place may be a little later, and the wave to go on with
            // has to be there, too.
            let needed = (wanted + moves).max(self.last.unwrap_or(0) + half) + 2 * half;
            if self.begins + self.input.len() < needed {
                break;
            }
            let at = match self.last {
                None => wanted,
                Some(last) => {
                    let goes_on = &self.from(last + half)[..half];
                    let earliest = wanted.saturating_sub(moves).max(self.begins);
                    let around = &self.from(earliest)[..wanted + moves - earliest + half];
                    let at = earliest + best_fit(goes_on, around);
                    // From the wave of the last piece over to that of this one.
                    let new = &self.from(at)[..half];
                    out.extend(goes_on.iter().zip(new).enumerate().map(|(i, (old, new))| {
                        #[allow(clippy::cast_precision_loss)]
                        let share = (i as f32 + 0.5) / half as f32;
                        let share = 0.5 - 0.5 * (std::f32::consts::PI * share).cos();
                        old + (new - old) * share
                    }));
                    at
                }
            };
            if self.last.is_none() {
                out.extend_from_slice(&self.from(at)[..half]);
            }
            self.last = Some(at);
            self.count += 1;
            // What neither the next search nor the last wave needs.
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let next = (f64::from(self.count) * half as f64 * self.speed) as usize;
            let keep = next.saturating_sub(moves).min(at + half);
            let gone = keep.saturating_sub(self.begins).min(self.input.len());
            self.input.drain(..gone);
            self.begins += gone;
        }
        Pcm {
            sample_rate: self.rate,
            samples: out,
        }
    }

    /// The utterance is complete: returns its end.
    pub fn finish(&mut self) -> Option<Pcm> {
        if self.rate == 0 {
            return None;
        }
        let rest = self.last.map_or(self.begins, |last| last + self.half());
        let samples = self.from(rest).to_vec();
        let sample_rate = std::mem::take(&mut self.rate);
        self.input.clear();
        (!samples.is_empty()).then_some(Pcm {
            sample_rate,
            samples,
        })
    }
}

/// Where in `around` the wave is most like `wave`.
fn best_fit(wave: &[f32], around: &[f32]) -> usize {
    /// Every other sample is enough to compare.
    const STEP: usize = 2;
    let mut best = (0, f32::MIN);
    for (at, piece) in around.windows(wave.len()).enumerate() {
        let (mut both, mut energy) = (0.0, 1e-6);
        for (a, b) in wave.iter().zip(piece).step_by(STEP) {
            both += a * b;
            energy += b * b;
        }
        let likeness = both / energy.sqrt();
        if likeness > best.1 {
            best = (at, likeness);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::silero::tests::voice;
    use crate::wav::resample;

    const RATE: u32 = 24_000;

    fn stretched(samples: &[f32], percent: u8, piece: usize) -> Vec<f32> {
        let mut stretch = Stretch::new(percent);
        let mut out = Vec::new();
        for piece in samples.chunks(piece) {
            let pcm = Pcm {
                sample_rate: RATE,
                samples: piece.to_vec(),
            };
            out.extend(stretch.push(pcm).samples);
        }
        out.extend(stretch.finish().map(|p| p.samples).unwrap_or_default());
        out
    }

    #[allow(clippy::cast_precision_loss)]
    fn tone(hz: f32, seconds: u16) -> Vec<f32> {
        (0..usize::from(seconds) * RATE as usize)
            .map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin())
            .collect()
    }

    /// Share of the energy that is not a tone of `hz`, in pieces of 50 ms.
    #[allow(clippy::cast_precision_loss)]
    fn impurity(samples: &[f32], hz: f32) -> f32 {
        let pieces = samples.as_chunks::<1200>().0.iter();
        let count = pieces.len() as f32;
        let sum: f32 = pieces
            .map(|piece| {
                let (mut s, mut c, mut all) = (0.0, 0.0, 0.0);
                for (i, v) in piece.iter().enumerate() {
                    let (sin, cos) = (std::f32::consts::TAU * hz * i as f32 / 24_000.0).sin_cos();
                    s += v * sin;
                    c += v * cos;
                    all += v * v;
                }
                1.0 - 2.0 * (s * s + c * c) / (all * piece.len() as f32)
            })
            .sum();
        sum / count
    }

    /// Mean length of the waves of a voice of about 120 Hz, in samples, and how
    /// much each one is like the next (1 = the same).
    #[allow(clippy::cast_precision_loss)]
    fn waves(samples: &[f32]) -> (f32, f32) {
        const PIECE: usize = 720;
        let (mut length, mut likeness, mut count) = (0.0, 0.0, 0.0);
        for at in (0..samples.len() - PIECE - 260).step_by(240) {
            let piece = &samples[at..at + PIECE];
            let like = |lag: usize| -> f32 {
                let later = &samples[at + lag..at + lag + PIECE];
                let product = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum();
                let both: f32 = product(piece, later);
                let energy: f32 = product(piece, piece);
                let other: f32 = product(later, later);
                both / (energy * other).sqrt().max(1e-9)
            };
            let best = (165..250).max_by(|a, b| like(*a).total_cmp(&like(*b)));
            let best = best.unwrap_or(165);
            length += best as f32;
            likeness += like(best);
            count += 1.0;
        }
        (length / count, likeness / count)
    }

    #[test]
    #[allow(clippy::cast_precision_loss)]
    fn keeps_the_pitch_and_changes_the_length() {
        for percent in [75, 85, 95, 110, 120, 130] {
            for hz in [120.0, 200.0, 440.0] {
                let sound = tone(hz, 2);
                let out = stretched(&sound, percent, 1920);
                let ratio = sound.len() as f32 / out.len() as f32;
                let wanted = f32::from(percent) / 100.0;
                assert!((ratio - wanted).abs() < 0.03, "{percent}: {ratio}");
                let dirt = impurity(&out, hz);
                assert!(dirt < 0.005, "{percent} % of {hz} Hz: {dirt}");
            }
        }
    }

    #[test]
    fn a_voice_stays_a_clean_voice() {
        let sound = resample(&voice(2000, 0.3), 16_000, RATE);
        let steepest = |s: &[f32]| {
            s.windows(2)
                .fold(0.0, |m: f32, w| m.max((w[1] - w[0]).abs()))
        };
        let peak = |s: &[f32]| s.iter().fold(0.0, |m: f32, v| m.max(v.abs()));
        for percent in [75, 90, 115, 130] {
            let out = stretched(&sound, percent, 1920);
            assert!(peak(&out) <= 1.05 * peak(&sound), "{percent}");
            // A seam would jump.
            assert!(steepest(&out) <= 1.1 * steepest(&sound), "{percent}");
            let (before, after) = (waves(&sound), waves(&out));
            assert!(
                (after.0 / before.0 - 1.0).abs() < 0.02,
                "{percent}: {after:?}"
            );
            // Echoes and roughness would show here. Faster speech changes from
            // wave to wave a little more by itself.
            assert!(after.1 > before.1 - 0.05, "{percent}: {before:?} {after:?}");
        }
    }

    #[test]
    fn the_size_of_the_pieces_does_not_matter() {
        let sound = resample(&voice(700, 0.3), 16_000, RATE);
        let whole = stretched(&sound, 120, usize::MAX);
        for piece in [100, 777, 4800] {
            assert_eq!(stretched(&sound, 120, piece), whole, "{piece}");
        }
        assert_eq!(stretched(&sound, 100, 777), sound, "as it is");
        // Shorter than one piece: nothing is lost.
        assert_eq!(stretched(&sound[..200], 120, 50), sound[..200]);
        assert!(Stretch::new(120).finish().is_none());
    }
}

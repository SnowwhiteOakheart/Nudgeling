//! Which vowel somebody says, from the sound alone: a vowel is where the two
//! lowest resonances of the mouth are.
//!
//! After the lip-sync of Uvi (<https://github.com/uviapp/uvi>, MIT, see
//! `LICENSE-uvi.txt`).

use std::f32::consts::{PI, TAU};

/// The sound is looked at at this rate (Hz): all resonances that tell vowels
/// apart are below half of it.
const RATE: u32 = 8000;
/// Samples looked at together, and how far the next ones are away (20 ms).
const WINDOW: usize = 240;
const STEP: usize = 160;
/// The same in milliseconds.
pub const STEP_MS: u32 = 1000 * STEP as u32 / RATE;
/// Order of the linear prediction.
const ORDER: usize = 10;
/// The envelope is taken at so many frequencies from the lowest one on (Hz).
const BINS: usize = 65;
const LOWEST_HZ: f32 = 180.0;
const BIN_HZ: f32 = 45.0;
/// Where the two resonances are for a, i, u, e and o (Hz).
const VOWELS: [[f32; 2]; 5] = [
    [760.0, 1380.0],
    [300.0, 2350.0],
    [360.0, 880.0],
    [500.0, 2050.0],
    [525.0, 1030.0],
];
/// How far beside it a resonance may be (natural logarithm).
const SPREAD: [f32; 2] = [0.24, 0.21];
/// The filter for the lower rate reaches so far to both sides (samples of
/// [`RATE`]) and ends at this frequency (Hz).
const REACH: f32 = 8.0;
const CUT_HZ: f32 = 3600.0;

/// How loud it is, and how much it sounds like a, i, u, e and o (sum 1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sound {
    /// RMS without hisses.
    pub level: f32,
    /// In the order of the description.
    pub vowels: [f32; 5],
}

/// Listens to one clip, whose audio may come in pieces.
#[derive(Debug)]
pub struct Formants {
    /// All resonances are higher by this factor.
    pitch: f32,
    /// Audio at its own rate that is still needed, and where in it the next
    /// sample of [`RATE`] is.
    raw: Vec<f32>,
    next: f64,
    /// The same at [`RATE`].
    slow: Vec<f32>,
    hann: Vec<f32>,
}

impl Formants {
    /// For a voice that was raised by this factor; `1.0` as it is.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn new(pitch: f32) -> Self {
        let hann = |i| 0.5 - 0.5 * (TAU * i as f32 / (WINDOW - 1) as f32).cos();
        Self {
            pitch: pitch.max(0.1),
            raw: Vec::new(),
            next: 0.0,
            // The first window is centred on the beginning.
            slow: vec![0.0; WINDOW / 2],
            hann: (0..WINDOW).map(hann).collect(),
        }
    }

    /// What is heard every 20 ms in this piece. The last few milliseconds wait
    /// for the piece after it.
    pub fn push(&mut self, samples: &[f32], rate: u32) -> Vec<Sound> {
        self.slow_down(samples, rate);
        let mut heard = Vec::new();
        let mut from = 0;
        while let Some(window) = self.slow.get(from..from + WINDOW) {
            heard.push(self.listen(window));
            from += STEP;
        }
        self.slow.drain(..from);
        heard
    }

    /// Brings it to [`RATE`] without folding the hisses down.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn slow_down(&mut self, samples: &[f32], rate: u32) {
        if rate == 0 {
            return;
        }
        self.raw.extend(samples);
        let step = f64::from(rate) / f64::from(RATE);
        let reach = f64::from(REACH) * step.max(1.0);
        let cut = (2.0 * CUT_HZ / rate as f32).min(1.0);
        while self.next + reach < self.raw.len() as f64 {
            let (first, last) = ((self.next - reach).max(0.0), self.next + reach);
            let (mut sum, mut all) = (0.0, 0.0);
            for i in first.ceil() as usize..=last as usize {
                let away = (i as f64 - self.next) as f32;
                let turn = PI * away * cut;
                let sinc = if turn.abs() < 1e-4 {
                    1.0
                } else {
                    turn.sin() / turn
                };
                let weight = sinc * (0.5 + 0.5 * (PI * away / reach as f32).cos());
                sum += self.raw[i] * weight;
                all += weight;
            }
            self.slow.push(sum / all);
            self.next += step;
        }
        let done = (self.next - reach).max(0.0) as usize;
        self.raw.drain(..done.min(self.raw.len()));
        self.next -= done as f64;
    }

    #[allow(clippy::cast_precision_loss)]
    fn listen(&self, window: &[f32]) -> Sound {
        let mut power = 0.0;
        let mut before = 0.0;
        let mut signal = [0.0; WINDOW];
        for ((out, sample), hann) in signal.iter_mut().zip(window).zip(&self.hann) {
            power += sample * sample * hann;
            // Speech gets weaker towards the high notes.
            *out = (sample - 0.94 * before) * hann;
            before = *sample;
        }
        let level = (power / (WINDOW / 2) as f32).sqrt();
        if level < 1e-4 {
            return Sound::default();
        }
        let envelope = envelope(&signal);
        let first = peak(&envelope, 225.0 * self.pitch, 935.0 * self.pitch);
        let lowest = (720.0 * self.pitch).max(first + 170.0 * self.pitch);
        let second = peak(&envelope, lowest, 2950.0 * self.pitch);
        let mut vowels = VOWELS.map(|at| {
            let away = |heard: f32, i: usize| (heard / self.pitch / at[i]).ln() / SPREAD[i];
            (-0.5 * (away(first, 0).powi(2) + away(second, 1).powi(2))).exp()
        });
        let sum = vowels.iter().sum::<f32>().max(1e-12);
        vowels.iter_mut().for_each(|v| *v /= sum);
        Sound { level, vowels }
    }
}

/// How strong each frequency is, smoothed to the resonances: linear prediction
/// after Levinson and Durbin.
#[allow(clippy::cast_precision_loss)]
fn envelope(signal: &[f32; WINDOW]) -> [f32; BINS] {
    let mut like = [0.0; ORDER + 1];
    for (lag, like) in like.iter_mut().enumerate() {
        *like = signal.iter().zip(&signal[lag..]).map(|(a, b)| a * b).sum();
    }
    let mut filter = [0.0; ORDER + 1];
    filter[0] = 1.0;
    let mut error = like[0] * 1.001 + 1e-10;
    for i in 1..=ORDER {
        let sum: f32 = like[i] + (1..i).map(|j| filter[j] * like[i - j]).sum::<f32>();
        let mirror = (-sum / error).clamp(-0.98, 0.98);
        let before = filter;
        for j in 1..i {
            filter[j] = before[j] + mirror * before[i - j];
        }
        filter[i] = mirror;
        error = (error * (1.0 - mirror * mirror)).max(1e-10);
    }
    std::array::from_fn(|bin| {
        let turn = TAU * (LOWEST_HZ + BIN_HZ * bin as f32) / RATE as f32;
        let (mut re, mut im) = (0.0, 0.0);
        for (j, factor) in filter.iter().enumerate() {
            re += factor * (turn * j as f32).cos();
            im += factor * (turn * j as f32).sin();
        }
        1.0 / (re * re + im * im + 1e-8)
    })
}

/// The lowest clear resonance between these frequencies (Hz).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn peak(envelope: &[f32; BINS], from: f32, to: f32) -> f32 {
    let bin = |hz: f32| ((hz - LOWEST_HZ) / BIN_HZ).max(1.0);
    let last = (bin(to) as usize).min(BINS - 2);
    let bins = (bin(from).ceil() as usize).min(last)..=last;
    let is_peak = |i: &usize| {
        let at = envelope[*i];
        at >= envelope[i - 1] && at >= envelope[i + 1]
    };
    let highest = (bins.clone().filter(is_peak))
        .map(|i| envelope[i])
        .fold(0.0, f32::max);
    let clear = |i: &usize| is_peak(i) && envelope[*i] >= highest * 0.1;
    let found = bins.clone().find(clear).or_else(|| {
        // It only rises or falls.
        bins.max_by(|a, b| envelope[*a].total_cmp(&envelope[*b]))
    });
    LOWEST_HZ + BIN_HZ * found.unwrap_or(last) as f32
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Somebody says one vowel after the other, each for `secs`, at 24 kHz.
    pub(crate) fn says(vowels: &[usize], secs: f32, voice: f32, pitch: f32) -> Vec<f32> {
        const RATE: f32 = 24_000.0;
        let mut out = Vec::new();
        for vowel in vowels {
            let [first, second] = VOWELS[*vowel].map(|hz| hz * pitch);
            let count = (secs * RATE) as usize;
            // The voice is a row of beats, softened like the vocal cords do it.
            let (mut beat, mut soft) = (0.0, 0.0);
            let mut sound: Vec<f32> = (0..count)
                .map(|_| {
                    beat += voice * pitch / RATE;
                    let push = if beat >= 1.0 { 1.0 } else { 0.0 };
                    beat = beat.fract();
                    soft = soft * 0.95 + push;
                    soft
                })
                .collect();
            for (hz, wide) in [(first, 80.0), (second, 110.0), (3000.0 * pitch, 180.0)] {
                let keeps = (-PI * wide / RATE).exp();
                let (a, b) = (2.0 * keeps * (TAU * hz / RATE).cos(), -keeps * keeps);
                let (mut one, mut two) = (0.0, 0.0);
                for sample in &mut sound {
                    let now = *sample * (1.0 - a - b) + a * one + b * two;
                    (two, one) = (one, now);
                    *sample = now;
                }
            }
            let loudest = sound.iter().fold(1e-6f32, |a, b| a.max(b.abs()));
            out.extend(sound.iter().map(|s| s / loudest * 0.4));
        }
        out
    }

    fn best(sound: &Sound) -> usize {
        let vowels = sound.vowels;
        (0..5)
            .max_by(|a, b| vowels[*a].total_cmp(&vowels[*b]))
            .expect("five")
    }

    #[test]
    fn hears_the_five_vowels_of_low_and_high_voices() {
        for (voice, pitch) in [(110.0, 1.0), (210.0, 1.0), (210.0, 1.2)] {
            for vowel in 0..5 {
                let heard = Formants::new(pitch).push(&says(&[vowel], 0.3, voice, pitch), 24_000);
                let right = heard.iter().filter(|s| best(s) == vowel).count();
                assert!(right * 10 >= heard.len() * 8, "{vowel} at {voice}: {right}");
            }
        }
    }

    #[test]
    fn pieces_sound_like_the_whole() {
        let sound = says(&[0, 1, 4], 0.2, 180.0, 1.0);
        let whole = Formants::new(1.0).push(&sound, 24_000);
        assert!((28..=30).contains(&whole.len()), "{}", whole.len());
        let mut listens = Formants::new(1.0);
        let pieces: Vec<Sound> = sound
            .chunks(777)
            .flat_map(|piece| listens.push(piece, 24_000))
            .collect();
        assert_eq!(pieces.len(), whole.len());
        for (a, b) in pieces.iter().zip(&whole) {
            assert!((a.level - b.level).abs() < 1e-3);
        }
    }

    #[test]
    fn hisses_are_quiet_and_nonsense_does_no_harm() {
        let hiss: Vec<f32> = (0..12_000)
            .map(|i| (TAU * 7000.0 * i as f32 / 24_000.0).sin() * 0.5)
            .collect();
        let heard = Formants::new(1.0).push(&hiss, 24_000);
        assert!(heard[3..].iter().all(|s| s.level < 0.01));
        assert!(Formants::new(0.0).push(&hiss, 0).is_empty());
        let still = Formants::new(1.0).push(&[0.0; 4000], 16_000);
        assert!(!still.is_empty() && still.iter().all(|s| *s == Sound::default()));
    }
}

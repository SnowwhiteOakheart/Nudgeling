//! Finds the beat of the music that is playing.
//!
//! Only the loudness counts, a hundred values a second and the last eight
//! seconds of them. The sound itself is neither kept nor passed on.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::audio::AudioError;

/// Loudness values per second.
const RATE: usize = 100;
/// Length of what it remembers.
const KEPT: usize = 8 * RATE;
/// It looks for a beat this often, and not before it heard this much.
const LOOK_EVERY: usize = RATE / 2;
const LEAST: usize = 5 * RATE;
/// Time between two beats: 65 to 180 a minute.
const PERIODS: std::ops::RangeInclusive<usize> = 33..=92;
/// People tap about this fast.
const USUAL: f32 = 52.0;
/// From here on it is a rhythm and not speech or noise.
const CLEAR: f32 = 0.3;
/// Quieter is silence.
const SILENT: f32 = 1e-4;

/// The beat right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// From one beat to the next.
    pub period: Duration,
    /// When there was one.
    pub at: Instant,
    /// How clear it is, `0.0..=1.0`.
    pub clarity: f32,
}

/// The pure part: samples in, beat out.
#[derive(Debug)]
struct Tracker {
    samples_per_value: usize,
    /// Slow average, leaves the bass.
    low: f32,
    keep_low: f32,
    /// Sum and number of samples of the running value.
    sum: (f32, f32),
    count: usize,
    last: (f32, f32),
    /// How much louder it became, per value.
    rises: VecDeque<f32>,
    since_look: usize,
    level: f32,
}

/// Values between two beats, values since the last one, clarity.
type Found = (f32, f32, f32);

impl Tracker {
    fn new(sample_rate: u32) -> Self {
        #[allow(clippy::cast_precision_loss)]
        let keep_low = (-std::f32::consts::TAU * 150.0 / sample_rate.max(1) as f32).exp();
        Self {
            samples_per_value: (sample_rate as usize / RATE).max(1),
            low: 0.0,
            keep_low,
            sum: (0.0, 0.0),
            count: 0,
            last: (0.0, 0.0),
            rises: VecDeque::with_capacity(KEPT),
            since_look: 0,
            level: 0.0,
        }
    }

    /// `Some` if it looked for a beat just now; the inner one is what it found.
    fn hear(&mut self, sample: f32) -> Option<Option<Found>> {
        self.low = sample + self.keep_low * (self.low - sample);
        self.sum.0 += self.low * self.low;
        self.sum.1 += sample * sample;
        self.count += 1;
        if self.count < self.samples_per_value {
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        let count = self.count as f32;
        let loud = (self.sum.0 / count, self.sum.1 / count);
        self.sum = (0.0, 0.0);
        self.count = 0;
        self.level = 0.98 * self.level + 0.02 * loud.1.sqrt();
        let log = (((loud.0 + 1e-7).ln()), (loud.1 + 1e-7).ln());
        let rise = (log.0 - self.last.0).max(0.0) + 0.5 * (log.1 - self.last.1).max(0.0);
        self.last = log;
        if self.rises.len() == KEPT {
            self.rises.pop_front();
        }
        self.rises.push_back(rise.min(4.0));
        self.since_look += 1;
        if self.since_look < LOOK_EVERY || self.rises.len() < LEAST {
            return None;
        }
        self.since_look = 0;
        Some(self.look())
    }

    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn look(&self) -> Option<Found> {
        if self.level < SILENT {
            return None;
        }
        let mean = self.rises.iter().sum::<f32>() / self.rises.len() as f32;
        // A little blurred, so that a beat need not be exact.
        let x: Vec<f32> = (0..self.rises.len())
            .map(|i| {
                let at = |i: usize| self.rises.get(i).copied().unwrap_or(mean) - mean;
                0.25 * at(i.wrapping_sub(1)) + 0.5 * at(i) + 0.25 * at(i + 1)
            })
            .collect();
        let power = x.iter().map(|v| v * v).sum::<f32>();
        if power <= f32::EPSILON {
            return None;
        }
        let alike = |lag: usize| {
            let sum: f32 = x[lag..].iter().zip(&x).map(|(a, b)| a * b).sum();
            sum / power * x.len() as f32 / (x.len() - lag) as f32
        };
        // A beat is also there after two and four of them.
        let score = |lag: usize| {
            let usual = (lag as f32 / USUAL).ln();
            (alike(lag) + 0.6 * alike(2 * lag) + 0.4 * alike(4 * lag)) / 2.0
                * (-0.5 * (usual / 0.7).powi(2)).exp()
        };
        let best = PERIODS.max_by(|a, b| score(*a).total_cmp(&score(*b)))?;
        let clarity = alike(best).max(alike(2 * best));
        if clarity < CLEAR {
            return None;
        }
        // Between the values: the top of the parabola through three of them.
        let far = 4 * best;
        let around = (far - 3..=far + 3).max_by(|a, b| alike(*a).total_cmp(&alike(*b)))?;
        let (a, b, c) = (alike(around - 1), alike(around), alike(around + 1));
        let bend = a - 2.0 * b + c;
        let shift = if bend < 0.0 {
            0.5 * (a - c) / bend
        } else {
            0.0
        };
        let period = (around as f32 + shift.clamp(-0.5, 0.5)) / 4.0;
        // Where the beats fall, counted back from now.
        let hits = |phase: usize| {
            let mut sum = 0.0;
            let mut back = phase as f32;
            while (back as usize) < x.len() {
                sum += x[x.len() - 1 - back as usize];
                back += period;
            }
            sum
        };
        let phase = (0..period as usize).max_by(|a, b| hits(*a).total_cmp(&hits(*b)))?;
        Some((period, phase as f32, clarity.min(1.0)))
    }
}

/// Listens to what the speakers play until it is dropped.
#[derive(Debug)]
pub struct BeatListener {
    stop: Arc<AtomicBool>,
    beat: Arc<Mutex<Option<Beat>>>,
    thread: Option<JoinHandle<()>>,
}

impl BeatListener {
    /// Opens the default output device for listening. May take a moment.
    ///
    /// # Errors
    /// No device, or the system does not let anybody listen to it.
    pub fn start() -> Result<Self, AudioError> {
        let stop = Arc::new(AtomicBool::new(false));
        let beat = Arc::new(Mutex::new(None));
        let (tx, rx) = std::sync::mpsc::channel();
        let (stops, found) = (Arc::clone(&stop), Arc::clone(&beat));
        let thread = std::thread::Builder::new()
            .name("nudgeling-beat".into())
            .spawn(move || {
                let open = || {
                    *found.lock().unwrap_or_else(PoisonError::into_inner) = None;
                    let found = Arc::clone(&found);
                    let mut tracker: Option<Tracker> = None;
                    crate::audio::listen_to_output(move |samples, sample_rate| {
                        let tracker = tracker.get_or_insert_with(|| Tracker::new(sample_rate));
                        for sample in samples {
                            if let Some(new) = tracker.hear(*sample) {
                                #[allow(clippy::cast_precision_loss)]
                                let seconds = |values: f32| values / RATE as f32;
                                let new = new.map(|(period, since, clarity)| Beat {
                                    period: Duration::from_secs_f32(seconds(period)),
                                    at: Instant::now()
                                        .checked_sub(Duration::from_secs_f32(seconds(since)))
                                        .unwrap_or_else(Instant::now),
                                    clarity,
                                });
                                *found.lock().unwrap_or_else(PoisonError::into_inner) = new;
                            }
                        }
                    })
                };
                match open() {
                    Ok(first) => {
                        let _ = tx.send(Ok(()));
                        crate::audio::keep_open(
                            &stops,
                            "music",
                            Some(first),
                            || false,
                            open,
                            |_| {},
                        );
                    }
                    Err(err) => {
                        let _ = tx.send(Err(err));
                    }
                }
            })
            .map_err(|e| AudioError::Device {
                what: "beat thread",
                message: e.to_string(),
            })?;
        let started = rx.recv().unwrap_or(Err(AudioError::NoDevice("output")));
        started.map(|()| Self {
            stop,
            beat,
            thread: Some(thread),
        })
    }

    /// The beat, if there is a clear one.
    #[must_use]
    pub fn beat(&self) -> Option<Beat> {
        *self.beat.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for BeatListener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
#[allow(clippy::cast_precision_loss)]
mod tests {
    use super::*;

    const HZ: u32 = 16_000;

    /// Ten seconds of `sound(time)`; what it found last.
    fn listen(sound: impl Fn(f32) -> f32) -> Option<Found> {
        let mut tracker = Tracker::new(HZ);
        (0..10 * HZ)
            .filter_map(|i| tracker.hear(sound(i as f32 / HZ as f32)))
            .last()
            .flatten()
    }

    fn noise(t: f32) -> f32 {
        ((t * 12_345.678).sin() * 43_758.547).fract()
    }

    /// Kick on every beat, hats in between, something steady below.
    fn music(t: f32, bpm: f32) -> f32 {
        let beat = 60.0 / bpm;
        let (kick, hat) = (t % beat, (t + beat / 2.0) % beat);
        0.8 * (t * 380.0).sin() * (-kick * 25.0).exp()
            + 0.15 * noise(t) * (-hat * 60.0).exp()
            + 0.1 * (t * 1380.0).sin()
    }

    #[test]
    fn finds_the_beat_of_music() {
        for bpm in [75.0, 100.0, 120.0, 128.0, 150.0] {
            let (period, since, clarity) = listen(|t| music(t, bpm)).expect("a beat");
            let found = 60.0 * RATE as f32 / period;
            assert!((found - bpm).abs() < 1.5, "{bpm}: {found}");
            assert!(clarity > 0.5, "{bpm}: {clarity}");
            // The last beat before the end, or rather a moment after it began.
            let real = (10.0 % (60.0 / bpm)) * RATE as f32;
            let off = (since - real).abs() % period;
            assert!(off.min(period - off) < 6.0, "{bpm}: {since} for {real}");
        }
    }

    #[test]
    fn hears_no_beat_in_noise_silence_and_speech() {
        assert_eq!(listen(|_| 0.0), None);
        assert_eq!(listen(noise), None);
        // Syllables of uneven length.
        let speech = |t: f32| {
            let loud = (t * 17.0 + 3.0 * (t * 2.3).sin() + 2.0 * (t * 0.7).sin()).sin();
            0.5 * (t * 900.0).sin() * loud.max(0.0) * f32::from(noise((t * 1.7).floor()) > -0.3)
        };
        assert_eq!(listen(speech), None);
    }
}

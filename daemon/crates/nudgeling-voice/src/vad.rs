//! Energy-based voice activity detection with an adaptive noise floor.
//!
//! Works on 16 kHz mono audio in 20 ms frames. A frame counts as speech when
//! its level is `margin_db` above the tracked noise floor (and above an
//! absolute minimum). An utterance starts after `min_speech_ms` of speech and
//! ends after `hangover_ms` of silence; `preroll_ms` of audio before the start
//! is kept so the first syllable is not clipped.
//!
//! Barge-in mode (while the buddy speaks) raises the margin, because the
//! microphone also hears the speaker output (OtakuSoul uses 2.5× the
//! threshold for the same reason). A neural VAD (Silero) can replace this
//! behind the same events later.

use std::collections::VecDeque;

/// Sample rate the VAD expects.
pub const VAD_SAMPLE_RATE: u32 = 16_000;
const FRAME: usize = 320; // 20 ms

/// Tuning parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VadConfig {
    /// Level above the noise floor that counts as speech (dB).
    pub margin_db: f32,
    /// Extra margin while the buddy is speaking (dB, ≈ 2.5× amplitude = 8 dB).
    pub barge_in_extra_db: f32,
    /// Absolute minimum speech level (dBFS).
    pub min_level_db: f32,
    /// Speech needed to start an utterance.
    pub min_speech_ms: u32,
    /// Speech needed to signal barge-in.
    pub barge_in_ms: u32,
    /// Silence that ends an utterance.
    pub hangover_ms: u32,
    /// Audio kept before the detected start.
    pub preroll_ms: u32,
    /// Hard cap for one utterance.
    pub max_utterance_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            margin_db: 12.0,
            barge_in_extra_db: 8.0,
            min_level_db: -48.0,
            min_speech_ms: 200,
            barge_in_ms: 300,
            hangover_ms: 700,
            preroll_ms: 300,
            max_utterance_ms: 15_000,
        }
    }
}

/// VAD output.
#[derive(Debug, Clone, PartialEq)]
pub enum VadEvent {
    /// The user started speaking (in barge-in mode: loud enough to interrupt).
    SpeechStarted,
    /// A complete utterance (16 kHz mono).
    Utterance(Vec<f32>),
}

/// Streaming energy VAD.
#[derive(Debug)]
pub struct EnergyVad {
    config: VadConfig,
    pending: Vec<f32>,
    noise_db: f32,
    preroll: VecDeque<f32>,
    speech: Vec<f32>,
    in_speech: bool,
    speech_frames: u32,
    silence_frames: u32,
    barge_in: bool,
    /// Frames seen so far during the initial noise calibration.
    calibrated_frames: u32,
}

/// Room-noise calibration at startup (no detection meanwhile).
const CALIBRATION_FRAMES: u32 = 15;

const fn frames(ms: u32) -> u32 {
    ms / 20
}

/// RMS level of a frame in dBFS.
#[must_use]
pub fn level_db(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return -100.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
    10.0 * mean.max(1e-10).log10()
}

impl EnergyVad {
    /// Creates a VAD.
    #[must_use]
    pub fn new(config: VadConfig) -> Self {
        Self {
            config,
            pending: Vec::new(),
            noise_db: -60.0,
            preroll: VecDeque::new(),
            speech: Vec::new(),
            in_speech: false,
            speech_frames: 0,
            silence_frames: 0,
            barge_in: false,
            calibrated_frames: 0,
        }
    }

    /// Enables the stricter threshold while the buddy is speaking.
    pub fn set_barge_in(&mut self, enabled: bool) {
        self.barge_in = enabled;
    }

    /// Drops any partial utterance (e.g. after the buddy started speaking).
    pub fn reset(&mut self) {
        self.pending.clear();
        self.speech.clear();
        self.in_speech = false;
        self.speech_frames = 0;
        self.silence_frames = 0;
    }

    /// Current noise floor estimate (dBFS).
    #[must_use]
    pub const fn noise_floor_db(&self) -> f32 {
        self.noise_db
    }

    /// Feeds 16 kHz mono samples.
    pub fn push(&mut self, samples: &[f32]) -> Vec<VadEvent> {
        self.pending.extend_from_slice(samples);
        let mut events = Vec::new();
        let mut offset = 0;
        while self.pending.len() - offset >= FRAME {
            let frame: Vec<f32> = self.pending[offset..offset + FRAME].to_vec();
            offset += FRAME;
            self.frame(&frame, &mut events);
        }
        self.pending.drain(..offset);
        events
    }

    fn frame(&mut self, frame: &[f32], events: &mut Vec<VadEvent>) {
        let level = level_db(frame);
        if self.calibrated_frames < CALIBRATION_FRAMES {
            // Running mean of the first frames = room noise.
            self.calibrated_frames += 1;
            #[allow(clippy::cast_precision_loss)]
            let n = self.calibrated_frames as f32;
            self.noise_db = if self.calibrated_frames == 1 {
                level
            } else {
                self.noise_db + (level - self.noise_db) / n
            };
            return;
        }
        let margin = self.config.margin_db
            + if self.barge_in {
                self.config.barge_in_extra_db
            } else {
                0.0
            };
        let loud = level > (self.noise_db + margin).max(self.config.min_level_db);

        if !self.in_speech {
            // Track the floor only outside speech: fast down, slow up.
            let rate = if level < self.noise_db { 0.2 } else { 0.02 };
            self.noise_db += (level - self.noise_db) * rate;

            self.preroll.extend(frame.iter().copied());
            let max_pre = (VAD_SAMPLE_RATE * self.config.preroll_ms / 1000) as usize;
            while self.preroll.len() > max_pre {
                self.preroll.pop_front();
            }
            if loud {
                self.speech_frames += 1;
                self.speech.extend_from_slice(frame);
            } else {
                self.speech_frames = 0;
                self.speech.clear();
            }
            let needed = frames(if self.barge_in {
                self.config.barge_in_ms
            } else {
                self.config.min_speech_ms
            });
            if self.speech_frames >= needed {
                self.in_speech = true;
                self.silence_frames = 0;
                let mut utterance: Vec<f32> = self.preroll.drain(..).collect();
                // The preroll already contains the speech frames; avoid duplicates.
                let dup = self.speech.len().min(utterance.len());
                utterance.truncate(utterance.len() - dup);
                utterance.append(&mut self.speech);
                self.speech = utterance;
                events.push(VadEvent::SpeechStarted);
            }
            return;
        }

        self.speech.extend_from_slice(frame);
        if loud {
            self.silence_frames = 0;
        } else {
            self.silence_frames += 1;
        }
        let too_long =
            self.speech.len() >= (VAD_SAMPLE_RATE * self.config.max_utterance_ms / 1000) as usize;
        if self.silence_frames >= frames(self.config.hangover_ms) || too_long {
            // Trim most of the trailing silence.
            let keep_silence = (FRAME as u32 * frames(200)) as usize;
            let trailing = (self.silence_frames as usize * FRAME).saturating_sub(keep_silence);
            let len = self.speech.len().saturating_sub(trailing);
            self.speech.truncate(len);
            events.push(VadEvent::Utterance(std::mem::take(&mut self.speech)));
            self.in_speech = false;
            self.speech_frames = 0;
            self.silence_frames = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, amplitude: f32) -> Vec<f32> {
        (0..ms * 16)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let t = i as f32 / 16_000.0;
                (t * 220.0 * std::f32::consts::TAU).sin() * amplitude
            })
            .collect()
    }

    fn noise(ms: usize, amplitude: f32) -> Vec<f32> {
        let mut x: u32 = 12345;
        (0..ms * 16)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                #[allow(clippy::cast_precision_loss)]
                let r = (x >> 8) as f32 / (1u32 << 24) as f32;
                (r - 0.5) * 2.0 * amplitude
            })
            .collect()
    }

    #[test]
    fn detects_one_utterance_with_preroll() {
        let mut vad = EnergyVad::new(VadConfig::default());
        let mut events = vad.push(&noise(1000, 0.002));
        events.extend(vad.push(&tone(800, 0.3)));
        events.extend(vad.push(&noise(1200, 0.002)));
        assert_eq!(events.first(), Some(&VadEvent::SpeechStarted));
        let Some(VadEvent::Utterance(samples)) = events.last() else {
            panic!("no utterance: {events:?}");
        };
        // 800 ms speech + up to 300 ms preroll + ~200 ms tail.
        let ms = samples.len() / 16;
        assert!((800..=1400).contains(&ms), "utterance {ms} ms");
    }

    #[test]
    fn ignores_short_clicks_and_steady_noise() {
        let mut vad = EnergyVad::new(VadConfig::default());
        let mut events = vad.push(&noise(2000, 0.01));
        events.extend(vad.push(&tone(100, 0.3)));
        events.extend(vad.push(&noise(1000, 0.01)));
        assert!(events.is_empty(), "{events:?}");
    }

    #[test]
    fn barge_in_needs_a_louder_voice() {
        let mut vad = EnergyVad::new(VadConfig::default());
        vad.push(&noise(1000, 0.002));
        vad.set_barge_in(true);
        // Quiet speaker echo: ~ -40 dBFS, below floor + 20 dB.
        assert!(vad.push(&tone(600, 0.008)).is_empty());
        let events = vad.push(&tone(600, 0.3));
        assert_eq!(events.first(), Some(&VadEvent::SpeechStarted));
    }
}

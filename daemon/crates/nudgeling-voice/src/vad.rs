//! Voice activity detection: cuts the microphone stream into utterances.
//!
//! Works on 16 kHz mono audio in short frames. Whether a frame is speech is
//! decided by the neural [`Silero`] network or, as the simple alternative, by
//! its level above the tracked noise floor. An utterance starts after
//! `min_speech_ms` of speech and ends after `hangover_ms` of silence;
//! `preroll_ms` of audio before the start is kept so the first syllable is
//! not clipped. A shorter silence already reports a [`VadEvent::Pause`], so the
//! transcription can start before it is certain that the user is done.
//!
//! Barge-in mode (while the buddy speaks) also demands a level well above the
//! noise floor from the network, because the microphone hears the buddy's own
//! voice from the speakers (OtakuSoul uses 2.5× the threshold for the same
//! reason).

use std::collections::VecDeque;

use crate::silero::{self, Silero};

/// Sample rate the VAD expects.
pub const VAD_SAMPLE_RATE: u32 = 16_000;
/// Frame of the level detector (20 ms).
const LEVEL_FRAME: usize = 320;
/// Speech probability that starts an utterance, keeps it going, and that
/// starts one while the buddy speaks.
const SPEECH_START: f32 = 0.5;
const SPEECH_GOES_ON: f32 = 0.35;
const SPEECH_BARGE_IN: f32 = 0.5;
/// Frames below this only contain room noise.
const NOISE_ONLY: f32 = 0.2;
/// Quieter than this is not meant for the buddy, whatever the network says.
const NEURAL_MIN_LEVEL_DB: f32 = -56.0;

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
    /// Silence after which a [`VadEvent::Pause`] is reported.
    pub pause_ms: u32,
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
            // A short "stop" has no more in one piece. It only lowers the voice at first.
            barge_in_ms: 100,
            hangover_ms: 700,
            pause_ms: 260,
            preroll_ms: 300,
            max_utterance_ms: 15_000,
        }
    }
}

/// VAD output.
#[derive(Debug, Clone, PartialEq)]
pub enum VadEvent {
    /// The user started speaking (in barge-in mode: loud enough to matter).
    SpeechStarted,
    /// The user paused, maybe for good: the utterance so far (16 kHz mono).
    Pause(Vec<f32>),
    /// A complete utterance.
    Utterance {
        /// 16 kHz mono.
        samples: Vec<f32>,
        /// Nothing was said since the last [`VadEvent::Pause`], so what was
        /// made of that still holds.
        settled: bool,
    },
}

/// What tells speech from silence.
#[derive(Debug)]
enum Detector {
    Level,
    Neural(Box<Silero>),
}

/// Streaming voice activity detection.
#[derive(Debug)]
pub struct Vad {
    config: VadConfig,
    detector: Detector,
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

impl Vad {
    /// Decides with the neural network.
    #[must_use]
    pub fn neural(config: VadConfig) -> Self {
        Self::new(config, Detector::Neural(Box::default()))
    }

    /// Decides by the level alone.
    #[must_use]
    pub fn level(config: VadConfig) -> Self {
        Self::new(config, Detector::Level)
    }

    fn new(config: VadConfig, detector: Detector) -> Self {
        Self {
            config,
            detector,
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
        if let Detector::Neural(net) = &mut self.detector {
            net.reset();
        }
        self.pending.clear();
        self.speech.clear();
        self.in_speech = false;
        self.speech_frames = 0;
        self.silence_frames = 0;
    }

    /// The utterance that is going on, as far as it was heard.
    #[must_use]
    pub fn so_far(&self) -> Option<&[f32]> {
        self.in_speech.then_some(&self.speech)
    }

    /// Whether the utterance goes on right now, without a pause.
    #[must_use]
    pub const fn is_voiced(&self) -> bool {
        self.in_speech && self.silence_frames == 0
    }

    /// Current noise floor estimate (dBFS).
    #[must_use]
    pub const fn noise_floor_db(&self) -> f32 {
        self.noise_db
    }

    const fn frame_len(&self) -> usize {
        match self.detector {
            Detector::Level => LEVEL_FRAME,
            Detector::Neural(_) => silero::FRAME,
        }
    }

    /// Whole frames in `ms`, at least one.
    #[allow(clippy::cast_possible_truncation)] // a frame has some hundred samples
    fn frames(&self, ms: u32) -> u32 {
        (ms * VAD_SAMPLE_RATE / 1000 / self.frame_len() as u32).max(1)
    }

    /// Feeds 16 kHz mono samples.
    pub fn push(&mut self, samples: &[f32]) -> Vec<VadEvent> {
        self.pending.extend_from_slice(samples);
        let mut events = Vec::new();
        let mut offset = 0;
        let size = self.frame_len();
        while self.pending.len() - offset >= size {
            let frame: Vec<f32> = self.pending[offset..offset + size].to_vec();
            offset += size;
            self.frame(&frame, &mut events);
        }
        self.pending.drain(..offset);
        events
    }

    fn frame(&mut self, frame: &[f32], events: &mut Vec<VadEvent>) {
        let level = level_db(frame);
        let probability = match &mut self.detector {
            Detector::Level => None,
            Detector::Neural(net) => Some(net.push(frame)),
        };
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
        let above_noise = level > self.noise_db + margin;
        let loud = match probability {
            None => above_noise && level > self.config.min_level_db,
            Some(p) if self.barge_in && !self.in_speech => above_noise && p > SPEECH_BARGE_IN,
            Some(p) => {
                level > NEURAL_MIN_LEVEL_DB
                    && p > if self.in_speech {
                        SPEECH_GOES_ON
                    } else {
                        SPEECH_START
                    }
            }
        };

        if !self.in_speech {
            // Track the floor only outside speech: fast down, slow up.
            // The network knows better than to learn a voice as noise.
            let rate = if level < self.noise_db { 0.2 } else { 0.02 };
            if probability.is_none_or(|p| p < NOISE_ONLY) {
                self.noise_db += (level - self.noise_db) * rate;
            }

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
            let needed = self.frames(if self.barge_in {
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
        let pause = self.frames(self.config.pause_ms);
        if self.silence_frames == pause {
            events.push(VadEvent::Pause(self.speech.clone()));
        }
        let too_long =
            self.speech.len() >= (VAD_SAMPLE_RATE * self.config.max_utterance_ms / 1000) as usize;
        if self.silence_frames >= self.frames(self.config.hangover_ms) || too_long {
            // Trim most of the trailing silence.
            let keep_silence = (VAD_SAMPLE_RATE / 5) as usize;
            let trailing =
                (self.silence_frames as usize * frame.len()).saturating_sub(keep_silence);
            let len = self.speech.len().saturating_sub(trailing);
            self.speech.truncate(len);
            events.push(VadEvent::Utterance {
                samples: std::mem::take(&mut self.speech),
                settled: self.silence_frames >= pause,
            });
            self.in_speech = false;
            self.speech_frames = 0;
            self.silence_frames = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::silero::tests::voice;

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
        let mut vad = Vad::level(VadConfig::default());
        let mut events = vad.push(&noise(1000, 0.002));
        events.extend(vad.push(&tone(800, 0.3)));
        events.extend(vad.push(&noise(1200, 0.002)));
        assert_eq!(events.first(), Some(&VadEvent::SpeechStarted));
        let Some(VadEvent::Utterance { samples, settled }) = events.last() else {
            panic!("no utterance: {events:?}");
        };
        assert!(settled);
        assert_eq!(events.len(), 3, "started, pause, utterance");
        // 800 ms speech + up to 300 ms preroll + ~200 ms tail.
        let ms = samples.len() / 16;
        assert!((800..=1400).contains(&ms), "utterance {ms} ms");
    }

    #[test]
    fn ignores_short_clicks_and_steady_noise() {
        let mut vad = Vad::level(VadConfig::default());
        let mut events = vad.push(&noise(2000, 0.01));
        events.extend(vad.push(&tone(100, 0.3)));
        events.extend(vad.push(&noise(1000, 0.01)));
        assert!(events.is_empty(), "{events:?}");
    }

    #[test]
    fn neural_hears_the_voice_only() {
        let mut vad = Vad::neural(VadConfig::default());
        // A loud hum and typing would fool the level detector.
        let mut events = vad.push(&noise(1000, 0.002));
        for _ in 0..4 {
            events.extend(vad.push(&noise(300, 0.2)));
            events.extend(vad.push(&noise(300, 0.002)));
        }
        assert!(events.is_empty(), "{}", events.len());

        events.extend(vad.push(&voice(1500, 0.3)));
        events.extend(vad.push(&noise(400, 0.002)));
        assert!(matches!(
            events.as_slice(),
            [VadEvent::SpeechStarted, VadEvent::Pause(_)]
        ));
        // Talks on after the pause, then stops.
        events.extend(vad.push(&voice(800, 0.3)));
        events.extend(vad.push(&noise(1200, 0.002)));
        let kinds: Vec<&str> = events
            .iter()
            .map(|e| match e {
                VadEvent::SpeechStarted => "start",
                VadEvent::Pause(_) => "pause",
                VadEvent::Utterance { settled: true, .. } => "settled",
                VadEvent::Utterance { .. } => "unsettled",
            })
            .collect();
        assert_eq!(kinds, ["start", "pause", "pause", "settled"]);
        let Some(VadEvent::Utterance { samples, .. }) = events.last() else {
            panic!("no utterance");
        };
        let ms = samples.len() / 16;
        assert!((2500..=3400).contains(&ms), "utterance {ms} ms");
    }

    #[test]
    fn neural_barge_in_ignores_quiet_echo() {
        let mut vad = Vad::neural(VadConfig::default());
        vad.push(&noise(1000, 0.002));
        vad.set_barge_in(true);
        assert!(vad.push(&voice(1000, 0.02)).is_empty());
        assert!(vad.so_far().is_none());
        let events = vad.push(&voice(1000, 0.5));
        assert_eq!(events.first(), Some(&VadEvent::SpeechStarted));
        assert!(vad.so_far().is_some_and(|s| s.len() > 8000));
    }

    #[test]
    fn barge_in_needs_a_louder_voice() {
        let mut vad = Vad::level(VadConfig::default());
        vad.push(&noise(1000, 0.002));
        vad.set_barge_in(true);
        // Quiet speaker echo: ~ -40 dBFS, below floor + 20 dB.
        assert!(vad.push(&tone(600, 0.008)).is_empty());
        let events = vad.push(&tone(600, 0.3));
        assert_eq!(events.first(), Some(&VadEvent::SpeechStarted));
    }
}

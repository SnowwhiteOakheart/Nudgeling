//! Silero VAD: a small neural network that tells speech from typing,
//! breathing, noise and music.
//!
//! The network is tiny (240 000 weights: STFT, four convolutions, one LSTM
//! cell), so it is computed here instead of pulling in an ONNX runtime. The
//! weights are embedded, see `assets/README.md` for origin and licence.

/// New samples per step (32 ms at 16 kHz).
pub const FRAME: usize = 512;
/// Samples of the previous step in front of them.
const CONTEXT: usize = 64;
/// Samples mirrored at the end.
const PAD: usize = 64;

const STFT_SIZE: usize = 256;
const STFT_HOP: usize = 128;
const BINS: usize = STFT_SIZE / 2 + 1;
const KERNEL: usize = 3;
const HIDDEN: usize = 128;
/// Channels in, channels out and stride of the encoder's convolutions.
const ENCODER: [(usize, usize, usize); 4] =
    [(BINS, 128, 1), (128, 64, 2), (64, 64, 2), (64, 128, 1)];

static WEIGHTS: &[u8] = include_bytes!("../assets/silero_vad_16k.bin");

/// Fully connected or convolution weights with one bias per output.
#[derive(Debug)]
struct Layer {
    /// One row per output.
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl Layer {
    /// `weight * input + bias`
    fn apply(&self, input: &[f32]) -> impl Iterator<Item = f32> {
        self.weight
            .chunks_exact(input.len())
            .zip(&self.bias)
            .map(move |(row, bias)| dot(row, input) + bias)
    }
}

/// The detector of one audio stream.
#[derive(Debug)]
pub struct Silero {
    stft: Vec<f32>,
    encoder: Vec<Layer>,
    input_gates: Layer,
    hidden_gates: Layer,
    output: Layer,
    context: [f32; CONTEXT],
    hidden: Vec<f32>,
    cell: Vec<f32>,
}

impl Default for Silero {
    fn default() -> Self {
        Self::new()
    }
}

/// Dot product in eight lanes, which the compiler turns into SIMD.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0_f32; 8];
    let ((a8, a_rest), (b8, b_rest)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    for (x, y) in a8.iter().zip(b8) {
        for i in 0..8 {
            lanes[i] += x[i] * y[i];
        }
    }
    lanes.iter().sum::<f32>() + rest
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Convolution over time with padding 1, then `ReLU`. `input` and the result
/// hold one vector of all channels per time step.
fn convolve(layer: &Layer, input: &[Vec<f32>], stride: usize) -> Vec<Vec<f32>> {
    let channels = input.first().map_or(0, Vec::len);
    let mut window = vec![0.0; channels * KERNEL];
    (0..input.len())
        .step_by(stride)
        .map(|at| {
            // Same order as a row of the weights: channel, then time.
            for (channel, taps) in window.as_chunks_mut::<KERNEL>().0.iter_mut().enumerate() {
                for (tap, value) in taps.iter_mut().enumerate() {
                    *value = (at + tap)
                        .checked_sub(1)
                        .and_then(|t| input.get(t))
                        .map_or(0.0, |step| step[channel]);
                }
            }
            layer.apply(&window).map(|x| x.max(0.0)).collect()
        })
        .collect()
}

impl Silero {
    /// Loads the embedded network.
    #[must_use]
    pub fn new() -> Self {
        let mut floats = WEIGHTS
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let mut take = |n: usize| floats.by_ref().take(n).collect::<Vec<f32>>();
        let stft = take(2 * BINS * STFT_SIZE);
        let encoder = ENCODER
            .iter()
            .map(|&(inputs, outputs, _)| Layer {
                weight: take(outputs * inputs * KERNEL),
                bias: take(outputs),
            })
            .collect();
        let (input_weight, hidden_weight) = (take(4 * HIDDEN * HIDDEN), take(4 * HIDDEN * HIDDEN));
        Self {
            stft,
            encoder,
            input_gates: Layer {
                weight: input_weight,
                bias: take(4 * HIDDEN),
            },
            hidden_gates: Layer {
                weight: hidden_weight,
                bias: take(4 * HIDDEN),
            },
            output: Layer {
                weight: take(HIDDEN),
                bias: take(1),
            },
            context: [0.0; CONTEXT],
            hidden: vec![0.0; HIDDEN],
            cell: vec![0.0; HIDDEN],
        }
    }

    /// Forgets what was heard so far.
    pub fn reset(&mut self) {
        self.context.fill(0.0);
        self.hidden.fill(0.0);
        self.cell.fill(0.0);
    }

    /// Probability (0–1) that `frame` (16 kHz mono, [`FRAME`] samples)
    /// contains speech. Shorter frames are filled up with silence.
    pub fn push(&mut self, frame: &[f32]) -> f32 {
        let mut signal = [0.0_f32; CONTEXT + FRAME + PAD];
        signal[..CONTEXT].copy_from_slice(&self.context);
        for (to, from) in signal[CONTEXT..CONTEXT + FRAME].iter_mut().zip(frame) {
            *to = *from;
        }
        self.context
            .copy_from_slice(&signal[FRAME..FRAME + CONTEXT]);
        let end = CONTEXT + FRAME;
        for i in 0..PAD {
            signal[end + i] = signal[end - 2 - i];
        }

        let mut steps: Vec<Vec<f32>> = signal
            .windows(STFT_SIZE)
            .step_by(STFT_HOP)
            .map(|window| {
                let (real, imaginary) = self.stft.split_at(BINS * STFT_SIZE);
                real.as_chunks::<STFT_SIZE>()
                    .0
                    .iter()
                    .zip(imaginary.as_chunks::<STFT_SIZE>().0)
                    .map(|(re, im)| dot(re, window).hypot(dot(im, window)))
                    .collect()
            })
            .collect();
        for (layer, (_, _, stride)) in self.encoder.iter().zip(ENCODER) {
            steps = convolve(layer, &steps, stride);
        }

        let mut probability = 0.0;
        for features in &steps {
            self.remember(features);
            let active: Vec<f32> = self.hidden.iter().map(|h| h.max(0.0)).collect();
            probability = self.output.apply(&active).map(sigmoid).sum();
        }
        probability
    }

    /// One step of the LSTM cell.
    fn remember(&mut self, features: &[f32]) {
        let gates: Vec<f32> = self
            .input_gates
            .apply(features)
            .zip(self.hidden_gates.apply(&self.hidden))
            .map(|(a, b)| a + b)
            .collect();
        for i in 0..HIDDEN {
            let input = sigmoid(gates[i]);
            let forget = sigmoid(gates[HIDDEN + i]);
            let candidate = gates[2 * HIDDEN + i].tanh();
            let output = sigmoid(gates[3 * HIDDEN + i]);
            self.cell[i] = forget * self.cell[i] + input * candidate;
            self.hidden[i] = output * self.cell[i].tanh();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// A synthetic voice: glottal pulses through the resonances of changing
    /// vowels, with a syllable rhythm. No recording needed.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn voice(ms: usize, amplitude: f32) -> Vec<f32> {
        const VOWELS: [[f32; 3]; 4] = [
            [730.0, 1090.0, 2440.0],
            [270.0, 2290.0, 3010.0],
            [570.0, 840.0, 2410.0],
            [530.0, 1840.0, 2480.0],
        ];
        let mut memory = [[0.0_f32; 2]; 3];
        let mut phase = 0.0_f32;
        let samples: Vec<f32> = (0..ms * 16)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                let vowel = VOWELS[(t / 0.18) as usize % VOWELS.len()];
                phase += (120.0 + 18.0 * (t * 2.3 * TAU).sin()) / 16_000.0;
                let mut pulse = 0.0;
                if phase >= 1.0 {
                    phase -= 1.0;
                    pulse = 1.0;
                }
                let mut sound = 0.0;
                for (m, f) in memory.iter_mut().zip(vowel) {
                    let r = (-90.0 * TAU / 2.0 / 16_000.0_f32).exp();
                    let y = pulse + 2.0 * r * (TAU * f / 16_000.0).cos() * m[0] - r * r * m[1];
                    *m = [y, m[0]];
                    sound += y;
                }
                sound * (0.35 + 0.65 * (t / 0.18 * TAU / 2.0).sin().abs())
            })
            .collect();
        let peak = samples.iter().fold(1e-6_f32, |p, s| p.max(s.abs()));
        samples.iter().map(|s| s / peak * amplitude).collect()
    }

    fn highest(samples: &[f32]) -> f32 {
        let mut vad = Silero::new();
        samples
            .as_chunks::<FRAME>()
            .0
            .iter()
            .map(|frame| vad.push(frame))
            .fold(0.0, f32::max)
    }

    #[test]
    fn weights_have_the_right_size() {
        let net = Silero::new();
        let layers = net
            .encoder
            .iter()
            .chain([&net.input_gates, &net.hidden_gates, &net.output]);
        let floats: usize =
            net.stft.len() + layers.map(|l| l.weight.len() + l.bias.len()).sum::<usize>();
        assert_eq!(floats * 4, WEIGHTS.len());
    }

    #[test]
    fn hears_a_voice_but_no_noise_clicks_or_tones() {
        assert!(
            highest(&voice(1500, 0.3)) > 0.8,
            "{}",
            highest(&voice(1500, 0.3))
        );

        let mut x: u32 = 1;
        let mut random = || {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            #[allow(clippy::cast_precision_loss)]
            let r = (x >> 8) as f32 / (1_u32 << 24) as f32;
            r * 2.0 - 1.0
        };
        let noise: Vec<f32> = (0..24_000).map(|_| random() * 0.1).collect();
        assert!(highest(&noise) < 0.3, "{}", highest(&noise));
        let typing: Vec<f32> = (0..24_000)
            .map(|i| if i % 3000 < 60 { random() * 0.6 } else { 0.0 })
            .collect();
        assert!(highest(&typing) < 0.3, "{}", highest(&typing));
        assert!(highest(&[0.0; 16_000]) < 0.1);
    }

    #[test]
    fn reset_starts_over() {
        let sound = voice(600, 0.3);
        let mut vad = Silero::new();
        let run = |vad: &mut Silero| -> Vec<f32> {
            sound
                .as_chunks::<FRAME>()
                .0
                .iter()
                .map(|f| vad.push(f))
                .collect()
        };
        let first = run(&mut vad);
        assert_ne!(first, run(&mut vad));
        vad.reset();
        assert_eq!(first, run(&mut vad));
    }
}

//! Minimal WAV (RIFF) reading/writing and resampling for mono speech audio.

/// Mono audio in `f32` samples (-1..1).
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    /// Samples per second.
    pub sample_rate: u32,
    /// Mono samples.
    pub samples: Vec<f32>,
}

impl Pcm {
    /// Duration in seconds.
    #[must_use]
    pub fn duration_secs(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            #[allow(clippy::cast_precision_loss)]
            let d = self.samples.len() as f32 / self.sample_rate as f32;
            d
        }
    }
}

/// WAV decoding error.
#[derive(Debug, thiserror::Error)]
pub enum WavError {
    /// Not a RIFF/WAVE file or truncated.
    #[error("not a valid WAV file: {0}")]
    Invalid(&'static str),
    /// Encoding other than PCM16 / float32.
    #[error("unsupported WAV encoding (format {format}, {bits} bits)")]
    Unsupported {
        /// `wFormatTag`.
        format: u16,
        /// Bits per sample.
        bits: u16,
    },
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(i)?,
        *b.get(i + 1)?,
        *b.get(i + 2)?,
        *b.get(i + 3)?,
    ]))
}

/// Samples from 16-bit little-endian PCM; a single byte at the end is left out.
#[must_use]
pub fn from_pcm16(bytes: &[u8]) -> Vec<f32> {
    let samples = bytes.as_chunks::<2>().0.iter();
    samples
        .map(|c| f32::from(i16::from_le_bytes(*c)) / 32768.0)
        .collect()
}

/// Decodes PCM16 or float32 WAV into mono (channels are averaged).
///
/// # Errors
/// [`WavError`] for malformed or unsupported files.
pub fn decode(bytes: &[u8]) -> Result<Pcm, WavError> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(WavError::Invalid("missing RIFF/WAVE header"));
    }
    let mut pos = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None; // format, channels, rate, bits
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32_at(bytes, pos + 4).ok_or(WavError::Invalid("chunk size"))? as usize;
        let body = pos + 8;
        if id == b"fmt " {
            let format = u16_at(bytes, body).ok_or(WavError::Invalid("fmt"))?;
            let channels = u16_at(bytes, body + 2).ok_or(WavError::Invalid("fmt"))?;
            let rate = u32_at(bytes, body + 4).ok_or(WavError::Invalid("fmt"))?;
            let bits = u16_at(bytes, body + 14).ok_or(WavError::Invalid("fmt"))?;
            // WAVE_FORMAT_EXTENSIBLE: real format in the sub-format GUID.
            let format = if format == 0xFFFE {
                u16_at(bytes, body + 24).unwrap_or(format)
            } else {
                format
            };
            fmt = Some((format, channels.max(1), rate, bits));
        } else if id == b"data" {
            let (format, channels, rate, bits) = fmt.ok_or(WavError::Invalid("data before fmt"))?;
            // Streaming servers may write 0 or 0xFFFFFFFF as size: use the rest.
            let end = if size == 0 || size == u32::MAX as usize {
                bytes.len()
            } else {
                (body + size).min(bytes.len())
            };
            let data = &bytes[body..end];
            let interleaved: Vec<f32> = match (format, bits) {
                (1, 16) => from_pcm16(data),
                (3, 32) => data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect(),
                _ => return Err(WavError::Unsupported { format, bits }),
            };
            let ch = usize::from(channels);
            #[allow(clippy::cast_precision_loss)]
            let samples = interleaved
                .chunks(ch)
                .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
                .collect();
            return Ok(Pcm {
                sample_rate: rate,
                samples,
            });
        }
        pos = body + size + (size & 1);
    }
    Err(WavError::Invalid("no data chunk"))
}

/// Encodes mono samples as 16-bit PCM WAV.
#[must_use]
pub fn encode_pcm16(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = u32::try_from(samples.len() * 2).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        #[allow(clippy::cast_possible_truncation)]
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Linear-interpolation resampling (good enough for speech).
#[must_use]
pub fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() || from == 0 || to == 0 {
        return samples.to_vec();
    }
    let ratio = f64::from(from) / f64::from(to);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let out_len = (samples.len() as f64 / ratio).floor() as usize;
    (0..out_len)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let src = i as f64 * ratio;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let idx = src.floor() as usize;
            #[allow(clippy::cast_possible_truncation)]
            let frac = (src - src.floor()) as f32;
            let a = samples[idx.min(samples.len() - 1)];
            let b = samples[(idx + 1).min(samples.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_pcm16() {
        let samples: Vec<f32> = (0..1000).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
        let pcm = decode(&encode_pcm16(&samples, 16_000)).expect("decode");
        assert_eq!(pcm.sample_rate, 16_000);
        assert_eq!(pcm.samples.len(), 1000);
        assert!(
            pcm.samples
                .iter()
                .zip(&samples)
                .all(|(a, b)| (a - b).abs() < 1e-3)
        );
    }

    #[test]
    fn resample_halves_length() {
        let samples = vec![0.0f32; 48_000];
        assert_eq!(resample(&samples, 48_000, 24_000).len(), 24_000);
        assert_eq!(resample(&samples, 16_000, 16_000).len(), 48_000);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode(b"{\"error\":1}").is_err());
    }
}

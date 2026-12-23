//! HTTP clients for OpenAI-compatible speech servers (CrispASR).
//!
//! * TTS: `POST /v1/audio/speech` (JSON) → WAV.
//! * STT: `POST /v1/audio/transcriptions` (multipart WAV) → `{"text": …}`.
//!
//! Note: CrispASR's JSON parser rejects `\uXXXX` escapes; serde_json writes
//! raw UTF-8, which works.

use std::time::Duration;

use serde_json::json;

use crate::wav::{self, Pcm, WavError};

/// Speech client errors.
#[derive(Debug, thiserror::Error)]
pub enum SpeechError {
    /// Server unreachable or connection failed.
    #[error("speech server unreachable: {0}")]
    Unreachable(String),
    /// Server answered with an error status.
    #[error("speech server error {status}: {message}")]
    Server {
        /// HTTP status.
        status: u16,
        /// Body.
        message: String,
    },
    /// Audio could not be decoded.
    #[error(transparent)]
    Wav(#[from] WavError),
    /// Unexpected response.
    #[error("unexpected response: {0}")]
    Protocol(String),
}

fn client(timeout: Duration) -> Result<reqwest::Client, SpeechError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(timeout)
        .build()
        .map_err(|e| SpeechError::Protocol(e.to_string()))
}

async fn check(response: reqwest::Response) -> Result<reqwest::Response, SpeechError> {
    let status = response.status();
    if status.is_success() {
        Ok(response)
    } else {
        Err(SpeechError::Server {
            status: status.as_u16(),
            message: response.text().await.unwrap_or_default(),
        })
    }
}

/// Text-to-speech client.
#[derive(Debug, Clone)]
pub struct TtsClient {
    base_url: String,
    /// Preset voice name (Qwen3-TTS: vivian, serena, ono_anna, sohee, ryan, …).
    pub voice: Option<String>,
    /// Language code, e.g. `de`.
    pub language: String,
    http: reqwest::Client,
}

impl TtsClient {
    /// Creates a client for `base_url` (e.g. `http://127.0.0.1:47831`).
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn new(
        base_url: impl Into<String>,
        voice: Option<String>,
        language: impl Into<String>,
    ) -> Result<Self, SpeechError> {
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            voice,
            language: language.into(),
            http: client(Duration::from_secs(60))?,
        })
    }

    /// Synthesizes one chunk. `style` is an optional speaking-style
    /// instruction (Qwen3-TTS CustomVoice), e.g. `"cheerful, playful"`.
    ///
    /// # Errors
    /// [`SpeechError`] on transport, server or decoding failure.
    pub async fn synthesize(&self, text: &str, style: Option<&str>) -> Result<Pcm, SpeechError> {
        let mut body = json!({
            "input": text,
            "language": self.language,
            "response_format": "wav",
        });
        if let Some(voice) = &self.voice {
            body["voice"] = voice.clone().into();
        }
        if let Some(style) = style.filter(|s| !s.trim().is_empty()) {
            body["instructions"] = style.trim().into();
        }
        let response = self
            .http
            .post(format!("{}/v1/audio/speech", self.base_url))
            .json(&body)
            .send()
            .await
            .map_err(|e| SpeechError::Unreachable(e.to_string()))?;
        let bytes = check(response)
            .await?
            .bytes()
            .await
            .map_err(|e| SpeechError::Unreachable(e.to_string()))?;
        Ok(wav::decode(&bytes)?)
    }
}

/// Speech-to-text client.
#[derive(Debug, Clone)]
pub struct SttClient {
    base_url: String,
    /// Language hint (`de`), empty = auto.
    pub language: String,
    /// Text the server takes as said before; names in it are recognized better.
    /// Empty = none.
    pub prompt: String,
    http: reqwest::Client,
}

impl SttClient {
    /// Creates a client for `base_url`.
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn new(
        base_url: impl Into<String>,
        language: impl Into<String>,
    ) -> Result<Self, SpeechError> {
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            language: language.into(),
            prompt: String::new(),
            http: client(Duration::from_secs(60))?,
        })
    }

    /// Names the server should recognize. Unknown ones are garbled otherwise
    /// ("Nudgeling" became "Noteling").
    #[must_use]
    pub fn with_names<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut known: Vec<&str> = Vec::new();
        for name in names.into_iter().map(str::trim) {
            if !name.is_empty() && !known.contains(&name) {
                known.push(name);
            }
        }
        self.prompt = known
            .iter()
            .map(|n| format!("{n}."))
            .collect::<Vec<_>>()
            .join(" ");
        self
    }

    /// Transcribes mono audio.
    ///
    /// # Errors
    /// [`SpeechError`] on transport or server failure.
    pub async fn transcribe(
        &self,
        samples: &[f32],
        sample_rate: u32,
    ) -> Result<String, SpeechError> {
        let wav = wav::encode_pcm16(samples, sample_rate);
        let part = reqwest::multipart::Part::bytes(wav)
            .file_name("speech.wav")
            .mime_str("audio/wav")
            .map_err(|e| SpeechError::Protocol(e.to_string()))?;
        let mut form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", "whisper-1")
            .text("response_format", "json");
        if !self.language.is_empty() {
            form = form.text("language", self.language.clone());
        }
        if !self.prompt.is_empty() {
            form = form.text("prompt", self.prompt.clone());
        }
        let response = self
            .http
            .post(format!("{}/v1/audio/transcriptions", self.base_url))
            .multipart(form)
            .send()
            .await
            .map_err(|e| SpeechError::Unreachable(e.to_string()))?;
        let value: serde_json::Value = check(response)
            .await?
            .json()
            .await
            .map_err(|e| SpeechError::Protocol(e.to_string()))?;
        value
            .get("text")
            .and_then(|t| t.as_str())
            .map(|t| t.trim().to_owned())
            .ok_or_else(|| SpeechError::Protocol(format!("no text in {value}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_a_prompt() {
        let client = SttClient::new("http://127.0.0.1:1", "de").expect("client");
        assert_eq!(client.prompt, "");
        let client = client.with_names(["Mira", " ", "Nudgeling", "Mira"]);
        assert_eq!(client.prompt, "Mira. Nudgeling.");
    }
}

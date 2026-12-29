//! HTTP clients for OpenAI-compatible speech servers (CrispASR).
//!
//! * TTS: `POST /v1/audio/speech` (JSON) → WAV, or raw PCM while it is made.
//! * STT: `POST /v1/audio/transcriptions` (multipart WAV) → `{"text": …}`.
//!
//! Note: CrispASR's JSON parser rejects `\uXXXX` escapes; serde_json writes
//! raw UTF-8, which works.

use std::sync::{Arc, Mutex, PoisonError};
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

/// The servers run on this machine. A proxy from the environment would get to
/// hear what is said.
fn client(timeout: Duration) -> Result<reqwest::Client, SpeechError> {
    reqwest::Client::builder()
        .no_proxy()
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
    /// The same for all clones. Preset voice name (Qwen3-TTS: vivian, serena, ono_anna, sohee, ryan, …).
    voice: Arc<Mutex<Option<String>>>,
    /// See [`Self::in_pieces`].
    in_pieces: bool,
    /// See [`Self::with_emotions`].
    has_emotions: bool,
    http: reqwest::Client,
}

impl TtsClient {
    /// Creates a client for `base_url` (e.g. `http://127.0.0.1:47831`).
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn new(base_url: impl Into<String>, voice: Option<String>) -> Result<Self, SpeechError> {
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            voice: Arc::new(Mutex::new(voice)),
            in_pieces: false,
            has_emotions: false,
            http: client(Duration::from_secs(60))?,
        })
    }

    /// The server is Qwen3-TTS, which sends its audio while it makes it.
    #[must_use]
    pub const fn in_pieces(mut self, in_pieces: bool) -> Self {
        self.in_pieces = in_pieces;
        self
    }

    /// The server is Kartoffel-Orpheus, which knows no instructions: the style
    /// is one of its emotions and goes in front of the text.
    #[must_use]
    pub const fn with_emotions(mut self, has_emotions: bool) -> Self {
        self.has_emotions = has_emotions;
        self
    }

    /// Whether a style must be an emotion, see [`Self::with_emotions`].
    #[must_use]
    pub const fn has_emotions(&self) -> bool {
        self.has_emotions
    }

    /// The preset voice it speaks with.
    #[must_use]
    pub fn voice(&self) -> Option<String> {
        self.voice
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// This client and its clones speak with another preset voice from now on.
    pub fn set_voice(&self, voice: &str) {
        *self.voice.lock().unwrap_or_else(PoisonError::into_inner) = Some(voice.to_owned());
    }

    /// The same server for somebody else, whose voice changes nothing here.
    #[must_use]
    pub fn for_another(&self, voice: &str) -> Self {
        Self {
            voice: Arc::new(Mutex::new(Some(voice.to_owned()))),
            ..self.clone()
        }
    }

    /// Synthesizes one chunk. `language` is a code, e.g. `de`; `style` an
    /// optional speaking-style instruction (Qwen3-TTS CustomVoice), e.g.
    /// `"cheerful, playful"`, or an emotion (see [`Self::with_emotions`]).
    ///
    /// # Errors
    /// [`SpeechError`] on transport, server or decoding failure.
    pub async fn synthesize(
        &self,
        text: &str,
        language: &str,
        style: Option<&str>,
    ) -> Result<Pcm, SpeechError> {
        let response = self.ask(text, language, style, false).await?;
        Ok(wav::decode(&response.bytes().await.map_err(lost)?)?)
    }

    /// Like [`Self::synthesize`], but the audio comes in pieces if the server
    /// can do that.
    ///
    /// # Errors
    /// [`SpeechError`] on transport or server failure.
    pub async fn speak(
        &self,
        text: &str,
        language: &str,
        style: Option<&str>,
    ) -> Result<Speech, SpeechError> {
        let source = if self.in_pieces {
            Source::Pieces(self.ask(text, language, style, true).await?)
        } else {
            Source::Whole(Some(self.synthesize(text, language, style).await?))
        };
        Ok(Speech {
            source,
            rest: Vec::new(),
            is_empty: true,
        })
    }

    async fn ask(
        &self,
        text: &str,
        language: &str,
        style: Option<&str>,
        in_pieces: bool,
    ) -> Result<reqwest::Response, SpeechError> {
        let mut body = json!({
            "input": text,
            "language": language,
            "response_format": if in_pieces { "pcm" } else { "wav" },
            "stream": in_pieces,
        });
        let voice = self.voice();
        if let Some(style) = style.map(str::trim).filter(|s| !s.is_empty()) {
            if !self.has_emotions {
                body["instructions"] = style.into();
            } else if let Some(voice) = &voice {
                body["input"] = format!("{voice} - {style}: {text}").into();
            }
        }
        if let Some(voice) = voice {
            body["voice"] = voice.into();
        }
        let request = self
            .http
            .post(format!("{}/v1/audio/speech", self.base_url))
            .json(&body);
        check(request.send().await.map_err(lost)?).await
    }
}

fn lost(error: reqwest::Error) -> SpeechError {
    SpeechError::Unreachable(error.to_string())
}

/// Qwen3-TTS speaks at this rate; raw PCM does not tell.
const PIECES_RATE: u32 = 24_000;

#[derive(Debug)]
enum Source {
    Whole(Option<Pcm>),
    Pieces(reqwest::Response),
}

/// Audio of one chunk on its way. Dropped early, the server stops making it.
#[derive(Debug)]
pub struct Speech {
    source: Source,
    /// Half a sample.
    rest: Vec<u8>,
    is_empty: bool,
}

impl Speech {
    /// The next piece, `None` at the end.
    ///
    /// # Errors
    /// [`SpeechError`] if the connection breaks, or ends without any audio: the
    /// server cannot report a failure once it began to answer.
    pub async fn next(&mut self) -> Result<Option<Pcm>, SpeechError> {
        let response = match &mut self.source {
            Source::Whole(pcm) => return Ok(pcm.take()),
            Source::Pieces(response) => response,
        };
        while let Some(bytes) = response.chunk().await.map_err(lost)? {
            self.rest.extend_from_slice(&bytes);
            let samples = wav::from_pcm16(&self.rest);
            self.rest.drain(..samples.len() * 2);
            if !samples.is_empty() {
                self.is_empty = false;
                return Ok(Some(Pcm {
                    sample_rate: PIECES_RATE,
                    samples,
                }));
            }
        }
        if self.is_empty {
            return Err(SpeechError::Protocol("no audio".into()));
        }
        Ok(None)
    }
}

/// Speech-to-text client.
#[derive(Debug, Clone)]
pub struct SttClient {
    base_url: String,
    /// Text the server takes as said before; names in it are recognized better.
    /// Empty = none.
    pub prompt: String,
    /// The names in it.
    pub names: Vec<String>,
    http: reqwest::Client,
}

impl SttClient {
    /// Creates a client for `base_url`.
    ///
    /// # Errors
    /// If the HTTP client cannot be built.
    pub fn new(base_url: impl Into<String>) -> Result<Self, SpeechError> {
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            prompt: String::new(),
            names: Vec::new(),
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
        self.names = known.into_iter().map(str::to_owned).collect();
        self
    }

    /// Transcribes mono audio spoken in `language` (a code, e.g. `de`).
    ///
    /// # Errors
    /// [`SpeechError`] on transport or server failure.
    pub async fn transcribe(
        &self,
        samples: &[f32],
        sample_rate: u32,
        language: &str,
    ) -> Result<Transcript, SpeechError> {
        let wav = wav::encode_pcm16(samples, sample_rate);
        let part = reqwest::multipart::Part::bytes(wav)
            .file_name("speech.wav")
            .mime_str("audio/wav")
            .map_err(|e| SpeechError::Protocol(e.to_string()))?;
        let mut form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", "whisper-1")
            .text("response_format", "verbose_json")
            .text("language", language.to_owned());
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
        Transcript::parse(&value).ok_or_else(|| SpeechError::Protocol("no text".into()))
    }
}

/// What the server heard.
#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    /// The words.
    pub text: String,
    /// How sure it is of its clearest part: 0 is certain, below -0.8 it
    /// guesses. Not every server tells.
    pub confidence: Option<f32>,
}

impl Transcript {
    fn parse(value: &serde_json::Value) -> Option<Self> {
        let text = value.get("text")?.as_str()?.trim().to_owned();
        #[allow(clippy::cast_possible_truncation)] // a small number
        let confidence = value
            .get("segments")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|segment| segment.get("avg_logprob")?.as_f64())
            .map(|sure| sure as f32)
            .reduce(f32::max);
        Some(Self { text, confidence })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_how_sure_it_is() {
        let parse = |json: &str| Transcript::parse(&serde_json::from_str(json).expect("json"));
        let heard = parse(
            r#"{"text": " Ja. Gut.", "segments": [{"avg_logprob": -0.9}, {"avg_logprob": -0.25}]}"#,
        )
        .expect("text");
        assert_eq!(heard.text, "Ja. Gut.");
        assert_eq!(heard.confidence, Some(-0.25));
        assert_eq!(parse(r#"{"text": "Ja"}"#).expect("text").confidence, None);
        assert_eq!(parse(r#"{"segments": []}"#), None);
    }

    #[test]
    fn names_become_a_prompt() {
        let client = SttClient::new("http://127.0.0.1:1").expect("client");
        assert_eq!(client.prompt, "");
        let client = client.with_names(["Mira", " ", "Nudgeling", "Mira"]);
        assert_eq!(client.prompt, "Mira. Nudgeling.");
    }

    /// Answers one request with `body`, sent in the given pieces.
    async fn server(pieces: &'static [&'static [u8]]) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut request = vec![0; 4096];
            let _ = stream.read(&mut request).await;
            let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
            stream.write_all(head.as_bytes()).await.expect("head");
            for piece in pieces {
                let size = format!("{:x}\r\n", piece.len());
                let all = [size.as_bytes(), piece, b"\r\n"].concat();
                stream.write_all(&all).await.expect("piece");
                stream.flush().await.expect("flush");
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            let _ = stream.write_all(b"0\r\n\r\n").await;
        });
        format!("http://{address}")
    }

    #[test]
    fn clones_change_their_voice_together() {
        let client = TtsClient::new("http://127.0.0.1:1", Some("vivian".into())).expect("client");
        client.clone().set_voice("serena");
        assert_eq!(client.voice().as_deref(), Some("serena"));
    }

    #[tokio::test]
    async fn an_emotion_goes_in_front_of_the_text() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        for (has_emotions, input) in [(true, "Anne - Happy: Hallo"), (false, "Hallo")] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind");
            let url = format!("http://{}", listener.local_addr().expect("address"));
            let asked = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.expect("accept");
                let mut request = Vec::new();
                while !request.ends_with(b"}") {
                    assert!(stream.read_buf(&mut request).await.expect("read") > 0);
                }
                let _ = stream
                    .write_all(b"HTTP/1.1 500 No\r\nContent-Length: 0\r\n\r\n")
                    .await;
                String::from_utf8(request).expect("text")
            });
            let client = TtsClient::new(url, Some("Anne".into()))
                .expect("client")
                .with_emotions(has_emotions);
            assert!(
                client
                    .synthesize("Hallo", "de", Some("Happy"))
                    .await
                    .is_err()
            );
            let asked = asked.await.expect("request");
            let (_, body) = asked.split_once("\r\n\r\n").expect("body");
            let body: serde_json::Value = serde_json::from_str(body).expect("json");
            assert_eq!(
                (&body["input"], &body["voice"]),
                (&json!(input), &json!("Anne"))
            );
            assert_eq!(body.get("instructions").is_none(), has_emotions);
        }
    }

    #[tokio::test]
    async fn audio_comes_in_pieces() {
        // The second sample is split between two pieces.
        let url = server(&[&[0, 64, 0], &[192], &[0, 32]]).await;
        let client = TtsClient::new(url, None).expect("client").in_pieces(true);
        let mut speech = client.speak("Hallo", "de", None).await.expect("speech");
        let mut heard = Vec::new();
        while let Some(pcm) = speech.next().await.expect("piece") {
            assert_eq!(pcm.sample_rate, PIECES_RATE);
            heard.push(pcm.samples);
        }
        assert_eq!(heard, [[0.5], [-0.5], [0.25]]);

        let client = TtsClient::new(server(&[]).await, None).expect("client");
        let speech = client.in_pieces(true).speak("Hallo", "de", None).await;
        assert!(speech.expect("speech").next().await.is_err(), "no audio");
    }
}

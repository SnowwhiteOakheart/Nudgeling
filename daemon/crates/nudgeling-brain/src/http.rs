//! What all providers share: the HTTP client, the key, the reading of the
//! event stream.

use std::time::Duration;

use futures_util::StreamExt;
use serde_json::Value;

use crate::llm::{LlmChunk, LlmError, LlmStream};
use crate::sse::{Segment, StreamDecoder, WireFormat};

/// Room for the reasoning of remote models: it counts towards the limit of
/// the answer, which is kept short by the prompt anyway.
pub(crate) const REASONING_TOKENS: u32 = 4096;

/// Never shows up in logs.
#[derive(Clone)]
pub(crate) struct ApiKey(pub(crate) String);

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

/// `https` anywhere, `http` only to this machine: the key and the
/// conversation must not cross a network in the clear.
pub(crate) fn is_safe_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|url| match url.scheme() {
        "https" => true,
        "http" => matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    })
}

/// Follows no redirects: the key would go along to the new address.
pub(crate) fn client() -> Result<reqwest::Client, LlmError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| LlmError::Protocol(format!("http client: {e}")))
}

/// Address of a third party, checked and without a slash at the end.
pub(crate) fn remote_url(url: &str) -> Result<&str, LlmError> {
    if is_safe_url(url) {
        Ok(url.trim_end_matches('/'))
    } else {
        Err(LlmError::Protocol(
            "the address of a remote model must start with https://".into(),
        ))
    }
}

/// Busy, over the limit or broken over there: another provider may do.
const fn is_temporary(status: u16) -> bool {
    status == 429 || status >= 500
}

/// Sends the request and reads the answer as it comes in.
pub(crate) async fn stream(
    request: reqwest::RequestBuilder,
    provider: &str,
    format: WireFormat,
) -> Result<LlmStream, LlmError> {
    let provider = provider.to_owned();
    let response = request.send().await.map_err(|e| LlmError::Unavailable {
        provider: provider.clone(),
        reason: e.to_string(),
    })?;
    let status = response.status();
    if !status.is_success() {
        let message = response.text().await.unwrap_or_default();
        let message = format!("HTTP {status}: {message}");
        return Err(if is_temporary(status.as_u16()) {
            LlmError::Unavailable {
                provider,
                reason: message,
            }
        } else {
            LlmError::Rejected { provider, message }
        });
    }
    let reader = Reader {
        body: response.bytes_stream().boxed(),
        decoder: StreamDecoder::new(format),
        queue: std::collections::VecDeque::new(),
        ended: false,
    };
    let stream = futures_util::stream::unfold(reader, |mut reader| async move {
        let item = reader.next().await?;
        Some((item, reader))
    });
    Ok(Box::pin(stream))
}

struct Reader<B> {
    body: B,
    decoder: StreamDecoder,
    queue: std::collections::VecDeque<LlmChunk>,
    ended: bool,
}

impl<B, T> Reader<B>
where
    B: futures_core::Stream<Item = Result<T, reqwest::Error>> + Unpin,
    T: AsRef<[u8]>,
{
    async fn next(&mut self) -> Option<Result<LlmChunk, LlmError>> {
        loop {
            if let Some(chunk) = self.queue.pop_front() {
                return Some(Ok(chunk));
            }
            if self.ended {
                return None;
            }
            if let Err(err) = self.read().await {
                self.ended = true;
                return Some(Err(err));
            }
        }
    }

    async fn read(&mut self) -> Result<(), LlmError> {
        let protocol = |e: crate::sse::StreamError| LlmError::Protocol(e.to_string());
        match self.body.next().await {
            Some(Ok(bytes)) => {
                let segments = self.decoder.push(bytes.as_ref()).map_err(protocol)?;
                self.say(segments);
            }
            Some(Err(e)) => {
                return Err(LlmError::Protocol(format!("stream interrupted: {e}")));
            }
            None => {
                let rest = self.decoder.finish().map_err(protocol)?;
                self.say(rest);
                self.end();
            }
        }
        match self.decoder.take_error() {
            Some(message) => Err(LlmError::Protocol(message)),
            None => Ok(()),
        }
    }

    /// Reasoning is neither spoken nor shown.
    fn say(&mut self, segments: Vec<Segment>) {
        self.queue.extend(
            segments
                .into_iter()
                .filter(|s| !s.is_thought && !s.text.is_empty())
                .map(|s| LlmChunk::TextDelta { text: s.text }),
        );
    }

    fn end(&mut self) {
        self.ended = true;
        let calls = self.decoder.take_tool_calls().into_iter().map(|c| {
            let arguments = if c.arguments.trim().is_empty() {
                Value::Object(serde_json::Map::new())
            } else {
                serde_json::from_str(&c.arguments).unwrap_or(Value::String(c.arguments))
            };
            LlmChunk::ToolCall {
                id: c.id,
                name: c.name,
                arguments,
                signature: c.signature,
            }
        });
        self.queue.extend(calls);
        let (prompt_tokens, completion_tokens) = match self.decoder.timings() {
            Some(timings) => log_timings(timings),
            None => self.decoder.usage(),
        };
        self.queue.push_back(LlmChunk::Done {
            prompt_tokens,
            completion_tokens,
        });
    }
}

/// Logs llama-server's per-request timings: how much of the prompt came from
/// the KV cache (`cache_n`) vs. was evaluated (`prompt_n`), and the speeds.
/// Returns (prompt tokens, completion tokens).
fn log_timings(t: &Value) -> (Option<u32>, Option<u32>) {
    let int = |key: &str| {
        t.get(key)
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
    };
    let float = |key: &str| t.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let prompt_n = int("prompt_n");
    let predicted_n = int("predicted_n");
    tracing::info!(
        cache_n = int("cache_n").unwrap_or(0),
        prompt_n = prompt_n.unwrap_or(0),
        prompt_ms = float("prompt_ms").round(),
        prompt_tps = float("prompt_per_second").round(),
        predicted_n = predicted_n.unwrap_or(0),
        predicted_tps = float("predicted_per_second").round(),
        "llm timings"
    );
    (prompt_n, predicted_n)
}

/// Standard base64 (RFC 4648) without a dependency.
pub(crate) fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(TABLE[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (input, expected) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(input.as_bytes()), expected);
        }
    }

    #[test]
    fn only_temporary_trouble_goes_on_to_the_next_provider() {
        assert!([429, 500, 503, 529].into_iter().all(is_temporary));
        assert!(![400, 401, 403, 404].into_iter().any(is_temporary));
    }
}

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
    reqwest::Url::parse(url).is_ok_and(|parsed| match parsed.scheme() {
        "https" => true,
        "http" => is_here(url),
        _ => false,
    })
}

/// Whether the server at `url` runs on this machine.
fn is_here(url: &str) -> bool {
    reqwest::Url::parse(url)
        .is_ok_and(|url| matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")))
}

/// A server that says nothing for so long hangs. Reading a long prompt on the
/// processor alone takes a good minute before the first word.
const SILENCE: Duration = Duration::from_secs(180);

/// For the server at `url`. Follows no redirects: the key would go along to the
/// new address. What is meant for this machine takes no proxy, even if the
/// environment names one: the conversation would leave the machine.
pub(crate) fn client(url: &str) -> Result<reqwest::Client, LlmError> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(SILENCE)
        .redirect(reqwest::redirect::Policy::none());
    if is_here(url) {
        builder = builder.no_proxy();
    }
    builder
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
        trouble: None,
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
    trouble: Option<LlmError>,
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
                return self.trouble.take().map(Err);
            }
            if let Err(err) = self.read().await {
                self.ended = true;
                // First what came before it.
                self.trouble = Some(err);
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
                if self.decoder.has_error() {
                    // Told below, and nothing after it.
                } else if self.decoder.is_done() {
                    self.end();
                } else {
                    // What came so far was said; nothing is done with it.
                    let why = "the stream ended in the middle of the answer";
                    return Err(LlmError::Protocol(why.into()));
                }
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
            is_cut: self.decoder.is_cut(),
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

#[cfg(test)]
mod tests {
    use super::*;

    async fn read(wire: &'static str) -> (String, usize, Option<bool>, bool) {
        let body = futures_util::stream::iter([Ok::<_, reqwest::Error>(wire.as_bytes())]);
        let mut reader = Reader {
            body,
            decoder: StreamDecoder::new(WireFormat::OpenAi),
            queue: std::collections::VecDeque::new(),
            ended: false,
            trouble: None,
        };
        let (mut text, mut calls, mut cut, mut failed) = (String::new(), 0, None, false);
        while let Some(chunk) = reader.next().await {
            match chunk {
                Ok(LlmChunk::TextDelta { text: more }) => text.push_str(&more),
                Ok(LlmChunk::ToolCall { .. }) => calls += 1,
                Ok(LlmChunk::Done { is_cut, .. }) => cut = Some(is_cut),
                Err(_) => failed = true,
            }
        }
        (text, calls, cut, failed)
    }

    #[tokio::test]
    async fn half_an_answer_is_not_taken_for_a_whole_one() {
        const CALL: &str = r#"data: {"choices":[{"delta":{"content":"Ja","tool_calls":[{"index":0,"function":{"name":"forget","arguments":"{}"}}]}}]}"#;
        let with = |end: &str| -> &'static str { format!("{CALL}\n\n{end}").leak() };
        let end = |why: &str| {
            format!("data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"{why}\"}}]}}\n\n")
        };
        let whole = read(with(&end("tool_calls"))).await;
        assert_eq!(whole, ("Ja".into(), 1, Some(false), false));
        assert_eq!(
            read(with(&end("length"))).await,
            ("Ja".into(), 0, Some(true), false)
        );
        assert_eq!(read(with("data: [DONE]\n\n")).await.2, Some(false));
        assert_eq!(
            read(with("")).await,
            ("Ja".into(), 0, None, true),
            "the server died"
        );
        let broken = format!(
            "data: {{\"error\":{{\"message\":\"x\"}}}}\n\n{}",
            end("error")
        );
        for end in [broken, end("error")] {
            let answer = read(with(&end)).await;
            assert_eq!(answer, ("Ja".into(), 0, None, true), "{end}");
        }
        let refused = r#"data: {"error":{"message":"overloaded"}}"#;
        assert_eq!(
            read(with(refused)).await,
            ("Ja".into(), 0, None, true),
            "without an end of the line"
        );
    }

    const PROXY_TEST: &str = "http::tests::asks_this_machine_directly";

    /// Runs itself once more with a proxy in the environment that is not there.
    #[tokio::test]
    async fn asks_this_machine_directly() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        if std::env::var_os("HTTP_PROXY").is_none_or(|proxy| proxy != "http://127.0.0.1:1") {
            let again = std::process::Command::new(std::env::current_exe().expect("this program"))
                .args(["--exact", PROXY_TEST])
                .env("HTTP_PROXY", "http://127.0.0.1:1")
                .env_remove("NO_PROXY")
                .env_remove("no_proxy")
                .output()
                .expect("runs");
            assert!(again.status.success(), "{again:?}");
            return;
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("port");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("connection");
            let _ = stream.read(&mut [0; 1024]).await;
            let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n";
            stream.write_all(answer).await.expect("answer");
        });
        let there = client("https://example.com").expect("client").get(&url);
        assert!(there.send().await.is_err(), "others take the proxy");
        let here = client(&url).expect("client").get(&url);
        assert!(here.send().await.is_ok());
    }

    #[test]
    fn only_temporary_trouble_goes_on_to_the_next_provider() {
        assert!([429, 500, 503, 529].into_iter().all(is_temporary));
        assert!(![400, 401, 403, 404].into_iter().any(is_temporary));
    }
}

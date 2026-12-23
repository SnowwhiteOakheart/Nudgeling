//! OpenAI-compatible chat completion provider (llama-server, OpenAI,
//! OpenRouter, LM Studio, …) with streaming.

use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{Value, json};

use crate::llm::{
    ChatMessage, ChatRequest, ContentPart, LlmChunk, LlmError, LlmProvider, LlmStream, Locality,
    ProviderDescriptor, Role,
};
use crate::sse::{StreamDecoder, WireFormat};

/// Never shows up in logs.
#[derive(Clone)]
struct ApiKey(String);

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

/// `https` anywhere, `http` only to this machine: the key and the
/// conversation must not cross a network in the clear.
fn is_safe_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|url| match url.scheme() {
        "https" => true,
        "http" => matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    })
}

/// Provider for any `/v1/chat/completions` endpoint.
#[derive(Debug, Clone)]
pub struct OpenAiCompatibleProvider {
    descriptor: ProviderDescriptor,
    endpoint: String,
    model: String,
    api_key: Option<ApiKey>,
    http: reqwest::Client,
}

impl OpenAiCompatibleProvider {
    /// Creates a provider. `base_url` without trailing `/v1`, e.g.
    /// `http://127.0.0.1:47830`.
    ///
    /// # Errors
    /// [`LlmError::Protocol`] if the HTTP client cannot be built.
    pub fn new(
        descriptor: ProviderDescriptor,
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| LlmError::Protocol(format!("http client: {e}")))?;
        Ok(Self {
            descriptor,
            endpoint: format!(
                "{}/v1/chat/completions",
                base_url.into().trim_end_matches('/')
            ),
            model: model.into(),
            api_key: api_key.map(ApiKey),
            http,
        })
    }

    /// Convenience constructor for a local llama-server.
    ///
    /// # Errors
    /// See [`Self::new`].
    pub fn llama_server(base_url: impl Into<String>, vision: bool) -> Result<Self, LlmError> {
        Self::new(
            ProviderDescriptor {
                id: "llama-local".into(),
                locality: Locality::Local,
                vision,
                // llama-server with `--jinja` streams OpenAI-style tool calls.
                tools: true,
            },
            base_url,
            "local",
            None,
        )
    }

    /// A model of a third party. `api_url` includes the version, e.g.
    /// `https://api.openai.com/v1`. It never gets pictures.
    ///
    /// # Errors
    /// [`LlmError::Protocol`] for an address that is neither `https` nor on
    /// this machine; see also [`Self::new`].
    pub fn remote(
        api_url: &str,
        model: impl Into<String>,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        if !is_safe_url(api_url) {
            return Err(LlmError::Protocol(
                "the address of a remote model must start with https://".into(),
            ));
        }
        let descriptor = ProviderDescriptor {
            id: "remote".into(),
            locality: Locality::Remote,
            vision: false,
            tools: true,
        };
        let mut provider = Self::new(descriptor, api_url, model, api_key)?;
        provider.endpoint = format!("{}/chat/completions", api_url.trim_end_matches('/'));
        Ok(provider)
    }

    fn body(&self, request: &ChatRequest) -> Value {
        let messages: Vec<Value> = request.messages.iter().map(message_json).collect();
        let mut body = json!({
            "model": self.model,
            "messages": messages,
            "stream": true,
            "temperature": request.temperature,
            "max_tokens": request.max_tokens,
        });
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.parameters,
                        }
                    })
                })
                .collect();
        }
        body
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

fn message_json(message: &ChatMessage) -> Value {
    let only_text = message
        .content
        .iter()
        .all(|p| matches!(p, ContentPart::Text { .. }));
    let content = if only_text {
        let text: String = message
            .content
            .iter()
            .filter_map(|p| match p {
                ContentPart::Text { text } => Some(text.as_str()),
                ContentPart::Image { .. } => None,
            })
            .collect();
        Value::String(text)
    } else {
        Value::Array(
            message
                .content
                .iter()
                .map(|p| match p {
                    ContentPart::Text { text } => json!({"type": "text", "text": text}),
                    ContentPart::Image { mime, data } => json!({
                        "type": "image_url",
                        "image_url": {"url": format!("data:{mime};base64,{}", base64(data))}
                    }),
                })
                .collect(),
        )
    };
    let mut value = json!({"role": role_name(message.role), "content": content});
    if let Some(id) = &message.tool_call_id {
        value["tool_call_id"] = Value::String(id.clone());
    }
    if !message.tool_calls.is_empty() {
        value["tool_calls"] = message
            .tool_calls
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "type": "function",
                    // OpenAI wire format: arguments as a JSON string.
                    "function": {"name": c.name, "arguments": c.arguments.to_string()},
                })
            })
            .collect();
    }
    value
}

/// Logs llama-server's per-request timings: how much of the prompt came from
/// the KV cache (`cache_n`) vs. was evaluated (`prompt_n`), and the speeds.
/// Returns (prompt tokens, completion tokens).
fn log_timings(timings: Option<&Value>) -> (Option<u32>, Option<u32>) {
    let Some(t) = timings else {
        return (None, None);
    };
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
fn base64(data: &[u8]) -> String {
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

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError> {
        let provider = self.descriptor.id.clone();
        let mut builder = self.http.post(&self.endpoint).json(&self.body(&request));
        if let Some(key) = &self.api_key {
            builder = builder.bearer_auth(&key.0);
        }
        let response = builder.send().await.map_err(|e| LlmError::Unavailable {
            provider: provider.clone(),
            reason: e.to_string(),
        })?;
        let status = response.status();
        if !status.is_success() {
            let message = response.text().await.unwrap_or_default();
            return Err(if status.as_u16() == 503 {
                LlmError::Unavailable {
                    provider,
                    reason: format!("HTTP 503: {message}"),
                }
            } else {
                LlmError::Rejected {
                    provider,
                    message: format!("HTTP {status}: {message}"),
                }
            });
        }

        let body = response.bytes_stream();
        let state = (
            body,
            StreamDecoder::new(WireFormat::OpenAi),
            Vec::<LlmChunk>::new(),
            false,
        );
        let stream = futures_util::stream::unfold(
            state,
            |(mut body, mut decoder, mut queue, ended)| async move {
                loop {
                    if !queue.is_empty() {
                        let chunk = queue.remove(0);
                        return Some((Ok(chunk), (body, decoder, queue, ended)));
                    }
                    if ended {
                        return None;
                    }
                    let segments = match body.next().await {
                        Some(Ok(bytes)) => decoder.push(&bytes),
                        Some(Err(e)) => {
                            return Some((
                                Err(LlmError::Protocol(format!("stream interrupted: {e}"))),
                                (body, decoder, queue, true),
                            ));
                        }
                        None => {
                            let rest = decoder.finish();
                            let ended_rest = rest.map(|mut s| {
                                s.retain(|seg| !seg.is_thought);
                                s
                            });
                            match ended_rest {
                                Ok(segments) => {
                                    queue.extend(
                                        segments
                                            .into_iter()
                                            .map(|s| LlmChunk::TextDelta { text: s.text }),
                                    );
                                    queue.extend(decoder.take_tool_calls().into_iter().map(|c| {
                                        LlmChunk::ToolCall {
                                            arguments: serde_json::from_str(&c.arguments)
                                                .unwrap_or(Value::String(c.arguments)),
                                            id: c.id,
                                            name: c.name,
                                        }
                                    }));
                                    let (prompt_tokens, completion_tokens) =
                                        log_timings(decoder.timings());
                                    queue.push(LlmChunk::Done {
                                        prompt_tokens,
                                        completion_tokens,
                                    });
                                    return Some((
                                        Ok(queue.remove(0)),
                                        (body, decoder, queue, true),
                                    ));
                                }
                                Err(e) => {
                                    return Some((
                                        Err(LlmError::Protocol(e.to_string())),
                                        (body, decoder, queue, true),
                                    ));
                                }
                            }
                        }
                    };
                    match segments {
                        Ok(segments) => queue.extend(
                            segments
                                .into_iter()
                                .filter(|s| !s.is_thought && !s.text.is_empty())
                                .map(|s| LlmChunk::TextDelta { text: s.text }),
                        ),
                        Err(e) => {
                            return Some((
                                Err(LlmError::Protocol(e.to_string())),
                                (body, decoder, queue, true),
                            ));
                        }
                    }
                }
            },
        );
        Ok(Box::pin(stream))
    }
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
    fn remote_needs_https_and_hides_its_key() {
        let remote = |url| OpenAiCompatibleProvider::remote(url, "m", Some("geheim".into()));
        for bad in [
            "http://example.com/v1",
            "ftp://example.com",
            "example.com",
            "",
        ] {
            assert!(remote(bad).is_err(), "{bad}");
        }
        assert!(remote("http://127.0.0.1:9/v1").is_ok());
        let provider = remote("https://example.com/v1/").expect("remote");
        assert_eq!(provider.endpoint, "https://example.com/v1/chat/completions");
        assert!(!format!("{provider:?}").contains("geheim"));
        assert!(!provider.descriptor().vision);
    }

    #[test]
    fn text_messages_are_plain_strings_images_are_parts() {
        let text = message_json(&ChatMessage::text(Role::User, "Hallo"));
        assert_eq!(text, json!({"role": "user", "content": "Hallo"}));
        let mut with_image = ChatMessage::text(Role::User, "Was ist das?");
        with_image.content.push(ContentPart::Image {
            mime: "image/png".into(),
            data: b"foo".to_vec(),
        });
        let value = message_json(&with_image);
        assert_eq!(
            value["content"][1]["image_url"]["url"],
            "data:image/png;base64,Zm9v"
        );
    }
}

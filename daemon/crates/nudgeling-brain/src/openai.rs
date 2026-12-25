//! OpenAI-compatible chat completion provider (llama-server, OpenAI,
//! OpenRouter, LM Studio, …) with streaming.

use async_trait::async_trait;
use serde_json::{Value, json};

use nudgeling_protocol::base64;

use crate::http::{self, ApiKey};
use crate::llm::{
    ChatMessage, ChatRequest, ContentPart, LlmError, LlmProvider, LlmStream, Locality,
    ProviderDescriptor, Role,
};
use crate::sse::WireFormat;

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
        let http = http::client()?;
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
        id: impl Into<String>,
        api_url: &str,
        model: impl Into<String>,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        let api_url = http::remote_url(api_url)?;
        let descriptor = ProviderDescriptor {
            id: id.into(),
            locality: Locality::Remote,
            vision: false,
            tools: true,
        };
        let mut provider = Self::new(descriptor, api_url, model, api_key)?;
        provider.endpoint = format!("{api_url}/chat/completions");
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
                        "image_url": {"url": format!("data:{mime};base64,{}", base64::encode(data))}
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

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError> {
        let mut builder = self.http.post(&self.endpoint).json(&self.body(&request));
        if let Some(key) = &self.api_key {
            builder = builder.bearer_auth(&key.0);
        }
        http::stream(builder, &self.descriptor.id, WireFormat::OpenAi).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_needs_https_and_hides_its_key() {
        let remote = |url| OpenAiCompatibleProvider::remote("r", url, "m", Some("geheim".into()));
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

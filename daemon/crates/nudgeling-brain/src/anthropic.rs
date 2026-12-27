//! Anthropic Messages API with streaming and tool use.

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::http::{self, ApiKey, REASONING_TOKENS};
use crate::llm::{
    ChatMessage, ChatRequest, LlmError, LlmProvider, LlmStream, Locality, ProviderDescriptor, Role,
};
use crate::sse::WireFormat;

/// The address if none is given.
pub const DEFAULT_URL: &str = "https://api.anthropic.com/v1";
const API_VERSION: &str = "2026-10-21";

/// Models of Anthropic. They never get pictures.
#[derive(Debug, Clone)]
pub struct AnthropicProvider {
    descriptor: ProviderDescriptor,
    endpoint: String,
    model: String,
    effort: Option<String>,
    api_key: Option<ApiKey>,
    http: reqwest::Client,
}

impl AnthropicProvider {
    /// `effort`: how long the model thinks (`low` … `max`); `None` for models
    /// that do not know it.
    ///
    /// # Errors
    /// [`LlmError::Protocol`] for an address that is neither `https` nor on
    /// this machine.
    pub fn new(
        id: impl Into<String>,
        api_url: &str,
        model: impl Into<String>,
        effort: Option<String>,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        Ok(Self {
            descriptor: ProviderDescriptor {
                id: id.into(),
                locality: Locality::Remote,
                vision: false,
                tools: true,
            },
            endpoint: format!("{}/messages", http::remote_url(api_url)?),
            model: model.into(),
            effort,
            api_key: api_key.map(ApiKey),
            http: http::client(api_url)?,
        })
    }

    /// The API takes no temperature any more.
    fn body(&self, request: &ChatRequest) -> Value {
        let system: Vec<String> = request
            .messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(ChatMessage::plain_text)
            .collect();
        let mut body = json!({
            "model": self.model,
            "max_tokens": request.max_tokens.saturating_add(REASONING_TOKENS),
            "stream": true,
            "cache_control": {"type": "ephemeral"},
            "messages": messages(&request.messages),
        });
        if !system.is_empty() {
            body["system"] = Value::String(system.join("\n\n"));
        }
        if let Some(effort) = &self.effort {
            body["output_config"] = json!({"effort": effort});
        }
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.parameters,
                    })
                })
                .collect();
        }
        body
    }
}

/// Turns of user and model by turns; the results of tools belong to the user,
/// all of one round in one message.
fn messages(messages: &[ChatMessage]) -> Vec<Value> {
    let mut turns: Vec<(&str, Vec<Value>)> = Vec::new();
    for message in messages {
        let text = message.plain_text();
        let (role, blocks) = match message.role {
            Role::System => continue,
            Role::Tool => {
                let id = call_id(message.tool_call_id.as_deref().unwrap_or_default());
                let result = json!({"type": "tool_result", "tool_use_id": id, "content": text});
                ("user", vec![result])
            }
            Role::User | Role::Assistant => {
                let mut blocks = Vec::new();
                if !text.trim().is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                blocks.extend(message.tool_calls.iter().map(|c| {
                    let input = if c.arguments.is_object() {
                        c.arguments.clone()
                    } else {
                        json!({})
                    };
                    json!({"type": "tool_use", "id": call_id(&c.id), "name": c.name, "input": input})
                }));
                let is_user = message.role == Role::User;
                (if is_user { "user" } else { "assistant" }, blocks)
            }
        };
        if blocks.is_empty() {
            continue;
        }
        match turns.last_mut() {
            Some((last, content)) if *last == role => content.extend(blocks),
            // The first word has to be the user's.
            None if role == "assistant" => {
                turns.push(("user", vec![json!({"type": "text", "text": "…"})]));
                turns.push((role, blocks));
            }
            _ => turns.push((role, blocks)),
        }
    }
    turns
        .into_iter()
        .map(|(role, content)| json!({"role": role, "content": content}))
        .collect()
}

/// The history may hold ids of other providers; only these characters are
/// allowed.
fn call_id(id: &str) -> String {
    let id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if id.is_empty() { "call".into() } else { id }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError> {
        let mut builder = self
            .http
            .post(&self.endpoint)
            .header("anthropic-version", API_VERSION)
            .json(&self.body(&request));
        if let Some(key) = &self.api_key {
            builder = builder.header("x-api-key", &key.0);
        }
        http::stream(builder, &self.descriptor.id, WireFormat::Anthropic).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{ToolCallRequest, ToolSpec};

    #[test]
    fn builds_the_request() {
        let call = |id: &str| ToolCallRequest {
            id: id.into(),
            name: "list_windows".into(),
            arguments: json!({}),
            signature: None,
        };
        let request = ChatRequest {
            messages: vec![
                ChatMessage::text(Role::System, "Du bist Mia."),
                ChatMessage::text(Role::Assistant, "Hallo!"),
                ChatMessage::text(Role::User, "Welche Fenster?"),
                ChatMessage::assistant_tool_calls("", vec![call("a.1"), call("b")]),
                ChatMessage::tool_result("a.1", "Editor"),
                ChatMessage::tool_result("b", "Browser"),
            ],
            tools: vec![ToolSpec {
                name: "list_windows".into(),
                description: "Lists windows".into(),
                parameters: json!({"type": "object"}),
            }],
            temperature: 0.7,
            max_tokens: 100,
        };
        let provider =
            AnthropicProvider::new("a", DEFAULT_URL, "m", Some("low".into()), None).expect("new");
        let body = provider.body(&request);
        assert_eq!(body["system"], "Du bist Mia.");
        assert_eq!(body["output_config"]["effort"], "low");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
        assert!(body.get("temperature").is_none());
        let roles: Vec<_> = body["messages"]
            .as_array()
            .expect("messages")
            .iter()
            .map(|m| m["role"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(roles, ["user", "assistant", "user", "assistant", "user"]);
        let results = &body["messages"][4]["content"];
        assert_eq!(results[0]["tool_use_id"], "a_1");
        assert_eq!(results[1]["content"], "Browser");
        assert_eq!(body["messages"][3]["content"][0]["id"], "a_1");
    }

    #[test]
    fn hides_its_key_and_wants_https() {
        let new = |url| AnthropicProvider::new("a", url, "m", None, Some("geheim".into()));
        assert!(new("http://example.com/v1").is_err());
        let provider = new("https://example.com/v1/").expect("new");
        assert_eq!(provider.endpoint, "https://example.com/v1/messages");
        assert!(!format!("{provider:?}").contains("geheim"));
    }
}

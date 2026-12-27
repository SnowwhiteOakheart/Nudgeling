//! Gemini API (`streamGenerateContent`) with tool use.

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::http::{self, ApiKey, REASONING_TOKENS};
use crate::llm::{
    ChatMessage, ChatRequest, LlmError, LlmProvider, LlmStream, Locality, ProviderDescriptor, Role,
};
use crate::sse::WireFormat;

/// The address if none is given.
pub const DEFAULT_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
/// Documented stand-in for calls that another model made.
const NO_SIGNATURE: &str = "skip_thought_signature_validator";

/// Models of Google. They never get pictures.
#[derive(Debug, Clone)]
pub struct GeminiProvider {
    descriptor: ProviderDescriptor,
    endpoint: String,
    thinking_level: Option<String>,
    api_key: Option<ApiKey>,
    http: reqwest::Client,
}

impl GeminiProvider {
    /// `thinking_level`: `minimal` … `high`; `None` for models that do not
    /// know it.
    ///
    /// # Errors
    /// [`LlmError::Protocol`] for an address that is neither `https` nor on
    /// this machine.
    pub fn new(
        id: impl Into<String>,
        api_url: &str,
        model: &str,
        thinking_level: Option<String>,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        let url = http::remote_url(api_url)?;
        let model = model.trim_start_matches("models/");
        Ok(Self {
            descriptor: ProviderDescriptor {
                id: id.into(),
                locality: Locality::Remote,
                vision: false,
                tools: true,
            },
            endpoint: format!("{url}/models/{model}:streamGenerateContent?alt=sse"),
            thinking_level,
            api_key: api_key.map(ApiKey),
            http: http::client(url)?,
        })
    }

    /// Newer models ignore or refuse a temperature, so there is none.
    fn body(&self, request: &ChatRequest) -> Value {
        let system: Vec<Value> = request
            .messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| json!({"text": m.plain_text()}))
            .collect();
        let limit = request.max_tokens.saturating_add(REASONING_TOKENS);
        let mut body = json!({
            "contents": contents(&request.messages),
            "generationConfig": {"maxOutputTokens": limit},
        });
        if !system.is_empty() {
            body["systemInstruction"] = json!({"parts": system});
        }
        if let Some(level) = &self.thinking_level {
            body["generationConfig"]["thinkingConfig"] = json!({"thinkingLevel": level});
        }
        if !request.tools.is_empty() {
            let declarations: Vec<Value> = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "parametersJsonSchema": t.parameters,
                    })
                })
                .collect();
            body["tools"] = json!([{"functionDeclarations": declarations}]);
        }
        body
    }
}

fn contents(messages: &[ChatMessage]) -> Vec<Value> {
    let mut turns: Vec<(&str, Vec<Value>)> = Vec::new();
    // Results name the function, not only the call.
    let mut names: Vec<(&str, &str)> = Vec::new();
    for message in messages {
        let text = message.plain_text();
        let (role, parts) = match message.role {
            Role::System => continue,
            Role::Tool => {
                let id = message.tool_call_id.as_deref().unwrap_or_default();
                let name = names.iter().rev().find(|(known, _)| *known == id);
                let name = name.map_or("unknown", |(_, name)| name);
                let response = json!({"id": id, "name": name, "response": {"result": text}});
                ("user", vec![json!({"functionResponse": response})])
            }
            Role::User | Role::Assistant => {
                let mut parts = Vec::new();
                if !text.trim().is_empty() {
                    parts.push(json!({"text": text}));
                }
                for (i, call) in message.tool_calls.iter().enumerate() {
                    names.push((&call.id, &call.name));
                    let args = if call.arguments.is_object() {
                        call.arguments.clone()
                    } else {
                        json!({})
                    };
                    let mut part = json!({
                        "functionCall": {"id": call.id, "name": call.name, "args": args}
                    });
                    // Of parallel calls only the first one is signed.
                    if let Some(signature) = &call.signature {
                        part["thoughtSignature"] = json!(signature);
                    } else if i == 0 {
                        part["thoughtSignature"] = json!(NO_SIGNATURE);
                    }
                    parts.push(part);
                }
                let is_user = message.role == Role::User;
                (if is_user { "user" } else { "model" }, parts)
            }
        };
        if parts.is_empty() {
            continue;
        }
        match turns.last_mut() {
            Some((last, all)) if *last == role => all.extend(parts),
            None if role == "model" => {
                turns.push(("user", vec![json!({"text": "…"})]));
                turns.push((role, parts));
            }
            _ => turns.push((role, parts)),
        }
    }
    turns
        .into_iter()
        .map(|(role, parts)| json!({"role": role, "parts": parts}))
        .collect()
}

#[async_trait]
impl LlmProvider for GeminiProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError> {
        let mut builder = self.http.post(&self.endpoint).json(&self.body(&request));
        if let Some(key) = &self.api_key {
            builder = builder.header("x-goog-api-key", &key.0);
        }
        http::stream(builder, &self.descriptor.id, WireFormat::Gemini).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::ToolCallRequest;

    #[test]
    fn builds_the_request() {
        let call = |id: &str, signature: Option<&str>| ToolCallRequest {
            id: id.into(),
            name: format!("tool_{id}"),
            arguments: json!({"x": 1}),
            signature: signature.map(Into::into),
        };
        let request = ChatRequest {
            messages: vec![
                ChatMessage::text(Role::System, "Du bist Mia."),
                ChatMessage::text(Role::User, "Los"),
                ChatMessage::assistant_tool_calls("", vec![call("a", None), call("b", None)]),
                ChatMessage::tool_result("a", "gut"),
                ChatMessage::tool_result("b", "auch gut"),
                ChatMessage::assistant_tool_calls("Klar", vec![call("c", Some("sig"))]),
                ChatMessage::tool_result("c", "fertig"),
            ],
            tools: vec![],
            temperature: 0.7,
            max_tokens: 100,
        };
        let provider = GeminiProvider::new("g", DEFAULT_URL, "models/m", Some("low".into()), None)
            .expect("new");
        assert!(
            provider
                .endpoint
                .ends_with("/models/m:streamGenerateContent?alt=sse")
        );
        let body = provider.body(&request);
        assert_eq!(
            body["systemInstruction"]["parts"][0]["text"],
            "Du bist Mia."
        );
        let level = &body["generationConfig"]["thinkingConfig"]["thinkingLevel"];
        assert_eq!(level, "low");
        let contents = &body["contents"];
        assert_eq!(contents[1]["parts"][0]["thoughtSignature"], NO_SIGNATURE);
        assert!(contents[1]["parts"][1].get("thoughtSignature").is_none());
        let answer = &contents[2]["parts"][1]["functionResponse"];
        assert_eq!(answer["name"], "tool_b");
        assert_eq!(answer["response"]["result"], "auch gut");
        assert_eq!(contents[3]["parts"][1]["thoughtSignature"], "sig");
        assert_eq!(contents.as_array().map(Vec::len), Some(5));
    }
}

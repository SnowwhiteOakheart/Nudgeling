//! LLM abstraction and routing.
//!
//! Providers stream [`LlmChunk`]s so the daemon can chunk sentences for TTS
//! while the model is still generating. Concrete HTTP providers
//! (`llama-server` OpenAI-compatible endpoint, Gemini, Anthropic) live
//! behind this trait; the daemon only ever talks to [`LlmRouter`].

use std::fmt::Debug;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use futures_core::Stream;
use serde::{Deserialize, Serialize};

/// Boxed stream of response chunks.
pub type LlmStream = Pin<Box<dyn Stream<Item = Result<LlmChunk, LlmError>> + Send>>;

/// Errors from LLM providers.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// Provider is not reachable/loaded (router may fall back).
    #[error("provider {provider} unavailable: {reason}")]
    Unavailable {
        /// Provider id.
        provider: String,
        /// Reason.
        reason: String,
    },
    /// No configured provider satisfies the request's requirements.
    #[error("no provider satisfies the request (vision: {vision}, tools: {tools})")]
    NoSuitableProvider {
        /// Vision input required.
        vision: bool,
        /// Tool calling required.
        tools: bool,
    },
    /// Provider rejected the request (bad input, quota, auth).
    #[error("provider {provider} rejected request: {message}")]
    Rejected {
        /// Provider id.
        provider: String,
        /// Message.
        message: String,
    },
    /// Malformed provider response.
    #[error("protocol error: {0}")]
    Protocol(String),
}

impl LlmError {
    /// `true` if another provider might succeed.
    #[must_use]
    pub const fn is_fallback_eligible(&self) -> bool {
        matches!(self, Self::Unavailable { .. })
    }
}

/// Chat roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// System prompt (persona, mood hint, memories).
    System,
    /// The human.
    User,
    /// The buddy.
    Assistant,
    /// Tool result.
    Tool,
}

/// Part of a multimodal message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContentPart {
    /// Plain text.
    Text {
        /// Text.
        text: String,
    },
    /// Encoded image (webcam frame, screenshot).
    Image {
        /// MIME type, e.g. `image/jpeg`.
        mime: String,
        /// Encoded bytes.
        data: Vec<u8>,
    },
}

/// One chat message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Author role.
    pub role: Role,
    /// Content parts.
    pub content: Vec<ContentPart>,
    /// For [`Role::Tool`]: id of the call being answered.
    pub tool_call_id: Option<String>,
    /// For [`Role::Assistant`]: tool calls the model made in this message.
    #[serde(default)]
    pub tool_calls: Vec<ToolCallRequest>,
}

/// A tool call made by the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCallRequest {
    /// Call id (echoed in the tool result).
    pub id: String,
    /// Tool name.
    pub name: String,
    /// Arguments object.
    pub arguments: serde_json::Value,
}

impl ChatMessage {
    /// Text-only message.
    #[must_use]
    pub fn text(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            content: vec![ContentPart::Text { text: text.into() }],
            tool_call_id: None,
            tool_calls: Vec::new(),
        }
    }

    /// Assistant message that (also) calls tools.
    #[must_use]
    pub fn assistant_tool_calls(text: impl Into<String>, calls: Vec<ToolCallRequest>) -> Self {
        Self {
            tool_calls: calls,
            ..Self::text(Role::Assistant, text)
        }
    }

    /// Result of a tool call.
    #[must_use]
    pub fn tool_result(call_id: impl Into<String>, result: impl Into<String>) -> Self {
        Self {
            tool_call_id: Some(call_id.into()),
            ..Self::text(Role::Tool, result)
        }
    }

    /// `true` if the message carries an image.
    #[must_use]
    pub fn has_image(&self) -> bool {
        self.content
            .iter()
            .any(|p| matches!(p, ContentPart::Image { .. }))
    }
}

/// Tool definition offered to the model (JSON-Schema parameters).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    /// Unique tool name, e.g. `push_window`.
    pub name: String,
    /// Description for the model.
    pub description: String,
    /// JSON Schema of the arguments object.
    pub parameters: serde_json::Value,
}

/// A chat completion request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    /// Conversation including system prompt.
    pub messages: Vec<ChatMessage>,
    /// Tools the model may call.
    pub tools: Vec<ToolSpec>,
    /// Sampling temperature.
    pub temperature: f32,
    /// Max output tokens.
    pub max_tokens: u32,
}

impl ChatRequest {
    /// Requirements derived from the request content.
    #[must_use]
    pub fn requirements(&self) -> Requirements {
        Requirements {
            vision: self.messages.iter().any(ChatMessage::has_image),
            tools: !self.tools.is_empty(),
        }
    }
}

/// What a request needs from a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Requirements {
    /// Image input.
    pub vision: bool,
    /// Tool/function calling.
    pub tools: bool,
}

/// Streamed response piece.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LlmChunk {
    /// Incremental text.
    TextDelta {
        /// Text fragment.
        text: String,
    },
    /// A complete tool call.
    ToolCall {
        /// Call id.
        id: String,
        /// Tool name.
        name: String,
        /// Arguments object.
        arguments: serde_json::Value,
    },
    /// End of response.
    Done {
        /// Prompt tokens used (if reported).
        prompt_tokens: Option<u32>,
        /// Completion tokens used (if reported).
        completion_tokens: Option<u32>,
    },
}

/// Where inference happens (privacy & cost relevant).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locality {
    /// On this machine (llama.cpp).
    Local,
    /// Third-party API.
    Remote,
}

/// Static description of a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDescriptor {
    /// Unique id, e.g. `llama-local`, `anthropic`.
    pub id: String,
    /// Local or remote.
    pub locality: Locality,
    /// Accepts image input (e.g. llama.cpp with `--mmproj`).
    pub vision: bool,
    /// Supports tool calling.
    pub tools: bool,
}

impl ProviderDescriptor {
    /// `true` if this provider meets `req`.
    #[must_use]
    pub const fn satisfies(&self, req: Requirements) -> bool {
        (!req.vision || self.vision) && (!req.tools || self.tools)
    }
}

/// A chat-capable model backend.
#[async_trait]
pub trait LlmProvider: Send + Sync + Debug {
    /// Static capabilities.
    fn descriptor(&self) -> &ProviderDescriptor;

    /// Starts a streaming chat completion.
    ///
    /// # Errors
    /// [`LlmError::Unavailable`] if the backend cannot be reached (the
    /// router then tries the next provider), other variants otherwise.
    async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError>;
}

/// Provider ordering policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingPolicy {
    /// Never send data to remote APIs.
    LocalOnly,
    /// Local first, remote as fallback.
    #[default]
    PreferLocal,
    /// Remote first, local as fallback.
    PreferRemote,
}

/// Selects providers by capability and policy, with automatic fallback.
#[derive(Debug, Clone, Default)]
pub struct LlmRouter {
    providers: Vec<Arc<dyn LlmProvider>>,
    policy: RoutingPolicy,
}

impl LlmRouter {
    /// Creates an empty router.
    #[must_use]
    pub fn new(policy: RoutingPolicy) -> Self {
        Self {
            providers: Vec::new(),
            policy,
        }
    }

    /// Registers a provider. Registration order is the tie-breaker.
    pub fn register(&mut self, provider: Arc<dyn LlmProvider>) {
        self.providers.push(provider);
    }

    /// Active policy.
    #[must_use]
    pub const fn policy(&self) -> RoutingPolicy {
        self.policy
    }

    /// Providers able to serve `req`, in preference order.
    #[must_use]
    pub fn candidates(&self, req: Requirements) -> Vec<Arc<dyn LlmProvider>> {
        let mut list: Vec<_> = self
            .providers
            .iter()
            .filter(|p| p.descriptor().satisfies(req))
            .filter(|p| {
                self.policy != RoutingPolicy::LocalOnly
                    || p.descriptor().locality == Locality::Local
            })
            .cloned()
            .collect();
        let preferred = match self.policy {
            RoutingPolicy::LocalOnly | RoutingPolicy::PreferLocal => Locality::Local,
            RoutingPolicy::PreferRemote => Locality::Remote,
        };
        // Stable sort keeps registration order within a locality.
        list.sort_by_key(|p| p.descriptor().locality != preferred);
        list
    }

    /// Streams from the first provider that accepts the request.
    ///
    /// # Errors
    /// [`LlmError::NoSuitableProvider`] if nothing matches, or the last
    /// provider error if all candidates were unavailable.
    pub async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError> {
        let req = request.requirements();
        let candidates = self.candidates(req);
        let mut last_error = LlmError::NoSuitableProvider {
            vision: req.vision,
            tools: req.tools,
        };
        for provider in candidates {
            match provider.stream_chat(request.clone()).await {
                Ok(stream) => return Ok(stream),
                Err(err) if err.is_fallback_eligible() => {
                    tracing::warn!(provider = %provider.descriptor().id, %err, "falling back");
                    last_error = err;
                }
                Err(err) => return Err(err),
            }
        }
        Err(last_error)
    }
}

/// The router in place of a single provider.
#[derive(Debug)]
pub struct RoutedProvider {
    router: LlmRouter,
    descriptor: ProviderDescriptor,
}

impl RoutedProvider {
    /// Wraps `router`; can what any of its providers can.
    #[must_use]
    pub fn new(router: LlmRouter) -> Self {
        let any = |f: fn(&ProviderDescriptor) -> bool| {
            router
                .candidates(Requirements::default())
                .iter()
                .any(|p| f(p.descriptor()))
        };
        let descriptor = ProviderDescriptor {
            id: "router".into(),
            locality: if any(|d| d.locality == Locality::Remote) {
                Locality::Remote
            } else {
                Locality::Local
            },
            vision: any(|d| d.vision),
            tools: any(|d| d.tools),
        };
        Self { router, descriptor }
    }
}

#[async_trait]
impl LlmProvider for RoutedProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError> {
        self.router.stream_chat(request).await
    }
}

/// Deterministic provider that replays fixed chunks; for tests and offline
/// development of the conversation pipeline.
#[derive(Debug)]
pub struct ScriptedProvider {
    descriptor: ProviderDescriptor,
    script: Vec<LlmChunk>,
    available: bool,
}

impl ScriptedProvider {
    /// Creates a scripted provider.
    #[must_use]
    pub const fn new(descriptor: ProviderDescriptor, script: Vec<LlmChunk>) -> Self {
        Self {
            descriptor,
            script,
            available: true,
        }
    }

    /// Simulates an offline backend.
    #[must_use]
    pub fn unavailable(mut self) -> Self {
        self.available = false;
        self
    }
}

#[async_trait]
impl LlmProvider for ScriptedProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    async fn stream_chat(&self, _request: ChatRequest) -> Result<LlmStream, LlmError> {
        if !self.available {
            return Err(LlmError::Unavailable {
                provider: self.descriptor.id.clone(),
                reason: "scripted offline".into(),
            });
        }
        let items: Vec<Result<LlmChunk, LlmError>> = self.script.iter().cloned().map(Ok).collect();
        Ok(Box::pin(futures_util::stream::iter(items)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;

    fn provider(id: &str, locality: Locality, vision: bool) -> ScriptedProvider {
        ScriptedProvider::new(
            ProviderDescriptor {
                id: id.into(),
                locality,
                vision,
                tools: true,
            },
            vec![LlmChunk::TextDelta { text: id.into() }],
        )
    }

    fn request(image: bool) -> ChatRequest {
        let mut msg = ChatMessage::text(Role::User, "was ist das?");
        if image {
            msg.content.push(ContentPart::Image {
                mime: "image/jpeg".into(),
                data: vec![0xff, 0xd8],
            });
        }
        ChatRequest {
            messages: vec![msg],
            tools: vec![],
            temperature: 0.7,
            max_tokens: 256,
        }
    }

    async fn first_text(router: &LlmRouter, req: ChatRequest) -> String {
        let mut stream = router.stream_chat(req).await.expect("stream");
        match stream.next().await {
            Some(Ok(LlmChunk::TextDelta { text })) => text,
            other => panic!("unexpected chunk {other:?}"),
        }
    }

    #[tokio::test]
    async fn prefers_local_and_falls_back() {
        let mut router = LlmRouter::new(RoutingPolicy::PreferLocal);
        router.register(Arc::new(provider("remote", Locality::Remote, true)));
        router.register(Arc::new(
            provider("local", Locality::Local, false).unavailable(),
        ));
        assert_eq!(first_text(&router, request(false)).await, "remote");
    }

    #[tokio::test]
    async fn vision_requires_capable_provider() {
        let mut router = LlmRouter::new(RoutingPolicy::LocalOnly);
        router.register(Arc::new(provider("local", Locality::Local, false)));
        router.register(Arc::new(provider("remote", Locality::Remote, true)));
        let err = router
            .stream_chat(request(true))
            .await
            .err()
            .expect("must fail");
        assert!(matches!(
            err,
            LlmError::NoSuitableProvider { vision: true, .. }
        ));
        assert_eq!(first_text(&router, request(false)).await, "local");
    }
}

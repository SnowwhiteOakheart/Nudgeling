//! LLM abstraction and routing.
//!
//! Providers stream [`LlmChunk`]s so the daemon can chunk sentences for TTS
//! while the model is still generating. Concrete HTTP providers
//! (`llama-server` OpenAI-compatible endpoint, Gemini, Anthropic) live
//! behind this trait; the daemon only ever talks to [`LlmRouter`].

use std::collections::HashMap;
use std::fmt::Debug;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_core::Stream;
use futures_util::StreamExt;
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
    /// Goes back to the provider unchanged (Gemini signs its calls).
    #[serde(default)]
    pub signature: Option<String>,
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

    /// The text parts, one after the other.
    #[must_use]
    pub fn plain_text(&self) -> String {
        self.content
            .iter()
            .filter_map(|p| match p {
                ContentPart::Text { text } => Some(text.as_str()),
                ContentPart::Image { .. } => None,
            })
            .collect()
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
        /// See [`ToolCallRequest::signature`].
        #[serde(default)]
        signature: Option<String>,
    },
    /// End of response.
    Done {
        /// Prompt tokens used (if reported).
        prompt_tokens: Option<u32>,
        /// Completion tokens used (if reported).
        completion_tokens: Option<u32>,
        /// The end is missing: the limit was reached.
        #[serde(default)]
        is_cut: bool,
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
    /// What answered fastest lately.
    Fastest,
    /// What costs least; the model on this machine costs nothing.
    Cheapest,
}

/// Price in thousandths of a dollar per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Price {
    /// Prompt tokens.
    pub input: u32,
    /// Tokens of the answer.
    pub output: u32,
}

impl Price {
    /// Weight of a usual turn: a long prompt, a short answer.
    const fn of_a_turn(self) -> u64 {
        self.input as u64 * 20 + self.output as u64
    }
}

#[derive(Debug, Clone)]
struct Registered {
    provider: Arc<dyn LlmProvider>,
    price: Option<Price>,
}

impl Registered {
    fn is_local(&self) -> bool {
        self.provider.descriptor().locality == Locality::Local
    }

    fn cost(&self) -> u64 {
        if self.is_local() {
            0
        } else {
            self.price.map_or(u64::MAX, Price::of_a_turn)
        }
    }
}

/// A provider that fails counts as at least this slow, or one that refuses at
/// once would be the fastest of all.
const FAILED: Duration = Duration::from_secs(10);

/// Smoothed time to the first piece of an answer, in milliseconds, by
/// provider.
type Latencies = Arc<Mutex<HashMap<String, f32>>>;

/// Selects providers by capability and policy, with automatic fallback.
#[derive(Debug, Clone, Default)]
pub struct LlmRouter {
    providers: Vec<Registered>,
    policy: RoutingPolicy,
    /// How long a provider may take for the first piece while there is
    /// another one.
    patience: Option<Duration>,
    latencies: Latencies,
}

impl LlmRouter {
    /// Creates an empty router.
    #[must_use]
    pub fn new(policy: RoutingPolicy) -> Self {
        Self {
            policy,
            ..Self::default()
        }
    }

    /// Asks the next provider if one takes longer than this to begin.
    #[must_use]
    pub const fn with_patience(mut self, patience: Duration) -> Self {
        self.patience = Some(patience);
        self
    }

    /// Registers a provider. Registration order is the tie-breaker.
    pub fn register(&mut self, provider: Arc<dyn LlmProvider>) {
        self.register_priced(provider, None);
    }

    /// Like [`Self::register`], with what it costs. Without a price a remote
    /// provider counts as the most expensive one.
    pub fn register_priced(&mut self, provider: Arc<dyn LlmProvider>, price: Option<Price>) {
        self.providers.push(Registered { provider, price });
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
            .filter(|p| p.provider.descriptor().satisfies(req))
            .filter(|p| self.policy != RoutingPolicy::LocalOnly || p.is_local())
            .collect();
        // Stable sorts keep the order of registration among equals.
        match self.policy {
            RoutingPolicy::LocalOnly | RoutingPolicy::PreferLocal => {
                list.sort_by_key(|p| !p.is_local());
            }
            RoutingPolicy::PreferRemote => list.sort_by_key(|p| p.is_local()),
            RoutingPolicy::Cheapest => list.sort_by_key(|p| p.cost()),
            RoutingPolicy::Fastest => {
                let known = self.latencies();
                // Unknown ones go first, to get to know them.
                let latency = |p: &Registered| {
                    let id = &p.provider.descriptor().id;
                    known.get(id).copied().unwrap_or(0.0)
                };
                list.sort_by(|a, b| latency(a).total_cmp(&latency(b)));
            }
        }
        list.into_iter().map(|p| Arc::clone(&p.provider)).collect()
    }

    fn latencies(&self) -> MutexGuard<'_, HashMap<String, f32>> {
        self.latencies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Remembers how long `id` took. The others slowly get another chance.
    fn took(&self, id: &str, time: Duration) {
        let ms = time.as_secs_f32() * 1000.0;
        let mut known = self.latencies();
        for (other, latency) in known.iter_mut() {
            if other != id {
                *latency *= 0.97;
            }
        }
        known
            .entry(id.to_owned())
            .and_modify(|latency| *latency += (ms - *latency) * 0.3)
            .or_insert(ms);
    }

    /// Asks `provider` and waits for the first piece of its answer.
    async fn begin(
        provider: &dyn LlmProvider,
        request: ChatRequest,
    ) -> Result<LlmStream, LlmError> {
        let mut stream = provider.stream_chat(request).await?;
        match stream.next().await {
            // Nothing was said yet, so another one can still answer.
            Some(Err(err)) => Err(LlmError::Unavailable {
                provider: provider.descriptor().id.clone(),
                reason: err.to_string(),
            }),
            Some(Ok(first)) => {
                let first = futures_util::stream::iter([Ok(first)]);
                Ok(Box::pin(first.chain(stream)))
            }
            None => Ok(stream),
        }
    }

    /// Streams from the first provider that begins to answer.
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
        let last = candidates.len().saturating_sub(1);
        for (i, provider) in candidates.iter().enumerate() {
            let id = &provider.descriptor().id;
            let started = Instant::now();
            let answer = Self::begin(provider.as_ref(), request.clone());
            let answer = match self.patience.filter(|_| i < last) {
                Some(patience) => {
                    let slow = |_| LlmError::Unavailable {
                        provider: id.clone(),
                        reason: "took too long to begin".into(),
                    };
                    tokio::time::timeout(patience, answer)
                        .await
                        .unwrap_or_else(|elapsed| Err(slow(elapsed)))
                }
                None => answer.await,
            };
            let time = started.elapsed();
            self.took(
                id,
                if answer.is_ok() {
                    time
                } else {
                    time.max(FAILED)
                },
            );
            match answer {
                Ok(stream) => {
                    tracing::debug!(provider = %id, "answers");
                    return Ok(stream);
                }
                Err(err) if err.is_fallback_eligible() => {
                    tracing::warn!(provider = %id, %err, "falling back");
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

    /// Takes its time before it answers.
    #[derive(Debug)]
    struct Slow(ScriptedProvider, Duration);

    #[async_trait]
    impl LlmProvider for Slow {
        fn descriptor(&self) -> &ProviderDescriptor {
            self.0.descriptor()
        }

        async fn stream_chat(&self, request: ChatRequest) -> Result<LlmStream, LlmError> {
            tokio::time::sleep(self.1).await;
            self.0.stream_chat(request).await
        }
    }

    fn slow(id: &str, ms: u64) -> Arc<Slow> {
        let scripted = provider(id, Locality::Remote, false);
        Arc::new(Slow(scripted, Duration::from_millis(ms)))
    }

    #[tokio::test]
    async fn does_not_wait_forever_while_there_is_another() {
        let mut router =
            LlmRouter::new(RoutingPolicy::PreferLocal).with_patience(Duration::from_millis(30));
        router.register(slow("stuck", 60_000));
        router.register(slow("other", 60));
        assert_eq!(first_text(&router, request(false)).await, "other");
    }

    #[tokio::test]
    async fn fastest_learns_from_what_it_measured() {
        let mut router = LlmRouter::new(RoutingPolicy::Fastest);
        router.register(slow("slow", 60));
        router.register(slow("fast", 1));
        assert_eq!(first_text(&router, request(false)).await, "slow");
        assert_eq!(first_text(&router, request(false)).await, "fast");
        assert_eq!(first_text(&router, request(false)).await, "fast");
    }

    #[tokio::test]
    async fn failing_at_once_is_not_fast() {
        let mut router = LlmRouter::new(RoutingPolicy::Fastest);
        let broken = provider("broken", Locality::Remote, false).unavailable();
        router.register(Arc::new(broken));
        router.register(slow("works", 20));
        assert_eq!(first_text(&router, request(false)).await, "works");
        let next = router.candidates(Requirements::default());
        assert_eq!(next[0].descriptor().id, "works");
    }

    #[test]
    fn cheapest_goes_by_price() {
        let price = |input, output| Some(Price { input, output });
        let mut router = LlmRouter::new(RoutingPolicy::Cheapest);
        let remote = |id| Arc::new(provider(id, Locality::Remote, false));
        router.register(remote("unknown"));
        router.register_priced(remote("dear"), price(4000, 20_000));
        router.register_priced(remote("cheap"), price(100, 500));
        router.register(Arc::new(provider("local", Locality::Local, false)));
        let order: Vec<String> = router
            .candidates(Requirements::default())
            .iter()
            .map(|p| p.descriptor().id.clone())
            .collect();
        assert_eq!(order, ["local", "cheap", "dear", "unknown"]);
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

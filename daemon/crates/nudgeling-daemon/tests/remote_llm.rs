//! The remote language model steps in when the local one does not answer.
//! The "third party" is a small server inside the test.

use std::sync::Arc;

use futures_util::StreamExt;
use nudgeling_brain::anthropic::AnthropicProvider;
use nudgeling_brain::gemini::GeminiProvider;
use nudgeling_brain::llm::{
    ChatMessage, ChatRequest, ContentPart, LlmChunk, LlmProvider, LlmRouter, Role, RoutedProvider,
    RoutingPolicy,
};
use nudgeling_brain::openai::OpenAiCompatibleProvider;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Answers one request with "Hallo" and returns what it was sent.
async fn third_party() -> (String, tokio::task::JoinHandle<String>) {
    answering("data: {\"choices\":[{\"delta\":{\"content\":\"Hallo\"}}]}\n\ndata: [DONE]\n\n").await
}

/// Answers one request with `body` and returns what it was sent.
async fn answering(body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}/v1", listener.local_addr().expect("addr"));
    let served = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut request = Vec::new();
        let mut buffer = [0_u8; 4096];
        while !request.ends_with(b"}") {
            let n = socket.read(&mut buffer).await.expect("read");
            assert_ne!(n, 0, "closed early");
            request.extend_from_slice(&buffer[..n]);
        }

        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n";
        let answer = format!("{head}content-length: {}\r\n\r\n{body}", body.len());
        socket.write_all(answer.as_bytes()).await.expect("write");
        String::from_utf8(request).expect("utf8")
    });
    (url, served)
}

/// A local model whose server is gone.
async fn gone() -> Arc<dyn LlmProvider> {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    drop(listener);
    Arc::new(OpenAiCompatibleProvider::llama_server(url, true).expect("local"))
}

fn request() -> ChatRequest {
    ChatRequest {
        messages: vec![ChatMessage::text(Role::User, "Hi")],
        tools: vec![],
        temperature: 0.5,
        max_tokens: 16,
    }
}

async fn routed(policy: RoutingPolicy, url: &str) -> RoutedProvider {
    let mut router = LlmRouter::new(policy);
    router.register(gone().await);
    router.register(Arc::new(
        OpenAiCompatibleProvider::remote("remote", url, "big-model", Some("test-key".into()))
            .expect("remote"),
    ));
    RoutedProvider::new(router)
}

#[tokio::test]
async fn remote_answers_when_the_local_server_is_gone() {
    let (url, served) = third_party().await;
    let provider = routed(RoutingPolicy::PreferLocal, &url).await;
    let mut stream = provider.stream_chat(request()).await.expect("stream");
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        if let LlmChunk::TextDelta { text: delta } = chunk.expect("chunk") {
            text.push_str(&delta);
        }
    }
    assert_eq!(text, "Hallo");
    let sent = served.await.expect("served");
    assert!(sent.starts_with("POST /v1/chat/completions "), "{sent}");
    assert!(sent.contains("Bearer test-key"));
    assert!(sent.contains("big-model"));
}

async fn text_of(provider: &dyn LlmProvider) -> String {
    let mut stream = provider.stream_chat(request()).await.expect("stream");
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        if let LlmChunk::TextDelta { text: delta } = chunk.expect("chunk") {
            text.push_str(&delta);
        }
    }
    text
}

#[tokio::test]
async fn talks_to_anthropic_and_gemini_in_their_own_way() {
    let (url, served) = answering(
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hallo\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n",
    )
    .await;
    let provider = AnthropicProvider::new("a", &url, "m", None, Some("test-key".into()));
    assert_eq!(text_of(&provider.expect("new")).await, "Hallo");
    let sent = served.await.expect("served");
    assert!(sent.starts_with("POST /v1/messages "), "{sent}");
    assert!(sent.contains("x-api-key: test-key"));
    assert!(sent.contains("anthropic-version: "));

    let (url, served) = answering(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Hallo\"}]},\"finishReason\":\"STOP\"}]}\n\n",
    )
    .await;
    let provider = GeminiProvider::new("g", &url, "m", None, Some("test-key".into()));
    assert_eq!(text_of(&provider.expect("new")).await, "Hallo");
    let sent = served.await.expect("served");
    let path = "POST /v1/models/m:streamGenerateContent?alt=sse ";
    assert!(sent.starts_with(path), "{sent}");
    assert!(sent.contains("x-goog-api-key: test-key"));
}

#[tokio::test]
async fn pictures_and_local_only_never_reach_the_remote() {
    let (url, served) = third_party().await;
    let mut with_picture = request();
    with_picture.messages[0].content.push(ContentPart::Image {
        mime: "image/jpeg".into(),
        data: vec![1],
    });
    let prefer_remote = routed(RoutingPolicy::PreferRemote, &url).await;
    assert!(prefer_remote.stream_chat(with_picture).await.is_err());
    let local_only = routed(RoutingPolicy::LocalOnly, &url).await;
    assert!(local_only.stream_chat(request()).await.is_err());
    assert!(!served.is_finished(), "nobody connected");
    served.abort();
}

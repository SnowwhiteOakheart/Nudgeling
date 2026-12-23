//! Finds memories by meaning: gives every memory a vector in the background
//! and the words of the user one before each turn. Without the embedding
//! server recall goes by words alone.

use std::sync::Arc;
use std::time::Duration;

use nudgeling_brain::embedding::EmbeddingClient;
use nudgeling_brain::llm::LlmError;
use nudgeling_brain::memory::{Likeness, MemoryStore};

/// The user is waiting for the answer.
const PATIENCE: Duration = Duration::from_millis(250);
/// How often new memories get their vector.
const PAUSE: Duration = Duration::from_secs(20);
const AT_ONCE: usize = 32;

/// Embedding model and what counts as related.
#[derive(Debug, Clone)]
pub struct Associations {
    client: EmbeddingClient,
    at_least: f32,
}

impl Associations {
    /// `at_least`: cosine similarity from which on a memory is related.
    #[must_use]
    pub const fn new(client: EmbeddingClient, at_least: f32) -> Self {
        Self { client, at_least }
    }

    /// What to look for; `None` if the model does not answer in time.
    pub async fn of(&self, text: &str) -> Option<Likeness> {
        match self.client.embed_query(text, PATIENCE).await {
            Ok(vector) => Some(Likeness {
                vector,
                at_least: self.at_least,
            }),
            Err(err) => {
                tracing::debug!(%err, "recall by words only");
                None
            }
        }
    }

    /// Keeps the vectors in `memory` up to date until it is dropped.
    pub async fn keep_up(self, memory: Arc<dyn MemoryStore>, model: String) {
        let store = Arc::clone(&memory);
        let prepared = tokio::task::spawn_blocking(move || store.use_embeddings_of(&model)).await;
        if !matches!(prepared, Ok(Ok(()))) {
            tracing::warn!(?prepared, "no recall by meaning");
            return;
        }
        loop {
            match self.catch_up(&memory).await {
                Ok(0) => {}
                Ok(done) => tracing::debug!(done, "memories embedded"),
                Err(err) => tracing::warn!("cannot embed memories: {err:#}"),
            }
            tokio::time::sleep(PAUSE).await;
        }
    }

    /// Gives every memory without a vector one. Returns how many.
    ///
    /// # Errors
    /// Server or storage failures.
    pub async fn catch_up(&self, memory: &Arc<dyn MemoryStore>) -> anyhow::Result<usize> {
        let mut done = 0;
        loop {
            let store = Arc::clone(memory);
            let open = tokio::task::spawn_blocking(move || store.unembedded(AT_ONCE)).await??;
            if open.is_empty() {
                return Ok(done);
            }
            let mut vectors = Vec::with_capacity(open.len());
            for (id, text) in open {
                let vector = match self.client.embed(&text).await {
                    Ok(vector) => vector,
                    // Never related to anything, and not tried again.
                    Err(LlmError::Protocol(_)) => Vec::new(),
                    Err(err) => return Err(err.into()),
                };
                vectors.push((id, vector));
            }
            done += vectors.len();
            let store = Arc::clone(memory);
            tokio::task::spawn_blocking(move || {
                vectors
                    .iter()
                    .try_for_each(|(id, vector)| store.set_embedding(*id, vector))
            })
            .await??;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::memory::{MemoryKind, MemoryQuery, NewMemory, SqliteMemoryStore};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    /// A "model" that knows two topics: dogs and everything else.
    async fn model() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = Vec::new();
                let mut buffer = [0_u8; 4096];
                while !request.ends_with(b"}") {
                    let n = socket.read(&mut buffer).await.expect("read");
                    request.extend_from_slice(&buffer[..n]);
                }
                let text = String::from_utf8_lossy(&request);
                let is_dog = text.contains("Hund") || text.contains("Vierbeiner");
                let vector = if is_dog { "[2.0,0.0]" } else { "[0.0,2.0]" };
                let body = format!("{{\"data\":[{{\"embedding\":{vector}}}]}}");
                let head = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-type: application/json";
                let answer = format!("{head}\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                socket.write_all(answer.as_bytes()).await.expect("write");
            }
        });
        url
    }

    #[tokio::test]
    async fn finds_the_dog_without_the_word() {
        let store = SqliteMemoryStore::open_in_memory().expect("open");
        let memory: Arc<dyn MemoryStore> = Arc::new(store);
        for content in ["Hat einen Hund namens Bruno", "Trinkt gern Kaffee"] {
            let new = NewMemory {
                kind: MemoryKind::Fact,
                content: content.into(),
                importance: 0.5,
                tags: vec![],
            };
            memory.remember(&new).expect("remember");
        }
        let client = EmbeddingClient::new(&model().await, "").expect("client");
        let associations = Associations::new(client, 0.5);
        assert_eq!(associations.catch_up(&memory).await.expect("embed"), 2);
        assert_eq!(associations.catch_up(&memory).await.expect("embed"), 0);

        let text = "Ich muss mit dem Vierbeiner raus";
        let like = associations.of(text).await;
        assert!(like.is_some());
        let query = MemoryQuery {
            text: Some(text.into()),
            like,
            ..MemoryQuery::default()
        };
        let found = memory.recall(&query).expect("recall");
        assert_eq!(found.len(), 1);
        assert!(found[0].content.contains("Bruno"));
    }

    #[tokio::test]
    async fn goes_on_without_the_server() {
        let client = EmbeddingClient::new("http://127.0.0.1:1", "").expect("client");
        assert!(Associations::new(client, 0.5).of("Hallo").await.is_none());
    }
}

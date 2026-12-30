//! Understands sentences by their meaning, if there is an embedding model:
//! "mir fällt die Decke auf den Kopf" is close to "mir ist langweilig" without
//! a word in common. Only asked if the comparison of words
//! ([`nudgeling_brain::companion::hearing`]) finds nothing.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use nudgeling_brain::companion::hearing;
use nudgeling_brain::embedding::EmbeddingClient;
use nudgeling_protocol::Language;

/// The user is waiting for the answer.
const PATIENCE: Duration = Duration::from_millis(600);
/// So much closer to one meaning than to every other one.
const MARGIN: f32 = 0.03;
/// Less than that is not alike for any model.
const LEAST: f32 = 0.5;
/// The server may still be starting.
const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_secs(3);

/// Sentences about the world, which mean nothing to the figure. Whatever is
/// closer to one of them is none of its business.
#[rustfmt::skip]
const OTHERS: &[&str] = &[
    "Was hältst du von Rom?", "Wie funktioniert ein Motor?", "Ich habe heute ein Buch gekauft",
    "Der Zug fährt um acht ab", "Mein Chef war gemein zu mir", "Was kostet ein neues Fahrrad?",
    "Wo ist mein Handy?", "Kannst du mir die Quantenphysik erklären?", "Schreib mir ein Gedicht über den Herbst",
    "Meine Schwester kommt am Samstag", "Der Monitor flackert", "Welchen Film soll ich schauen?",
    "What do you think of Rome?", "How does an engine work?", "I bought a book today",
    "The train leaves at eight", "My boss was mean to me", "How much is a new bicycle?", "Where is my phone?",
    "Write me a poem about autumn", "My sister is coming on Saturday", "Which film should I watch?",
];

#[derive(Debug)]
struct Known {
    /// `None`: means nothing to the figure.
    meaning: Option<&'static str>,
    /// Of length 1.
    vector: Vec<f32>,
}

/// Compares sentences by meaning. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Gist {
    client: EmbeddingClient,
    known: Arc<OnceLock<Vec<Known>>>,
}

fn unit(mut vector: Vec<f32>) -> Option<Vec<f32>> {
    let length = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_normal() {
        return None;
    }
    vector.iter_mut().for_each(|x| *x /= length);
    Some(vector)
}

fn likeness(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

impl Gist {
    /// It understands nothing before [`Self::learn`] is done.
    #[must_use]
    pub fn new(client: EmbeddingClient) -> Self {
        Self {
            client,
            known: Arc::default(),
        }
    }

    /// Gives every example its place, German and English. Takes a while.
    pub async fn learn(self) {
        for _ in 0..TRIES {
            match self.places().await {
                Ok(known) => {
                    tracing::info!(count = known.len(), "sentences are understood by meaning");
                    let _ = self.known.set(known);
                    return;
                }
                Err(err) => tracing::debug!(%err, "the embedding model does not answer yet"),
            }
            tokio::time::sleep(PAUSE).await;
        }
        tracing::warn!("sentences are understood by their words only");
    }

    async fn places(&self) -> Result<Vec<Known>, nudgeling_brain::llm::LlmError> {
        let examples = [Language::De, Language::En]
            .into_iter()
            .flat_map(hearing::all_examples)
            .map(|(meaning, example)| (Some(meaning), example));
        let mut known = Vec::new();
        for (meaning, text) in examples.chain(OTHERS.iter().map(|text| (None, *text))) {
            if let Some(vector) = unit(self.client.embed(text).await?) {
                known.push(Known { meaning, vector });
            }
        }
        Ok(known)
    }

    /// What `text` means, one of the keys in the example files; `None` if that
    /// is not clear or the model does not answer in time.
    pub async fn meaning(&self, text: &str) -> Option<&'static str> {
        let known = self.known.get()?;
        let vector = tokio::time::timeout(PATIENCE, self.client.embed(text)).await;
        let vector = unit(vector.ok()?.ok()?)?;
        let near = |known: &Known| likeness(&known.vector, &vector);
        let best = known.iter().max_by(|a, b| near(a).total_cmp(&near(b)))?;
        let next = known
            .iter()
            .filter(|other| other.meaning != best.meaning)
            .map(near)
            .fold(0.0, f32::max);
        let score = near(best);
        best.meaning
            .filter(|_| score >= LEAST && score - next >= MARGIN)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    /// A "model" that knows boredom, jokes and everything else.
    pub(crate) async fn model() -> String {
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
                let text = String::from_utf8_lossy(&request).to_lowercase();
                let holds = |any: &[&str]| any.iter().any(|w| text.contains(w));
                let vector = if holds(&["langweil", "bored", "decke auf den kopf"]) {
                    "[2.0,0.0,0.0]"
                } else if holds(&["witz", "joke", "zum lachen"]) {
                    "[0.0,2.0,0.0]"
                } else {
                    "[0.0,0.0,2.0]"
                };
                let body = format!("{{\"data\":[{{\"embedding\":{vector}}}]}}");
                let head = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-type: application/json";
                let answer = format!("{head}\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                socket.write_all(answer.as_bytes()).await.expect("write");
            }
        });
        url
    }

    #[tokio::test]
    async fn understands_without_a_word_in_common() {
        let gist = Gist::new(EmbeddingClient::new(&model().await, "").expect("client"));
        let text = "Mir fällt die Decke auf den Kopf";
        assert_eq!(gist.meaning(text).await, None, "nothing learned yet");
        gist.clone().learn().await;
        assert_eq!(gist.meaning(text).await, Some("user_bored"));
        // As close to many meanings as to something else.
        assert_eq!(gist.meaning("Was hältst du von Rom?").await, None);
    }
}

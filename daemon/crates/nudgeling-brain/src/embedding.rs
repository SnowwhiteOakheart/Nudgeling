//! Vectors for the meaning of a text, from a server with the OpenAI-style
//! `/v1/embeddings` endpoint (`llama-server --embedding`).

use std::time::Duration;

use serde_json::{Value, json};

use crate::http;
use crate::llm::LlmError;

/// Client for an embedding model on this machine.
#[derive(Debug, Clone)]
pub struct EmbeddingClient {
    endpoint: String,
    query_prefix: String,
    http: reqwest::Client,
}

impl EmbeddingClient {
    /// `query_prefix` goes in front of questions, not of what is stored; some
    /// models want to be told what they are looking for.
    ///
    /// # Errors
    /// [`LlmError::Protocol`] if the HTTP client cannot be built.
    pub fn new(base_url: &str, query_prefix: impl Into<String>) -> Result<Self, LlmError> {
        Ok(Self {
            endpoint: format!("{}/v1/embeddings", base_url.trim_end_matches('/')),
            query_prefix: query_prefix.into(),
            http: http::client(base_url)?,
        })
    }

    /// Vector of something to store.
    ///
    /// # Errors
    /// Server gone, slower than 10 s or an answer without a vector.
    pub async fn embed(&self, text: &str) -> Result<Vec<f32>, LlmError> {
        self.ask(text, Duration::from_secs(10)).await
    }

    /// Vector of a question.
    ///
    /// # Errors
    /// Like [`Self::embed`], but after `patience`: the user is waiting.
    pub async fn embed_query(&self, text: &str, patience: Duration) -> Result<Vec<f32>, LlmError> {
        let text = format!("{}{text}", self.query_prefix);
        self.ask(&text, patience).await
    }

    async fn ask(&self, text: &str, patience: Duration) -> Result<Vec<f32>, LlmError> {
        let unavailable = |e: reqwest::Error| LlmError::Unavailable {
            provider: "embedding".into(),
            reason: e.to_string(),
        };
        let request = self.http.post(&self.endpoint).timeout(patience);
        let answer: Value = request
            .json(&json!({"input": text, "model": "local"}))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(unavailable)?
            .json()
            .await
            .map_err(unavailable)?;
        unit_vector(&answer).ok_or_else(|| LlmError::Protocol("no vector in the answer".into()))
    }
}

fn unit_vector(answer: &Value) -> Option<Vec<f32>> {
    let values = answer.pointer("/data/0/embedding")?.as_array()?;
    #[expect(clippy::cast_possible_truncation)]
    let vector: Vec<f32> = values
        .iter()
        .map(|v| v.as_f64().map(|v| v as f32))
        .collect::<Option<_>>()?;
    let length = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    (length.is_finite() && length > 0.0).then(|| vector.iter().map(|v| v / length).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_get_length_one() {
        let answer = json!({"data": [{"embedding": [3.0, 4.0]}]});
        assert_eq!(unit_vector(&answer), Some(vec![0.6, 0.8]));
        for bad in [
            json!({"data": []}),
            json!({"data": [{"embedding": [0.0, 0.0]}]}),
            json!({"data": [{"embedding": ["a"]}]}),
        ] {
            assert_eq!(unit_vector(&bad), None, "{bad}");
        }
    }
}

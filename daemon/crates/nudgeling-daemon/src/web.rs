//! Asks a service on the internet a question and reads its answer as JSON.

use std::time::Duration;

use futures_util::StreamExt as _;
use serde::de::DeserializeOwned;
use thiserror::Error;

/// The user waits for the answer.
const PATIENCE: Duration = Duration::from_secs(8);
/// An answer has some kB.
const MOST_BYTES: usize = 64 * 1024;
/// Some services want a name. It says nothing about the user.
const WHO: &str = concat!("Nudgeling/", env!("CARGO_PKG_VERSION"));

/// Why there is no answer. Never contains the question.
#[derive(Debug, Error)]
pub enum WebError {
    /// Server or connection.
    #[error("no answer: {0}")]
    Download(reqwest::Error),
    /// Not what was asked for.
    #[error("the service sent something else")]
    Unexpected,
}

impl From<reqwest::Error> for WebError {
    fn from(err: reqwest::Error) -> Self {
        Self::Download(err.without_url())
    }
}

/// Follows no redirects and reads no endless answers.
///
/// # Errors
/// [`WebError`].
pub async fn ask<T: DeserializeOwned>(
    service: &str,
    question: &[(&str, &str)],
) -> Result<T, WebError> {
    let url =
        reqwest::Url::parse_with_params(service, question).map_err(|_| WebError::Unexpected)?;
    let client = reqwest::Client::builder()
        .user_agent(WHO)
        .timeout(PATIENCE)
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let response = client.get(url).send().await?.error_for_status()?;
    if !response.status().is_success() {
        return Err(WebError::Unexpected);
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk?);
        if bytes.len() > MOST_BYTES {
            return Err(WebError::Unexpected);
        }
    }
    serde_json::from_slice(&bytes).map_err(|_| WebError::Unexpected)
}

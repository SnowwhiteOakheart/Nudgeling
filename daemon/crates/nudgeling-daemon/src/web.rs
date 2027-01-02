//! Asks a service on the internet a question and reads its answer.

use std::time::Duration;

use futures_util::StreamExt as _;
use nudgeling_protocol::{SearchProblem, Secret, WebPage};
use reqwest::header::{ACCEPT, HeaderValue, USER_AGENT};
use serde::de::DeserializeOwned;
use serde_json::Value;
use thiserror::Error;

/// The user waits for the answer.
const PATIENCE: Duration = Duration::from_secs(8);
/// An answer has some kB.
const MOST_BYTES: usize = 64 * 1024;
/// Some services want a name. It says nothing about the user.
const WHO: &str = concat!("Nudgeling/", env!("CARGO_PKG_VERSION"));

/// Longest title that is shown.
const LONGEST_TITLE: usize = 120;

/// Something that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// For the model.
    pub text: String,
    /// Where it stands, if the user can open that.
    pub page: Option<WebPage>,
}

/// What a search was for and what came of it, for the user to see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Looked {
    /// The words that went out.
    pub query: String,
    /// Best first.
    pub pages: Vec<WebPage>,
    /// Why only the Wikipedia was asked in the end.
    pub problem: Option<SearchProblem>,
}

impl WebError {
    /// Number of the answer, if the server refused.
    #[must_use]
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Download(err) => err.status().map(|status| status.as_u16()),
            Self::Unexpected => None,
        }
    }
}

/// The page at `url`, if it is an ordinary website.
#[must_use]
pub fn page(title: &str, url: &str) -> Option<WebPage> {
    let url = reqwest::Url::parse(url.trim()).ok()?;
    // Nothing that turns the line around or breaks it.
    let is_shown = |c: &char| {
        !c.is_control()
            && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let page = WebPage {
        title: title.chars().filter(is_shown).take(LONGEST_TITLE).collect(),
        url: url.into(),
    };
    page.host().is_some().then_some(page)
}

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

/// The answer as JSON. Follows no redirects and reads no endless answers.
///
/// # Errors
/// [`WebError`].
pub async fn ask<T: DeserializeOwned>(
    service: &str,
    question: &[(&str, &str)],
) -> Result<T, WebError> {
    ask_for(service, question, WHO, MOST_BYTES).await
}

/// As [`ask`], for a service that wants to know more of `who` asks and sends up
/// to `most` bytes.
///
/// # Errors
/// [`WebError`].
pub async fn ask_for<T: DeserializeOwned>(
    service: &str,
    question: &[(&str, &str)],
    who: &str,
    most: usize,
) -> Result<T, WebError> {
    let url =
        reqwest::Url::parse_with_params(service, question).map_err(|_| WebError::Unexpected)?;
    let bytes = read(client()?.get(url).header(USER_AGENT, who), most).await?;
    serde_json::from_slice(&bytes).map_err(|_| WebError::Unexpected)
}

/// Asks with JSON and gives back the text of the answer, up to `most` bytes.
/// The service gets the user's `key`, if there is one.
///
/// # Errors
/// [`WebError`].
pub async fn post(
    service: &str,
    question: &Value,
    key: Option<&Secret>,
    most: usize,
) -> Result<String, WebError> {
    let mut request = client()?
        .post(service)
        .header(ACCEPT, "application/json, text/event-stream")
        .json(question);
    if let Some(key) = key {
        let mut key = HeaderValue::from_str(&key.0).map_err(|_| WebError::Unexpected)?;
        // Not in any log.
        key.set_sensitive(true);
        request = request.header("x-api-key", key);
    }
    let bytes = read(request, most).await?;
    String::from_utf8(bytes).map_err(|_| WebError::Unexpected)
}

fn client() -> Result<reqwest::Client, WebError> {
    let client = reqwest::Client::builder()
        .user_agent(WHO)
        .timeout(PATIENCE)
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    Ok(client)
}

async fn read(request: reqwest::RequestBuilder, most: usize) -> Result<Vec<u8>, WebError> {
    let response = request.send().await?.error_for_status()?;
    if !response.status().is_success() {
        return Err(WebError::Unexpected);
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk?);
        if bytes.len() > most {
            return Err(WebError::Unexpected);
        }
    }
    Ok(bytes)
}

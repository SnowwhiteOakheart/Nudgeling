//! Looks something up on the internet when the user asks what the figure does
//! not know: the search of Exa first (free and without a key, but only so many
//! questions a day), the Wikipedia if that has nothing.
//!
//! Only the words to search for go out. What comes back was written by others:
//! it goes to the model as text and no other tool runs in that turn
//! (`Tool::outside`). The pages themselves are never opened; the user sees which
//! ones were found and can open them in the browser.

use nudgeling_protocol::Language;
use serde_json::{Value, json};

use crate::song_info::Library;
use crate::web::{self, Found, WebError};

/// The tool of the model for it.
pub const TOOL: &str = "web_search";
const SERVICE: &str = "https://mcp.exa.ai/mcp";
/// An answer has about 5 kB.
const MOST_BYTES: usize = 256 * 1024;
const MOST_RESULTS: usize = 4;
/// Longest passages of a result, and longest question.
const MOST_CHARS: usize = 600;
const LONGEST_QUESTION: usize = 160;
/// So many digits in one number are a phone or an account, no year or price.
const LONG_NUMBER: usize = 10;

/// Where the figure looks things up.
#[derive(Debug, Clone)]
pub struct Search {
    address: String,
    library: Library,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            address: SERVICE.into(),
            library: Library::default(),
        }
    }
}

/// Words to search for, or `None` if they are none or look like something
/// personal: an address for mails or a long number.
#[must_use]
pub fn question(words: &str) -> Option<String> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut digits = 0;
    let mut longest = 0;
    for c in words.chars() {
        // "0170 / 123-45" is one number.
        digits = match c {
            c if c.is_ascii_digit() => digits + 1,
            ' ' | '-' | '/' | '.' | '(' | ')' => digits,
            _ => 0,
        };
        longest = longest.max(digits);
    }
    let is_fine = !words.is_empty() && !words.contains('@') && longest <= LONG_NUMBER;
    is_fine.then(|| words.chars().take(LONGEST_QUESTION).collect())
}

/// Text in the answer of the service, which comes as a stream of events.
fn text_of(answer: &str) -> Option<String> {
    let line = answer
        .lines()
        .find_map(|line| line.strip_prefix("data:"))
        .unwrap_or(answer);
    let answer: Value = serde_json::from_str(line.trim()).ok()?;
    let result = answer.get("result")?;
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let text = result.pointer("/content/0/text")?.as_str()?;
    Some(text.to_owned())
}

/// Title, day and the best passages of each result.
fn results(text: &str) -> Vec<Found> {
    let one = |part: &str| {
        let (head, passages) = part.split_once("Highlights:")?;
        let field = |name: &str| head.lines().find_map(|line| line.strip_prefix(name));
        let title = field("Title:")?.trim();
        // "2026-07-19T00:00:00.000Z"
        let day: String = field("Published:")
            .unwrap_or_default()
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-')
            .collect();
        let day = if day.is_empty() {
            day
        } else {
            format!(" ({day})")
        };
        let passages: String = passages
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(MOST_CHARS)
            .collect();
        (!passages.is_empty()).then(|| Found {
            text: format!("{title}{day}: {passages}"),
            page: field("URL:").and_then(|url| web::page(title, url)),
        })
    };
    text.split("\n---\n")
        .filter_map(one)
        .take(MOST_RESULTS)
        .collect()
}

impl Search {
    /// Asks other servers, for tests.
    #[must_use]
    pub fn at(address: &str, library: Library) -> Self {
        Self {
            address: address.into(),
            library,
        }
    }

    async fn ask(&self, wanted: &str) -> Result<Vec<Found>, WebError> {
        let question = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "web_search_exa",
                "arguments": {
                    "query": wanted,
                    "objective": "Pages that answer the question, the newest first.",
                    "numResults": MOST_RESULTS
                }
            }
        });
        let answer = web::post(&self.address, &question, MOST_BYTES).await?;
        let text = text_of(&answer).ok_or(WebError::Unexpected)?;
        Ok(results(&text))
    }

    /// The first results for `wanted` (from [`question`]), best first; empty if
    /// nobody knows anything.
    ///
    /// # Errors
    /// [`WebError`], if neither service answers.
    pub async fn look_up(&self, wanted: &str, language: Language) -> Result<Vec<Found>, WebError> {
        let found = self.ask(wanted).await;
        match &found {
            Ok(results) if !results.is_empty() => return found,
            Ok(_) => {}
            Err(err) => tracing::info!(%err, "no web search, trying the Wikipedia"),
        }
        let pages = self.library.about(wanted, language).await;
        // An empty answer is one, too.
        if pages.is_err() { found } else { pages }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_personal_things_at_home() {
        assert_eq!(question("  wer ist\nAda "), Some("wer ist Ada".into()));
        assert!(question("Olympia 2028 100000 Euro").is_some());
        for bad in ["", " ", "ada@example.org", "wem gehört 0170 / 123-4567"] {
            assert_eq!(question(bad), None, "{bad}");
        }
        assert_eq!(
            question(&"ä".repeat(500)).map(|q| q.chars().count()),
            Some(160)
        );
    }

    #[test]
    fn reads_the_answer_of_the_service() {
        let text = "Title: Ada\nURL: https://example.org\nPublished: 2026-07-19T00:00:00.000Z\n\
            Author: N/A\nHighlights:\nAda wohnt\n\n in Bern.\n\n---\n\nTitle: Bo\nPublished: N/A\n\
            Highlights:\nEin Hund.\n\n---\n\nTitle: Empty\nHighlights:\n";
        assert_eq!(
            results(text),
            [
                Found {
                    text: "Ada (2026-07-19): Ada wohnt in Bern.".into(),
                    page: web::page("Ada", "https://example.org/"),
                },
                Found {
                    text: "Bo: Ein Hund.".into(),
                    page: None,
                }
            ]
        );
        assert!(results(text)[0].page.is_some());
        let turned = web::page("Ada\u{202e}\n gro", "https://example.org/ä b").expect("page");
        assert_eq!(turned.title, "Ada gro");
        assert_eq!(turned.url, "https://example.org/%C3%A4%20b");
        let answer = json!({"result": {"content": [{"type": "text", "text": "x"}]}});
        assert_eq!(text_of(&answer.to_string()).as_deref(), Some("x"));
        let event = format!("event: message\ndata: {answer}\n\n");
        assert_eq!(text_of(&event).as_deref(), Some("x"));
        let failed = json!({"result": {"isError": true, "content": [{"text": "too many"}]}});
        assert_eq!(text_of(&failed.to_string()), None);
        assert_eq!(text_of("are you a robot?"), None);
    }
}

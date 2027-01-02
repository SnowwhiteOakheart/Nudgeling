//! Looks something up on the internet when the user asks what the figure does
//! not know: the search of Exa first, the Wikipedia if that has nothing. Without
//! a key Exa is free, but only for so many questions; the user can give it a key
//! of their own, which is kept in the password store of the system.
//!
//! Only the words to search for go out. What comes back was written by others:
//! it goes to the model as text and no other tool runs in that turn
//! (`Tool::outside`). The pages themselves are never opened; the user sees which
//! ones were found and can open them in the browser.

use std::sync::Arc;

use nudgeling_protocol::{DaemonToStage, Language, SearchProblem, Secret};
use serde_json::{Value, json};
use tokio::sync::watch;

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

/// Longest key that can be one.
const LONGEST_KEY: usize = 200;

/// What the service needs to know of the user, and what it said last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Access {
    key: Option<Secret>,
    problem: Option<SearchProblem>,
}

impl Access {
    /// For the menu; without the key itself.
    #[must_use]
    pub const fn for_stage(&self) -> DaemonToStage {
        DaemonToStage::SearchAccess {
            has_key: self.key.is_some(),
            problem: self.problem,
        }
    }
}

/// What a search brought.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    /// Best first; empty if nobody knows anything.
    pub found: Vec<Found>,
    /// Why only the Wikipedia was asked in the end.
    pub problem: Option<SearchProblem>,
}

/// Why the service gave no results.
enum Refusal {
    Problem(SearchProblem),
    Other(WebError),
}

/// Where the figure looks things up. Clones share the key.
#[derive(Debug, Clone)]
pub struct Search {
    address: String,
    library: Library,
    access: Arc<watch::Sender<Access>>,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            address: SERVICE.into(),
            library: Library::default(),
            access: Arc::default(),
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

/// What a refusal with this number means. 429 with a key are only too many
/// questions at once.
const fn problem_of(status: u16, has_key: bool) -> Option<SearchProblem> {
    match (status, has_key) {
        (401 | 403, true) => Some(SearchProblem::KeyRejected),
        (402, true) => Some(SearchProblem::NoCredit),
        (402 | 429, false) => Some(SearchProblem::UsedUp),
        _ => None,
    }
}

/// The results in the answer of the service, or why there are none.
fn read(answer: &str, has_key: bool) -> Result<Vec<Found>, Refusal> {
    let unexpected = || Refusal::Other(WebError::Unexpected);
    let result = result_of(answer).ok_or_else(unexpected)?;
    let text = result.pointer("/content/0/text").and_then(Value::as_str);
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        // "web_search_exa error (401): Invalid API key. ..."
        let status = text
            .and_then(|text| text.split_once("error ("))
            .and_then(|(_, rest)| rest.split_once(')'))
            .and_then(|(status, _)| status.parse().ok());
        let problem = status.and_then(|status| problem_of(status, has_key));
        return Err(problem.map_or_else(unexpected, Refusal::Problem));
    }
    let found = results(text.ok_or_else(unexpected)?);
    // No error for the service: it explains where to get a key instead.
    let is_limited = result
        .get("_meta")
        .and_then(|meta| meta.get("ai.exa/rateLimited"))
        .and_then(Value::as_bool)
        == Some(true);
    if found.is_empty() && is_limited {
        let problem = problem_of(429, has_key);
        return Err(problem.map_or_else(unexpected, Refusal::Problem));
    }
    Ok(found)
}

/// The result in the answer, which comes as a stream of events.
fn result_of(answer: &str) -> Option<Value> {
    let line = answer
        .lines()
        .find_map(|line| line.strip_prefix("data:"))
        .unwrap_or(answer);
    let answer: Value = serde_json::from_str(line.trim()).ok()?;
    answer.get("result").cloned()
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
            access: Arc::default(),
        }
    }

    /// The key and how it stands, now and on every change.
    #[must_use]
    pub fn access(&self) -> watch::Receiver<Access> {
        self.access.subscribe()
    }

    /// The user's key.
    #[must_use]
    pub fn key(&self) -> Option<Secret> {
        self.access.borrow().key.clone()
    }

    /// Takes the user's key; `None` or an empty one: none. `false`: this is no
    /// key at all.
    pub fn set_key(&self, key: Option<Secret>) -> bool {
        let key = key.map(|key| Secret(key.0.trim().to_owned()));
        let key = key.filter(|key| !key.0.is_empty());
        let is_key = key.as_ref().is_none_or(|key| {
            key.0.len() <= LONGEST_KEY && key.0.chars().all(|c| c.is_ascii_graphic())
        });
        if is_key {
            self.access.send_replace(Access { key, problem: None });
        } else {
            self.has_problem(Some(SearchProblem::KeyRejected));
        }
        is_key
    }

    /// Shows it in the menu until a search works again.
    pub fn has_problem(&self, problem: Option<SearchProblem>) {
        self.access
            .send_if_modified(|access| std::mem::replace(&mut access.problem, problem) != problem);
    }

    async fn ask(&self, wanted: &str, key: Option<&Secret>) -> Result<Vec<Found>, Refusal> {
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
        let answer = web::post(&self.address, &question, key, MOST_BYTES).await;
        let answer = answer.map_err(|err| {
            (err.status())
                .and_then(|status| problem_of(status, key.is_some()))
                .map_or(Refusal::Other(err), Refusal::Problem)
        })?;
        read(&answer, key.is_some())
    }

    /// The first results for `wanted` (from [`question`]), and whether the
    /// service refused. A key that does not work is not the end: it asks again
    /// without one.
    ///
    /// # Errors
    /// [`WebError`], if neither service answers.
    pub async fn look_up(&self, wanted: &str, language: Language) -> Result<Answer, WebError> {
        let key = self.key();
        let mut asked = self.ask(wanted, key.as_ref()).await;
        let mut problem = None;
        if let (Some(_), Err(Refusal::Problem(with_key))) = (&key, &asked) {
            problem = Some(*with_key);
            asked = self.ask(wanted, None).await;
        }
        let failed = match asked {
            Ok(found) => {
                self.has_problem(problem);
                if !found.is_empty() {
                    return Ok(Answer { found, problem });
                }
                None
            }
            Err(Refusal::Problem(now)) => {
                // What is wrong with the key is what the user can change.
                problem = problem.or(Some(now));
                self.has_problem(problem);
                None
            }
            Err(Refusal::Other(err)) => {
                tracing::info!(%err, "no web search, trying the Wikipedia");
                Some(err)
            }
        };
        match (self.library.about(wanted, language).await, failed) {
            (Ok(found), _) => Ok(Answer { found, problem }),
            (Err(_), Some(err)) => Err(err),
            // That nothing was found is an answer, too.
            (Err(_), None) => Ok(Answer {
                found: Vec::new(),
                problem,
            }),
        }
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
        let problem = |answer: &str, has_key| match read(answer, has_key) {
            Err(Refusal::Problem(problem)) => Some(problem),
            _ => None,
        };
        let answer = json!({"result": {"content": [{"type": "text", "text": text}]}});
        assert!(read(&answer.to_string(), false).is_ok_and(|found| found.len() == 2));
        let event = format!("event: message\ndata: {answer}\n\n");
        assert!(read(&event, false).is_ok_and(|found| found.len() == 2));
        // As the service says it.
        let limited = json!({"result": {
            "_meta": {"ai.exa/rateLimited": true},
            "content": [{"type": "text", "text": "You've hit Exa's free MCP rate limit."}]
        }});
        let limited = limited.to_string();
        assert_eq!(problem(&limited, false), Some(SearchProblem::UsedUp));
        assert!(matches!(read(&limited, true), Err(Refusal::Other(_))));
        let failed = |status: u16| {
            let text = format!("web_search_exa error ({status}): no");
            json!({"result": {"isError": true, "content": [{"text": text}]}}).to_string()
        };
        assert_eq!(
            problem(&failed(401), true),
            Some(SearchProblem::KeyRejected)
        );
        assert_eq!(problem(&failed(402), true), Some(SearchProblem::NoCredit));
        assert_eq!(problem(&failed(429), false), Some(SearchProblem::UsedUp));
        for answer in [failed(500).as_str(), "are you a robot?"] {
            assert!(matches!(read(answer, true), Err(Refusal::Other(_))));
        }
    }

    #[test]
    fn takes_only_what_can_be_a_key() {
        let search = Search::default();
        let now = || search.access().borrow().for_stage();
        let access = |has_key, problem| DaemonToStage::SearchAccess { has_key, problem };
        assert!(search.set_key(Some(Secret(" not-a-real-key\n".into()))));
        assert_eq!(now(), access(true, None));
        assert!(!search.set_key(Some(Secret("two words".into()))));
        assert_eq!(now(), access(true, Some(SearchProblem::KeyRejected)));
        assert!(search.clone().set_key(Some(Secret(" ".into()))));
        assert_eq!(now(), access(false, None), "clones share it");
        assert!(!format!("{search:?}").contains("real"));
    }
}

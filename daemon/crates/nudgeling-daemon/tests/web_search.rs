//! Searching the web, from a small server inside the test.

use std::sync::{Arc, Mutex};

use nudgeling_daemon::song_info::Library;
use nudgeling_daemon::web::Found;
use nudgeling_daemon::web_search::Search;
use nudgeling_protocol::SearchProblem::{NoCredit, UsedUp};
use nudgeling_protocol::{DaemonToStage, Language, Secret};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const FOUND: &str = r#"event: message
data: {"result": {"content": [{"text": "Title: Ada\nHighlights:\nAda wohnt in Bern."}]}}
"#;

/// `question`: head and body of the request.
fn answer(question: &str) -> &'static str {
    if question.contains("/wiki") && question.contains("Bo") {
        r#"{"query": {"pages": [{"title": "Bo", "index": 1, "extract": "Bo ist ein Hund."}]}}"#
    } else if question.contains("x-api-key: old-key") {
        r#"{"result": {"isError": true, "content": [{"text": "web_search_exa error (402): no credit"}]}}"#
    } else if question.contains("Dora") && !question.contains("x-api-key") {
        LIMITED
    } else if question.contains("/wiki") {
        r#"{"batchcomplete": true}"#
    } else if question.contains("Ada") || question.contains("Dora") {
        FOUND
    } else if question.contains("Cleo") {
        r#"{"result": {"content": [{"text": "No results"}]}}"#
    } else {
        "are you a robot?"
    }
}

const LIMITED: &str =
    r#"{"result": {"_meta": {"ai.exa/rateLimited": true}, "content": [{"text": "Create a key"}]}}"#;

async fn serve() -> (Search, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = format!("http://{}", listener.local_addr().expect("addr"));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut text = String::new();
            let mut buffer = [0_u8; 4096];
            // Head and body may come one after the other.
            while !text.contains("\r\n\r\n") || (text.starts_with("POST") && !text.ends_with('}')) {
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                if read == 0 {
                    break;
                }
                text.push_str(&String::from_utf8_lossy(&buffer[..read]));
            }
            let body = answer(&text);
            log.lock().expect("log").push(text);
            let head = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length";
            let answer = format!("{head}: {}\r\n\r\n{body}", body.len());
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    let library = Library::at(&format!("{address}/wiki/{{}}"));
    (Search::at(&format!("{address}/search"), library), asked)
}

#[tokio::test]
async fn asks_the_wikipedia_only_if_the_search_has_nothing() {
    let (search, asked) = serve().await;
    let look = async |words| {
        (search.look_up(words, Language::De).await)
            .expect("answer")
            .found
    };
    let texts = |found: Vec<Found>| found.into_iter().map(|f| f.text).collect::<Vec<_>>();
    assert_eq!(
        texts(look("wo wohnt Ada").await),
        ["Ada: Ada wohnt in Bern."]
    );
    {
        let asked = asked.lock().expect("log");
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("POST /search "));
        assert!(
            asked[0].contains(r#""query":"wo wohnt Ada""#),
            "{}",
            asked[0]
        );
    }
    let found = look("wer ist Bo").await;
    let page = found[0].page.as_ref().expect("page");
    assert_eq!(page.url, "https://de.wikipedia.org/wiki/Bo");
    assert_eq!(texts(found), ["Bo: Bo ist ein Hund."]);
    assert!(look("wer ist Cleo").await.is_empty());
}

#[tokio::test]
async fn knows_why_the_search_says_no() {
    let (search, asked) = serve().await;
    let look = async |words| search.look_up(words, Language::De).await.expect("answer");
    let access = |has_key, problem| DaemonToStage::SearchAccess { has_key, problem };
    let now = || search.access().borrow().for_stage();
    let none = look("wer ist Dora").await;
    assert_eq!((none.found.len(), none.problem), (0, Some(UsedUp)));
    assert_eq!(now(), access(false, Some(UsedUp)));
    // With a key there are more.
    assert!(search.set_key(Some(Secret("new-key".into()))));
    assert_eq!(now(), access(true, None));
    let found = look("wer ist Dora").await;
    assert_eq!((found.found.len(), found.problem), (1, None));
    // One without credit does not keep it from searching as before.
    assert!(search.set_key(Some(Secret("old-key".into()))));
    let found = look("wo wohnt Ada").await;
    assert_eq!((found.found.len(), found.problem), (1, Some(NoCredit)));
    assert_eq!(now(), access(true, Some(NoCredit)));
    for asked in asked.lock().expect("log").iter() {
        let to_others = asked.contains("/wiki") && asked.contains("-key");
        assert!(!to_others, "{asked}");
    }
}

#[tokio::test]
async fn copes_without_the_internet() {
    let search = Search::at("http://127.0.0.1:1/", Library::at("http://127.0.0.1:1/{}/"));
    let err = search.look_up("wo wohnt Ada", Language::En).await;
    let text = err.expect_err("nobody there").to_string();
    assert!(!text.contains("Ada"), "{text}");
}

/// Asks the real search: `cargo test --test web_search -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn finds_something() {
    for (words, language) in [
        ("höchster Berg Österreichs", Language::De),
        ("who won the last football world cup", Language::En),
    ] {
        let found = Search::default().look_up(words, language).await;
        println!("{words}: {found:#?}");
        assert!(!found.expect("answer").found.is_empty(), "{words}");
    }
}

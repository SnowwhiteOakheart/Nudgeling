//! Looking up a song, from a small server inside the test.

use std::sync::{Arc, Mutex};

use nudgeling_daemon::song_info::{Known, Library};
use nudgeling_protocol::Language;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Knows the song only in English and the artist everywhere.
fn answer(question: &str) -> &'static str {
    if question.contains("gsrsearch=Regen+Ada") && question.contains("/en/") {
        r#"{"query": {"pages": [
            {"title": "Ada", "index": 2, "extract": "Ada is a singer."},
            {"title": "Regen (song)", "index": 1, "extract": "Regen is a song by\n Ada."}]}}"#
    } else if question.contains("gsrsearch=Ada") {
        r#"{"query": {"pages": [{"title": "Ada", "index": 1, "extract": "Ada singt."}]}}"#
    } else {
        r#"{"batchcomplete": true}"#
    }
}

async fn serve() -> (Library, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = format!("http://{}/{{}}/", listener.local_addr().expect("addr"));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0_u8; 4096];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let line = text.lines().next().unwrap_or_default().to_owned();
            let body = answer(&line);
            log.lock().expect("log").push(line);
            let head = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length";
            let answer = format!("{head}: {}\r\n\r\n{body}", body.len());
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    (Library::at(&address), asked)
}

#[tokio::test]
async fn looks_in_its_language_then_in_english_then_for_the_artist() {
    let (library, asked) = serve().await;
    let look = async |name| library.look_up(name, Language::De).await.expect("answer");
    assert_eq!(
        look("Ada – Regen feat. Bo").await,
        Some(Known::Song("Regen is a song by Ada.".into()))
    );
    assert_eq!(asked.lock().expect("log").len(), 2);
    assert_eq!(
        look("Ada – Sonne").await,
        Some(Known::Artist("Ada singt.".into()))
    );
    assert_eq!(look("Bo – Wind").await, None);
}

#[tokio::test]
async fn copes_without_the_internet() {
    let library = Library::at("http://127.0.0.1:1/{}/");
    let err = library.look_up("Ada – Regen", Language::En).await;
    let text = err.expect_err("nobody there").to_string();
    assert!(!text.contains("Ada") && !text.contains("Regen"), "{text}");
}

/// Asks the real Wikipedia: `cargo test --test song_info -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn knows_famous_songs() {
    for name in [
        "Queen – Bohemian Rhapsody",
        "Nena - 99 Luftballons",
        "a-ha – Take On Me",
        "Rick Astley – Never Gonna Give You Up",
        "Kraftwerk – Das Model",
    ] {
        let known = Library::default().look_up(name, Language::De).await;
        println!("{name}: {known:?}");
        assert!(matches!(known, Ok(Some(_))), "{name}");
    }
}

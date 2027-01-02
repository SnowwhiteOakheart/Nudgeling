//! Looking up a song, from a small server inside the test.

use std::sync::{Arc, Mutex};

use nudgeling_daemon::song_facts::{Archive, Facts};
use nudgeling_daemon::song_info::{Known, Library};
use nudgeling_daemon::web::Found;
use nudgeling_protocol::{Language, WebPage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn found(text: &str, url: &str, title: &str) -> Found {
    Found {
        text: text.into(),
        page: Some(WebPage {
            title: format!("{title} – Wikipedia"),
            url: url.into(),
        }),
    }
}

/// Knows the song only in English and the artist everywhere.
fn answer(question: &str) -> &'static str {
    if question.contains("/release-group?") {
        r#"{"release-groups": [{"id": "a1", "title": "Regen", "primary-type": "Single",
            "first-release-date": "1977-03", "artist-credit": [{"name": "Ada"}]}]}"#
    } else if question.contains("/recording?") {
        r#"{"recordings": [{"id": "b1", "title": "Regen", "artist-credit": [{"name": "Ada"}],
            "releases": [{"date": "1977", "release-group":
                {"title": "Wetter", "primary-type": "Album"}}]}]}"#
    } else if question.contains("gsrsearch=Regen+Ada") && question.contains("/en/") {
        r#"{"query": {"pages": [
            {"title": "Ada", "index": 2, "extract": "Ada is a singer."},
            {"title": "Regen (song)", "index": 1, "extract": "Regen is a song by\n Ada."}]}}"#
    } else if question.contains("gsrsearch=Ada") {
        r#"{"query": {"pages": [{"title": "Ada", "index": 1, "extract": "Ada singt."}]}}"#
    } else {
        r#"{"batchcomplete": true}"#
    }
}

async fn serve() -> (Library, Archive, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = format!("http://{}/{{}}/", listener.local_addr().expect("addr"));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0_u8; 4096];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            // MusicBrainz wants to know whom to write to, nobody else does.
            let has_contact = text.contains("github.com/");
            assert_eq!(has_contact, text.contains("/facts/"), "{text}");
            let line = text.lines().next().unwrap_or_default().to_owned();
            let body = answer(&line);
            // Busy at first, as MusicBrainz often is.
            let is_busy = {
                let mut log = log.lock().expect("log");
                log.push(line);
                log[0].contains("/release-group?") && log.len() == 1
            };
            let status = if is_busy { "503 Busy" } else { "200 OK" };
            let head = format!("HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length");
            let answer = format!("{head}: {}\r\n\r\n{body}", body.len());
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    let archive = Archive::at(&address.replace("{}", "facts"));
    (Library::at(&address), archive, asked)
}

#[tokio::test]
async fn looks_in_its_language_then_in_english_then_for_the_artist() {
    let (library, _, asked) = serve().await;
    let look = async |name| library.look_up(name, Language::De).await.expect("answer");
    assert_eq!(
        look("Ada – Regen feat. Bo").await,
        Some(Known::Song(found(
            "Regen is a song by Ada.",
            "https://en.wikipedia.org/wiki/Regen_(song)",
            "Regen (song)"
        )))
    );
    assert_eq!(asked.lock().expect("log").len(), 2);
    assert_eq!(
        look("Ada – Sonne").await,
        Some(Known::Artist(found(
            "Ada singt.",
            "https://de.wikipedia.org/wiki/Ada",
            "Ada"
        )))
    );
    assert_eq!(look("Bo – Wind").await, None);
}

#[tokio::test]
async fn knows_year_and_album_even_from_a_busy_server() {
    let (_, archive, asked) = serve().await;
    let facts = archive.look_up("Ada – Regen feat. Bo").await;
    assert_eq!(
        (facts.year, facts.album.as_deref()),
        (Some(1977), Some("Wetter"))
    );
    let page = facts.page.expect("page").url;
    assert_eq!(page, "https://musicbrainz.org/release-group/a1");
    let asked_for = asked.lock().expect("log").clone();
    assert_eq!(asked_for.len(), 3, "{asked_for:?}");
    assert!(asked_for[2].contains("1976+TO+1979"), "{asked_for:?}");
    // It could be by anybody.
    assert_eq!(archive.look_up("Regen").await, Facts::default());
    assert_eq!(asked.lock().expect("log").len(), 3);
}

#[tokio::test]
async fn copes_without_the_internet() {
    let library = Library::at("http://127.0.0.1:1/{}/");
    let err = library.look_up("Ada – Regen", Language::En).await;
    let text = err.expect_err("nobody there").to_string();
    assert!(!text.contains("Ada") && !text.contains("Regen"), "{text}");
}

/// Asks the real Wikipedia and MusicBrainz: `cargo test --test song_info -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn knows_famous_songs() {
    let archive = Archive::default();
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
        // Often busy, so this is only to read.
        println!("{:?}", archive.look_up(name).await);
    }
}

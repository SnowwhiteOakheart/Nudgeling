//! Loading a figure from a small server inside the test.

use nudgeling_daemon::more_figures::{FigureError, Offer, download, list};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// SHA-256 of "hello".
const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

/// Serves the list and `body` as the figure in it; the address ends with `/`.
async fn serve(status: &'static str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let source = format!("http://{}/", listener.local_addr().expect("addr"));
    let list = serde_json::json!({"avatars": [{
        "id": "mia", "kind": "vrm", "name": "Mia", "author": "Somebody", "license": "CC BY 4.0",
        "license_url": "https://example.org/by", "nsfw": false,
        "files": [{"path": "Mia.vrm", "url": format!("{source}Mia.vrm"), "sha256": HELLO, "size_bytes": 5}]
    }]})
    .to_string();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0_u8; 2048];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let is_list = buffer[..read].starts_with(b"GET /avatars_registry.json");
            let (status, body) = if is_list {
                ("200 OK", list.as_str())
            } else {
                (status, body)
            };
            let head = format!("HTTP/1.1 {status}\r\nconnection: close\r\nlocation: /other\r\n");
            let answer = format!("{head}content-length: {}\r\n\r\n{body}", body.len());
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    source
}

async fn offer(status: &'static str, body: &'static str) -> Offer {
    let source = serve(status, body).await;
    list(&source).await.expect("list").remove(0)
}

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("nudgeling-more-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[tokio::test]
async fn loads_a_figure_with_its_credits() {
    let dir = folder("ok");
    let mia = offer("200 OK", "hello").await;
    let path = download(&mia, &dir).await.expect("download");
    assert_eq!(path, dir.join("Mia.vrm"));
    assert_eq!(std::fs::read(&path).expect("figure"), b"hello");
    let credits = std::fs::read_to_string(dir.join("Mia.vrm.license.txt")).expect("credits");
    for part in ["Mia", "Somebody", "CC BY 4.0", "https://example.org/by"] {
        assert!(credits.contains(part), "{credits}");
    }
    // One of the user's own with that name is left alone.
    std::fs::write(&path, "mine").expect("write");
    download(&mia, &dir).await.expect("nothing to load");
    assert_eq!(std::fs::read(&path).expect("figure"), b"mine");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn anything_else_leaves_nothing_behind() {
    let dir = folder("bad");
    for (status, body) in [
        ("200 OK", "hullo"),
        ("200 OK", "hello and much more"),
        ("302 Found", "hello"),
        ("404 Not Found", "hello"),
    ] {
        let mia = offer(status, body).await;
        let result = download(&mia, &dir).await;
        assert!(
            matches!(
                result,
                Err(FigureError::Unexpected(_) | FigureError::Download(_))
            ),
            "{status} {body}: {result:?}"
        );
        assert_eq!(std::fs::read_dir(&dir).expect("folder").count(), 0);
    }
    assert!(list("http://127.0.0.1:1/").await.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Against the real collection: `cargo test --test more_figures -- --ignored`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn the_collection_can_be_read() {
    let offers = list(nudgeling_daemon::more_figures::SOURCE)
        .await
        .expect("list");
    println!("{} figures", offers.len());
    assert!(offers.len() > 50);
    let dir = folder("real");
    let smallest = offers.iter().min_by_key(|o| o.size).expect("one");
    let path = download(smallest, &dir).await.expect("download");
    let loaded = std::fs::metadata(&path).expect("file").len();
    assert_eq!(loaded, smallest.size);
    let _ = std::fs::remove_dir_all(&dir);
}

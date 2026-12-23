//! Loading the optional dances from a small server inside the test.

use nudgeling_daemon::dance_pack::{DanceError, DanceFile, download, installed};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const A: DanceFile = DanceFile {
    name: "a.vrma",
    size: 5,
    // "hello"
    sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
};

/// Answers every request with `body`.
async fn serve(status: &'static str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0_u8; 2048];
            let _ = socket.read(&mut buffer).await;
            let head = format!("HTTP/1.1 {status}\r\nconnection: close\r\n");
            let answer = format!("{head}content-length: {}\r\n\r\n{body}", body.len());
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    url
}

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("nudgeling-dances-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[tokio::test]
async fn loads_the_expected_file_once() {
    let dir = folder("ok");
    assert!(installed(&dir, &[A]).is_empty());
    let url = serve("200 OK", "hello").await;
    download(&url, &[A], &dir).await.expect("download");
    assert_eq!(installed(&dir, &[A]).len(), 1);
    // Present: the server (gone now) is not asked again.
    download("http://127.0.0.1:1", &[A], &dir)
        .await
        .expect("nothing to load");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn refuses_anything_else() {
    let dir = folder("bad");
    for body in ["hullo", "hello and much more"] {
        let url = serve("200 OK", body).await;
        let result = download(&url, &[A], &dir).await;
        assert!(matches!(result, Err(DanceError::WrongFile("a.vrma"))));
    }
    let url = serve("404 Not Found", "hello").await;
    assert!(matches!(
        download(&url, &[A], &dir).await,
        Err(DanceError::Download(_))
    ));
    assert!(installed(&dir, &[A]).is_empty());
    assert_eq!(std::fs::read_dir(&dir).expect("folder").count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

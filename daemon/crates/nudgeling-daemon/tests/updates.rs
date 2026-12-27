//! Finding and loading newer programs, from a small server inside the test.

use std::io::{Cursor, Write as _};
use std::path::{Path, PathBuf};

use nudgeling_daemon::updates::itself::{Way, clean_up, is_reached};
use nudgeling_daemon::updates::{Source, question, with_updates};
use nudgeling_daemon::voice_config::VoiceConfig;
use nudgeling_protocol::UiLanguage;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const LLAMA: &str = "ggml-org/llama.cpp/releases";
const CRISP: &str = "CrispStrobe/CrispASR/releases";
const OWN: &str = "SnowwhiteOakheart/Nudgeling/releases";
const SETUP: &str = "Nudgeling-Setup.exe";

fn archive(file: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(file, SimpleFileOptions::default())
        .expect("entry");
    zip.write_all(b"new").expect("content");
    zip.finish().expect("archive").into_inner()
}

fn asset(address: &str, repository: &str, tag: &str, name: &str, content: &[u8]) -> Value {
    let sum: String = Sha256::digest(content)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    json!({
        "name": name,
        "size": content.len(),
        "digest": format!("sha256:{sum}"),
        "browser_download_url": format!("{address}/{repository}/download/{tag}/{name}"),
    })
}

/// A stable llama.cpp made from build `build`, and CrispASR 0.9.0.
async fn github(build: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let base = address.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0_u8; 4096];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let path = text.split(' ').nth(1).unwrap_or_default().to_owned();
            let llama = archive("llama-server.exe");
            let crisp = archive("crispasr/crispasr.exe");
            let zip = format!("llama-{build}-bin-win-vulkan-x64.zip");
            let body = if path == format!("/repos/{LLAMA}/latest") {
                let hint = asset(&base, LLAMA, "v2", "nightly-tag.txt", build.as_bytes());
                json!({"tag_name": "v2.0.0", "assets": [hint]})
                    .to_string()
                    .into_bytes()
            } else if path.ends_with("nightly-tag.txt") {
                format!("{build}\n").into_bytes()
            } else if path == format!("/repos/{LLAMA}/tags/{build}") {
                json!({"tag_name": build, "assets": [asset(&base, LLAMA, build, &zip, &llama)]})
                    .to_string()
                    .into_bytes()
            } else if path == format!("/repos/{CRISP}/latest") {
                let name = "crispasr-windows-x86_64-vulkan.zip";
                let asset = asset(&base, CRISP, "v0.9.0", name, &crisp);
                json!({"tag_name": "v0.9.0", "assets": [asset]})
                    .to_string()
                    .into_bytes()
            } else if path == format!("/repos/{OWN}/latest") {
                let setup = asset(&base, OWN, "v1.2.0", SETUP, b"setup");
                json!({"tag_name": "v1.2.0", "assets": [setup]})
                    .to_string()
                    .into_bytes()
            } else if path.ends_with(SETUP) {
                b"setup".to_vec()
            } else if path.ends_with(&zip) {
                llama
            } else {
                crisp
            };
            let head = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length";
            let head = format!("{head}: {}\r\n\r\n", body.len());
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(&body).await;
        }
    });
    address
}

fn config(data: &Path, flavour: &str) -> VoiceConfig {
    let runtimes = data.join("runtimes");
    let program = |inside: String| runtimes.join(inside).display().to_string();
    let mut config = VoiceConfig::default();
    config.llm.server = program(format!("llama.cpp-b100-{flavour}/llama-server.exe"));
    config.tts.server = program(format!("crispasr-v0.8.61-{flavour}/crispasr/crispasr.exe"));
    config.stt.server.clone_from(&config.tts.server);
    config
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nudgeling-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[tokio::test(flavor = "multi_thread")]
async fn finds_and_loads_what_is_newer() {
    let data = folder("newer");
    let source = Source::at(&github("b200").await);
    let config = config(&data, "vulkan");
    let found = source.look(&config, &data).await.expect("answer");
    let titles: Vec<String> = found.iter().map(|update| update.title()).collect();
    assert_eq!(titles, ["llama.cpp b200", "CrispASR v0.9.0"]);
    let asked = question(&found, UiLanguage::De);
    assert!(
        asked.contains("llama.cpp b200 und CrispASR v0.9.0"),
        "{asked}"
    );

    let after = with_updates(&config, &found, &data);
    let (runtime, folder) = (tokio::runtime::Handle::current(), data.clone());
    tokio::task::spawn_blocking(move || {
        for update in &found {
            let cancel = CancellationToken::new();
            update
                .load(&source, &folder, &cancel, &runtime)
                .expect("loaded");
        }
    })
    .await
    .expect("thread");
    for program in [&after.llm.server, &after.tts.server, &after.stt.server] {
        assert_eq!(std::fs::read(program).expect(program), b"new");
    }
    assert!(!data.join("downloads").exists());
    std::fs::remove_dir_all(data).expect("cleaned");
}

#[tokio::test]
async fn leaves_alone_what_is_newer_already_or_for_another_card() {
    let data = Path::new("/data");
    let source = Source::at(&github("b99").await);
    let found = source.look(&config(data, "vulkan"), data).await;
    let titles: Vec<String> = found.expect("answer").iter().map(|u| u.title()).collect();
    assert_eq!(titles, ["CrispASR v0.9.0"], "the build in use is newer");
    let source = Source::at(&github("b200").await);
    let found = source.look(&config(data, "cuda-99"), data).await;
    assert_eq!(found.expect("answer"), []);
}

#[tokio::test]
async fn finds_and_loads_a_newer_nudgeling() {
    let data = folder("itself");
    let source = Source::at(&github("b200").await);
    for current in ["1.2.0", "1.10.0", "2.0.0"] {
        assert_eq!(source.newer_than(current).await.expect("answer"), None);
    }
    let new = source.newer_than("0.9.0").await.expect("answer");
    let new = new.expect("a newer one");
    assert_eq!(
        (new.number.as_str(), new.way(Way::Installs)),
        ("1.2.0", Way::Installs)
    );
    assert!(
        new.question(Way::Installs, UiLanguage::De)
            .contains("1.2.0")
    );
    assert!(new.page().ends_with("/releases/tag/v1.2.0"));

    let cancel = CancellationToken::new();
    let downloads = data.join("downloads");
    std::fs::create_dir_all(&downloads).expect("folder");
    // Somebody else's file of the same size is never started.
    std::fs::write(downloads.join("Nudgeling-Setup-1.2.0.exe"), b"wrong").expect("file");
    let installer = new.load(&source, &data, &cancel).await.expect("loaded");
    assert_eq!(std::fs::read(&installer).expect("file"), b"setup");
    // After an update that did not work the whole file goes, a begun one stays.
    std::fs::write(downloads.join("Nudgeling-Setup-1.1.0.exe.part"), b"x").expect("file");
    std::fs::write(downloads.join("Nudgeling-Setup-1.3.0.exe.part"), b"x").expect("file");
    clean_up(&data, "1.1.0");
    assert!(!installer.exists(), "loaded anew anyway");
    assert_eq!(std::fs::read_dir(&downloads).expect("folder").count(), 1);
    clean_up(&data, "1.3.0");
    assert!(!downloads.exists());
    assert!(is_reached("1.2.0", "1.10.0") && !is_reached("1.2.0", "1.1.9"));
    std::fs::remove_dir_all(data).expect("cleaned");
}

/// Asks GitHub, loads nothing: `cargo test --test updates -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn github_answers_as_expected() {
    let data = Path::new("/data");
    let source = Source::github().expect("client");
    let mut config = config(data, "vulkan");
    config.tts.server = config.tts.server.replace("0.8.61", "0.1.0");
    config.stt.server.clear();
    let found = source.look(&config, data).await.expect("answer");
    println!("{}", question(&found, UiLanguage::De));
    assert_eq!(found.len(), 2);
    let new = source.newer_than("0.1.0").await.expect("answer");
    let new = new.expect("a newer one");
    println!("{}", new.question(Way::Installs, UiLanguage::De));
    assert_eq!(new.way(Way::Installs), Way::Installs);
}

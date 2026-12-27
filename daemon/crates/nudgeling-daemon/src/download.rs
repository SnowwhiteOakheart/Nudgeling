//! One file from the internet: goes on where it stopped, and only counts once
//! its checksum is right.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::StatusCode;
use reqwest::header::RANGE;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

/// Without a single byte for this long the connection counts as dead.
const SILENCE: Duration = Duration::from_secs(30);
/// Tries in a row that bring nothing.
const TRIES: u32 = 5;

/// Why there is no file.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("cancelled")]
    Cancelled,
    #[error("the server says {0}")]
    Refused(StatusCode),
    #[error("no connection: {0}")]
    Offline(String),
    #[error("the file arrived damaged")]
    Damaged,
    #[error("cannot write {path}: {source}")]
    Disk {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl Failure {
    fn disk(path: &Path) -> impl FnOnce(std::io::Error) -> Self + '_ {
        |source| Self::Disk {
            path: path.to_owned(),
            source,
        }
    }

    /// Trying again may help.
    fn is_passing(&self) -> bool {
        match self {
            Self::Offline(_) => true,
            Self::Refused(status) => {
                status.is_server_error()
                    || matches!(
                        *status,
                        StatusCode::TOO_MANY_REQUESTS
                            | StatusCode::REQUEST_TIMEOUT
                            | StatusCode::RANGE_NOT_SATISFIABLE
                    )
            }
            _ => false,
        }
    }
}

/// What to get and where to put it.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    pub url: &'a str,
    pub size: u64,
    pub sha256: &'a str,
    pub target: &'a Path,
}

/// The client for all downloads: nothing without encryption.
///
/// # Errors
/// If TLS cannot be set up.
pub fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .https_only(true)
        .user_agent(concat!("Nudgeling/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(SILENCE)
        .read_timeout(SILENCE)
        .build()
}

/// Whether the file is there in full. The checksum was compared before it got
/// its name.
#[must_use]
pub fn is_there(path: &Path, size: u64) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == size)
}

/// Checksum of a file, `None` if cancelled.
///
/// # Errors
/// If it cannot be read.
pub fn checksum(path: &Path, cancel: &CancellationToken) -> std::io::Result<Option<String>> {
    let mut hasher = Sha256::new();
    Ok(feed(&mut hasher, path, cancel, &mut |_| {})?.then(|| hex(hasher)))
}

/// `false` if cancelled.
fn feed(
    hasher: &mut Sha256,
    path: &Path,
    cancel: &CancellationToken,
    report: &mut dyn FnMut(u64),
) -> std::io::Result<bool> {
    let mut done = 0;
    let mut file = File::open(path)?;
    let mut buffer = vec![0; 1 << 20];
    loop {
        if cancel.is_cancelled() {
            return Ok(false);
        }
        match file.read(&mut buffer)? {
            0 => return Ok(true),
            read => {
                hasher.update(&buffer[..read]);
                done += read as u64;
                report(done);
            }
        }
    }
}

fn hex(hasher: Sha256) -> String {
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn part_of(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

/// How much of the file is there from an earlier time.
#[must_use]
pub fn arrived(target: &Path) -> u64 {
    length(&part_of(target))
}

/// What of a file is on the disk, and its checksum so far.
#[derive(Default)]
struct Arrived {
    hasher: Sha256,
    bytes: u64,
}

/// Gets the file unless it is there. `report` hears how many bytes there are,
/// also while it looks through what arrived earlier.
/// Blocks its thread while it writes.
///
/// # Errors
/// See [`Failure`]; what has arrived stays for the next time.
pub async fn fetch(
    http: &reqwest::Client,
    wanted: Wanted<'_>,
    cancel: &CancellationToken,
    report: &mut (dyn FnMut(u64) + Send),
) -> Result<(), Failure> {
    if is_there(wanted.target, wanted.size) {
        report(wanted.size);
        return Ok(());
    }
    if let Some(folder) = wanted.target.parent() {
        std::fs::create_dir_all(folder).map_err(Failure::disk(folder))?;
    }
    let mut failed = 0;
    // Kept between the attempts: some files have several gigabytes.
    let mut arrived = Arrived::default();
    loop {
        let before = length(&part_of(wanted.target));
        match attempt(http, wanted, cancel, report, &mut arrived).await {
            Ok(()) => return Ok(()),
            Err(err) if !err.is_passing() => return Err(err),
            Err(err) => {
                let has_grown = length(&part_of(wanted.target)) > before;
                failed = if has_grown { 1 } else { failed + 1 };
                if failed >= TRIES {
                    return Err(err);
                }
                tracing::info!(failed, "download interrupted: {err}");
                let wait = Duration::from_secs(1 << failed);
                tokio::select! {
                    () = cancel.cancelled() => return Err(Failure::Cancelled),
                    () = tokio::time::sleep(wait) => {}
                }
            }
        }
    }
}

fn length(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

async fn attempt(
    http: &reqwest::Client,
    wanted: Wanted<'_>,
    cancel: &CancellationToken,
    report: &mut (dyn FnMut(u64) + Send),
    arrived: &mut Arrived,
) -> Result<(), Failure> {
    let part = part_of(wanted.target);
    let there = length(&part);
    if there > wanted.size {
        *arrived = Arrived::default();
    } else if there != arrived.bytes {
        *arrived = Arrived::default();
        if !feed(&mut arrived.hasher, &part, cancel, report).map_err(Failure::disk(&part))? {
            return Err(Failure::Cancelled);
        }
        arrived.bytes = there;
    }
    report(arrived.bytes);
    if arrived.bytes < wanted.size {
        let have = arrived.bytes;
        let mut request = http.get(wanted.url);
        if have > 0 {
            request = request.header(RANGE, format!("bytes={have}-"));
        }
        let response = tokio::select! {
            () = cancel.cancelled() => return Err(Failure::Cancelled),
            response = request.send() => response.map_err(offline)?,
        };
        match response.status() {
            StatusCode::PARTIAL_CONTENT if have > 0 => {}
            StatusCode::OK => *arrived = Arrived::default(),
            status => {
                if status == StatusCode::RANGE_NOT_SATISFIABLE {
                    // It does not go on from there, so it starts over.
                    if part.exists() {
                        std::fs::remove_file(&part).map_err(Failure::disk(&part))?;
                    }
                    *arrived = Arrived::default();
                }
                return Err(Failure::Refused(status));
            }
        }
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(arrived.bytes == 0)
            .append(arrived.bytes > 0)
            .open(&part)
            .map_err(Failure::disk(&part))?;
        let mut stream = response.bytes_stream();
        loop {
            let bytes = tokio::select! {
                () = cancel.cancelled() => return Err(Failure::Cancelled),
                bytes = stream.next() => bytes,
            };
            let Some(bytes) = bytes.transpose().map_err(offline)? else {
                break;
            };
            if arrived.bytes + bytes.len() as u64 > wanted.size {
                arrived.bytes = u64::MAX;
                break;
            }
            file.write_all(&bytes).map_err(Failure::disk(&part))?;
            arrived.hasher.update(&bytes);
            arrived.bytes += bytes.len() as u64;
            report(arrived.bytes);
        }
        file.sync_all().map_err(Failure::disk(&part))?;
        if arrived.bytes < wanted.size {
            return Err(Failure::Offline("it ended too early".into()));
        }
    }
    let arrived = std::mem::take(arrived);
    if arrived.bytes != wanted.size || !hex(arrived.hasher).eq_ignore_ascii_case(wanted.sha256) {
        // Not a single byte of it can be trusted.
        std::fs::remove_file(&part).map_err(Failure::disk(&part))?;
        return Err(Failure::Damaged);
    }
    std::fs::rename(&part, wanted.target).map_err(Failure::disk(wanted.target))
}

/// Without the address: it may be long and tells the user nothing.
fn offline(err: reqwest::Error) -> Failure {
    Failure::Offline(err.without_url().to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    const CONTENT: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

    fn sum(content: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(content);
        hex(hasher)
    }

    /// Serves `CONTENT`; the first answer breaks off after ten bytes.
    async fn server(knows_ranges: bool) -> (String, Arc<AtomicU32>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let url = format!("http://{}/file", listener.local_addr().expect("address"));
        let count = Arc::new(AtomicU32::new(0));
        let asked = Arc::clone(&count);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buffer = vec![0; 4096];
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buffer[..read]).to_lowercase();
                let from: usize = head
                    .split("range: bytes=")
                    .nth(1)
                    .filter(|_| knows_ranges)
                    .and_then(|rest| rest.split('-').next()?.parse().ok())
                    .unwrap_or(0);
                let number = count.fetch_add(1, Ordering::SeqCst);
                let rest = &CONTENT[from..];
                let status = if from > 0 { "206 Partial" } else { "200 OK" };
                let sent = if number == 0 { &rest[..10] } else { rest };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    rest.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(sent).await;
            }
        });
        (url, asked)
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nudgeling-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    async fn get(url: &str, target: &Path, sha256: &str) -> Result<u64, Failure> {
        let mut seen = 0;
        let wanted = Wanted {
            url,
            size: CONTENT.len() as u64,
            sha256,
            target,
        };
        let http = reqwest::Client::new();
        let cancel = CancellationToken::new();
        fetch(&http, wanted, &cancel, &mut |bytes| seen = bytes).await?;
        Ok(seen)
    }

    #[tokio::test]
    async fn goes_on_where_it_stopped() {
        for knows_ranges in [true, false] {
            let folder = folder(&format!("resume-{knows_ranges}"));
            let (url, asked) = server(knows_ranges).await;
            let target = folder.join("sub/file");
            let seen = get(&url, &target, &sum(CONTENT)).await.expect("arrives");
            assert_eq!(seen, CONTENT.len() as u64);
            assert_eq!(std::fs::read(&target).expect("file"), CONTENT);
            assert_eq!(asked.load(Ordering::SeqCst), 2);
            // Now it is there.
            get(&url, &target, "").await.expect("still there");
            assert_eq!(asked.load(Ordering::SeqCst), 2);
            std::fs::remove_dir_all(folder).expect("cleaned");
        }
    }

    #[tokio::test]
    async fn starts_over_if_it_cannot_go_on() {
        let folder = folder("range");
        std::fs::create_dir_all(&folder).expect("folder");
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let url = format!("http://{}/file", listener.local_addr().expect("address"));
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buffer = vec![0; 4096];
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buffer[..read]).to_lowercase();
                let (status, content) = if head.contains("range:") {
                    ("416 Range Not Satisfiable", &b""[..])
                } else {
                    ("200 OK", CONTENT)
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    content.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(content).await;
            }
        });
        let target = folder.join("file");
        std::fs::write(part_of(&target), b"0123").expect("part");
        assert_eq!(arrived(&target), 4);
        get(&url, &target, &sum(CONTENT)).await.expect("arrives");
        assert_eq!(std::fs::read(&target).expect("file"), CONTENT);
        std::fs::remove_dir_all(folder).expect("cleaned");
    }

    #[tokio::test]
    async fn never_keeps_a_wrong_file() {
        let folder = folder("wrong");
        let (url, _) = server(true).await;
        let target = folder.join("file");
        let result = get(&url, &target, &sum(b"something else")).await;
        assert!(matches!(result, Err(Failure::Damaged)));
        assert!(!target.exists() && !part_of(&target).exists());
        std::fs::remove_dir_all(folder).expect("cleaned");
    }

    #[tokio::test]
    async fn insists_on_encryption_and_can_be_stopped() {
        let folder = folder("stop");
        let target = folder.join("file");
        let wanted = Wanted {
            url: "http://127.0.0.1:9/file",
            size: 5,
            sha256: "",
            target: &target,
        };
        let sent = client().expect("client").get(wanted.url).send().await;
        assert!(sent.is_err_and(|err| err.is_builder()));
        let cancel = CancellationToken::new();
        cancel.cancel();
        let result = fetch(&reqwest::Client::new(), wanted, &cancel, &mut |_| {}).await;
        assert!(matches!(result, Err(Failure::Cancelled)));
        std::fs::remove_dir_all(folder).expect("cleaned");
    }
}

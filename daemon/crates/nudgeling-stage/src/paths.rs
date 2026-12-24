//! Folders shared with the daemon (`nudgeling-daemon/src/paths.rs`).

use std::path::PathBuf;

/// The daemon's data directory.
#[must_use]
pub fn data_dir() -> PathBuf {
    let env = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if cfg!(windows) {
        env("LOCALAPPDATA").map(|dir| dir.join("Nudgeling"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|home| home.join("Library/Application Support/Nudgeling"))
    } else {
        env("XDG_DATA_HOME")
            .or_else(|| env("HOME").map(|home| home.join(".local/share")))
            .map(|dir| dir.join("nudgeling"))
    };
    dir.unwrap_or_else(|| PathBuf::from("data"))
}

/// Where the daemon on `port` leaves the secret of its run.
#[must_use]
pub fn token_file(port: u16) -> PathBuf {
    data_dir().join(format!("session-{port}.token"))
}

//! Per-user data directory resolution (no extra dependency).

use std::path::PathBuf;

/// Application folder name.
const APP_DIR: &str = "Nudgeling";

/// Default data directory:
/// * Windows: `%LOCALAPPDATA%\Nudgeling`
/// * Linux: `$XDG_DATA_HOME/nudgeling` or `~/.local/share/nudgeling`
/// * macOS: `~/Library/Application Support/Nudgeling`
/// * In the package of the Microsoft Store: the folder of the package
///
/// Falls back to `./data` if nothing is set.
#[must_use]
pub fn default_data_dir() -> PathBuf {
    if let Some(package) = nudgeling_desktop::store_package() {
        return package.data_dir.clone();
    }
    let env = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        if let Some(dir) = env("LOCALAPPDATA") {
            return dir.join(APP_DIR);
        }
    } else if cfg!(target_os = "macos") {
        if let Some(home) = env("HOME") {
            return home.join("Library/Application Support").join(APP_DIR);
        }
    } else {
        if let Some(dir) = env("XDG_DATA_HOME") {
            return dir.join(APP_DIR.to_lowercase());
        }
        if let Some(home) = env("HOME") {
            return home.join(".local/share").join(APP_DIR.to_lowercase());
        }
    }
    PathBuf::from("data")
}

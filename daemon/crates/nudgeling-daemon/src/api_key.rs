//! Key of the remote language model: from an environment variable or the
//! system's password store, never from a config file.

use std::io::{BufRead as _, IsTerminal as _};

use anyhow::Context as _;
use keyring::Entry;

const SERVICE: &str = "Nudgeling";
const ACCOUNT: &str = "remote-llm";

fn entry(service: &str) -> anyhow::Result<Entry> {
    Entry::new(service, ACCOUNT).context("the password store is not available")
}

fn stored(service: &str) -> anyhow::Result<Option<String>> {
    match entry(service)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(err) => Err(err).context("cannot read the password store"),
    }
}

/// Stores `key`; `None` removes it.
fn store(service: &str, key: Option<&str>) -> anyhow::Result<()> {
    let entry = entry(service)?;
    match key {
        Some(key) => entry
            .set_password(key)
            .context("cannot write to the password store"),
        None => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err).context("cannot remove the key"),
        },
    }
}

/// The key: the environment variable `variable` first, then the store.
/// Blocks; the store may ask the user to unlock it.
#[must_use]
pub fn find(variable: &str) -> Option<String> {
    let given = std::env::var(variable).ok().filter(|key| !key.is_empty());
    given.or_else(|| {
        stored(SERVICE).unwrap_or_else(|err| {
            tracing::warn!("{err:#}");
            None
        })
    })
}

/// Asks for the key (without showing it) and stores it. An empty line removes
/// the stored one. Returns whether there is a key now.
///
/// # Errors
/// No input or no password store.
pub fn ask_and_store() -> anyhow::Result<bool> {
    let line = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("key (not shown, empty removes it): ")?
    } else {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        line
    };
    let key = Some(line.trim()).filter(|key| !key.is_empty());
    store(SERVICE, key)?;
    Ok(key.is_some())
}

// Only on Windows: elsewhere a test run may have no password store.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Uses an entry of its own, so the user's key stays untouched.
    #[test]
    fn keeps_and_removes_a_key() {
        let service = format!("Nudgeling-test-{}", std::process::id());
        assert_eq!(stored(&service).expect("read"), None);
        store(&service, Some("not-a-real-key")).expect("write");
        let found = stored(&service).expect("read");
        store(&service, None).expect("remove");
        assert_eq!(found.as_deref(), Some("not-a-real-key"));
        assert_eq!(stored(&service).expect("read"), None);
        store(&service, None).expect("removing nothing is fine");
    }
}

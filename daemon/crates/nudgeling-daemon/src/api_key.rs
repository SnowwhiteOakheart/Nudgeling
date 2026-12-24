//! Keys of the remote language models: from an environment variable or the
//! system's password store, never from a config file.

use std::io::{BufRead as _, IsTerminal as _};

use anyhow::Context as _;
use keyring::Entry;

const SERVICE: &str = "Nudgeling";
const ACCOUNT: &str = "remote-llm";

/// Every further model has a key of its own, by the name of its server: no
/// provider gets the key of another one.
fn account(host: Option<&str>) -> String {
    host.map_or_else(|| ACCOUNT.into(), |host| format!("{ACCOUNT}:{host}"))
}

fn entry(service: &str, host: Option<&str>) -> anyhow::Result<Entry> {
    Entry::new(service, &account(host)).context("the password store is not available")
}

fn stored(service: &str, host: Option<&str>) -> anyhow::Result<Option<String>> {
    match entry(service, host)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(err) => Err(err).context("cannot read the password store"),
    }
}

/// Stores `key`; `None` removes it.
fn store(service: &str, host: Option<&str>, key: Option<&str>) -> anyhow::Result<()> {
    let entry = entry(service, host)?;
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

/// The key: the environment variable `variable` first (empty = none), then the
/// store; `host` is `None` for the first remote model.
/// Blocks; the store may ask the user to unlock it.
#[must_use]
pub fn find(variable: &str, host: Option<&str>) -> Option<String> {
    let variable = Some(variable).filter(|name| !name.is_empty());
    let given = variable
        .and_then(|name| std::env::var(name).ok())
        .filter(|key| !key.is_empty());
    given.or_else(|| {
        stored(SERVICE, host).unwrap_or_else(|err| {
            tracing::warn!("{err:#}");
            None
        })
    })
}

/// Stores the key of the first remote model. Blocks.
///
/// # Errors
/// No password store.
pub fn save(key: &str) -> anyhow::Result<()> {
    store(SERVICE, None, Some(key))
}

/// Asks for the key (without showing it) and stores it. An empty line removes
/// the stored one. Returns whether there is a key now.
///
/// # Errors
/// No input or no password store.
pub fn ask_and_store(host: Option<&str>) -> anyhow::Result<bool> {
    let line = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("key (not shown, empty removes it): ")?
    } else {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        line
    };
    let key = Some(line.trim()).filter(|key| !key.is_empty());
    store(SERVICE, host, key)?;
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
        let other = Some("api.example.com");
        assert_eq!(stored(&service, None).expect("read"), None);
        store(&service, None, Some("not-a-real-key")).expect("write");
        let found = stored(&service, None).expect("read");
        let for_other = stored(&service, other).expect("read");
        store(&service, None, None).expect("remove");
        assert_eq!(found.as_deref(), Some("not-a-real-key"));
        assert_eq!(for_other, None);
        assert_eq!(stored(&service, None).expect("read"), None);
        store(&service, None, None).expect("removing nothing is fine");
    }
}

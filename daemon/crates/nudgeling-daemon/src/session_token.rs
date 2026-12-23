//! Secret of one daemon run that a stage must present.
//!
//! Loopback is open to every user and program of the computer. The token lies
//! in a file only the user can read, so only their own programs can pose as
//! the stage.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Context;

const BYTES: usize = 32;

/// Random token, new for every run.
#[derive(Clone)]
pub struct SessionToken(String);

impl SessionToken {
    /// Draws a new token from the system's random source.
    ///
    /// # Errors
    /// If the system has no randomness to give.
    pub fn generate() -> anyhow::Result<Self> {
        let mut bytes = [0_u8; BYTES];
        getrandom::fill(&mut bytes)
            .map_err(|err| anyhow::anyhow!("no random numbers for the session token: {err}"))?;
        Ok(Self(bytes.iter().map(|b| format!("{b:02x}")).collect()))
    }

    /// The token as the stage sends it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Compares without revealing through timing how much was right.
    #[must_use]
    pub fn matches(&self, presented: &str) -> bool {
        let (ours, theirs) = (self.0.as_bytes(), presented.as_bytes());
        ours.len() == theirs.len()
            && ours
                .iter()
                .zip(theirs)
                .fold(0_u8, |diff, (a, b)| diff | (a ^ b))
                == 0
    }

    /// Writes it to `path`, replacing the one of an earlier run.
    ///
    /// # Errors
    /// If the file cannot be written.
    pub fn write_to(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        // Created anew, so that the access rights below always apply.
        match std::fs::remove_file(path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                return Err(err).with_context(|| format!("cannot replace {}", path.display()));
            }
            _ => {}
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // Windows: inherited from the profile folder, which other users
        // cannot read.
        options
            .open(path)
            .and_then(|mut file| file.write_all(self.0.as_bytes()))
            .with_context(|| format!("cannot write {}", path.display()))
    }
}

/// Never prints the secret.
impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(..)")
    }
}

/// Where the stage looks for the token of the daemon on `port`
/// (`stage/scripts/ipc_client.gd` builds the same path).
#[must_use]
pub fn token_file(port: u16) -> PathBuf {
    crate::paths::default_data_dir().join(format!("session-{port}.token"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_differ_and_only_match_themselves() {
        let a = SessionToken::generate().expect("token");
        let b = SessionToken::generate().expect("token");
        assert_eq!(a.as_str().len(), BYTES * 2);
        assert!(a.matches(a.as_str()));
        assert!(!a.matches(b.as_str()));
        assert!(!a.matches(""));
        assert!(!a.matches(&a.as_str()[1..]));
        assert!(!format!("{a:?}").contains(a.as_str()));
    }

    #[test]
    fn file_is_replaced_and_private() {
        let dir = std::env::temp_dir().join(format!("nudgeling-token-{}", std::process::id()));
        let path = dir.join("session.token");
        for _ in 0..2 {
            let token = SessionToken::generate().expect("token");
            token.write_to(&path).expect("write");
            assert_eq!(
                std::fs::read_to_string(&path).expect("read"),
                token.as_str()
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir).expect("clean up");
    }
}

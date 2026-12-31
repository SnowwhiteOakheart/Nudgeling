//! What is kept about the user's devices: who may come in, and where the figure
//! is. In a file of its own beside the memory, because a copy of the memory that
//! is put back must neither let in a device that was separated nor double the
//! figure.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use nudgeling_link::{Keys, PublicKey};
use serde::{Deserialize, Serialize};

/// Longer names nobody can read in the menu.
const LONGEST_NAME: usize = 40;

/// A device that was paired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// Its key.
    pub key: PublicKey,
    /// What it calls itself.
    pub name: String,
    /// So many points the bond had on the device when they were last counted
    /// here; `None` = never.
    #[serde(default)]
    pub counted: Option<u32>,
}

/// All of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    /// Of this computer; made when the first device is paired.
    pub keys: Option<Keys>,
    /// Those that may come in.
    pub devices: Vec<Device>,
    /// The figure is on this one, `None` = at home.
    pub away: Option<PublicKey>,
    /// When it moved last (ms since the epoch).
    pub moved_ms: i64,
}

impl Book {
    /// Reads the file; without one, nobody was paired yet.
    #[must_use]
    pub fn read(file: &Path) -> Self {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(err) => {
                if err.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(%err, "paired devices not read");
                }
                return Self::default();
            }
        };
        let mut book = serde_json::from_str::<Self>(&text).unwrap_or_else(|err| {
            tracing::warn!(%err, "unreadable list of devices, they have to be paired again");
            Self::default()
        });
        // Otherwise it would be nowhere.
        if let Some(away) = book.away
            && book.device(&away).is_none()
        {
            book.away = None;
        }
        book
    }

    /// Only the user may read it, as it holds the key of this computer.
    ///
    /// # Errors
    /// The disk.
    pub fn write(&self, file: &Path) -> anyhow::Result<()> {
        let part = PathBuf::from(format!("{}.part", file.display()));
        let _ = std::fs::remove_file(&part);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut out = options.open(&part)?;
        out.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
        out.sync_all()?;
        drop(out);
        Ok(std::fs::rename(&part, file)?)
    }

    /// The one with this key.
    #[must_use]
    pub fn device(&self, key: &PublicKey) -> Option<&Device> {
        self.devices.iter().find(|device| device.key == *key)
    }

    /// The same, to change it.
    pub fn device_mut(&mut self, key: &PublicKey) -> Option<&mut Device> {
        self.devices.iter_mut().find(|device| device.key == *key)
    }

    /// Lets `key` in from now on, or gives it its new name.
    pub fn admit(&mut self, key: PublicKey, name: &str) {
        let name = readable(name);
        match self.device_mut(&key) {
            Some(device) => device.name = name,
            None => self.devices.push(Device {
                key,
                name,
                counted: None,
            }),
        }
    }
}

/// A name from outside, for a menu: one short line.
fn readable(name: &str) -> String {
    let name: String = (name.chars().filter(|c| !c.is_control()))
        .take(LONGEST_NAME)
        .collect();
    let name = name.trim();
    if name.is_empty() { "?" } else { name }.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_restart_and_nonsense() {
        let dir = std::env::temp_dir().join(format!("nudgeling-book-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("devices.json");
        let _ = std::fs::remove_file(&file);
        assert_eq!(Book::read(&file), Book::default());

        let phone = Keys::generate().expect("keys").public();
        let mut book = Book {
            keys: Some(Keys::generate().expect("keys")),
            away: Some(phone),
            moved_ms: 5,
            ..Book::default()
        };
        book.admit(phone, "Pixel\n\u{7}7 ");
        assert_eq!(book.device(&phone).expect("phone").name, "Pixel7");
        for _ in 0..2 {
            book.write(&file).expect("write");
            assert_eq!(Book::read(&file), book);
        }
        // Again with another name.
        book.admit(phone, "");
        assert_eq!(
            (book.devices.len(), book.devices[0].name.as_str()),
            (1, "?")
        );

        book.devices.clear();
        book.write(&file).expect("write");
        assert_eq!(Book::read(&file).away, None, "nobody knows that device");
        std::fs::write(&file, "{ broken").expect("write");
        assert_eq!(Book::read(&file), Book::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

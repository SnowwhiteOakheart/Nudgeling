//! A picture of the screen on Wayland, through the `Screenshot` portal of
//! `xdg-desktop-portal`. No client may take one itself there: the desktop asks
//! the user in its own window and hands over a file, which is read and removed.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use zbus::blocking::Connection;
use zbus::blocking::MessageIterator;
use zbus::blocking::connection::Builder;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};
use zbus::{MatchRule, message::Type};

use crate::camera::in_time;
use crate::{BackendKind, DesktopError, Picture, Result};

const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SCREENSHOT: &str = "org.freedesktop.portal.Screenshot";
const REQUEST: &str = "org.freedesktop.portal.Request";
/// For a plain call; the portal may have to be started first.
const CALL: Duration = Duration::from_secs(8);
/// How long the user may take for the window of the desktop.
const ANSWER: Duration = Duration::from_secs(120);
/// No screen needs a larger file.
const LARGEST_FILE: u64 = 256 * 1024 * 1024;

/// Whether the portal of this session takes pictures, asked once.
static FOUND: OnceLock<bool> = OnceLock::new();

/// Looks for the portal of the session, so that [`found`] need not. Blocks.
pub(super) fn look_for() {
    FOUND.get_or_init(|| Portal::session().is_there());
}

/// `true` if [`look_for`] found one.
pub(super) fn found() -> bool {
    FOUND.get().copied().unwrap_or(false)
}

/// The picture for [`crate::DesktopAdapter::capture_screen`].
pub(super) fn capture(backend: BackendKind) -> Result<Picture> {
    if !found() {
        return Err(DesktopError::Unsupported {
            backend,
            operation: "capture_screen",
            hint: "install xdg-desktop-portal and the one of your desktop",
        });
    }
    Portal::session().screenshot()
}

/// The screenshot portal on a bus.
#[derive(Debug, Clone)]
pub struct Portal {
    /// `None` is the session bus.
    address: Option<String>,
    patience: Duration,
}

fn failed(err: impl std::fmt::Display) -> DesktopError {
    DesktopError::Ipc(format!("screenshot portal: {err}"))
}

fn connect(address: Option<&str>) -> zbus::Result<Connection> {
    address
        .map_or_else(Builder::session, Builder::address)?
        .method_timeout(CALL)
        .build()
}

impl Portal {
    /// That of this session.
    #[must_use]
    pub fn session() -> Self {
        Self {
            address: None,
            patience: ANSWER,
        }
    }

    /// Like [`Self::session`] with the bus at `address`, waiting `patience` for
    /// the user.
    #[must_use]
    pub fn at(address: &str, patience: Duration) -> Self {
        Self {
            address: Some(address.to_owned()),
            patience,
        }
    }

    /// `true` if it is there and takes pictures. Takes none. Blocks.
    #[must_use]
    pub fn is_there(&self) -> bool {
        let address = self.address.clone();
        in_time(CALL, move || {
            let version = connect(address.as_deref()).and_then(|bus| {
                bus.call_method(
                    Some(NAME),
                    PATH,
                    Some("org.freedesktop.DBus.Properties"),
                    "Get",
                    &(SCREENSHOT, "version"),
                )
                .map(drop)
            });
            if let Err(err) = &version {
                tracing::debug!(%err, "no screenshot portal");
            }
            version.is_ok()
        })
        .unwrap_or(false)
    }

    /// Lets the desktop ask the user and reads the picture they allowed. Blocks
    /// until then.
    ///
    /// # Errors
    /// [`DesktopError::Os`] if the user does not allow it or does not answer,
    /// [`DesktopError::Ipc`] if the portal fails.
    pub fn screenshot(&self) -> Result<Picture> {
        static REQUESTS: AtomicU32 = AtomicU32::new(0);
        let token = format!(
            "nudgeling{}_{}",
            std::process::id(),
            REQUESTS.fetch_add(1, Ordering::Relaxed)
        );
        let bus = connect(self.address.as_deref()).map_err(failed)?;
        let sender = bus
            .unique_name()
            .map(|name| name.trim_start_matches(':').replace('.', "_"))
            .ok_or_else(|| failed("not on a bus"))?;
        // Where the answer comes from, as the portal documents it.
        let request = format!("{PATH}/request/{sender}/{token}");
        let started = SystemTime::now();
        let (asking, path) = (bus.clone(), request.clone());
        let answer = in_time(self.patience, move || ask(&asking, &path, &token));
        let Some(answer) = answer else {
            // Takes the window of the desktop away again.
            let _ = bus.call_method(Some(NAME), request.as_str(), Some(REQUEST), "Close", &());
            let _ = bus.close();
            return Err(DesktopError::Os {
                code: 0,
                message: "the user did not answer the window of the desktop".into(),
            });
        };
        match answer.map_err(failed)? {
            (0, results) => {
                let uri = results
                    .get("uri")
                    .and_then(|v| <&str>::try_from(v).ok())
                    .ok_or_else(|| failed("no file in the answer"))?;
                let file = file_of(uri).ok_or_else(|| failed("the answer names no file"))?;
                let picture = read(&file);
                remove_new(&file, started);
                picture
            }
            (1, _) => Err(DesktopError::Os {
                code: 1,
                message: "the user did not allow the picture".into(),
            }),
            (code, _) => Err(failed(format!("it gave up with code {code}"))),
        }
    }
}

type Answer = (u32, HashMap<String, OwnedValue>);

/// Calls the portal and waits for its signal on `request`.
fn ask(bus: &Connection, request: &str, token: &str) -> zbus::Result<Answer> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(REQUEST)?
        .member("Response")?
        .path(ObjectPath::try_from(request)?)?
        .build();
    // Listens before it asks, so that a quick answer is not lost.
    let answers = MessageIterator::for_match_rule(rule, bus, Some(4))?;
    let options = HashMap::from([
        ("handle_token", Value::from(token)),
        // The window of the desktop: the user chooses what is in the picture.
        ("interactive", Value::from(true)),
    ]);
    bus.call_method(
        Some(NAME),
        PATH,
        Some(SCREENSHOT),
        "Screenshot",
        &("", options),
    )?;
    // Anybody on the bus could send a signal there; only the portal counts.
    let portal = zbus::blocking::fdo::DBusProxy::new(bus)?.get_name_owner(NAME.try_into()?)?;
    for message in answers {
        let message = message?;
        if message.header().sender().map(|s| s.as_str()) == Some(portal.as_str()) {
            return message.body().deserialize();
        }
    }
    Err(zbus::Error::Failure("the bus went away".into()))
}

/// The path of a `file://` address.
fn file_of(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt as _;
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(rest.len());
    let mut left = rest.bytes();
    while let Some(byte) = left.next() {
        if byte == b'%' {
            let digit = |b: Option<u8>| char::from(b?).to_digit(16);
            let value = digit(left.next())? * 16 + digit(left.next())?;
            bytes.push(u8::try_from(value).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

fn read(file: &Path) -> Result<Picture> {
    let mut data = Vec::new();
    std::fs::File::open(file)
        .and_then(|f| f.take(LARGEST_FILE).read_to_end(&mut data))
        .map_err(|err| failed(format!("cannot read the picture: {err}")))?;
    let decoded = image::load_from_memory(&data)
        .map_err(|err| failed(format!("unreadable picture: {err}")))?
        .into_rgb8();
    Ok(Picture {
        width: decoded.width(),
        height: decoded.height(),
        rgb: decoded.into_raw(),
    })
}

/// The picture is not kept. Only a file written for this request is removed,
/// never one that was there before.
fn remove_new(file: &Path, started: SystemTime) {
    // File systems round the time.
    let from = started - Duration::from_secs(2);
    let is_new = std::fs::symlink_metadata(file)
        .is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|at| at >= from));
    if !is_new {
        tracing::warn!("the portal's picture is an older file, it stays");
    } else if let Err(err) = std::fs::remove_file(file) {
        tracing::warn!(%err, "the portal's picture cannot be removed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_addresses() {
        let path = |uri| file_of(uri).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(
            path("file:///tmp/a%20b%C3%A4.png"),
            Some("/tmp/a bä.png".into())
        );
        assert_eq!(path("file://localhost/x.png"), Some("/x.png".into()));
        assert_eq!(path("file://elsewhere/x.png"), None);
        assert_eq!(path("https://x/y.png"), None);
        assert_eq!(path("file:///a%2"), None);
    }

    #[test]
    fn keeps_files_that_were_there() {
        let folder = std::env::temp_dir().join(format!("nudgeling-portal-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let file = folder.join("picture.png");
        std::fs::write(&file, "x").expect("file");
        remove_new(&file, SystemTime::now() + Duration::from_secs(60));
        assert!(file.exists());
        remove_new(&file, SystemTime::now());
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}

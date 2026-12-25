//! What plays right now, over D-Bus (MPRIS). Browsers and players offer it for
//! the media keys.

use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::blocking::fdo::DBusProxy;
use zbus::zvariant::{Array, OwnedValue, Value};

use crate::Playing;

const PLAYERS: &str = "org.mpris.MediaPlayer2.";
/// A player that hangs is left out.
const PATIENCE: Duration = Duration::from_millis(500);

type Fields = HashMap<String, OwnedValue>;

/// Waits for other programs: may block.
pub(crate) fn playing() -> zbus::Result<Option<Playing>> {
    ask(Builder::session()?)
}

/// Like the desktop does it, with the bus at `address`.
///
/// # Errors
/// The bus cannot be reached.
pub fn playing_at(address: &str) -> zbus::Result<Option<Playing>> {
    ask(Builder::address(address)?)
}

fn ask(bus: Builder<'_>) -> zbus::Result<Option<Playing>> {
    let bus = bus.method_timeout(PATIENCE).build()?;
    let names = DBusProxy::new(&bus)?.list_names()?;
    Ok(names
        .iter()
        .filter_map(|name| Some((name.as_str(), name.as_str().strip_prefix(PLAYERS)?)))
        .find_map(|(name, app)| read(&bus, name, app)))
}

/// `None` if it is paused, does not answer or has no title.
fn read(bus: &Connection, name: &str, app: &str) -> Option<Playing> {
    let player: Fields = bus
        .call_method(
            Some(name),
            "/org/mpris/MediaPlayer2",
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &"org.mpris.MediaPlayer2.Player",
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    if text(player.get("PlaybackStatus")) != "Playing" {
        return None;
    }
    let about = Fields::try_from(player.get("Metadata")?.try_clone().ok()?).ok()?;
    let title = text(about.get("xesam:title"));
    (!title.is_empty()).then(|| Playing {
        title,
        artist: text(about.get("xesam:artist")),
        album: text(about.get("xesam:album")),
        app_id: app.to_owned(),
        // Nobody tells.
        is_video: false,
    })
}

/// A text, or a list of them; empty if it is neither.
fn text(value: Option<&OwnedValue>) -> String {
    fn list(array: &Array<'_>) -> String {
        let texts: Vec<&str> = array
            .iter()
            .filter_map(|one| match one {
                Value::Str(text) => Some(text.trim()),
                _ => None,
            })
            .filter(|text| !text.is_empty())
            .collect();
        texts.join(", ")
    }
    match value.map(|v| &**v) {
        Some(Value::Str(text)) => text.trim().to_owned(),
        Some(Value::Array(array)) => list(array),
        _ => String::new(),
    }
}

//! Hyprland backend via its request socket (`.socket.sock`).
//!
//! Notes:
//! * Coordinates are Hyprland *layout* coordinates (logical pixels). With
//!   fractional scaling the stage must apply the monitor scale.
//! * Only **floating** windows can be moved freely; tiled windows are
//!   reported as [`DesktopError::WindowStateRefused`].

use std::collections::HashSet;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};
use serde::Deserialize;
use serde_json::Value;

use super::SessionEnv;
use crate::{BackendKind, Capabilities, DesktopAdapter, DesktopError, Picture, Result, WindowInfo};

const IO_TIMEOUT: Duration = Duration::from_millis(250);

/// Hyprland IPC adapter.
#[derive(Debug)]
pub struct HyprlandDesktop {
    socket: PathBuf,
    excluded: Mutex<HashSet<u32>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Client {
    address: String,
    #[serde(default)]
    mapped: bool,
    #[serde(default)]
    hidden: bool,
    at: [i32; 2],
    size: [i32; 2],
    #[serde(default)]
    floating: bool,
    #[serde(default)]
    fullscreen: Value,
    #[serde(default)]
    pid: i64,
    #[serde(default)]
    class: String,
    #[serde(default)]
    title: String,
    #[serde(default, rename = "focusHistoryID")]
    focus_history_id: i64,
}

#[derive(Debug, Deserialize)]
struct CursorPos {
    x: i32,
    y: i32,
}

/// The mode 1 is only maximized.
fn covers_monitor(value: &Value) -> bool {
    match value {
        Value::Bool(on) => *on,
        other => other.as_i64().is_some_and(|mode| mode & 2 != 0),
    }
}

/// Hyprland reports `fullscreen` as bool (old) or mode int (new, 0 = none).
fn is_fullscreen_value(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64().is_some_and(|n| n != 0),
        _ => false,
    }
}

fn parse_address(address: &str) -> Option<WindowId> {
    let hex = address.strip_prefix("0x").unwrap_or(address);
    u64::from_str_radix(hex, 16).ok().map(WindowId)
}

impl HyprlandDesktop {
    /// Locates the Hyprland socket and verifies it answers.
    ///
    /// # Errors
    /// [`DesktopError::Ipc`] if the socket is missing or does not respond.
    pub fn connect(env: &SessionEnv) -> Result<Self> {
        let signature = env
            .hyprland_signature
            .as_deref()
            .ok_or_else(|| DesktopError::Ipc("HYPRLAND_INSTANCE_SIGNATURE not set".into()))?;
        let candidates = env
            .runtime_dir
            .iter()
            .map(|dir| {
                PathBuf::from(dir)
                    .join("hypr")
                    .join(signature)
                    .join(".socket.sock")
            })
            .chain(std::iter::once(
                PathBuf::from("/tmp/hypr")
                    .join(signature)
                    .join(".socket.sock"),
            ));
        for socket in candidates {
            if socket.exists() {
                let adapter = Self {
                    socket,
                    excluded: Mutex::new(HashSet::new()),
                };
                adapter.request("version")?;
                return Ok(adapter);
            }
        }
        Err(DesktopError::Ipc("Hyprland socket not found".into()))
    }

    fn request(&self, command: &str) -> Result<String> {
        let ipc = |e: std::io::Error| DesktopError::Ipc(format!("{command}: {e}"));
        let mut stream = UnixStream::connect(&self.socket).map_err(ipc)?;
        stream.set_read_timeout(Some(IO_TIMEOUT)).map_err(ipc)?;
        stream.set_write_timeout(Some(IO_TIMEOUT)).map_err(ipc)?;
        stream.write_all(command.as_bytes()).map_err(ipc)?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply).map_err(ipc)?;
        Ok(reply)
    }

    fn request_json<T: for<'de> Deserialize<'de>>(&self, command: &str) -> Result<T> {
        let reply = self.request(command)?;
        serde_json::from_str(&reply)
            .map_err(|e| DesktopError::Ipc(format!("{command}: malformed reply: {e}")))
    }

    fn clients(&self) -> Result<Vec<Client>> {
        self.request_json("j/clients")
    }

    /// All but our own, the last one used first.
    fn foreign_clients(&self) -> Result<Vec<Client>> {
        let excluded = self
            .excluded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut clients = self.clients()?;
        clients.sort_by_key(|c| c.focus_history_id);
        clients.retain(|c| {
            let is_own = u32::try_from(c.pid).is_ok_and(|pid| excluded.contains(&pid));
            c.mapped && !c.hidden && !is_own
        });
        Ok(clients)
    }

    fn to_info(client: &Client) -> Option<WindowInfo> {
        Some(WindowInfo {
            id: parse_address(&client.address)?,
            title: client.title.clone(),
            app_id: client.class.clone(),
            process_id: u32::try_from(client.pid).unwrap_or(0),
            rect: ScreenRect::new(client.at[0], client.at[1], client.size[0], client.size[1]),
            is_maximized: is_fullscreen_value(&client.fullscreen),
            is_foreground: client.focus_history_id == 0,
        })
    }
}

impl DesktopAdapter for HyprlandDesktop {
    fn backend(&self) -> BackendKind {
        BackendKind::Hyprland
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            idle_time: false,
            key_presses: false,
            capture: false,
            capture_screen: super::portal::found(),
            ..Capabilities::FULL
        }
    }

    fn capture_screen(&self) -> Result<Picture> {
        super::portal::capture(self.backend())
    }

    fn get_visible_windows(&self) -> Result<Vec<WindowInfo>> {
        Ok(self
            .foreign_clients()?
            .iter()
            .filter_map(Self::to_info)
            .collect())
    }

    fn set_window_position(&self, id: WindowId, top_left: ScreenPoint) -> Result<()> {
        let client = self
            .clients()?
            .into_iter()
            .find(|c| parse_address(&c.address) == Some(id))
            .ok_or(DesktopError::WindowNotFound(id))?;
        if !client.floating {
            return Err(DesktopError::WindowStateRefused {
                window: id,
                reason: "tiled (only floating windows can be moved)",
            });
        }
        let reply = self.request(&format!(
            "dispatch movewindowpixel exact {} {},address:{}",
            top_left.x, top_left.y, client.address
        ))?;
        if reply.trim() == "ok" {
            Ok(())
        } else {
            Err(DesktopError::Ipc(format!(
                "movewindowpixel: {}",
                reply.trim()
            )))
        }
    }

    fn is_fullscreen_active(&self) -> Result<bool> {
        let active: Value = self.request_json("j/activewindow")?;
        Ok(active.get("fullscreen").is_some_and(is_fullscreen_value))
    }

    fn fullscreen_windows(&self) -> Result<Vec<ScreenRect>> {
        Ok(self
            .foreign_clients()?
            .iter()
            .filter(|c| covers_monitor(&c.fullscreen))
            .filter_map(Self::to_info)
            .map(|w| w.rect)
            .collect())
    }

    fn get_cursor_position(&self) -> Result<ScreenPoint> {
        let pos: CursorPos = self.request_json("j/cursorpos")?;
        Ok(ScreenPoint::new(pos.x, pos.y))
    }

    fn exclude_process(&self, process_id: u32) {
        self.excluded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(process_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clients_json() {
        let json = r#"[{"address":"0x55aa10","mapped":true,"hidden":false,"at":[10,20],
            "size":[300,200],"floating":true,"fullscreen":0,"pid":42,"class":"kitty",
            "title":"shell","focusHistoryID":0}]"#;
        let clients: Vec<Client> = serde_json::from_str(json).expect("parse");
        let info = HyprlandDesktop::to_info(&clients[0]).expect("info");
        assert_eq!(info.id, WindowId(0x55aa10));
        assert_eq!(info.rect, ScreenRect::new(10, 20, 300, 200));
        assert!(info.is_foreground);
        assert!(!info.is_maximized);
    }

    #[test]
    fn fullscreen_formats() {
        assert!(is_fullscreen_value(&Value::Bool(true)));
        assert!(is_fullscreen_value(&serde_json::json!(2)));
        assert!(!is_fullscreen_value(&serde_json::json!(0)));
        let covers = [0, 1, 2, 3].map(|mode| covers_monitor(&serde_json::json!(mode)));
        assert_eq!(covers, [false, false, true, true]);
    }
}

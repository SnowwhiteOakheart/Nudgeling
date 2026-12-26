//! Linux desktop adapters.
//!
//! Wayland deliberately gives clients no access to other clients' windows.
//! Window control therefore requires a compositor-specific IPC channel:
//!
//! * **Hyprland** — UNIX socket IPC ([`HyprlandDesktop`]), implemented.
//! * **KDE Plasma (KWin)** — a KWin script loaded via D-Bus ([`KWinDesktop`]).
//! * **X11** with any EWMH window manager — [`X11Desktop`].
//! * **GNOME/Mutter on Wayland, others** — [`FallbackDesktop`].
//!
//! Every adapter is crash-free: missing access yields
//! [`DesktopError::Unsupported`] and empty [`Capabilities`].

pub(crate) mod camera;
mod hyprland;
mod kwin;
mod media;
mod portal;
mod x11;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use nudgeling_protocol::{ScreenPoint, WindowId};

pub use hyprland::HyprlandDesktop;
pub use kwin::KWinDesktop;
pub use media::playing_at;
pub use portal::Portal;
pub use x11::X11Desktop;

use crate::{
    BackendKind, Capabilities, DesktopAdapter, DesktopError, Picture, Playing, Power,
    ProcessorTime, Result, WindowInfo,
};

/// Relevant session environment variables (separated for testability).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionEnv {
    /// `XDG_SESSION_TYPE` (`wayland`, `x11`, ...).
    pub session_type: Option<String>,
    /// `XDG_CURRENT_DESKTOP` (`KDE`, `GNOME`, `Hyprland`, ...).
    pub current_desktop: Option<String>,
    /// `HYPRLAND_INSTANCE_SIGNATURE`.
    pub hyprland_signature: Option<String>,
    /// `XDG_RUNTIME_DIR`.
    pub runtime_dir: Option<String>,
}

impl SessionEnv {
    /// Reads the variables from the process environment.
    #[must_use]
    pub fn from_process() -> Self {
        let get = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
        Self {
            session_type: get("XDG_SESSION_TYPE"),
            current_desktop: get("XDG_CURRENT_DESKTOP"),
            hyprland_signature: get("HYPRLAND_INSTANCE_SIGNATURE"),
            runtime_dir: get("XDG_RUNTIME_DIR"),
        }
    }

    /// Wayland, where programs cannot take pictures of the screen themselves.
    #[must_use]
    pub fn is_wayland(&self) -> bool {
        self.session_type.as_deref() == Some("wayland") || self.hyprland_signature.is_some()
    }

    /// Classifies the session into the backend that should be tried.
    #[must_use]
    pub fn preferred_backend(&self) -> BackendKind {
        let desktop = self
            .current_desktop
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if self.hyprland_signature.is_some() || desktop.contains("hyprland") {
            BackendKind::Hyprland
        } else if self.session_type.as_deref() == Some("x11") {
            BackendKind::X11
        } else if desktop.contains("kde") {
            BackendKind::KWin
        } else {
            BackendKind::Fallback
        }
    }
}

/// Detects the compositor and returns the best adapter. Never panics.
#[must_use]
pub fn detect() -> Arc<dyn DesktopAdapter> {
    let env = SessionEnv::from_process();
    if env.is_wayland() {
        portal::look_for();
    }
    match env.preferred_backend() {
        BackendKind::Hyprland => match HyprlandDesktop::connect(&env) {
            Ok(adapter) => return Arc::new(adapter),
            Err(err) => tracing::warn!(%err, "Hyprland detected but IPC unavailable"),
        },
        BackendKind::KWin => match KWinDesktop::connect() {
            Ok(adapter) => return Arc::new(adapter),
            Err(err) => tracing::warn!(%err, "KDE detected but KWin is out of reach"),
        },
        BackendKind::X11 => match X11Desktop::connect() {
            Ok(adapter) => return Arc::new(adapter),
            Err(err) => tracing::warn!(%err, "X11 session, but its windows are out of reach"),
        },
        _ => tracing::warn!(
            desktop = ?env.current_desktop,
            "no supported compositor IPC found, window control disabled"
        ),
    }
    Arc::new(FallbackDesktop::new())
}

/// Adapter without any compositor access. All window operations return
/// [`DesktopError::Unsupported`]; the daemon degrades to pantomime mode.
#[derive(Debug, Default)]
pub struct FallbackDesktop {
    excluded: Mutex<HashSet<u32>>,
}

impl FallbackDesktop {
    /// Creates the fallback adapter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    const fn unsupported(operation: &'static str) -> DesktopError {
        DesktopError::Unsupported {
            backend: BackendKind::Fallback,
            operation,
            hint: "run Hyprland or KDE Plasma, or enable the compositor bridge",
        }
    }
}

impl DesktopAdapter for FallbackDesktop {
    fn backend(&self) -> BackendKind {
        BackendKind::Fallback
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            capture_screen: portal::found(),
            ..Capabilities::NONE
        }
    }

    fn capture_screen(&self) -> Result<Picture> {
        portal::capture(BackendKind::Fallback)
    }

    fn get_visible_windows(&self) -> Result<Vec<WindowInfo>> {
        Err(Self::unsupported("get_visible_windows"))
    }

    fn window_info(&self, _id: WindowId) -> Result<WindowInfo> {
        Err(Self::unsupported("window_info"))
    }

    fn set_window_position(&self, _id: WindowId, _top_left: ScreenPoint) -> Result<()> {
        Err(Self::unsupported("set_window_position"))
    }

    fn is_fullscreen_active(&self) -> Result<bool> {
        Err(Self::unsupported("is_fullscreen_active"))
    }

    fn get_cursor_position(&self) -> Result<ScreenPoint> {
        Err(Self::unsupported("get_cursor_position"))
    }

    fn exclude_process(&self, process_id: u32) {
        self.excluded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(process_id);
    }
}

/// The battery of the computer itself; `Some(None)` if there is none.
#[allow(clippy::option_option)]
pub(crate) fn power() -> Option<Option<Power>> {
    let read = |path: std::path::PathBuf| {
        std::fs::read_to_string(path)
            .map(|text| text.trim().to_owned())
            .ok()
    };
    for entry in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        let folder = entry.path();
        let is_battery = read(folder.join("type")).is_some_and(|t| t == "Battery");
        // Mice and keyboards have batteries as well.
        if !is_battery || read(folder.join("scope")).is_some_and(|s| s == "Device") {
            continue;
        }
        let Some(percent) = read(folder.join("capacity")).and_then(|c| c.parse::<u8>().ok()) else {
            continue;
        };
        let status = read(folder.join("status")).unwrap_or_default();
        return Some(Some(Power {
            percent: percent.min(100),
            is_plugged_in: status != "Discharging",
        }));
    }
    Some(None)
}

/// Asks the players on the session bus.
pub(crate) fn now_playing() -> Result<Option<Playing>> {
    media::playing().map_err(|err| DesktopError::Ipc(format!("media players: {err}")))
}

/// Total and used memory of the largest card; only the driver for AMD tells.
pub(crate) fn graphics_memory() -> Option<(u64, u64)> {
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).ok()?.trim().parse().ok();
    std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let device = entry.path().join("device");
            let total: u64 = read(device.join("mem_info_vram_total"))?;
            Some((total, read(device.join("mem_info_vram_used"))?))
        })
        .max()
}

/// Start of the system (s) and of the process after it (ticks), as one number.
pub(crate) fn process_started(process_id: u32) -> Option<u64> {
    let read = |path: String| std::fs::read_to_string(path).ok();
    parse_started(
        &read("/proc/stat".into())?,
        &read(format!("/proc/{process_id}/stat"))?,
    )
}

fn parse_started(system: &str, process: &str) -> Option<u64> {
    let booted = system
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?;
    // The name in brackets may hold anything, even brackets.
    let (_, after_name) = process.rsplit_once(')')?;
    let ticks: u64 = after_name.split_whitespace().nth(19)?.parse().ok()?;
    let booted: u64 = booted.trim().parse().ok()?;
    Some((booted << 32).wrapping_add(ticks))
}

/// From the first line of `/proc/stat`.
pub(crate) fn processor_time() -> Option<ProcessorTime> {
    parse_stat(&std::fs::read_to_string("/proc/stat").ok()?)
}

fn parse_stat(stat: &str) -> Option<ProcessorTime> {
    let line = stat.lines().find_map(|line| line.strip_prefix("cpu "))?;
    // user nice system idle iowait irq softirq steal; the rest is counted
    // among them already.
    let times: Vec<u64> = line
        .split_whitespace()
        .take(8)
        .map_while(|t| t.parse().ok())
        .collect();
    let total: u64 = times.iter().sum();
    let idle = times.get(3)? + times.get(4).unwrap_or(&0);
    Some(ProcessorTime {
        busy: total - idle,
        total,
    })
}

/// Lets the program of `command` end when the thread that starts it ends,
/// however that happens.
pub fn end_with_this_process(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt as _;
    // SAFETY: runs between fork and exec; it only makes one system call, which
    // is async-signal-safe and allocates nothing.
    unsafe {
        command.pre_exec(|| {
            rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::KILL))
                .map_err(Into::into)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_processor_time() {
        let stat = "cpu  10 0 10 70 10 0 0 0 5 0\ncpu0 1 2 3 4\n";
        let time = parse_stat(stat).expect("time");
        assert_eq!((time.busy, time.total), (20, 100));
        assert_eq!(parse_stat("intr 5"), None);
    }

    #[test]
    fn reads_when_a_process_started() {
        let rest = "S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 4321 20 21";
        let system = "cpu 1 2\nbtime 1700000000\nprocesses 5\n";
        let started = parse_started(system, &format!("77 (a) name) {rest}"));
        assert_eq!(started, Some((1_700_000_000 << 32) + 4321));
        assert_eq!(parse_started(system, "77 (a) S 1"), None);
        assert_eq!(parse_started("", "77 (a) S 1"), None);
    }

    #[test]
    fn classify_sessions() {
        let hypr = SessionEnv {
            hyprland_signature: Some("abc".into()),
            ..SessionEnv::default()
        };
        assert_eq!(hypr.preferred_backend(), BackendKind::Hyprland);

        let kde = SessionEnv {
            session_type: Some("wayland".into()),
            current_desktop: Some("KDE".into()),
            ..SessionEnv::default()
        };
        assert_eq!(kde.preferred_backend(), BackendKind::KWin);

        let kde_on_x11 = SessionEnv {
            session_type: Some("x11".into()),
            ..kde
        };
        assert_eq!(kde_on_x11.preferred_backend(), BackendKind::X11);

        let gnome = SessionEnv {
            session_type: Some("wayland".into()),
            current_desktop: Some("GNOME".into()),
            ..SessionEnv::default()
        };
        assert_eq!(gnome.preferred_backend(), BackendKind::Fallback);
    }

    #[test]
    fn fallback_never_panics() {
        let desk = FallbackDesktop::new();
        assert!(desk.get_visible_windows().is_err());
        assert!(
            desk.set_window_position(WindowId(1), ScreenPoint::default())
                .is_err()
        );
        assert_eq!(desk.capabilities(), Capabilities::NONE);
    }
}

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

mod hyprland;
mod kwin;
mod x11;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use nudgeling_protocol::{ScreenPoint, WindowId};

pub use hyprland::HyprlandDesktop;
pub use kwin::KWinDesktop;
pub use x11::X11Desktop;

use crate::{BackendKind, Capabilities, DesktopAdapter, DesktopError, Result, WindowInfo};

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
        Capabilities::NONE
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

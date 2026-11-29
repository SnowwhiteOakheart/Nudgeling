//! KDE Plasma / KWin backend.
//!
//! KWin exposes window geometry only to *KWin scripts*. The planned bridge:
//!
//! 1. Load a bundled JS script through D-Bus
//!    (`org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript`).
//! 2. The script registers a D-Bus object `org.nudgeling.KWinBridge`
//!    exposing `ListWindows`, `MoveWindow(id, x, y)` and `ActiveFullscreen`.
//! 3. This adapter calls that object via `zbus` (blocking connection).
//!
//! Until the bridge lands (see ROADMAP Phase 2) every operation reports
//! [`DesktopError::Unsupported`] — the daemon keeps running in pantomime mode.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use nudgeling_protocol::{ScreenPoint, WindowId};

use crate::{BackendKind, Capabilities, DesktopAdapter, DesktopError, Result, WindowInfo};

const HINT: &str = "KWin script bridge not available yet (planned: D-Bus via zbus)";

/// KWin adapter (bridge pending).
#[derive(Debug, Default)]
pub struct KWinDesktop {
    excluded: Mutex<HashSet<u32>>,
}

impl KWinDesktop {
    /// Creates the adapter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    const fn unsupported(operation: &'static str) -> DesktopError {
        DesktopError::Unsupported {
            backend: BackendKind::KWin,
            operation,
            hint: HINT,
        }
    }
}

impl DesktopAdapter for KWinDesktop {
    fn backend(&self) -> BackendKind {
        BackendKind::KWin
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

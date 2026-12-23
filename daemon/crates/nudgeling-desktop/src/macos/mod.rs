//! macOS adapter stub.
//!
//! Planned implementation: `CGWindowListCopyWindowInfo` for enumeration and
//! the Accessibility API (`AXUIElementSetAttributeValue` with
//! `kAXPositionAttribute`) for moves; requires the user to grant
//! Accessibility permission. Until then everything is `Unsupported`.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use nudgeling_protocol::{ScreenPoint, WindowId};

use crate::{BackendKind, Capabilities, DesktopAdapter, DesktopError, Result, WindowInfo};

const HINT: &str = "macOS backend not implemented yet (planned: CoreGraphics + Accessibility API)";

/// macOS adapter (stub).
#[derive(Debug, Default)]
pub struct MacDesktop {
    excluded: Mutex<HashSet<u32>>,
}

impl MacDesktop {
    /// Creates the stub adapter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    const fn unsupported(operation: &'static str) -> DesktopError {
        DesktopError::Unsupported {
            backend: BackendKind::MacOs,
            operation,
            hint: HINT,
        }
    }
}

impl DesktopAdapter for MacDesktop {
    fn backend(&self) -> BackendKind {
        BackendKind::MacOs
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_everything_without_a_crash() {
        let desk = MacDesktop::new();
        desk.exclude_process(1);
        assert_eq!(desk.capabilities(), Capabilities::NONE);
        assert!(desk.get_visible_windows().is_err());
        let error = desk
            .set_window_position(WindowId(1), ScreenPoint::new(0, 0))
            .expect_err("not implemented");
        assert!(error.is_permanent());
    }
}

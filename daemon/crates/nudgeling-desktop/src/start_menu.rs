//! The programs the user has in their start menu. Windows only so far.

use crate::{DesktopError, Result};

/// A program in the start menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartMenuEntry {
    /// As the user reads it, in their language.
    pub name: String,
    /// What the system calls it.
    pub id: String,
}

/// Whether the start menu can be read on this system.
#[must_use]
pub const fn has_start_menu() -> bool {
    cfg!(windows)
}

/// Everything in the start menu, also what is no program (documents, web
/// pages). May block for a moment.
///
/// # Errors
/// The system does not tell.
pub fn start_menu() -> Result<Vec<StartMenuEntry>> {
    #[cfg(windows)]
    return crate::windows::start_menu::all().map_err(failed);
    #[cfg(not(windows))]
    Err(unsupported())
}

/// Starts the entry with this id, as if the user clicked it.
///
/// # Errors
/// There is none, or it cannot be started.
pub fn start_entry(id: &str) -> Result<()> {
    #[cfg(windows)]
    return crate::windows::start_menu::start(id).map_err(failed);
    #[cfg(not(windows))]
    {
        let _ = id;
        Err(unsupported())
    }
}

#[cfg(windows)]
#[allow(clippy::needless_pass_by_value)]
fn failed(err: windows::core::Error) -> DesktopError {
    DesktopError::Os {
        code: i64::from(err.code().0),
        message: err.message(),
    }
}

#[cfg(not(windows))]
fn unsupported() -> DesktopError {
    DesktopError::Os {
        code: -1,
        message: "no start menu on this system".into(),
    }
}

use nudgeling_protocol::WindowId;

use crate::BackendKind;

/// Errors produced by [`crate::DesktopAdapter`] implementations.
#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    /// The backend cannot perform this operation on this system.
    #[error("{operation} is not supported by the {backend} backend: {hint}")]
    Unsupported {
        /// Active backend.
        backend: BackendKind,
        /// Operation name, e.g. `"set_window_position"`.
        operation: &'static str,
        /// Human-readable hint how to enable it.
        hint: &'static str,
    },

    /// The window does not exist (anymore) or is not visible.
    #[error("window {0} not found")]
    WindowNotFound(WindowId),

    /// The window exists but its state forbids the operation.
    #[error("window {window} refused operation: {reason}")]
    WindowStateRefused {
        /// Window.
        window: WindowId,
        /// Reason, e.g. `"maximized"`.
        reason: &'static str,
    },

    /// The OS denied access (e.g. elevated target window and UIPI).
    #[error("access to window {0} denied by the OS")]
    AccessDenied(WindowId),

    /// A raw OS error.
    #[error("OS error {code}: {message}")]
    Os {
        /// Platform error code.
        code: i64,
        /// Message.
        message: String,
    },

    /// Compositor IPC failed (socket, D-Bus, malformed reply).
    #[error("compositor IPC error: {0}")]
    Ipc(String),
}

impl DesktopError {
    /// `true` for errors that will not go away by retrying.
    #[must_use]
    pub const fn is_permanent(&self) -> bool {
        matches!(
            self,
            Self::Unsupported { .. } | Self::AccessDenied(_) | Self::WindowNotFound(_)
        )
    }
}

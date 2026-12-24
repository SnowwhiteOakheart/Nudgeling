use nudgeling_protocol::{ScreenRect, WindowId};

/// Identifies the active desktop backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackendKind {
    /// Win32 API.
    Win32,
    /// Hyprland IPC socket.
    Hyprland,
    /// KDE Plasma KWin (scripting via D-Bus).
    KWin,
    /// X11 session with an EWMH window manager.
    X11,
    /// No compositor access; read-only/no-op.
    Fallback,
    /// macOS Accessibility API (stub).
    MacOs,
    /// In-memory test double.
    Mock,
}

impl BackendKind {
    /// Wayland compositors show programs the pointer only above their own
    /// windows, so the stage needs to be told where it is.
    #[must_use]
    pub const fn hides_cursor_from_clients(self) -> bool {
        matches!(self, Self::Hyprland | Self::KWin)
    }
}

impl std::fmt::Display for BackendKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Win32 => "win32",
            Self::Hyprland => "hyprland",
            Self::KWin => "kwin",
            Self::X11 => "x11",
            Self::Fallback => "fallback",
            Self::MacOs => "macos",
            Self::Mock => "mock",
        };
        f.write_str(name)
    }
}

/// Feature flags advertised by an adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Capabilities {
    /// [`crate::DesktopAdapter::get_visible_windows`] works.
    pub enumerate_windows: bool,
    /// [`crate::DesktopAdapter::set_window_position`] works.
    pub move_windows: bool,
    /// [`crate::DesktopAdapter::set_window_rect`] works.
    pub resize_windows: bool,
    /// [`crate::DesktopAdapter::is_fullscreen_active`] works.
    pub detect_fullscreen: bool,
    /// [`crate::DesktopAdapter::get_cursor_position`] works.
    pub cursor_position: bool,
    /// [`crate::DesktopAdapter::idle_time`] works.
    pub idle_time: bool,
    /// [`crate::DesktopAdapter::capture_window`] works.
    pub capture: bool,
}

impl Capabilities {
    /// Everything supported.
    pub const FULL: Self = Self {
        enumerate_windows: true,
        move_windows: true,
        resize_windows: true,
        detect_fullscreen: true,
        cursor_position: true,
        idle_time: true,
        capture: true,
    };

    /// Nothing supported.
    pub const NONE: Self = Self {
        enumerate_windows: false,
        move_windows: false,
        resize_windows: false,
        detect_fullscreen: false,
        cursor_position: false,
        idle_time: false,
        capture: false,
    };
}

/// Snapshot of a top-level window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// Backend window id.
    pub id: WindowId,
    /// Window title.
    pub title: String,
    /// Application id / window class (e.g. `"Notepad"`, `"firefox"`).
    pub app_id: String,
    /// Owning process id (0 if unknown).
    pub process_id: u32,
    /// Visible frame in physical desktop pixels.
    pub rect: ScreenRect,
    /// Window is maximized (cannot be pushed).
    pub is_maximized: bool,
    /// Window currently has keyboard focus.
    pub is_foreground: bool,
}

/// An icon on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopIcon {
    /// Its label.
    pub name: String,
    /// About where its picture is, physical desktop pixels.
    pub rect: ScreenRect,
    /// The system's recycle bin.
    pub is_recycle_bin: bool,
}

/// Picture of an icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconPicture {
    /// Pixels per row and rows.
    pub side: u16,
    /// `0xAARRGGBB`, multiplied by alpha, rows from the top.
    pub pixels: Vec<u32>,
}

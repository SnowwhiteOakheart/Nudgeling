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
    /// [`crate::DesktopAdapter::key_presses`] works.
    pub key_presses: bool,
    /// [`crate::DesktopAdapter::capture_window`] works.
    pub capture: bool,
    /// [`crate::DesktopAdapter::capture_screen`] works.
    pub capture_screen: bool,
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
        key_presses: true,
        capture: true,
        capture_screen: true,
    };

    /// Nothing supported.
    pub const NONE: Self = Self {
        enumerate_windows: false,
        move_windows: false,
        resize_windows: false,
        detect_fullscreen: false,
        cursor_position: false,
        idle_time: false,
        key_presses: false,
        capture: false,
        capture_screen: false,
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

/// What a browser or player plays right now, in its own words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Playing {
    /// Name of the song or video; never empty.
    pub title: String,
    /// Who made it, for videos usually the channel; may be empty.
    pub artist: String,
    /// Usually empty for videos.
    pub album: String,
    /// The program that plays it, in the words of the system.
    pub app_id: String,
    /// The program calls it a video. Browsers do not tell.
    pub is_video: bool,
}

/// The computer's battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    /// How full it is, `0..=100`.
    pub percent: u8,
    /// It is not needed right now.
    pub is_plugged_in: bool,
}

/// Two readings tell how busy the processors were in between. The unit is up
/// to the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProcessorTime {
    /// Time spent working.
    pub busy: u64,
    /// All time.
    pub total: u64,
}

impl ProcessorTime {
    /// Share of the time since `before` spent working, `0.0..=1.0`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn load_since(self, before: Self) -> f32 {
        let total = self.total.saturating_sub(before.total).max(1);
        let busy = self.busy.saturating_sub(before.busy);
        (busy as f64 / total as f64).min(1.0) as f32
    }
}

/// What lies uppermost at some point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The desktop, maybe an icon on it.
    Desktop,
    /// This window.
    Window(WindowId),
    /// Something else: the taskbar, a menu, the buddy itself.
    Other,
}

/// An icon on the desktop.
#[derive(Clone, PartialEq, Eq)]
pub struct DesktopIcon {
    /// Opaque key for [`crate::DesktopAdapter::icon_picture`]. It can contain a
    /// path, so it is never logged.
    pub id: String,
    /// Name as shown below the icon. Private to the user like the key.
    pub name: String,
    /// The picture of the icon without its name, physical desktop pixels.
    pub rect: ScreenRect,
    /// The system's recycle bin.
    pub is_recycle_bin: bool,
}

impl std::fmt::Debug for DesktopIcon {
    /// Never the key or the name.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DesktopIcon")
            .field("rect", &self.rect)
            .field("is_recycle_bin", &self.is_recycle_bin)
            .finish_non_exhaustive()
    }
}

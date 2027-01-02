//! # nudgeling-desktop
//!
//! Platform abstraction for reading and moving real OS windows.
//!
//! The central item is the [`DesktopAdapter`] trait. Use
//! [`platform_adapter`] to obtain the best adapter for the running system:
//!
//! | Platform        | Adapter                                   | Window moves |
//! |-----------------|-------------------------------------------|--------------|
//! | Windows         | [`windows::Win32Desktop`] (Win32 API)     | yes          |
//! | Linux/Hyprland  | `linux::HyprlandDesktop` (IPC socket)     | floating only|
//! | Linux/KDE       | `linux::KWinDesktop` (planned: D-Bus)     | not yet      |
//! | Linux/other     | `linux::FallbackDesktop`                  | no           |
//! | macOS           | `macos::MacDesktop` (stub)                | no           |
//!
//! Adapters never panic on missing compositor support; they report
//! [`DesktopError::Unsupported`] and advertise what they can do through
//! [`Capabilities`], so the daemon can degrade gracefully (e.g. the avatar
//! only pantomimes a push).
//!
//! All methods are synchronous and fast (no blocking on other processes'
//! message queues); they may be called directly from async tasks.

mod autostart;
mod camera;
mod clipboard;
mod computer;
mod controls;
mod error;
mod keys;
mod location;
mod mock;
mod start_menu;
mod store;
mod tray;
mod types;

mod icon_picture;
mod picture;
mod raw_microphone;
mod reading;

#[cfg(target_os = "linux")]
pub mod linux;
// Tests build the stub on every system, so that it cannot fall behind.
#[cfg(any(target_os = "macos", test))]
pub mod macos;
#[cfg(windows)]
pub mod windows;

use std::sync::Arc;
use std::time::Duration;

pub use autostart::Autostart;
pub use camera::{Camera, CameraError, SystemCamera};
pub use computer::{
    GraphicsCard, GraphicsMemory, free_space, graphics_cards, graphics_memory, has_cpp_runtime,
    menu_language, set_aside,
};
pub use controls::{Control, ControlKind};
pub use error::DesktopError;
pub use icon_picture::IconPicture;
pub use keys::{HotKey, KeyChord, can_watch_keys, is_held, pressed};
pub use location::{Location, LocationError, Locator, SystemLocator};
pub use mock::MockDesktop;
pub use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};
pub use picture::Picture;
pub use raw_microphone::RawMicrophone;
pub use reading::{ReadingError, read_picture, reads_pictures};
pub use start_menu::{StartMenuEntry, has_start_menu, start_entry, start_menu};
pub use store::{StorePackage, bring_cpp_runtime, store_package};
pub use tray::{OnTrayEvent, Tray, TrayEntry, TrayEvent};
pub use types::{
    BackendKind, Capabilities, DesktopIcon, Hit, Playing, Power, ProcessorTime, WindowInfo,
};

/// Tells the user about an error of a program without a terminal and waits until
/// it is read. Elsewhere than on Windows it goes to stderr.
pub fn show_error(title: &str, text: &str) {
    #[cfg(windows)]
    windows::show_error(title, text);
    #[cfg(not(windows))]
    eprintln!("{title}: {text}");
}

/// Asks the user in a window of the system and waits for the answer. Elsewhere
/// than on Windows nobody can answer, that counts as no.
#[must_use]
pub fn ask(title: &str, question: &str) -> bool {
    #[cfg(windows)]
    return windows::ask(title, question);
    #[cfg(not(windows))]
    {
        let _ = (title, question);
        false
    }
}

/// Where the user keeps files, the most important first.
#[must_use]
pub fn user_folders() -> Vec<std::path::PathBuf> {
    #[cfg(windows)]
    return windows::installed::user_folders();
    #[cfg(not(windows))]
    {
        let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
            return Vec::new();
        };
        let inside = ["Desktop", "Documents", "Downloads", "Pictures"].map(|f| home.join(f));
        let mut all: Vec<_> = inside.into_iter().filter(|f| f.is_dir()).collect();
        all.push(home);
        all
    }
}

/// Opens `folder` in the file manager.
///
/// # Errors
/// There is none that could be started.
pub fn open_folder(folder: &std::path::Path) -> std::io::Result<()> {
    open(folder.as_os_str())
}

/// Opens the page `url` in the user's browser. Only for addresses of our own.
///
/// # Errors
/// There is nothing that could be started.
pub fn open_page(url: &str) -> std::io::Result<()> {
    open(url.as_ref())
}

fn open(what: &std::ffi::OsStr) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(what)
        .spawn()
        .map(drop)
}

/// Convenience result alias.
pub type Result<T, E = DesktopError> = std::result::Result<T, E>;

/// Read and manipulate top-level OS windows.
///
/// Implementations must be cheap to call at 60 Hz and must never block on an
/// unresponsive foreign window.
pub trait DesktopAdapter: Send + Sync + std::fmt::Debug {
    /// Which backend is active.
    fn backend(&self) -> BackendKind;

    /// What this adapter can actually do on the current system.
    fn capabilities(&self) -> Capabilities;

    /// Visible, user-facing top-level windows in front-to-back z-order.
    ///
    /// Excludes minimized, cloaked, tool and own (excluded-process) windows.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot enumerate windows.
    fn get_visible_windows(&self) -> Result<Vec<WindowInfo>>;

    /// Information about a single window.
    ///
    /// The default implementation searches [`Self::get_visible_windows`].
    ///
    /// # Errors
    /// [`DesktopError::WindowNotFound`] if the window is gone or hidden.
    fn window_info(&self, id: WindowId) -> Result<WindowInfo> {
        self.get_visible_windows()?
            .into_iter()
            .find(|w| w.id == id)
            .ok_or(DesktopError::WindowNotFound(id))
    }

    /// Moves a window so that the top-left corner of its **visible frame**
    /// (see [`WindowInfo::rect`]) ends up at `top_left`. Size is unchanged.
    ///
    /// # Errors
    /// * [`DesktopError::WindowNotFound`] — the window no longer exists.
    /// * [`DesktopError::WindowStateRefused`] — e.g. maximized/minimized.
    /// * [`DesktopError::AccessDenied`] — e.g. elevated window (UIPI).
    /// * [`DesktopError::Unsupported`] — backend cannot move windows.
    fn set_window_position(&self, id: WindowId, top_left: ScreenPoint) -> Result<()>;

    /// Moves and resizes a window so that its **visible frame** becomes `rect`.
    /// Only for windows whose size the user can change as well.
    ///
    /// # Errors
    /// As for [`Self::set_window_position`]; [`DesktopError::Unsupported`] by
    /// default.
    fn set_window_rect(&self, id: WindowId, rect: ScreenRect) -> Result<()> {
        let _ = (id, rect);
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "set_window_rect",
            hint: "windows keep their size here",
        })
    }

    /// Lets a window fill its monitor (`true`) or gives it the size back that
    /// it had before.
    ///
    /// # Errors
    /// As for [`Self::set_window_rect`].
    fn maximize_window(&self, id: WindowId, on: bool) -> Result<()> {
        let _ = (id, on);
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "maximize_window",
            hint: "windows keep their size here",
        })
    }

    /// `true` if the foreground window covers its whole monitor
    /// (games, videos, presentations). Used to suppress proactive actions.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell.
    fn is_fullscreen_active(&self) -> Result<bool>;

    /// Where windows cover a whole monitor right now, also those without the
    /// keyboard: a game keeps its monitor while the user clicks on another one.
    /// Windows that are only maximized do not count.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn fullscreen_windows(&self) -> Result<Vec<ScreenRect>> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "fullscreen_windows",
            hint: "the buddy may start in front of a game",
        })
    }

    /// Global cursor position in physical desktop pixels.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot query the cursor.
    fn get_cursor_position(&self) -> Result<ScreenPoint>;

    /// Time since the last keyboard or mouse input anywhere in the session.
    /// Only *that* there was input is known, never what it was.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn idle_time(&self) -> Result<Duration> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "idle_time",
            hint: "presence is only noticed when the user touches or talks to the buddy",
        })
    }

    /// The part of the monitor at `at` that windows fill when they are
    /// maximized: all but the taskbar.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn work_area(&self, _at: ScreenPoint) -> Result<ScreenRect> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "work_area",
            hint: "a usual taskbar is assumed",
        })
    }

    /// Where the clock of the taskbar is, as long as the taskbar can be seen.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn taskbar_clock(&self) -> Result<Option<ScreenRect>> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "taskbar_clock",
            hint: "nobody walks to the clock here",
        })
    }

    /// Starts or stops listening for [`Self::flashed`]. Off until somebody asks
    /// for it.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn watch_flashing(&self, on: bool) -> Result<()> {
        let _ = on;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "watch_flashing",
            hint: "nobody notices here which program wants the user",
        })
    }

    /// The windows that flashed in the taskbar since the last time. Only which
    /// ones, never why.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default) or
    /// does not listen right now.
    fn flashed(&self) -> Result<Vec<WindowId>> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "flashed",
            hint: "nobody notices here which program wants the user",
        })
    }

    /// The button of the window `id` in the taskbar, as long as it can be seen.
    /// May take a moment.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn taskbar_button(&self, id: WindowId) -> Result<Option<ScreenRect>> {
        let _ = id;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "taskbar_button",
            hint: "nobody walks to the taskbar here",
        })
    }

    /// Whether the user has set the desktop to dark colors.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn prefers_dark(&self) -> Result<bool> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "prefers_dark",
            hint: "the light around the buddy only follows the time of day",
        })
    }

    /// Starts or stops counting key presses for [`Self::key_presses`]. Off until
    /// somebody asks for it.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn watch_key_presses(&self, on: bool) -> Result<()> {
        let _ = on;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "watch_key_presses",
            hint: "the buddy does not notice typing here",
        })
    }

    /// A counter that rises with every key press in the session. Only *that*
    /// somebody types is known: a backend must not even read which key it was.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default) or
    /// does not count right now.
    fn key_presses(&self) -> Result<u64> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "key_presses",
            hint: "the buddy does not notice typing here",
        })
    }

    /// Battery and power supply; `None` for a computer without a battery.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the system does not tell.
    fn power(&self) -> Result<Option<Power>> {
        #[cfg(target_os = "linux")]
        if let Some(power) = linux::power() {
            return Ok(power);
        }
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "power",
            hint: "the buddy does not notice the battery here",
        })
    }

    /// Time all processors together spent working, and all of their time.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the system does not tell.
    fn processor_time(&self) -> Result<ProcessorTime> {
        #[cfg(target_os = "linux")]
        if let Some(time) = linux::processor_time() {
            return Ok(time);
        }
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "processor_time",
            hint: "the buddy does not notice how busy the computer is",
        })
    }

    /// How loud the speakers play right now, `0.0..=1.0`. Nothing is recorded.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn output_level(&self) -> Result<f32> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "output_level",
            hint: "the buddy does not dance to music here",
        })
    }

    /// What plays right now, as programs tell the system for the media keys;
    /// `None` if nothing does. Browsers keep private windows out of it. May
    /// block.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the system does not tell.
    fn now_playing(&self) -> Result<Option<Playing>> {
        #[cfg(target_os = "linux")]
        return linux::now_playing();
        #[cfg(not(target_os = "linux"))]
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "now_playing",
            hint: "the buddy does not know which song is playing",
        })
    }

    /// Puts `text` into the clipboard, in place of what is there. Only on the
    /// user's request; may block.
    ///
    /// # Errors
    /// [`DesktopError::Os`] if another program holds it.
    fn copy_text(&self, text: &str) -> Result<()> {
        clipboard::copy(text)
    }

    /// What the window `id` shows: buttons, fields and texts, but never what is
    /// written in a field. Only when the user asked about it; may block for
    /// some seconds.
    ///
    /// # Errors
    /// * [`DesktopError::WindowNotFound`] if it is closed.
    /// * [`DesktopError::Unsupported`] if the backend cannot tell (default).
    fn controls(&self, id: WindowId) -> Result<Vec<Control>> {
        let _ = id;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "controls",
            hint: "the buddy does not know what is inside a window",
        })
    }

    /// Draws a frame around `area` for `time`, in front of all windows. Clicks
    /// go through it.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn show_frame(&self, area: ScreenRect, time: Duration) -> Result<()> {
        let _ = (area, time);
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "show_frame",
            hint: "the buddy only walks there",
        })
    }

    /// Picture of one window, taken only when the user agreed to it. May
    /// block.
    ///
    /// # Errors
    /// * [`DesktopError::WindowNotFound`], [`DesktopError::WindowStateRefused`].
    /// * [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn capture_window(&self, id: WindowId) -> Result<Picture> {
        let _ = id;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "capture_window",
            hint: "the buddy cannot look at windows here",
        })
    }

    /// Takes one picture of the whole monitor the mouse pointer is on, as the
    /// user sees it. Only on the user's request; may block.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default),
    /// [`DesktopError::Os`] if the system refuses.
    fn capture_screen(&self) -> Result<Picture> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "capture_screen",
            hint: "the buddy can only look at single windows here",
        })
    }

    /// The icons on the desktop. Only looks; may block.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn desktop_icons(&self) -> Result<Vec<DesktopIcon>> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "desktop_icons",
            hint: "the buddy does not see icons here",
        })
    }

    /// Picture of the icon, `side` pixels wide and high. May
    /// block.
    ///
    /// # Errors
    /// As for [`Self::desktop_icons`].
    fn icon_picture(&self, icon: &DesktopIcon, side: u16) -> Result<Option<IconPicture>> {
        let _ = (icon, side);
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "icon_picture",
            hint: "the buddy does not see icons here",
        })
    }

    /// Moves icons on the desktop: keys as in [`DesktopIcon::id`] and where the
    /// upper left corner of the picture goes. Only their places change, never a
    /// file. May block.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default) or
    /// the system arranges the icons by itself.
    fn place_icons(&self, places: &[(String, ScreenPoint)]) -> Result<()> {
        let _ = places;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "place_icons",
            hint: "the buddy leaves the icons alone",
        })
    }

    /// Whether the main mouse button is down, or was since the last call.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn primary_button(&self) -> Result<bool> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "primary_button",
            hint: "the buddy does not notice clicks beside it",
        })
    }

    /// Whether the Ctrl key is down right now.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn control_key(&self) -> Result<bool> {
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "control_key",
            hint: "the buddy cannot be called onto a window with a click",
        })
    }

    /// What a click at `point` hits.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn hit_at(&self, point: ScreenPoint) -> Result<Hit> {
        let _ = point;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "hit_at",
            hint: "the buddy does not notice clicks beside it",
        })
    }

    /// When the process started, as a number that only ever compares equal for
    /// the same process: ids are used again.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the system does not tell, or the
    /// process is gone or belongs to somebody else.
    fn process_started(&self, process_id: u32) -> Result<u64> {
        #[cfg(target_os = "linux")]
        if let Some(started) = linux::process_started(process_id) {
            return Ok(started);
        }
        let _ = process_id;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "process_started",
            hint: "a window that is narrow when the program crashes stays so",
        })
    }

    /// Excludes all windows of `process_id` from enumeration (used for the
    /// overlay stage process so the buddy never pushes itself).
    fn exclude_process(&self, process_id: u32);

    /// Takes the stage's overlay windows (those of `process_id`) off the
    /// taskbar and the window switcher. Other programs are left alone.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default).
    fn hide_overlay_from_taskbar(&self, process_id: u32) -> Result<()> {
        let _ = process_id;
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "hide_overlay_from_taskbar",
            hint: "add a window rule for the overlay (skip taskbar)",
        })
    }

    /// Lets the stage's overlay windows (those of `process_id`) take clicks or
    /// pass all of them on to what is below, without redrawing them. Other
    /// programs are left alone.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`] if the backend cannot do it (default),
    /// [`DesktopError::WindowNotFound`] if the process has no overlay.
    fn set_overlay_takes_clicks(&self, process_id: u32, takes_clicks: bool) -> Result<()> {
        let _ = (process_id, takes_clicks);
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "set_overlay_takes_clicks",
            hint: "the stage sets an input region instead",
        })
    }
}

/// Returns the best available adapter for the current platform.
///
/// Never fails: if no capable backend is detected, a fallback adapter with
/// empty [`Capabilities`] is returned and a warning is logged.
#[must_use]
pub fn platform_adapter() -> Arc<dyn DesktopAdapter> {
    #[cfg(windows)]
    {
        Arc::new(windows::Win32Desktop::new())
    }
    #[cfg(target_os = "linux")]
    {
        linux::detect()
    }
    #[cfg(target_os = "macos")]
    {
        Arc::new(macos::MacDesktop::new())
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        tracing::warn!("unsupported platform, using in-memory mock desktop");
        Arc::new(MockDesktop::new())
    }
}

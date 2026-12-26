//! X11 backend for window managers that follow EWMH (nearly all of them).
//!
//! Everything here is synchronous request and reply on one connection. Window
//! contents, titles of password prompts and the like are not looked at: only
//! geometry, state, title and class.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask,
    ImageFormat, ImageOrder, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

use crate::{BackendKind, Capabilities, DesktopAdapter, DesktopError, Picture, Result, WindowInfo};

x11rb::atom_manager! {
    /// Names used on the wire.
    Atoms: AtomsCookie {
        UTF8_STRING,
        _GTK_FRAME_EXTENTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _NET_SUPPORTED,
        _NET_WM_DESKTOP,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_UTILITY,
    }
}

/// "On all desktops" in `_NET_WM_DESKTOP`.
const ALL_DESKTOPS: u32 = u32::MAX;
/// Longest property that is read (in 32-bit units).
const MAX_PROPERTY: u32 = 4096;
/// `_NET_WM_STATE` action: set.
const STATE_ADD: u32 = 1;
/// Source of a request: a pager or similar tool, not the program itself.
const FROM_TOOL: u32 = 2;
/// Reference corner of a move: top left of the frame.
const NORTH_WEST: u32 = 1;

/// Width of something on each side of a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Extents {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

/// X11 desktop adapter.
#[derive(Debug)]
pub struct X11Desktop {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
    can_move_by_message: bool,
    has_idle_time: bool,
    excluded: Mutex<HashSet<u32>>,
}

/// Signed number as it travels in a message (two's complement).
const fn wire(value: i32) -> u32 {
    u32::from_ne_bytes(value.to_ne_bytes())
}

fn os_error(err: impl std::fmt::Display) -> DesktopError {
    DesktopError::Ipc(format!("X11: {err}"))
}

impl X11Desktop {
    /// Connects to the display in `$DISPLAY`.
    ///
    /// # Errors
    /// No X server, or a window manager without EWMH.
    pub fn connect() -> Result<Self> {
        Self::connect_to(None)
    }

    /// Connects to `display` (e.g. `:1`).
    ///
    /// # Errors
    /// As [`Self::connect`].
    pub fn connect_to(display: Option<&str>) -> Result<Self> {
        let (conn, screen) = x11rb::connect(display).map_err(os_error)?;
        let root = conn.setup().roots[screen].root;
        let atoms = Atoms::new(&conn)
            .map_err(os_error)?
            .reply()
            .map_err(os_error)?;
        let has_idle_time = conn
            .screensaver_query_version(1, 1)
            .map_err(os_error)?
            .reply()
            .is_ok();
        let mut desktop = Self {
            conn,
            root,
            atoms,
            can_move_by_message: false,
            has_idle_time,
            excluded: Mutex::default(),
        };
        let supported = desktop.numbers(root, atoms._NET_SUPPORTED)?;
        if !supported.contains(&atoms._NET_CLIENT_LIST) {
            return Err(DesktopError::Unsupported {
                backend: BackendKind::X11,
                operation: "connect",
                hint: "needs a window manager that supports EWMH",
            });
        }
        desktop.can_move_by_message = supported.contains(&atoms._NET_MOVERESIZE_WINDOW);
        Ok(desktop)
    }

    /// A list of 32-bit values; empty if the property is not set or the
    /// window is gone.
    fn numbers(&self, window: Window, property: Atom) -> Result<Vec<u32>> {
        let reply = self
            .conn
            .get_property(false, window, property, AtomEnum::ANY, 0, MAX_PROPERTY)
            .map_err(os_error)?
            .reply();
        match reply {
            Ok(reply) => Ok(reply.value32().map(Iterator::collect).unwrap_or_default()),
            Err(ReplyError::X11Error(_)) => Ok(Vec::new()),
            Err(err) => Err(os_error(err)),
        }
    }

    fn number(&self, window: Window, property: Atom) -> Result<Option<u32>> {
        Ok(self.numbers(window, property)?.first().copied())
    }

    fn text(&self, window: Window, property: Atom) -> Result<String> {
        let reply = self
            .conn
            .get_property(false, window, property, AtomEnum::ANY, 0, MAX_PROPERTY)
            .map_err(os_error)?
            .reply();
        match reply {
            Ok(reply) => Ok(String::from_utf8_lossy(&reply.value).into_owned()),
            Err(ReplyError::X11Error(_)) => Ok(String::new()),
            Err(err) => Err(os_error(err)),
        }
    }

    fn extents(&self, window: Window, property: Atom) -> Result<Extents> {
        let side = |v: u32| i32::try_from(v).unwrap_or(0);
        Ok(match self.numbers(window, property)?.as_slice() {
            [left, right, top, bottom, ..] => Extents {
                left: side(*left),
                right: side(*right),
                top: side(*top),
                bottom: side(*bottom),
            },
            _ => Extents::default(),
        })
    }

    /// Window without its frame in root coordinates; `None` if it is gone or
    /// not on the screen.
    fn client_rect(&self, window: Window) -> Result<Option<ScreenRect>> {
        let attributes = self.conn.get_window_attributes(window).map_err(os_error)?;
        let geometry = self.conn.get_geometry(window).map_err(os_error)?;
        let origin = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)
            .map_err(os_error)?;
        let (Ok(attributes), Ok(geometry), Ok(origin)) =
            (attributes.reply(), geometry.reply(), origin.reply())
        else {
            return Ok(None);
        };
        Ok((attributes.map_state == MapState::VIEWABLE).then(|| {
            ScreenRect::new(
                i32::from(origin.dst_x),
                i32::from(origin.dst_y),
                i32::from(geometry.width),
                i32::from(geometry.height),
            )
        }))
    }

    /// What the user sees of the window: with the window manager's frame,
    /// without the shadow some programs draw themselves.
    fn visible_rect(&self, window: Window) -> Result<Option<ScreenRect>> {
        let Some(client) = self.client_rect(window)? else {
            return Ok(None);
        };
        let frame = self.extents(window, self.atoms._NET_FRAME_EXTENTS)?;
        let shadow = self.extents(window, self.atoms._GTK_FRAME_EXTENTS)?;
        Ok(Some(ScreenRect::new(
            client.x - frame.left + shadow.left,
            client.y - frame.top + shadow.top,
            client.width + frame.left + frame.right - shadow.left - shadow.right,
            client.height + frame.top + frame.bottom - shadow.top - shadow.bottom,
        )))
    }

    fn describe(&self, window: Window, active: Option<u32>) -> Result<Option<WindowInfo>> {
        let atoms = &self.atoms;
        let state = self.numbers(window, atoms._NET_WM_STATE)?;
        if state.contains(&atoms._NET_WM_STATE_HIDDEN) {
            return Ok(None);
        }
        let kinds = self.numbers(window, atoms._NET_WM_WINDOW_TYPE)?;
        let ordinary = [
            atoms._NET_WM_WINDOW_TYPE_NORMAL,
            atoms._NET_WM_WINDOW_TYPE_DIALOG,
            atoms._NET_WM_WINDOW_TYPE_UTILITY,
        ];
        if !kinds.is_empty() && !kinds.iter().any(|k| ordinary.contains(k)) {
            return Ok(None);
        }
        let desktop = self.number(window, atoms._NET_WM_DESKTOP)?;
        let current = self.number(self.root, atoms._NET_CURRENT_DESKTOP)?;
        if let (Some(desktop), Some(current)) = (desktop, current)
            && desktop != ALL_DESKTOPS
            && desktop != current
        {
            return Ok(None);
        }
        let process_id = self.number(window, atoms._NET_WM_PID)?.unwrap_or(0);
        if process_id != 0
            && self
                .excluded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&process_id)
        {
            return Ok(None);
        }
        let Some(rect) = self.visible_rect(window)? else {
            return Ok(None);
        };
        let mut title = self.text(window, atoms._NET_WM_NAME)?;
        if title.is_empty() {
            title = self.text(window, AtomEnum::WM_NAME.into())?;
        }
        // "instance\0Class\0"
        let class = self.text(window, AtomEnum::WM_CLASS.into())?;
        let app_id = class
            .split('\0')
            .rfind(|part| !part.is_empty())
            .unwrap_or_default()
            .to_owned();
        Ok(Some(WindowInfo {
            id: WindowId(u64::from(window)),
            title,
            app_id,
            process_id,
            rect,
            is_maximized: state.contains(&atoms._NET_WM_STATE_MAXIMIZED_HORZ)
                || state.contains(&atoms._NET_WM_STATE_MAXIMIZED_VERT)
                || state.contains(&atoms._NET_WM_STATE_FULLSCREEN),
            is_foreground: active == Some(window),
        }))
    }

    /// Managed windows, topmost first.
    fn managed(&self) -> Result<Vec<Window>> {
        let mut windows = self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING)?;
        if windows.is_empty() {
            windows = self.numbers(self.root, self.atoms._NET_CLIENT_LIST)?;
        }
        windows.reverse();
        Ok(windows)
    }

    /// Asks the window manager for something.
    fn request(&self, window: Window, kind: Atom, data: [u32; 5]) -> Result<()> {
        self.conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                ClientMessageEvent::new(32, window, kind, data),
            )
            .map_err(os_error)?;
        self.conn.flush().map_err(os_error)
    }
}

impl DesktopAdapter for X11Desktop {
    fn backend(&self) -> BackendKind {
        BackendKind::X11
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            idle_time: self.has_idle_time,
            key_presses: false,
            capture_screen: false,
            ..Capabilities::FULL
        }
    }

    fn get_visible_windows(&self) -> Result<Vec<WindowInfo>> {
        let active = self.number(self.root, self.atoms._NET_ACTIVE_WINDOW)?;
        let mut found = Vec::new();
        for window in self.managed()? {
            found.extend(self.describe(window, active)?);
        }
        Ok(found)
    }

    fn window_info(&self, id: WindowId) -> Result<WindowInfo> {
        let gone = || DesktopError::WindowNotFound(id);
        let window = Window::try_from(id.0).map_err(|_| gone())?;
        // Only windows the window manager knows, never menus or panels.
        if !self.managed()?.contains(&window) {
            return Err(gone());
        }
        let active = self.number(self.root, self.atoms._NET_ACTIVE_WINDOW)?;
        self.describe(window, active)?.ok_or_else(gone)
    }

    fn set_window_position(&self, id: WindowId, top_left: ScreenPoint) -> Result<()> {
        let info = self.window_info(id)?;
        if info.is_maximized {
            return Err(DesktopError::WindowStateRefused {
                window: id,
                reason: "maximized",
            });
        }
        let window = Window::try_from(id.0).map_err(|_| DesktopError::WindowNotFound(id))?;
        let shadow = self.extents(window, self.atoms._GTK_FRAME_EXTENTS)?;
        let (x, y) = (top_left.x - shadow.left, top_left.y - shadow.top);
        if self.can_move_by_message {
            // Bits 8 and 9: x and y are given.
            let flags = NORTH_WEST | (1 << 8) | (1 << 9) | (FROM_TOOL << 12);
            self.request(
                window,
                self.atoms._NET_MOVERESIZE_WINDOW,
                [flags, wire(x), wire(y), 0, 0],
            )
        } else {
            self.conn
                .configure_window(window, &ConfigureWindowAux::new().x(x).y(y))
                .map_err(os_error)?;
            self.conn.flush().map_err(os_error)
        }
    }

    fn capture_window(&self, id: WindowId) -> Result<Picture> {
        let info = self.window_info(id)?;
        let window = Window::try_from(id.0).map_err(|_| DesktopError::WindowNotFound(id))?;
        let refused = |reason| DesktopError::WindowStateRefused { window: id, reason };
        let client = self
            .client_rect(window)?
            .ok_or_else(|| refused("not on the screen"))?;
        let size = |v: i32| u16::try_from(v).map_err(|_| refused("too large"));
        // Without the frame. Parts that are off the screen make this fail;
        // covered ones are missing unless a compositor runs.
        let reply = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                window,
                0,
                0,
                size(client.width)?,
                size(client.height)?,
                u32::MAX,
            )
            .map_err(os_error)?
            .reply()
            .map_err(|_| refused("does not let itself be captured"))?;
        tracing::debug!(depth = reply.depth, app = %info.app_id, "captured");
        let order = self.conn.setup().image_byte_order;
        if !matches!(reply.depth, 24 | 32) || order != ImageOrder::LSB_FIRST {
            return Err(refused("unusual colour format"));
        }
        Picture::from_bgrx(&reply.data, client.width, client.height)
            .ok_or_else(|| refused("unusual colour format"))
    }

    fn is_fullscreen_active(&self) -> Result<bool> {
        let Some(window) = self.number(self.root, self.atoms._NET_ACTIVE_WINDOW)? else {
            return Ok(false);
        };
        let own = self
            .number(window, self.atoms._NET_WM_PID)?
            .is_some_and(|pid| {
                self.excluded
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&pid)
            });
        Ok(!own
            && self
                .numbers(window, self.atoms._NET_WM_STATE)?
                .contains(&self.atoms._NET_WM_STATE_FULLSCREEN))
    }

    fn fullscreen_windows(&self) -> Result<Vec<ScreenRect>> {
        let mut found = Vec::new();
        for window in self.managed()? {
            let state = self.numbers(window, self.atoms._NET_WM_STATE)?;
            if state.contains(&self.atoms._NET_WM_STATE_FULLSCREEN) {
                found.extend(self.describe(window, None)?.map(|w| w.rect));
            }
        }
        Ok(found)
    }

    fn get_cursor_position(&self) -> Result<ScreenPoint> {
        let pointer = self
            .conn
            .query_pointer(self.root)
            .map_err(os_error)?
            .reply()
            .map_err(os_error)?;
        Ok(ScreenPoint::new(
            i32::from(pointer.root_x),
            i32::from(pointer.root_y),
        ))
    }

    fn idle_time(&self) -> Result<Duration> {
        if !self.has_idle_time {
            return Err(DesktopError::Unsupported {
                backend: BackendKind::X11,
                operation: "idle_time",
                hint: "the X server lacks the MIT-SCREEN-SAVER extension",
            });
        }
        let info = self
            .conn
            .screensaver_query_info(self.root)
            .map_err(os_error)?
            .reply()
            .map_err(os_error)?;
        Ok(Duration::from_millis(u64::from(info.ms_since_user_input)))
    }

    fn exclude_process(&self, process_id: u32) {
        self.excluded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(process_id);
    }

    fn hide_overlay_from_taskbar(&self, process_id: u32) -> Result<()> {
        for window in self.managed()? {
            if self.number(window, self.atoms._NET_WM_PID)? == Some(process_id) {
                self.request(
                    window,
                    self.atoms._NET_WM_STATE,
                    [
                        STATE_ADD,
                        self.atoms._NET_WM_STATE_SKIP_TASKBAR,
                        self.atoms._NET_WM_STATE_SKIP_PAGER,
                        FROM_TOOL,
                        0,
                    ],
                )?;
            }
        }
        Ok(())
    }
}

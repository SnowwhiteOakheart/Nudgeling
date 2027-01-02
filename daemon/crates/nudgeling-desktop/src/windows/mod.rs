//! Win32 implementation of [`DesktopAdapter`].
//!
//! * The process is switched to *per-monitor DPI awareness v2* on creation so
//!   all coordinates are real physical pixels (matching the overlay).
//! * Window rectangles are the **visible frame** reported by DWM
//!   (`DWMWA_EXTENDED_FRAME_BOUNDS`), not the larger `GetWindowRect` that
//!   includes invisible resize borders. Moves compensate for that offset.
//! * Moves use `SWP_ASYNCWINDOWPOS`, so an unresponsive target window can
//!   never stall the 60 Hz interpolator.

pub(crate) mod camera;
mod capture;
mod child_job;
pub(crate) mod computer;
mod controls;
mod flashing;
pub(crate) mod graphics_priority;
pub(crate) mod hot_key;
mod icons;
pub mod installed;
mod key_presses;
pub(crate) mod keys;
pub(crate) mod location;
mod media;
mod message;
mod process_start;
pub(crate) mod raw_microphone;
pub(crate) mod reading;
mod readings;
pub(crate) mod start_menu;
pub(crate) mod store;
mod taskbar;
mod test_window;
pub(crate) mod tray;

pub use child_job::end_with_this_process;
pub use message::{ask, show_error};

use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};
use windows::Win32::Foundation::{
    COLORREF, ERROR_ACCESS_DENIED, ERROR_INVALID_WINDOW_HANDLE, HWND, LPARAM, POINT, RECT,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    MonitorFromWindow,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_CONTROL, VK_LBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetShellWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    LWA_ALPHA, SW_HIDE, SW_MAXIMIZE, SW_RESTORE, SW_SHOWNA, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, ShowWindowAsync, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX, WS_THICKFRAME, WindowFromPoint,
};
use windows::core::{BOOL, w};

pub use test_window::TestWindow;

use crate::{
    BackendKind, Capabilities, Control, DesktopAdapter, DesktopError, DesktopIcon, Hit,
    IconPicture, Picture, Playing, Power, ProcessorTime, Result, WindowInfo,
};

/// Window classes that belong to the shell and must never be touched.
const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
];

/// Window class of the stage. Only such windows are taken off the taskbar,
/// whatever process id a client claims to have.
const OVERLAY_CLASS: &str = "NudgelingStage";

/// Win32 desktop adapter.
#[derive(Debug)]
pub struct Win32Desktop {
    excluded_pids: Mutex<HashSet<u32>>,
    key_counter: Mutex<Option<key_presses::KeyCounter>>,
    flashing: Mutex<Option<flashing::Flashing>>,
}

impl Default for Win32Desktop {
    fn default() -> Self {
        Self::new()
    }
}

impl Win32Desktop {
    /// Creates the adapter and enables per-monitor DPI awareness v2.
    #[must_use]
    pub fn new() -> Self {
        // SAFETY: plain FFI call without pointers. Fails harmlessly if the
        // awareness was already set (manifest or earlier call).
        if let Err(err) =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
        {
            tracing::debug!(%err, "DPI awareness already configured");
        }
        Self {
            excluded_pids: Mutex::new(HashSet::new()),
            key_counter: Mutex::default(),
            flashing: Mutex::default(),
        }
    }

    fn excluded(&self) -> HashSet<u32> {
        self.excluded_pids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Converts a protocol id back into a window handle.
fn to_hwnd(id: WindowId) -> HWND {
    // HWNDs are opaque handles, not dereferenceable pointers.
    #[allow(clippy::cast_possible_truncation)]
    HWND(std::ptr::without_provenance_mut(id.0 as usize))
}

/// Converts a window handle into a protocol id.
fn to_id(hwnd: HWND) -> WindowId {
    WindowId(hwnd.0.addr() as u64)
}

fn os_error(err: &windows::core::Error) -> DesktopError {
    DesktopError::Os {
        code: i64::from(err.code().0),
        message: err.message(),
    }
}

fn map_window_error(id: WindowId, err: &windows::core::Error) -> DesktopError {
    let code = err.code();
    if code == ERROR_ACCESS_DENIED.to_hresult() {
        DesktopError::AccessDenied(id)
    } else if code == ERROR_INVALID_WINDOW_HANDLE.to_hresult() {
        DesktopError::WindowNotFound(id)
    } else {
        os_error(err)
    }
}

const fn rect_from(r: RECT) -> ScreenRect {
    ScreenRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn window_exists(hwnd: HWND) -> bool {
    // SAFETY: IsWindow accepts any handle value.
    unsafe { IsWindow(Some(hwnd)) }.as_bool()
}

fn window_rect(hwnd: HWND) -> windows::core::Result<RECT> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer for the duration of the call.
    unsafe { GetWindowRect(hwnd, &raw mut rect) }?;
    Ok(rect)
}

/// Visible frame without invisible borders; falls back to `GetWindowRect`.
fn visible_frame(hwnd: HWND) -> windows::core::Result<RECT> {
    let mut rect = RECT::default();
    // SAFETY: out pointer to a RECT of exactly the declared size.
    let dwm = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    };
    match dwm {
        Ok(()) => Ok(rect),
        Err(_) => window_rect(hwnd),
    }
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    // SAFETY: out pointer to a u32 of exactly the declared size.
    let result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    result.is_ok() && cloaked != 0
}

fn window_title(hwnd: HWND) -> String {
    // SAFETY: plain query on a handle.
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    let Ok(len) = usize::try_from(len) else {
        return String::new();
    };
    if len == 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len + 1];
    // SAFETY: buffer length is passed implicitly via the slice.
    let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
    let copied = usize::try_from(copied).unwrap_or(0).min(buf.len());
    String::from_utf16_lossy(&buf[..copied])
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: buffer length is passed implicitly via the slice.
    let copied = unsafe { GetClassNameW(hwnd, &mut buf) };
    let copied = usize::try_from(copied).unwrap_or(0).min(buf.len());
    String::from_utf16_lossy(&buf[..copied])
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    pid
}

fn ex_style(hwnd: HWND) -> u32 {
    // SAFETY: plain query on a handle.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    // Extended styles occupy the low 32 bits.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let style = style as u32;
    style
}

unsafe extern "system" fn collect_hwnd(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `&mut Vec<HWND>` passed by `top_level_windows`,
    // which outlives the synchronous EnumWindows call.
    let list = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    list.push(hwnd);
    BOOL::from(true)
}

/// All top-level windows in z-order (front to back).
fn top_level_windows() -> Result<Vec<HWND>> {
    let mut list: Vec<HWND> = Vec::with_capacity(256);
    // SAFETY: the callback only touches `list` during this synchronous call.
    unsafe { EnumWindows(Some(collect_hwnd), LPARAM((&raw mut list) as isize)) }
        .map_err(|e| os_error(&e))?;
    Ok(list)
}

fn build_info(hwnd: HWND, foreground: HWND) -> Result<WindowInfo> {
    let id = to_id(hwnd);
    let rect = visible_frame(hwnd).map_err(|e| map_window_error(id, &e))?;
    Ok(WindowInfo {
        id,
        title: window_title(hwnd),
        app_id: window_class(hwnd),
        process_id: window_pid(hwnd),
        rect: rect_from(rect),
        // SAFETY: plain query on a handle.
        is_maximized: unsafe { IsZoomed(hwnd) }.as_bool(),
        is_foreground: hwnd == foreground,
    })
}

/// Filters out invisible, minimized, cloaked, tool, shell and excluded windows.
fn is_user_window(hwnd: HWND, shell: HWND, excluded: &HashSet<u32>) -> bool {
    if hwnd == shell {
        return false;
    }
    // SAFETY: plain queries on a handle.
    let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
    // SAFETY: as above.
    let minimized = unsafe { IsIconic(hwnd) }.as_bool();
    if !visible || minimized || is_cloaked(hwnd) {
        return false;
    }
    let style = ex_style(hwnd);
    if style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
        return false;
    }
    if excluded.contains(&window_pid(hwnd)) {
        return false;
    }
    let class = window_class(hwnd);
    if SHELL_CLASSES.contains(&class.as_str()) {
        return false;
    }
    !window_title(hwnd).trim().is_empty()
}

/// The whole monitor a window is on.
fn monitor_rect(hwnd: HWND) -> Option<ScreenRect> {
    // SAFETY: plain query on a handle; flag constant.
    rect_of_monitor(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
}

fn rect_of_monitor(monitor: HMONITOR) -> Option<ScreenRect> {
    Some(rect_from(monitor_info(monitor)?.rcMonitor))
}

fn monitor_info(monitor: HMONITOR) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid, size-initialised out struct.
    unsafe { GetMonitorInfoW(monitor, &raw mut info) }
        .as_bool()
        .then_some(info)
}

/// Whether a window has the monitor for itself. One that is only maximized
/// does so as well where there is no taskbar, but it still has its frame.
const fn fills(window: ScreenRect, monitor: ScreenRect, is_maximized: bool) -> bool {
    !is_maximized && window.contains_rect(&monitor)
}

/// Where the window is if it has its monitor for itself.
fn filled(hwnd: HWND) -> Option<ScreenRect> {
    let rect = rect_from(visible_frame(hwnd).ok()?);
    // SAFETY: plain queries on a handle.
    let (style, zoomed) = unsafe { (GetWindowLongPtrW(hwnd, GWL_STYLE), IsZoomed(hwnd)) };
    // Styles occupy the low 32 bits.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let framed = style as u32 & (WS_CAPTION.0 | WS_THICKFRAME.0) != 0;
    fills(rect, monitor_rect(hwnd)?, framed && zoomed.as_bool()).then_some(rect)
}

impl DesktopAdapter for Win32Desktop {
    fn backend(&self) -> BackendKind {
        BackendKind::Win32
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::FULL
    }

    fn get_visible_windows(&self) -> Result<Vec<WindowInfo>> {
        let excluded = self.excluded();
        // SAFETY: plain queries without arguments.
        let (shell, foreground) = unsafe { (GetShellWindow(), GetForegroundWindow()) };
        let windows = top_level_windows()?
            .into_iter()
            .filter(|&hwnd| is_user_window(hwnd, shell, &excluded))
            .filter_map(|hwnd| build_info(hwnd, foreground).ok())
            .filter(|info| !info.rect.is_empty())
            .collect();
        Ok(windows)
    }

    fn controls(&self, id: WindowId) -> Result<Vec<Control>> {
        controls::of(id)
    }

    fn show_frame(&self, area: ScreenRect, time: Duration) -> Result<()> {
        controls::frame(area, time)
    }

    fn window_info(&self, id: WindowId) -> Result<WindowInfo> {
        let hwnd = to_hwnd(id);
        if !window_exists(hwnd) {
            return Err(DesktopError::WindowNotFound(id));
        }
        // SAFETY: plain query without arguments.
        let foreground = unsafe { GetForegroundWindow() };
        build_info(hwnd, foreground)
    }

    fn capture_screen(&self) -> Result<Picture> {
        let refused = || DesktopError::Os {
            code: -1,
            message: "the screen does not let itself be captured".into(),
        };
        let at = self.get_cursor_position().unwrap_or_default();
        let at = POINT { x: at.x, y: at.y };
        // SAFETY: plain query with a point and a flag.
        let monitor = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
        let whole = rect_of_monitor(monitor).ok_or_else(refused)?;
        capture::screen(whole).ok_or_else(refused)
    }

    fn capture_window(&self, id: WindowId) -> Result<Picture> {
        let hwnd = to_hwnd(id);
        if !window_exists(hwnd) {
            return Err(DesktopError::WindowNotFound(id));
        }
        let error = |e: windows::core::Error| map_window_error(id, &e);
        let outer = rect_from(window_rect(hwnd).map_err(error)?);
        let frame = rect_from(visible_frame(hwnd).map_err(error)?);
        capture::window(id, hwnd, outer, frame)
    }

    fn set_window_position(&self, id: WindowId, top_left: ScreenPoint) -> Result<()> {
        place(id, top_left, None)
    }

    fn set_window_rect(&self, id: WindowId, rect: ScreenRect) -> Result<()> {
        place(id, rect.origin(), Some((rect.width, rect.height)))
    }

    fn maximize_window(&self, id: WindowId, on: bool) -> Result<()> {
        let hwnd = to_hwnd(id);
        if !window_exists(hwnd) {
            return Err(DesktopError::WindowNotFound(id));
        }
        // SAFETY: plain query on a valid handle.
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
        if on && style & WS_MAXIMIZEBOX.0 as isize == 0 {
            return Err(DesktopError::WindowStateRefused {
                window: id,
                reason: "of a fixed size",
            });
        }
        let how = if on { SW_MAXIMIZE } else { SW_RESTORE };
        // SAFETY: valid handle; does not wait for the other program.
        if unsafe { ShowWindowAsync(hwnd, how) }.as_bool() {
            Ok(())
        } else {
            Err(DesktopError::AccessDenied(id))
        }
    }

    fn is_fullscreen_active(&self) -> Result<bool> {
        // SAFETY: plain queries without arguments.
        let (foreground, shell) = unsafe { (GetForegroundWindow(), GetShellWindow()) };
        if foreground.is_invalid() || foreground == shell {
            return Ok(false);
        }
        if self.excluded().contains(&window_pid(foreground)) {
            // Our own overlay is borderless & screen-sized by design.
            return Ok(false);
        }
        if SHELL_CLASSES.contains(&window_class(foreground).as_str()) {
            return Ok(false);
        }
        Ok(filled(foreground).is_some())
    }

    fn fullscreen_windows(&self) -> Result<Vec<ScreenRect>> {
        let excluded = self.excluded();
        // SAFETY: plain query without arguments.
        let shell = unsafe { GetShellWindow() };
        Ok(top_level_windows()?
            .into_iter()
            .filter(|&hwnd| is_user_window(hwnd, shell, &excluded))
            // Overlays of other programs that lie over everything.
            .filter(|&hwnd| ex_style(hwnd) & WS_EX_TRANSPARENT.0 == 0)
            .filter_map(filled)
            .collect())
    }

    fn get_cursor_position(&self) -> Result<ScreenPoint> {
        let mut point = POINT::default();
        // SAFETY: `point` is a valid out pointer.
        unsafe { GetCursorPos(&raw mut point) }.map_err(|e| os_error(&e))?;
        Ok(ScreenPoint::new(point.x, point.y))
    }

    fn watch_key_presses(&self, on: bool) -> Result<()> {
        let mut counter = self
            .key_counter
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !on {
            *counter = None;
        } else if counter.is_none() {
            *counter = Some(key_presses::KeyCounter::start()?);
        }
        Ok(())
    }

    fn key_presses(&self) -> Result<u64> {
        let counter = self
            .key_counter
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if counter.is_none() {
            return Err(DesktopError::Unsupported {
                backend: self.backend(),
                operation: "key_presses",
                hint: "nobody asked to count",
            });
        }
        Ok(key_presses::KeyCounter::count())
    }

    fn work_area(&self, at: ScreenPoint) -> Result<ScreenRect> {
        let at = POINT { x: at.x, y: at.y };
        // SAFETY: plain query with a point and a flag.
        let monitor = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
        let info = monitor_info(monitor).ok_or_else(|| DesktopError::Os {
            code: -1,
            message: "the monitor does not tell its size".into(),
        })?;
        Ok(rect_from(info.rcWork))
    }

    fn taskbar_clock(&self) -> Result<Option<ScreenRect>> {
        Ok(taskbar::clock())
    }

    fn watch_flashing(&self, on: bool) -> Result<()> {
        let mut flashing = self.flashing.lock().unwrap_or_else(PoisonError::into_inner);
        if !on {
            *flashing = None;
        } else if flashing.is_none() {
            *flashing = Some(flashing::Flashing::start()?);
        }
        Ok(())
    }

    fn flashed(&self) -> Result<Vec<WindowId>> {
        let flashing = self.flashing.lock().unwrap_or_else(PoisonError::into_inner);
        if flashing.is_none() {
            return Err(DesktopError::Unsupported {
                backend: self.backend(),
                operation: "flashed",
                hint: "nobody asked to listen",
            });
        }
        Ok(flashing::Flashing::take())
    }

    fn taskbar_button(&self, id: WindowId) -> Result<Option<ScreenRect>> {
        taskbar::button(id)
    }

    fn prefers_dark(&self) -> Result<bool> {
        let mut light = 1_u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: `light` has room for the `size` bytes of a number, both live
        // until the call is over.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut light).cast()),
                Some(&raw mut size),
            )
        };
        // Nobody has ever chosen: light.
        Ok(status.is_ok() && light == 0)
    }

    fn idle_time(&self) -> Result<Duration> {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a valid, size-initialised out struct.
        if !unsafe { GetLastInputInfo(&raw mut info) }.as_bool() {
            return Err(os_error(&windows::core::Error::from_thread()));
        }
        // SAFETY: plain query without arguments.
        let now = unsafe { GetTickCount() };
        // Both tick counters wrap after 49.7 days.
        Ok(Duration::from_millis(u64::from(
            now.wrapping_sub(info.dwTime),
        )))
    }

    fn power(&self) -> Result<Option<Power>> {
        readings::power().map_err(|e| os_error(&e))
    }

    fn process_started(&self, process_id: u32) -> Result<u64> {
        process_start::process_started(process_id).map_err(|e| os_error(&e))
    }

    fn processor_time(&self) -> Result<ProcessorTime> {
        readings::processor_time().map_err(|e| os_error(&e))
    }

    fn output_level(&self) -> Result<f32> {
        readings::output_level().map_err(|e| os_error(&e))
    }

    fn now_playing(&self) -> Result<Option<Playing>> {
        media::playing().map_err(|e| os_error(&e))
    }

    fn desktop_icons(&self) -> Result<Vec<DesktopIcon>> {
        icons::all().map_err(|e| os_error(&e))
    }

    fn icon_picture(&self, icon: &DesktopIcon, side: u16) -> Result<Option<IconPicture>> {
        icons::picture(&icon.id, side).map_err(|e| os_error(&e))
    }

    fn place_icons(&self, places: &[(String, ScreenPoint)]) -> Result<()> {
        if icons::place(places).map_err(|e| os_error(&e))? {
            return Ok(());
        }
        Err(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "place_icons",
            hint: "the desktop arranges its icons by itself or shows none",
        })
    }

    fn primary_button(&self) -> Result<bool> {
        // SAFETY: takes a number, touches no memory. The sign says "down", the
        // lowest bit "pressed since the last call".
        Ok(unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } != 0)
    }

    fn control_key(&self) -> Result<bool> {
        // SAFETY: takes a number, touches no memory. Only the sign: "down".
        Ok(unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0)
    }

    fn hit_at(&self, point: ScreenPoint) -> Result<Hit> {
        let at = POINT {
            x: point.x,
            y: point.y,
        };
        // SAFETY: plain queries; an invalid handle is answered with none.
        let root = unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) };
        if root.is_invalid() {
            return Ok(Hit::Other);
        }
        if matches!(window_class(root).as_str(), "Progman" | "WorkerW") {
            return Ok(Hit::Desktop);
        }
        let is_excluded = self
            .excluded_pids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&window_pid(root));
        Ok(if is_excluded {
            Hit::Other
        } else {
            Hit::Window(to_id(root))
        })
    }

    fn exclude_process(&self, process_id: u32) {
        self.excluded_pids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(process_id);
    }

    fn hide_overlay_from_taskbar(&self, process_id: u32) -> Result<()> {
        for hwnd in top_level_windows()? {
            // SAFETY: plain query on a handle.
            let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
            if !visible || window_pid(hwnd) != process_id || window_class(hwnd) != OVERLAY_CLASS {
                continue;
            }
            let style = ex_style(hwnd);
            let wanted = (style | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
            if style == wanted {
                continue;
            }
            // SAFETY: valid handles, no pointers. The taskbar only notices the
            // new style when the window is shown again; asynchronous, so a
            // busy stage cannot block the daemon.
            unsafe {
                let _ = ShowWindowAsync(hwnd, SW_HIDE);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize);
                let _ = ShowWindowAsync(hwnd, SW_SHOWNA);
            }
        }
        Ok(())
    }

    fn set_overlay_takes_clicks(&self, process_id: u32, takes_clicks: bool) -> Result<()> {
        let mut is_found = false;
        for hwnd in top_level_windows()? {
            if window_pid(hwnd) != process_id || window_class(hwnd) != OVERLAY_CLASS {
                continue;
            }
            is_found = true;
            set_takes_clicks(hwnd, takes_clicks)?;
        }
        if is_found {
            Ok(())
        } else {
            Err(DesktopError::WindowNotFound(WindowId(0)))
        }
    }
}

/// Moves the visible frame of a window, and resizes it to `size`.
fn place(id: WindowId, top_left: ScreenPoint, size: Option<(i32, i32)>) -> Result<()> {
    let hwnd = to_hwnd(id);
    if !window_exists(hwnd) {
        return Err(DesktopError::WindowNotFound(id));
    }
    let refused = |reason| Err(DesktopError::WindowStateRefused { window: id, reason });
    // SAFETY: plain query on a valid handle.
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return refused("minimized");
    }
    // SAFETY: as above.
    if unsafe { IsZoomed(hwnd) }.as_bool() {
        return refused("maximized");
    }
    // SAFETY: as above.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
    if size.is_some() && style & WS_THICKFRAME.0 as isize == 0 {
        return refused("of a fixed size");
    }

    // Compensate for invisible borders: the caller addresses the
    // visible frame, SetWindowPos the full window rect.
    let outer = window_rect(hwnd).map_err(|e| map_window_error(id, &e))?;
    let frame = visible_frame(hwnd).map_err(|e| map_window_error(id, &e))?;
    let x = top_left.x - (frame.left - outer.left);
    let y = top_left.y - (frame.top - outer.top);
    let border = |outer: i32, frame: i32| outer - frame;
    let (width, height) = size.map_or((0, 0), |(width, height)| {
        (
            width + border(outer.right - outer.left, frame.right - frame.left),
            height + border(outer.bottom - outer.top, frame.bottom - frame.top),
        )
    });
    let mut flags = SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    if size.is_none() {
        flags |= SWP_NOSIZE;
    }
    // SAFETY: valid handle; no pointers involved.
    unsafe { SetWindowPos(hwnd, None, x, y, width, height, flags) }
        .map_err(|e| map_window_error(id, &e))
}

/// Clicks only pass on to other programs if the window is layered as well. It
/// stays layered: changing just `WS_EX_TRANSPARENT` does not disturb the picture.
fn set_takes_clicks(hwnd: HWND, takes_clicks: bool) -> Result<()> {
    let style = ex_style(hwnd);
    let layered = style | WS_EX_LAYERED.0;
    let wanted = if takes_clicks {
        layered & !WS_EX_TRANSPARENT.0
    } else {
        layered | WS_EX_TRANSPARENT.0
    };
    if style == wanted {
        return Ok(());
    }
    // SAFETY: valid handle, no pointers.
    unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize) };
    if style & WS_EX_LAYERED.0 == 0 {
        // SAFETY: valid handle, no pointers. A layered window stays invisible
        // until its opacity is set.
        unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) }
            .map_err(|e| map_window_error(to_id(hwnd), &e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerate_and_cursor_do_not_fail() {
        let desk = Win32Desktop::new();
        assert!(desk.get_visible_windows().is_ok());
        assert!(desk.get_cursor_position().is_ok());
        assert!(desk.is_fullscreen_active().is_ok());
        assert!(desk.fullscreen_windows().is_ok());
        assert!(desk.idle_time().is_ok());
    }

    #[test]
    fn a_game_fills_its_monitor_and_a_maximized_window_does_not() {
        let monitor = ScreenRect::new(-1920, 0, 1920, 1080);
        assert!(fills(monitor, monitor, false));
        assert!(!fills(monitor, monitor, true), "no taskbar there");
        let above_taskbar = ScreenRect::new(-1920, 0, 1920, 1040);
        assert!(!fills(above_taskbar, monitor, false));
    }

    #[test]
    fn unknown_window_is_not_found() {
        let desk = Win32Desktop::new();
        let err = desk
            .set_window_position(WindowId(0x1), ScreenPoint::new(0, 0))
            .expect_err("bogus handle");
        assert!(matches!(err, DesktopError::WindowNotFound(_)));
    }

    #[test]
    fn window_lets_clicks_through_and_takes_them_again() {
        let window = TestWindow::spawn(
            "nudgeling-desktop click test",
            ScreenRect::new(240, 240, 200, 150),
        )
        .expect("spawn test window");
        let hwnd = to_hwnd(window.id());
        let before = ex_style(hwnd);
        set_takes_clicks(hwnd, false).expect("pass on");
        let both = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        assert_eq!(ex_style(hwnd) & both, both);
        set_takes_clicks(hwnd, true).expect("take");
        assert_eq!(ex_style(hwnd), before | WS_EX_LAYERED.0);
    }

    #[test]
    fn only_overlays_are_switched() {
        // This process has no window of the stage's class.
        let err = Win32Desktop::new()
            .set_overlay_takes_clicks(std::process::id(), false)
            .expect_err("no overlay");
        assert!(matches!(err, DesktopError::WindowNotFound(_)));
    }

    #[test]
    fn test_window_can_be_moved() {
        let desk = Win32Desktop::new();
        let window = TestWindow::spawn(
            "nudgeling-desktop unit test",
            ScreenRect::new(200, 200, 400, 300),
        )
        .expect("spawn test window");
        let target = ScreenPoint::new(260, 220);
        desk.set_window_position(window.id(), target).expect("move");
        // Same-process window: the async flag is applied once the owning
        // thread pumps messages, so poll briefly.
        let mut last = ScreenPoint::default();
        for _ in 0..50 {
            last = desk.window_info(window.id()).expect("info").rect.origin();
            if last == target {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(last, target);

        let smaller = ScreenRect::new(260, 220, 330, 300);
        desk.set_window_rect(window.id(), smaller).expect("resize");
        let mut last = ScreenRect::default();
        for _ in 0..50 {
            last = desk.window_info(window.id()).expect("info").rect;
            if last == smaller {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(last, smaller, "the visible frame, without its border");
    }
}

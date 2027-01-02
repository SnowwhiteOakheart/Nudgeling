//! What winit does not know: the pointer outside of the window, the work area
//! of a monitor, clicks that pass through.

use crate::Monitor;
use glam::Vec2;
use nudgeling_protocol::ScreenRect;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes};

use egui_winit::winit;

/// The daemon looks for this class (`nudgeling-desktop`).
#[cfg(windows)]
const CLASS: &str = "NudgelingStage";

pub fn monitors(event_loop: &ActiveEventLoop, only: Option<ScreenRect>) -> Vec<Monitor> {
    if let Some(rect) = only {
        #[allow(clippy::cast_precision_loss)]
        return vec![Monitor {
            rect,
            floor: (rect.y + rect.height) as f32,
            scale: 1.0,
            is_primary: true,
        }];
    }
    let primary = event_loop.primary_monitor();
    event_loop
        .available_monitors()
        // A monitor that is just being switched off has no size.
        .filter(|m| m.size().width > 0 && m.size().height > 0)
        .enumerate()
        .map(|(i, m)| {
            let (at, size) = (m.position(), m.size());
            #[allow(clippy::cast_possible_wrap)]
            let rect = ScreenRect::new(at.x, at.y, size.width as i32, size.height as i32);
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            Monitor {
                rect,
                floor: imp::floor(&m).unwrap_or((rect.y + rect.height) as f32),
                scale: m.scale_factor() as f32,
                is_primary: primary.as_ref().map_or(i == 0, |p| *p == m),
            }
        })
        .collect()
}

pub use imp::{
    decorate, is_button_down, is_in_front, on_wayland, open_folder, open_page, pass_clicks,
    pointer, raise, sink, wait_for_desktop,
};

/// The program that started this one; `None` if it is gone or cannot be told.
#[must_use]
pub fn parent_program() -> Option<std::path::PathBuf> {
    imp::parent_program()
}

#[cfg(windows)]
mod imp {
    use super::{CLASS, MonitorHandle, Vec2, Window, WindowAttributes};
    use windows::Win32::Foundation::{COLORREF, HWND, POINT};
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GWL_EXSTYLE, GetCursorPos, GetWindow, GetWindowLongPtrW, HWND_BOTTOM,
        HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, LWA_ALPHA, SW_SHOWNORMAL,
        SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes,
        SetWindowLongPtrW, SetWindowPos, WS_EX_LAYERED, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    use windows::core::{HSTRING, Owned, PWSTR, w};

    use std::os::windows::ffi::OsStringExt as _;

    use egui_winit::winit::platform::windows::{
        MonitorHandleExtWindows, WindowAttributesExtWindows,
    };
    use egui_winit::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    pub fn on_wayland() -> bool {
        false
    }

    pub fn decorate(attributes: WindowAttributes) -> WindowAttributes {
        attributes
            .with_class_name(CLASS)
            .with_skip_taskbar(true)
            // The picture comes through DirectComposition only.
            .with_no_redirection_bitmap(true)
    }

    /// Lower edge of the work area.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub fn floor(monitor: &MonitorHandle) -> Option<f32> {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        // SAFETY: `info` is valid and says its size.
        unsafe { GetMonitorInfoW(HMONITOR(monitor.hmonitor() as _), &raw mut info) }
            .as_bool()
            .then_some(info.rcWork.bottom as f32)
    }

    /// Pointer in desktop pixels, wherever it is.
    #[allow(clippy::cast_precision_loss)]
    pub fn pointer() -> Option<Vec2> {
        let mut at = POINT::default();
        // SAFETY: `at` is valid.
        unsafe { GetCursorPos(&raw mut at) }.ok()?;
        Some(Vec2::new(at.x as f32, at.y as f32))
    }

    /// Whether a mouse button is down, wherever the pointer is.
    pub fn is_button_down() -> bool {
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|key| {
            // SAFETY: takes a number, touches no memory. The sign says "down".
            unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
        })
    }

    fn hwnd(window: &Window) -> Option<HWND> {
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as _)),
            _ => None,
        }
    }

    /// Waits until the desktop was put together once more: what changes right
    /// after that is seen at once, all of it in the same picture.
    pub fn wait_for_desktop() {
        // SAFETY: takes nothing and touches no memory.
        if let Err(err) = unsafe { DwmFlush() } {
            tracing::debug!(%err, "nobody puts the desktop together");
        }
    }

    /// Puts the window behind all others, in front of the desktop only.
    pub fn sink(window: &Window) {
        let Some(hwnd) = hwnd(window) else { return };
        let only_order = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        // SAFETY: the window lives, no pointers.
        if let Err(err) = unsafe { SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, only_order) } {
            tracing::debug!(%err, "the window does not go to the back");
        }
    }

    /// Whether no ordinary window lies in front of this one. Others that stay
    /// on top, e.g. the taskbar, may.
    pub fn is_in_front(window: &Window) -> bool {
        /// More than there ever are on top; the order may change meanwhile.
        const MOST: usize = 500;
        let Some(hwnd) = hwnd(window) else {
            return true;
        };
        let on_top = |hwnd: HWND| {
            // SAFETY: plain query, a window that is gone gives 0.
            let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
            style & WS_EX_TOPMOST.0 as isize != 0
        };
        // SAFETY: plain query, a window that is gone gives an error.
        let above = |hwnd: &HWND| unsafe { GetWindow(*hwnd, GW_HWNDPREV) }.ok();
        on_top(hwnd)
            && !std::iter::successors(above(&hwnd), above)
                .take(MOST)
                // SAFETY: plain query.
                .any(|other| unsafe { IsWindowVisible(other) }.as_bool() && !on_top(other))
    }

    /// Puts the window in front of all ordinary ones once more. Windows does
    /// not move one that already counts as on top, so it stops being that first.
    pub fn raise(window: &Window) {
        let Some(hwnd) = hwnd(window) else { return };
        for order in [HWND_NOTOPMOST, HWND_TOPMOST] {
            let only_order = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            // SAFETY: the window lives and belongs to this thread, no pointers.
            if let Err(err) = unsafe { SetWindowPos(hwnd, Some(order), 0, 0, 0, 0, only_order) } {
                tracing::debug!(%err, "the window does not come to the front");
            }
        }
    }

    /// Lets clicks pass on to what is below the window. That only works if it is
    /// layered as well; it stays so, because only changing `WS_EX_TRANSPARENT`
    /// does not disturb the picture.
    pub fn pass_clicks(window: &Window, pass: bool) {
        let Some(hwnd) = hwnd(window) else { return };
        // SAFETY: the window lives, no pointers.
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let (layered, transparent) = (WS_EX_LAYERED.0 as isize, WS_EX_TRANSPARENT.0 as isize);
        let wanted = if pass {
            style | layered | transparent
        } else {
            (style | layered) & !transparent
        };
        if wanted == style {
            return;
        }
        // SAFETY: as above.
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted) };
        if style & layered == 0 {
            // SAFETY: as above. A layered window is invisible until then.
            if let Err(err) =
                unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) }
            {
                tracing::warn!(%err, "the window may stay invisible");
            }
        }
    }

    /// In the browser. Starting one takes a while, so not on this thread. The
    /// explorer would read a comma in the address as an option of its own.
    pub fn open_page(page: String) -> std::io::Result<()> {
        std::thread::Builder::new()
            .name("browser".into())
            .spawn(move || {
                let page = HSTRING::from(page);
                // SAFETY: COM is started and ended on this thread, the texts
                // outlive the call.
                let result = unsafe {
                    let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    let result = ShellExecuteW(None, w!("open"), &page, None, None, SW_SHOWNORMAL);
                    if com.is_ok() {
                        CoUninitialize();
                    }
                    result
                };
                // More than 32 means that it worked.
                if result.0 as usize <= 32 {
                    tracing::warn!(code = result.0 as usize, "page not opened");
                }
            })
            .map(drop)
    }

    pub fn open_folder(path: &std::path::Path) -> std::io::Result<()> {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map(drop)
    }

    pub fn parent_program() -> Option<std::path::PathBuf> {
        let parent = parent_id(std::process::id())?;
        let mut name = [0_u16; 1024];
        let mut length = u32::try_from(name.len()).ok()?;
        // SAFETY: the handle is owned and closed at the end; `name` is as long
        // as `length` says and outlives the call.
        unsafe {
            let process =
                Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, parent).ok()?);
            QueryFullProcessImageNameW(
                *process,
                PROCESS_NAME_WIN32,
                PWSTR(name.as_mut_ptr()),
                &raw mut length,
            )
            .ok()?;
        }
        let name = name.get(..length as usize)?;
        Some(std::ffi::OsString::from_wide(name).into())
    }

    fn parent_id(of: u32) -> Option<u32> {
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).ok()?,
            ..Default::default()
        };
        // SAFETY: the snapshot is owned and closed at the end; `entry` knows its
        // size and outlives the calls.
        unsafe {
            let processes = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
            Process32FirstW(*processes, &raw mut entry).ok()?;
            while entry.th32ProcessID != of {
                Process32NextW(*processes, &raw mut entry).ok()?;
            }
        }
        Some(entry.th32ParentProcessID)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{MonitorHandle, Vec2, Window, WindowAttributes};

    /// Neither the window's place nor the pointer is known there.
    pub fn on_wayland() -> bool {
        // The daemon's window control works through X11 where it can.
        std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some()
    }

    pub fn decorate(attributes: WindowAttributes) -> WindowAttributes {
        attributes
    }

    pub fn floor(monitor: &MonitorHandle) -> Option<f32> {
        x11::floor(monitor)
    }

    pub fn pointer() -> Option<Vec2> {
        x11::pointer()
    }

    pub fn is_button_down() -> bool {
        x11::is_button_down()
    }

    /// Nobody tells when that is.
    pub fn wait_for_desktop() {}

    /// The window manager keeps it there.
    pub fn sink(_window: &Window) {}

    /// The window manager sees to it.
    pub fn is_in_front(_window: &Window) -> bool {
        true
    }

    pub fn raise(window: &Window) {
        x11::raise(window);
    }

    pub fn pass_clicks(window: &Window, pass: bool) {
        if let Err(err) = window.set_cursor_hittest(!pass) {
            tracing::warn!(%err, "clicks do not pass through");
        }
    }

    pub fn open_page(page: String) -> std::io::Result<()> {
        // The same programs open both.
        open_folder(page.as_ref())
    }

    pub fn open_folder(path: &std::path::Path) -> std::io::Result<()> {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(path)
            .spawn()
            .map(drop)
    }

    pub fn parent_program() -> Option<std::path::PathBuf> {
        let id = std::os::unix::process::parent_id();
        let program = std::fs::read_link(format!("/proc/{id}/exe")).ok()?;
        // So it is called once an update has replaced it while it runs.
        let name = program.to_str().and_then(|p| p.strip_suffix(" (deleted)"));
        Some(name.map_or_else(|| program.clone(), Into::into))
    }

    #[cfg(target_os = "linux")]
    mod x11 {
        use std::sync::OnceLock;

        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, KeyButMask};
        use x11rb::rust_connection::RustConnection;

        use egui_winit::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use x11rb::protocol::xproto::{ConfigureWindowAux, StackMode};

        use super::{MonitorHandle, Vec2, Window};

        /// In front of the others that stay on top; the window manager may refuse.
        pub fn raise(window: &Window) {
            let id = match window.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Xlib(handle)) => u32::try_from(handle.window).ok(),
                Ok(RawWindowHandle::Xcb(handle)) => Some(handle.window.get()),
                _ => None,
            };
            if let (Some(id), Some((connection, _))) = (id, display()) {
                let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
                let _ = connection.configure_window(id, &above);
                let _ = connection.flush();
            }
        }

        fn display() -> Option<&'static (RustConnection, u32)> {
            static DISPLAY: OnceLock<Option<(RustConnection, u32)>> = OnceLock::new();
            DISPLAY
                .get_or_init(|| {
                    let (connection, screen) = x11rb::connect(None).ok()?;
                    let root = connection.setup().roots.get(screen)?.root;
                    Some((connection, root))
                })
                .as_ref()
        }

        pub fn pointer() -> Option<Vec2> {
            let (connection, root) = display()?;
            let at = connection.query_pointer(*root).ok()?.reply().ok()?;
            Some(Vec2::new(at.root_x.into(), at.root_y.into()))
        }

        pub fn is_button_down() -> bool {
            let buttons = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
            display()
                .and_then(|(connection, root)| connection.query_pointer(*root).ok()?.reply().ok())
                .is_some_and(|at| at.mask.intersects(buttons))
        }

        /// X11 has one work area for all monitors together: its lower edge
        /// counts for those it ends on.
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
        pub fn floor(monitor: &MonitorHandle) -> Option<f32> {
            let (connection, root) = display()?;
            let name = connection
                .intern_atom(true, b"_NET_WORKAREA")
                .ok()?
                .reply()
                .ok()?;
            let area = connection
                .get_property(false, *root, name.atom, AtomEnum::CARDINAL, 0, 4)
                .ok()?
                .reply()
                .ok()?;
            let area: Vec<u32> = area.value32()?.collect();
            let bottom = (*area.get(1)? + *area.get(3)?) as f32;
            let (at, size) = (monitor.position(), monitor.size());
            let full = (at.y + size.height as i32) as f32;
            (bottom > at.y as f32 + size.height as f32 * 0.5 && bottom <= full).then_some(bottom)
        }
    }

    #[cfg(not(target_os = "linux"))]
    mod x11 {
        use super::{MonitorHandle, Vec2, Window};

        pub fn raise(_: &Window) {}

        pub fn pointer() -> Option<Vec2> {
            None
        }

        pub fn is_button_down() -> bool {
            false
        }

        pub fn floor(_: &MonitorHandle) -> Option<f32> {
            None
        }
    }
}

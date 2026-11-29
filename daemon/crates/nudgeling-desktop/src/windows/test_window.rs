//! A real, harmless top-level window owned by the daemon.
//!
//! Used by the end-to-end demo (`nudgeling-daemon demo-push`) and tests so the
//! buddy never has to touch the user's own windows during development.

use std::sync::mpsc;
use std::thread::JoinHandle;

use nudgeling_protocol::{ScreenRect, WindowId};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColorBrush};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW,
    IDC_ARROW, LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
    WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{HSTRING, w};

use crate::{DesktopError, Result};

const CLASS_NAME: windows::core::PCWSTR = w!("NudgelingTestWindow");

/// A daemon-owned test window running its own message loop thread.
/// Closed automatically on drop.
#[derive(Debug)]
pub struct TestWindow {
    id: WindowId,
    thread: Option<JoinHandle<()>>,
}

impl TestWindow {
    /// Creates and shows a test window whose outer rect is `rect`.
    ///
    /// # Errors
    /// Returns [`DesktopError::Os`] if window creation fails.
    pub fn spawn(title: &str, rect: ScreenRect) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<std::result::Result<u64, String>>();
        let title = HSTRING::from(title);
        let thread = std::thread::Builder::new()
            .name("nudgeling-test-window".into())
            .spawn(move || run_window_thread(&title, rect, &tx))
            .map_err(|e| DesktopError::Os {
                code: -1,
                message: format!("failed to spawn window thread: {e}"),
            })?;

        match rx.recv() {
            Ok(Ok(raw)) => Ok(Self {
                id: WindowId(raw),
                thread: Some(thread),
            }),
            Ok(Err(message)) => {
                let _ = thread.join();
                Err(DesktopError::Os { code: -1, message })
            }
            Err(_) => {
                let _ = thread.join();
                Err(DesktopError::Os {
                    code: -1,
                    message: "test window thread exited unexpectedly".into(),
                })
            }
        }
    }

    /// Window id usable with [`crate::DesktopAdapter`].
    #[must_use]
    pub const fn id(&self) -> WindowId {
        self.id
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        let hwnd = super::to_hwnd(self.id);
        // SAFETY: posting to a possibly already destroyed window is harmless.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_window_thread(
    title: &HSTRING,
    rect: ScreenRect,
    tx: &mpsc::Sender<std::result::Result<u64, String>>,
) {
    let hwnd = match create_window(title, rect) {
        Ok(hwnd) => hwnd,
        Err(err) => {
            let _ = tx.send(Err(err.message()));
            return;
        }
    };
    let _ = tx.send(Ok(super::to_id(hwnd).0));

    let mut msg = MSG::default();
    // SAFETY: standard message loop on the thread that owns the window.
    // GetMessageW returns -1 on error, 0 on WM_QUIT.
    while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `msg` was filled by GetMessageW.
        unsafe {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }
}

fn create_window(title: &HSTRING, rect: ScreenRect) -> windows::core::Result<HWND> {
    // SAFETY: all pointers passed below reference live locals or statics.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassW(&raw const class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            title,
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_DESTROY {
        // SAFETY: ends this thread's message loop.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: default processing for all other messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

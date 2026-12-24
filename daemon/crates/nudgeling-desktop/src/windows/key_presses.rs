//! Counts key presses anywhere in the session, without knowing which keys.
//!
//! Windows sends `WM_INPUT` to a window that asked for keyboard input. The
//! message only carries a handle; the key would have to be fetched with
//! `GetRawInputData`. **That is never called here**: the message itself is
//! all that is counted, so nothing in this program ever learns what somebody
//! types, passwords included. Keep it that way.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

use nudgeling_protocol::WindowId;
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{
    RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    MSG, PostMessageW, PostQuitMessage, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
    WM_DESTROY, WM_INPUT, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use crate::{DesktopError, Result};

const CLASS_NAME: PCWSTR = w!("NudgelingKeyCounter");
/// "Generic desktop" and "keyboard" in the USB tables.
const USAGE_PAGE: u16 = 1;
const USAGE_KEYBOARD: u16 = 6;

/// Only ever rises. Pressing and releasing a key both count.
static COUNT: AtomicU64 = AtomicU64::new(0);

/// Counts as long as it lives.
#[derive(Debug)]
pub(super) struct KeyCounter {
    window: WindowId,
    thread: Option<JoinHandle<()>>,
}

fn failed(message: String) -> DesktopError {
    DesktopError::Os { code: -1, message }
}

impl KeyCounter {
    /// Starts to count.
    pub(super) fn start() -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("nudgeling-key-counter".into())
            .spawn(move || run(&tx))
            .map_err(|e| failed(format!("no thread to count key presses: {e}")))?;
        let started: std::result::Result<WindowId, String> = rx
            .recv()
            .unwrap_or_else(|_| Err("the key counter ended at once".into()));
        match started {
            Ok(window) => Ok(Self {
                window,
                thread: Some(thread),
            }),
            Err(message) => {
                let _ = thread.join();
                Err(failed(message))
            }
        }
    }

    /// How many there were so far.
    pub(super) fn count() -> u64 {
        COUNT.load(Ordering::Relaxed)
    }
}

impl Drop for KeyCounter {
    fn drop(&mut self) {
        let hwnd = super::to_hwnd(self.window);
        // SAFETY: posting to a possibly already destroyed window is harmless.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(tx: &mpsc::Sender<std::result::Result<WindowId, String>>) {
    let hwnd = match create_window() {
        Ok(hwnd) => hwnd,
        Err(err) => {
            let _ = tx.send(Err(err.message()));
            return;
        }
    };
    if let Err(err) = listen(hwnd) {
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { DestroyWindow(hwnd) };
        let _ = tx.send(Err(err.message()));
        return;
    }
    let _ = tx.send(Ok(super::to_id(hwnd)));
    let mut msg = MSG::default();
    // SAFETY: standard message loop on the thread that owns the window.
    while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `msg` was filled by GetMessageW.
        unsafe { DispatchMessageW(&raw const msg) };
    }
    let device = RAWINPUTDEVICE {
        usUsagePage: USAGE_PAGE,
        usUsage: USAGE_KEYBOARD,
        dwFlags: RIDEV_REMOVE,
        hwndTarget: HWND::default(),
    };
    // SAFETY: the slice holds one initialized entry of the given size.
    let _ = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
}

/// A window that is never shown and only gets messages.
fn create_window() -> windows::core::Result<HWND> {
    // SAFETY: all pointers passed below reference live locals or statics.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassW(&raw const class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
    }
}

/// Asks for a message per key press, also while other programs are in use.
fn listen(hwnd: HWND) -> windows::core::Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: USAGE_PAGE,
        usUsage: USAGE_KEYBOARD,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    // SAFETY: the slice holds one initialized entry of the given size and the
    // window is alive.
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT {
        // The content stays unread, see the module description.
        COUNT.fetch_add(1, Ordering::Relaxed);
    } else if msg == WM_DESTROY {
        // SAFETY: ends this thread's message loop.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: default processing; for WM_INPUT it frees the unread input.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::SendMessageW;

    #[test]
    fn counts_and_stops() {
        let counter = KeyCounter::start().expect("starts");
        let before = KeyCounter::count();
        // A message as for a key, without one: nobody's typing is touched.
        // SAFETY: the window is alive, the handle is empty and never read.
        unsafe {
            SendMessageW(
                super::super::to_hwnd(counter.window),
                WM_INPUT,
                Some(WPARAM(1)),
                Some(LPARAM(0)),
            )
        };
        assert!(KeyCounter::count() > before);
        drop(counter);
        // It can start again.
        drop(KeyCounter::start().expect("starts again"));
    }

    #[test]
    fn never_reads_which_key_it_was() {
        let source = include_str!("key_presses.rs");
        let code = source.split("#[cfg(test)]").next().expect("code");
        let calls = code
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| line.contains("GetRawInput"));
        assert_eq!(calls.count(), 0);
    }
}

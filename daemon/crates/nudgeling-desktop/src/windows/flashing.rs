//! Hears which windows flash in the taskbar because they want the user.
//!
//! Windows tells this every window that asked for the messages of the shell.
//! Only *which* window it is comes with them, never why.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;

use nudgeling_protocol::WindowId;
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DestroyWindow, DispatchMessageW,
    GetMessageW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterShellHookWindow,
    RegisterWindowMessageW, WM_CLOSE, WM_DESTROY, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::{DesktopError, Result};

const CLASS_NAME: PCWSTR = w!("NudgelingFlashing");
/// `HSHELL_REDRAW` with `HSHELL_HIGHBIT`: this window flashes.
const FLASHES: usize = 0x8006;
/// More nobody has to remember.
const MOST: usize = 16;

static SEEN: Mutex<VecDeque<WindowId>> = Mutex::new(VecDeque::new());

fn seen() -> MutexGuard<'static, VecDeque<WindowId>> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Listens as long as it lives.
#[derive(Debug)]
pub(super) struct Flashing {
    window: WindowId,
    thread: Option<JoinHandle<()>>,
}

fn failed(message: String) -> DesktopError {
    DesktopError::Os { code: -1, message }
}

impl Flashing {
    /// Starts to listen.
    pub(super) fn start() -> Result<Self> {
        seen().clear();
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("nudgeling-flashing".into())
            .spawn(move || run(&tx))
            .map_err(|e| failed(format!("no thread to notice flashing windows: {e}")))?;
        let started: std::result::Result<WindowId, String> = rx
            .recv()
            .unwrap_or_else(|_| Err("listening for flashing windows ended at once".into()));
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

    /// The windows that flashed since the last time, each once.
    pub(super) fn take() -> Vec<WindowId> {
        seen().drain(..).collect()
    }
}

impl Drop for Flashing {
    fn drop(&mut self) {
        let hwnd = super::to_hwnd(self.window);
        // SAFETY: posting to a possibly already destroyed window is harmless.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        seen().clear();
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
    // SAFETY: the window belongs to this thread and is alive.
    if !unsafe { RegisterShellHookWindow(hwnd) }.as_bool() {
        let err = windows::core::Error::from_thread();
        // SAFETY: as above.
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
}

/// A window that is never shown. One that only gets messages would not do: the
/// shell tells its news to real ones.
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
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

/// The number of the shell's message; the same in the whole session.
fn shell_message() -> u32 {
    // SAFETY: plain call with a static name; asking again gives the same one.
    unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_DESTROY {
        // SAFETY: the window is still there; then this thread's loop ends.
        unsafe {
            let _ = DeregisterShellHookWindow(hwnd);
            PostQuitMessage(0);
        }
        return LRESULT(0);
    }
    if wparam.0 == FLASHES && msg == shell_message() {
        let window = super::to_id(HWND(lparam.0 as *mut _));
        let mut seen = seen();
        if !seen.contains(&window) {
            if seen.len() >= MOST {
                seen.pop_front();
            }
            seen.push_back(window);
        }
        return LRESULT(0);
    }
    // SAFETY: default processing.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::SendMessageW;

    #[test]
    fn hears_each_window_once_and_stops() {
        let listens = Flashing::start().expect("starts");
        let tells = |what: usize, window: isize| {
            // A message as from the shell: nothing flashes on the desktop.
            // SAFETY: the window is alive, the handle is only remembered.
            unsafe {
                SendMessageW(
                    super::super::to_hwnd(listens.window),
                    shell_message(),
                    Some(WPARAM(what)),
                    Some(LPARAM(window)),
                )
            };
        };
        // Real windows may flash meanwhile.
        let heard = || {
            let mut seen = Flashing::take();
            seen.retain(|id| id.0 == 0x7FFF_0001);
            seen.len()
        };
        tells(6, 0x7FFF_0001);
        assert_eq!(heard(), 0, "only its title is new");
        tells(FLASHES, 0x7FFF_0001);
        tells(FLASHES, 0x7FFF_0001);
        assert_eq!(heard(), 1);
        assert_eq!(heard(), 0, "told already");
        drop(listens);
        drop(Flashing::start().expect("starts again"));
    }
}

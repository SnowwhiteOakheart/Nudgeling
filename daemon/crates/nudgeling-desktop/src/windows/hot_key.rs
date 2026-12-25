//! One key combination that works whatever program is in front.
//!
//! Asking for the state of the keys (`keys.rs`) gets no answer while a program
//! with more rights is in use, e.g. one that runs as administrator. A key that
//! is registered with Windows arrives nevertheless.

use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
};

use crate::{DesktopError, KeyChord, Result};

/// Belongs to the thread, so it is the only one.
const ID: i32 = 1;

fn failed(message: String) -> DesktopError {
    DesktopError::Os { code: -1, message }
}

/// Registered as long as it lives.
#[derive(Debug)]
pub(crate) struct Registered {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Registered {
    pub(crate) fn start(chord: KeyChord, on_press: Box<dyn Fn() + Send>) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("nudgeling-hot-key".into())
            .spawn(move || run(chord, on_press.as_ref(), &tx))
            .map_err(|e| failed(format!("no thread for the key: {e}")))?;
        let started: std::result::Result<u32, String> = rx
            .recv()
            .unwrap_or_else(|_| Err("the key ended at once".into()));
        match started {
            Ok(thread_id) => Ok(Self {
                thread_id,
                thread: Some(thread),
            }),
            Err(message) => {
                let _ = thread.join();
                Err(failed(message))
            }
        }
    }

    fn post(&self, message: u32) {
        // SAFETY: the thread runs until this is dropped; plain numbers.
        let _ = unsafe { PostThreadMessageW(self.thread_id, message, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        self.post(WM_QUIT);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(chord: KeyChord, on_press: &dyn Fn(), tx: &mpsc::Sender<std::result::Result<u32, String>>) {
    let mut with = MOD_NOREPEAT;
    for (is_wanted, modifier) in [
        (chord.ctrl, MOD_CONTROL),
        (chord.alt, MOD_ALT),
        (chord.shift, MOD_SHIFT),
        (chord.win, MOD_WIN),
    ] {
        if is_wanted {
            with |= modifier;
        }
    }
    // SAFETY: without a window the key belongs to this thread, which gets the
    // messages below.
    if let Err(err) = unsafe { RegisterHotKey(None, ID, with, u32::from(chord.key)) } {
        let _ = tx.send(Err(err.message()));
        return;
    }
    // SAFETY: plain query. The thread has a queue since it registered the key.
    let _ = tx.send(Ok(unsafe { GetCurrentThreadId() }));
    let mut msg = MSG::default();
    // SAFETY: standard message loop; WM_QUIT ends it.
    while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
        if msg.message == WM_HOTKEY {
            on_press();
        }
    }
    // SAFETY: registered above by this thread.
    let _ = unsafe { UnregisterHotKey(None, ID) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn belongs_to_one_and_is_given_back() {
        // F24 with everything: on no keyboard.
        let chord = KeyChord {
            ctrl: true,
            alt: true,
            shift: true,
            win: true,
            key: 0x87,
        };
        let (tx, rx) = mpsc::channel();
        let press = move || {
            let _ = tx.send(());
        };
        let key = Registered::start(chord, Box::new(press)).expect("free");
        assert!(Registered::start(chord, Box::new(|| {})).is_err(), "taken");
        // As if it was pressed; no real key is touched.
        key.post(WM_HOTKEY);
        rx.recv_timeout(Duration::from_secs(5)).expect("pressed");
        drop(key);
        drop(Registered::start(chord, Box::new(|| {})).expect("free again"));
    }
}

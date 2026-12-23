//! A message box, the only voice of a program without window and terminal.

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::HSTRING;

/// Shows `text` and returns once the user has closed it.
pub fn show_error(title: &str, text: &str) {
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    // SAFETY: no owner window; both strings are null-terminated and outlive the
    // call, which blocks.
    unsafe {
        MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }
}

//! A message box, the only voice of a program without window and terminal.

use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO,
    MessageBoxW,
};
use windows::core::HSTRING;

/// Asks a question with "No" as the default and waits for the answer.
pub fn ask(title: &str, question: &str) -> bool {
    let (title, question) = (HSTRING::from(title), HSTRING::from(question));
    let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND;
    // SAFETY: as in `show_error`.
    unsafe { MessageBoxW(None, &question, &title, style) == IDYES }
}

/// Shows `text` and returns once the user has closed it.
pub fn show_error(title: &str, text: &str) {
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    // SAFETY: no owner window; both strings are null-terminated and outlive the
    // call, which blocks.
    unsafe {
        MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }
}

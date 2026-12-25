//! Puts a text into the clipboard. Never reads it: what the user copied stays
//! unseen.

use std::sync::{Mutex, PoisonError};

use arboard::Clipboard;

use crate::{DesktopError, Result};

/// On Linux the text is gone as soon as nobody holds it.
static HELD: Mutex<Option<Clipboard>> = Mutex::new(None);

pub fn copy(text: &str) -> Result<()> {
    let failed = |err: arboard::Error| DesktopError::Os {
        code: 0,
        message: format!("clipboard: {err}"),
    };
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    let mut clipboard = match held.take() {
        Some(clipboard) => clipboard,
        None => Clipboard::new().map_err(failed)?,
    };
    clipboard.set_text(text).map_err(failed)?;
    *held = Some(clipboard);
    Ok(())
}

//! The MSIX package around this program, and the entry in it that lets it
//! start with the user's session.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::path::PathBuf;

use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::Storage::Packaging::Appx::{
    GetCurrentPackageFamilyName, GetCurrentPackagePath,
};
use windows::core::{Error, HSTRING, PWSTR};

use crate::{DesktopError, Result};

/// Family name and folder of the package this process is counted to.
pub(crate) fn package() -> Option<(String, PathBuf)> {
    // SAFETY: `text` hands over a buffer that is as long as it says.
    let family =
        text(|length, buffer| unsafe { GetCurrentPackageFamilyName(length, Some(buffer)) })?;
    // SAFETY: as above.
    let folder = text(|length, buffer| unsafe { GetCurrentPackagePath(length, Some(buffer)) })?;
    Some((family.into_string().ok()?, folder.into()))
}

/// What `ask` writes; `None` if there is no package.
fn text(ask: impl Fn(*mut u32, PWSTR) -> WIN32_ERROR) -> Option<OsString> {
    // Longer than any path Windows installs packages to.
    let mut buffer = [0_u16; 1024];
    let mut length = u32::try_from(buffer.len()).ok()?;
    if ask(&raw mut length, PWSTR(buffer.as_mut_ptr())) != ERROR_SUCCESS {
        return None;
    }
    let written = buffer.get(..usize::try_from(length).ok()?)?;
    let end = written.iter().position(|&c| c == 0)?;
    Some(OsString::from_wide(&written[..end]))
}

fn failed(err: &Error) -> DesktopError {
    DesktopError::Os {
        code: i64::from(err.code().0),
        message: err.message(),
    }
}

fn is_on(state: StartupTaskState) -> bool {
    state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy
}

fn task(id: &str) -> windows::core::Result<StartupTask> {
    StartupTask::GetAsync(&HSTRING::from(id))?.join()
}

/// Whether the task `id` of the package starts with the session.
pub(crate) fn starts(id: &str) -> bool {
    task(id)
        .and_then(|task| task.State())
        .inspect_err(|err| tracing::warn!(%err, "startup task not read"))
        .is_ok_and(is_on)
}

/// Switches it. What the user switched off in the settings of Windows can only
/// be switched on there.
pub(crate) fn set_starts(id: &str, on: bool) -> Result<()> {
    let switch = || {
        let task = task(id)?;
        if on {
            task.RequestEnableAsync()?.join()
        } else {
            task.Disable()?;
            task.State()
        }
    };
    let state = switch().map_err(|err| failed(&err))?;
    if is_on(state) == on {
        return Ok(());
    }
    Err(DesktopError::Os {
        code: state.0.into(),
        message: "Windows keeps the startup task as it is".into(),
    })
}

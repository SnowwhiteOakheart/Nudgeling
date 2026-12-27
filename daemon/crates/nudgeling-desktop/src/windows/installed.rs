//! What makes a program an installed one: shortcuts and the entry in the list
//! of programs. Everything only for this user, so no administrator is needed.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IPersistFile,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Profile, FOLDERID_Programs, FOLDERID_Videos, IShellLinkW, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellLink,
};
use windows::core::{Error, GUID, HSTRING, Interface};
use windows_registry::CURRENT_USER;

use crate::{DesktopError, Result};

fn failed(err: &Error) -> DesktopError {
    DesktopError::Os {
        code: i64::from(err.code().0),
        message: err.message(),
    }
}

const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

fn folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: `id` names a known folder; the string belongs to us and is freed
    // once it is copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(|err| failed(&err))?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from).map_err(|_| DesktopError::Os {
            code: 0,
            message: "a folder with an unreadable name".into(),
        })
    }
}

/// The user's start menu.
///
/// # Errors
/// If Windows does not know it.
pub fn start_menu() -> Result<PathBuf> {
    folder(&FOLDERID_Programs)
}

/// The user's desktop, wherever it was moved to.
///
/// # Errors
/// If Windows does not know it.
pub fn desktop() -> Result<PathBuf> {
    folder(&FOLDERID_Desktop)
}

/// Where the user keeps files, the most important first, wherever they were
/// moved to. What Windows does not know is left out.
#[must_use]
pub fn user_folders() -> Vec<PathBuf> {
    [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Pictures,
        FOLDERID_Videos,
        FOLDERID_Music,
        FOLDERID_Profile,
    ]
    .iter()
    .filter_map(|id| folder(id).ok())
    .collect()
}

/// Writes the shortcut `link` (`….lnk`) to `program`.
///
/// # Errors
/// If it cannot be written.
pub fn create_shortcut(link: &Path, program: &Path, arguments: &str, about: &str) -> Result<()> {
    let write = || -> windows::core::Result<()> {
        // SAFETY: COM is started for this thread and stays, which is harmless; an
        // error only means that it runs already. All strings are null-terminated
        // and outlive their calls.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shortcut.SetPath(&HSTRING::from(program))?;
            shortcut.SetArguments(&HSTRING::from(arguments))?;
            shortcut.SetDescription(&HSTRING::from(about))?;
            if let Some(folder) = program.parent() {
                shortcut.SetWorkingDirectory(&HSTRING::from(folder))?;
            }
            let file: IPersistFile = shortcut.cast()?;
            file.Save(&HSTRING::from(link), true)
        }
    };
    write().map_err(|err| failed(&err))
}

/// An entry in the list of installed programs.
#[derive(Debug)]
pub struct ListedProgram<'a> {
    /// What the user reads.
    pub name: &'a str,
    pub version: &'a str,
    pub folder: &'a Path,
    /// Its icon is shown.
    pub program: &'a Path,
    /// Command line that removes it.
    pub uninstall: &'a str,
    pub kilobytes: u32,
}

/// Puts `program` into the list under `key`, or updates it there.
///
/// # Errors
/// If the registry cannot be written.
pub fn list_program(key: &str, program: &ListedProgram<'_>) -> Result<()> {
    let write = || -> windows_registry::Result<()> {
        let entry = CURRENT_USER.create(format!(r"{LIST}\{key}"))?;
        entry.set_string("DisplayName", program.name)?;
        entry.set_string("DisplayVersion", program.version)?;
        entry.set_string("Publisher", "Nudgeling")?;
        entry.set_string("InstallLocation", program.folder.to_string_lossy())?;
        entry.set_string("DisplayIcon", program.program.to_string_lossy())?;
        entry.set_string("UninstallString", program.uninstall)?;
        entry.set_u32("EstimatedSize", program.kilobytes)?;
        entry.set_u32("NoModify", 1)?;
        entry.set_u32("NoRepair", 1)
    };
    write().map_err(|err| failed(&err))
}

/// Folder of the program under `key`, if it is in the list.
#[must_use]
pub fn listed_folder(key: &str) -> Option<PathBuf> {
    let entry = CURRENT_USER.open(format!(r"{LIST}\{key}")).ok()?;
    entry.get_string("InstallLocation").ok().map(PathBuf::from)
}

/// Takes the entry `key` off the list; one that is not there is fine.
///
/// # Errors
/// If the registry cannot be written.
pub fn unlist_program(key: &str) -> Result<()> {
    if listed_folder(key).is_none() {
        return Ok(());
    }
    CURRENT_USER
        .remove_tree(format!(r"{LIST}\{key}"))
        .map_err(|err| failed(&err))
}

/// The command the entry `name` in `place` starts.
pub(crate) fn autostart(place: &Path, name: &str) -> Option<String> {
    let entries = CURRENT_USER.open(place.to_string_lossy()).ok()?;
    entries.get_string(name).ok()
}

pub(crate) fn set_autostart(place: &Path, name: &str, program: Option<&Path>) -> Result<()> {
    let write = || -> windows_registry::Result<()> {
        let entries = CURRENT_USER.create(place.to_string_lossy())?;
        match program {
            Some(program) => entries.set_string(name, format!("\"{}\"", program.display())),
            None if entries.get_string(name).is_ok() => entries.remove_value(name),
            None => Ok(()),
        }
    };
    write().map_err(|err| failed(&err))
}

/// Removes a key and everything in it.
pub(crate) fn remove_key(place: &Path) -> Result<()> {
    CURRENT_USER
        .remove_tree(place.to_string_lossy())
        .map_err(|err| failed(&err))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_unlists_a_program() {
        let key = format!("Nudgeling-test-{}", std::process::id());
        let folder = std::env::temp_dir();
        let program = ListedProgram {
            name: "Test",
            version: "1",
            folder: &folder,
            program: &folder.join("x.exe"),
            uninstall: "x --uninstall",
            kilobytes: 1,
        };
        list_program(&key, &program).expect("listed");
        let found = listed_folder(&key);
        unlist_program(&key).expect("unlisted");
        assert_eq!(found, Some(folder));
        assert_eq!(listed_folder(&key), None);
        unlist_program(&key).expect("twice is fine");
    }

    #[test]
    fn writes_a_shortcut() {
        let folder = std::env::temp_dir();
        let link = folder.join(format!("nudgeling-{}.lnk", std::process::id()));
        create_shortcut(&link, &folder.join("x.exe"), "--a", "Test").expect("written");
        assert!(link.is_file());
        std::fs::remove_file(link).expect("removed");
        assert!(start_menu().expect("start menu").is_dir());
        assert!(desktop().expect("desktop").is_dir());
    }
}

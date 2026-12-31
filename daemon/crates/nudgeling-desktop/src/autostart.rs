//! Starting a program together with the user's session. Always the user's own
//! choice, and only for this user.

use std::path::{Path, PathBuf};

#[cfg(not(windows))]
use crate::DesktopError;
use crate::Result;

/// The entry of one program among those that start with the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autostart {
    name: String,
    /// Key of the registry or folder of the entries.
    place: Option<PathBuf>,
    /// The entry is a task in the manifest of our package, `name` its id.
    is_task: bool,
}

/// Where Windows looks.
#[cfg(windows)]
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

impl Autostart {
    /// The entry with this name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        #[cfg(windows)]
        let place = Some(PathBuf::from(RUN));
        #[cfg(not(windows))]
        let place = Self::folder();
        Self {
            name: name.into(),
            place,
            is_task: false,
        }
    }

    /// The startup task with this id in the manifest of our package. The
    /// registry is no way there: Windows does not see what a package writes.
    #[must_use]
    pub fn of_package(id: &str) -> Self {
        Self {
            name: id.into(),
            place: None,
            is_task: true,
        }
    }

    /// Whether the settings of Windows have the last word about it.
    #[must_use]
    pub const fn is_task(&self) -> bool {
        self.is_task
    }

    /// An entry where the system does not look, for trying it out. `name` has
    /// to be unique.
    #[must_use]
    pub fn for_trying(name: &str) -> Self {
        let place = if cfg!(windows) {
            PathBuf::from("Software").join(name)
        } else {
            std::env::temp_dir().join(name)
        };
        Self {
            name: name.into(),
            place: Some(place),
            is_task: false,
        }
    }

    #[cfg(not(windows))]
    fn folder() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")));
        config.map(|c| c.join("autostart"))
    }

    /// Whether this system can do it.
    #[must_use]
    pub fn is_supported(&self) -> bool {
        cfg!(windows) || (cfg!(target_os = "linux") && self.place.is_some())
    }

    /// The program that starts, if there is an entry.
    #[must_use]
    pub fn program(&self) -> Option<PathBuf> {
        #[cfg(windows)]
        if self.is_task {
            // It can only name the program of the package.
            return std::env::current_exe()
                .ok()
                .filter(|_| crate::windows::store::starts(&self.name));
        }
        #[cfg(windows)]
        let command = crate::windows::installed::autostart(self.place.as_ref()?, &self.name)?;
        #[cfg(not(windows))]
        let command = std::fs::read_to_string(self.file()?)
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("Exec=").map(str::to_owned))?;
        Some(PathBuf::from(command.trim().trim_matches('"')))
    }

    /// Starts `program` with every session from now on, or nothing any more.
    ///
    /// # Errors
    /// [`DesktopError::Unsupported`], or if the entry cannot be written. In a
    /// package also if the user switched it off in the settings of Windows.
    pub fn set(&self, program: Option<&Path>) -> Result<()> {
        #[cfg(windows)]
        {
            if self.is_task {
                return crate::windows::store::set_starts(&self.name, program.is_some());
            }
            let place = self.place.as_deref().unwrap_or(Path::new(RUN));
            crate::windows::installed::set_autostart(place, &self.name, program)?;
            if program.is_none() && place != Path::new(RUN) {
                crate::windows::installed::remove_key(place)?;
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let Some(file) = self.file() else {
                return Err(DesktopError::Os {
                    code: -1,
                    message: "nowhere to start programs with the session".into(),
                });
            };
            let failed = |e: std::io::Error| DesktopError::Os {
                code: e.raw_os_error().unwrap_or(-1).into(),
                message: e.to_string(),
            };
            let Some(program) = program else {
                return match std::fs::remove_file(file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(failed(e)),
                    _ => Ok(()),
                };
            };
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder).map_err(failed)?;
            }
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName={}\nExec=\"{}\"\n",
                self.name,
                program.display()
            );
            std::fs::write(file, entry).map_err(failed)
        }
    }

    #[cfg(not(windows))]
    fn file(&self) -> Option<PathBuf> {
        let folder = self.place.as_ref().filter(|_| self.is_supported())?;
        Some(folder.join(format!("{}.desktop", self.name.to_lowercase())))
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;

    #[test]
    fn comes_and_goes() {
        let entry = Autostart::for_trying(&format!("nudgeling-auto-{}", std::process::id()));
        assert!(entry.is_supported());
        assert_eq!(entry.program(), None);
        let program = std::env::temp_dir().join("no such program.exe");
        entry.set(Some(&program)).expect("set");
        let found = entry.program();
        entry.set(None).expect("removed");
        assert_eq!(found, Some(program));
        assert_eq!(entry.program(), None);
        entry.set(None).expect("nothing to remove is fine");
    }
}

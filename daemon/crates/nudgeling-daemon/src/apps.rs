//! Programs the buddy may start, from `<data dir>/apps.toml`.
//!
//! The user lists them with full path and fixed arguments. The model only
//! picks a name from that list; nothing it writes ever reaches a command
//! line, and no shell is involved.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::Context;
use serde::Deserialize;

const TEMPLATE: &str = r#"# Programs your Nudgeling may start when you ask for it.
# It asks you every time before it does. Full path, no shell, fixed arguments.
#
# [apps.Rechner]
# path = 'C:\Windows\System32\calc.exe'
#
# [apps.Musik]
# path = '/usr/bin/spotify'
# args = ["--minimized"]
"#;

/// Scripts that Windows would hand to a shell.
const SHELL_SCRIPTS: &[&str] = &["bat", "cmd", "ps1", "vbs", "js", "lnk"];

/// A program the user allowed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// Absolute path of the executable.
    pub path: PathBuf,
    /// Fixed arguments.
    #[serde(default)]
    pub args: Vec<String>,
}

/// The allowed programs by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppList {
    apps: BTreeMap<String, App>,
}

impl AppList {
    /// Reads the list; writes an empty one with an explanation if there is
    /// none. Entries that cannot be started safely are left out.
    ///
    /// # Errors
    /// Unreadable or malformed file.
    pub fn load_or_create(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, TEMPLATE)
                .with_context(|| format!("cannot write {}", path.display()))?;
        }
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("cannot parse {}", path.display()))
    }

    fn parse(text: &str) -> anyhow::Result<Self> {
        let mut list: Self = toml::from_str(text)?;
        list.apps.retain(|name, app| match app.problem() {
            None => true,
            Some(problem) => {
                tracing::warn!(app = %name, path = %app.path.display(), "not allowed: {problem}");
                false
            }
        });
        Ok(list)
    }

    /// Names for the model.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.apps.keys().map(String::as_str).collect()
    }

    /// The entry with this name, ignoring case.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<(&str, &App)> {
        let wanted = name.trim().to_lowercase();
        self.apps
            .iter()
            .find(|(name, _)| name.to_lowercase() == wanted)
            .map(|(name, app)| (name.as_str(), app))
    }
}

impl App {
    fn problem(&self) -> Option<&'static str> {
        if !self.path.is_absolute() {
            return Some("the path must be absolute");
        }
        is_script(&self.path).then_some("scripts and shortcuts are not started, only programs")
    }
}

/// Windows would hand it to a shell.
pub(crate) fn is_script(path: &Path) -> bool {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    SHELL_SCRIPTS.contains(&extension.as_str())
}

/// Starts programs. Replaced in tests, so that they never start any.
pub trait Launcher: Send + Sync + std::fmt::Debug {
    /// Starts `app` and returns without waiting for it.
    ///
    /// # Errors
    /// If it cannot be started.
    fn launch(&self, app: &App) -> std::io::Result<()>;
}

/// Starts real processes.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessLauncher;

impl Launcher for ProcessLauncher {
    fn launch(&self, app: &App) -> std::io::Result<()> {
        let mut child = Command::new(&app.path)
            .args(&app.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // Collects the exit status, else Unix keeps a zombie.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_is_valid_and_empty() {
        assert!(AppList::parse(TEMPLATE).expect("parse").names().is_empty());
        let uncommented: String = TEMPLATE
            .lines()
            .skip(3)
            .map(|l| format!("{}\n", l.trim_start_matches("# ").trim_start_matches('#')))
            .collect();
        let list: AppList = toml::from_str(&uncommented).expect("examples parse");
        assert_eq!(list.names(), ["Musik", "Rechner"]);
    }

    #[test]
    fn only_absolute_programs_are_allowed() {
        let root = if cfg!(windows) { "C:/" } else { "/" };
        let list = AppList::parse(&format!(
            "[apps.Good]\npath = '{root}good.exe'\nargs = ['-x']\n\
             [apps.Relative]\npath = 'evil.exe'\n\
             [apps.Script]\npath = '{root}evil.CMD'\n"
        ))
        .expect("parse");
        assert_eq!(list.names(), ["Good"]);
        assert_eq!(list.find(" good ").expect("found").1.args, ["-x"]);
        assert!(list.find("Script").is_none());
        assert!(AppList::parse("[apps.X]\npath = '/x'\nshell = true").is_err());
    }
}

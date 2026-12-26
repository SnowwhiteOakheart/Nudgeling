//! Who started this program. In the shipped build (feature `shipped`) only
//! Nudgeling may: alone the figure would stand there without a mind.
//!
//! This keeps people from starting the wrong program. It is no protection
//! against somebody who wants to get around it.

use std::path::{Path, PathBuf};

use crate::app::parent_program;

/// The program for users, without the ending of the system.
const PROGRAM: &str = "nudgeling";

/// Whether the program for users in the same folder started this one.
#[must_use]
pub fn is_nudgeling() -> bool {
    match (parent_program(), std::env::current_exe()) {
        (Some(parent), Ok(this)) => is_beside(&resolved(parent), &resolved(this)),
        _ => false,
    }
}

/// Without links and short names, which differ with the way it was started.
fn resolved(path: PathBuf) -> PathBuf {
    path.canonicalize().unwrap_or(path)
}

fn is_beside(parent: &Path, this: &Path) -> bool {
    let is_program = parent
        .file_stem()
        .is_some_and(|name| name.eq_ignore_ascii_case(PROGRAM));
    is_program && parent.parent() == this.parent()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_program_beside_it_counts() {
        let folder = Path::new("programs").join("Nudgeling");
        let this = folder.join("nudgeling-stage.exe");
        let is_beside = |parent: PathBuf| is_beside(&parent, &this);
        assert!(is_beside(folder.join("Nudgeling.exe")));
        assert!(is_beside(folder.join("nudgeling")));
        assert!(!is_beside(folder.join("nudgeling-daemon.exe")));
        assert!(!is_beside(folder.join("cmd.exe")));
        assert!(!is_beside(Path::new("elsewhere").join("Nudgeling.exe")));
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn knows_who_started_it() {
        let parent = parent_program().expect("cargo or a shell");
        assert!(parent.is_file(), "{}", parent.display());
        assert!(!is_nudgeling());
    }
}

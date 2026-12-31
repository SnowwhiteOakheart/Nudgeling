//! The edition of the Microsoft Store: the same program in an MSIX package.
//! There the folder of the program is read-only, new files in `%LOCALAPPDATA%`
//! end up in a folder that only the package sees, entries in the registry too,
//! and only the Store may replace the program.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The package this program runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePackage {
    /// Folder of the user's data. Windows removes it together with the package.
    pub data_dir: PathBuf,
    /// Folder for what has to outlive the package: the copies of the memory.
    pub kept_dir: PathBuf,
}

/// The package this program belongs to; `None` for every other edition.
#[must_use]
pub fn store_package() -> Option<&'static StorePackage> {
    static PACKAGE: OnceLock<Option<StorePackage>> = OnceLock::new();
    PACKAGE.get_or_init(find).as_ref()
}

/// Puts the runtime of Visual C++ from our package beside a program that was
/// loaded, into `folder`. The package may not install it for the whole
/// computer, and Windows does not look into the package for that program. Does
/// nothing in other editions.
///
/// # Errors
/// If a file cannot be copied.
pub fn bring_cpp_runtime(folder: &Path) -> std::io::Result<()> {
    if store_package().is_none() {
        return Ok(());
    }
    let this = std::env::current_exe()?;
    copy_libraries(this.parent().unwrap_or(Path::new("")), folder)
}

/// What the program has itself stays.
fn copy_libraries(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let is_library = ["vcruntime140", "msvcp140", "concrt140", "vcomp140"]
            .iter()
            .any(|start| name.starts_with(start))
            && Path::new(&name).extension().is_some_and(|e| e == "dll");
        let target = to.join(&name);
        if is_library && !target.exists() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn find() -> Option<StorePackage> {
    let (family, folder) = crate::windows::store::package()?;
    // Programs that an app of the Store starts are counted to its package, for
    // example this one from a terminal. Only what lies inside is ours.
    if !is_inside(&std::env::current_exe().ok()?, &folder) {
        return None;
    }
    let folder_of = |key| std::env::var_os(key).filter(|dir| !dir.is_empty());
    Some(package(
        &family,
        Path::new(&folder_of("LOCALAPPDATA")?),
        Path::new(&folder_of("USERPROFILE")?),
    ))
}

#[cfg(not(windows))]
const fn find() -> Option<StorePackage> {
    None
}

#[cfg(any(windows, test))]
fn package(family: &str, local: &Path, home: &Path) -> StorePackage {
    StorePackage {
        // Its real place, so that nothing is redirected and programs outside
        // of the package find the same files.
        data_dir: local.join("Packages").join(family).join("LocalState"),
        kept_dir: home.join("Nudgeling"),
    }
}

#[cfg(any(windows, test))]
fn is_inside(program: &Path, folder: &Path) -> bool {
    let resolved = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    resolved(program).starts_with(resolved(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_editions_have_no_package() {
        // Also if whoever started the tests is an app of the Store.
        assert_eq!(store_package(), None);
    }

    #[test]
    fn data_goes_with_the_package_and_copies_stay() {
        let home = Path::new("home");
        let it = package("Nudgeling_abc", &home.join("Local"), home);
        assert!(it.data_dir.ends_with("Packages/Nudgeling_abc/LocalState"));
        assert_eq!(it.kept_dir, home.join("Nudgeling"));
        assert!(!it.kept_dir.starts_with(home.join("Local")));
    }

    #[test]
    fn libraries_come_along_and_replace_nothing() {
        let dir = std::env::temp_dir().join(format!("nudgeling-libraries-{}", std::process::id()));
        let (from, to) = (dir.join("from"), dir.join("to"));
        for folder in [&from, &to] {
            std::fs::create_dir_all(folder).expect("folder");
        }
        for name in ["vcruntime140_1.dll", "msvcp140.dll", "Nudgeling.exe"] {
            std::fs::write(from.join(name), "ours").expect("written");
        }
        std::fs::write(to.join("msvcp140.dll"), "its own").expect("written");
        copy_libraries(&from, &to).expect("copied");
        let read = |name| std::fs::read_to_string(to.join(name)).ok();
        assert_eq!(read("vcruntime140_1.dll").as_deref(), Some("ours"));
        assert_eq!(read("msvcp140.dll").as_deref(), Some("its own"));
        assert_eq!(read("Nudgeling.exe"), None);
        std::fs::remove_dir_all(dir).expect("removed");
    }

    #[test]
    fn only_programs_in_the_package_belong_to_it() {
        let folder = Path::new("apps").join("Nudgeling");
        assert!(is_inside(&folder.join("Nudgeling.exe"), &folder));
        assert!(!is_inside(Path::new("apps/Nudgeling2/x.exe"), &folder));
        assert!(!is_inside(Path::new("x.exe"), &folder));
    }
}

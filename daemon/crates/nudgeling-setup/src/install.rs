//! The program itself: `Nudgeling-Setup.exe` is this assistant with an archive
//! at its end. It is unpacked for this user only, listed among the installed
//! programs and can be removed again.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, ensure};
use nudgeling_desktop::Autostart;
use nudgeling_protocol::UiLanguage;
use tokio_util::sync::CancellationToken;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::catalog::{MODELS, RUNTIMES};
use nudgeling_daemon::{unpack, updates};

/// Ends the file, after the length of the archive.
const MARK: &[u8; 8] = b"NUDGESET";
/// Names of all files that were installed, one per line.
const LIST: &str = "installed.txt";
/// The program for users.
pub const PROGRAM: &str = "Nudgeling.exe";
/// This assistant, beside it.
pub const ASSISTANT: &str = "nudgeling-setup.exe";
/// Its entry in the list of programs.
pub const KEY: &str = "Nudgeling";

/// Where shortcuts and entry go. Tests have places of their own.
#[derive(Debug, Clone)]
pub struct Places {
    pub start_menu: PathBuf,
    pub desktop: PathBuf,
    /// Name of the entry in the list of installed programs.
    pub key: String,
    /// Lets it start with the user's session.
    pub autostart: Autostart,
}

impl Places {
    /// Those of the user.
    ///
    /// # Errors
    /// If the system does not tell or does not know such places.
    pub fn of_user() -> anyhow::Result<Self> {
        #[cfg(windows)]
        {
            use nudgeling_desktop::windows::installed;
            Ok(Self {
                start_menu: installed::start_menu()?,
                desktop: installed::desktop()?,
                key: KEY.into(),
                autostart: Autostart::new(KEY),
            })
        }
        #[cfg(not(windows))]
        anyhow::bail!("there is no installer for this system ({KEY})")
    }

    /// Everything inside `folder`, for trying it out.
    #[must_use]
    pub fn inside(folder: &Path, key: &str) -> Self {
        Self {
            start_menu: folder.join("start-menu"),
            desktop: folder.join("desktop"),
            key: key.into(),
            autostart: Autostart::for_trying(&format!("{key}-autostart")),
        }
    }
}

/// Where it was installed before.
#[must_use]
pub fn installed_folder(places: &Places) -> Option<PathBuf> {
    #[cfg(windows)]
    return nudgeling_desktop::windows::installed::listed_folder(&places.key)
        .filter(|folder| is_installed(folder));
    #[cfg(not(windows))]
    {
        let _ = places;
        None
    }
}

/// Whether there is a shortcut on the desktop.
#[must_use]
pub fn is_on_desktop(places: &Places) -> bool {
    places.desktop.join("Nudgeling.lnk").is_file()
}

/// Folder for programs of this user only.
#[must_use]
pub fn default_folder() -> PathBuf {
    nudgeling_daemon::paths::default_data_dir()
        .parent()
        .unwrap_or(Path::new("."))
        .join("Programs")
        .join("Nudgeling")
}

/// What an installer brings along.
#[derive(Debug)]
pub struct Payload {
    /// All files, without this assistant if it is the installer itself.
    pub archive: Vec<u8>,
    /// The installer without its archive, which is this assistant.
    pub assistant: Vec<u8>,
}

/// What is in `program`, if it is an installer.
///
/// # Errors
/// If the file cannot be read.
pub fn payload(program: &Path) -> anyhow::Result<Option<Payload>> {
    let mut file = File::open(program)?;
    let whole = file.metadata()?.len();
    let end = MARK.len() as u64 + 8;
    if whole < end {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(whole - end))?;
    let mut length = [0; 8];
    let mut mark = [0; MARK.len()];
    file.read_exact(&mut length)?;
    file.read_exact(&mut mark)?;
    if mark != *MARK {
        return Ok(None);
    }
    let length = u64::from_le_bytes(length);
    ensure!(length <= whole - end, "the installer is damaged");
    file.rewind()?;
    let mut assistant = Vec::new();
    (&mut file)
        .take(whole - end - length)
        .read_to_end(&mut assistant)?;
    let mut archive = Vec::new();
    file.take(length).read_to_end(&mut archive)?;
    Ok(Some(Payload { archive, assistant }))
}

/// Writes the installer `out`: `program` with everything in `folder`.
///
/// # Errors
/// Files that cannot be read or written, a folder without the program.
pub fn pack(program: &Path, folder: &Path, out: &Path) -> anyhow::Result<()> {
    ensure!(
        payload(program)?.is_none(),
        "this program is an installer already"
    );
    for needed in [PROGRAM, ASSISTANT] {
        ensure!(
            folder.join(needed).is_file(),
            "{needed} is missing in {}",
            folder.display()
        );
    }
    let mut installer = std::fs::read(program)?;
    // It is in there once already.
    let is_same = std::fs::read(folder.join(ASSISTANT))? == installer;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().large_file(false);
    for name in files_in(folder)? {
        if is_same && name == Path::new(ASSISTANT) {
            continue;
        }
        zip.start_file(name.to_string_lossy().replace('\\', "/"), options)?;
        std::io::copy(&mut File::open(folder.join(&name))?, &mut zip)?;
    }
    let archive = zip.finish()?.into_inner();
    installer.extend_from_slice(&archive);
    installer.extend_from_slice(&(archive.len() as u64).to_le_bytes());
    installer.extend_from_slice(MARK);
    std::fs::write(out, installer).with_context(|| format!("cannot write {}", out.display()))
}

/// All files below `folder`, by their path in it, in a fixed order.
fn files_in(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut left = vec![PathBuf::new()];
    while let Some(inside) = left.pop() {
        for entry in std::fs::read_dir(folder.join(&inside))? {
            let entry = entry?;
            let name = inside.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                left.push(name);
            } else {
                found.push(name);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Unpacks `payload` into `folder` and makes the program known to the system.
/// Files of an older version that are no longer needed go. `false` if
/// cancelled.
///
/// # Errors
/// Files in use, a disk that cannot be written.
pub fn install(
    payload: &Payload,
    folder: &Path,
    places: &Places,
    on_desktop: bool,
    language: UiLanguage,
    cancel: &CancellationToken,
) -> anyhow::Result<bool> {
    std::fs::create_dir_all(folder)
        .with_context(|| format!("cannot create {}", folder.display()))?;
    let old = listed(folder);
    // Known before the first one is written, so that nothing is left behind.
    let mut names: Vec<PathBuf> = Vec::new();
    let mut done = unpack::extract(Cursor::new(&payload.archive), folder, cancel, &mut |name| {
        names.push(name.to_owned());
    });
    if matches!(done, Ok(true)) && !names.iter().any(|name| name == Path::new(ASSISTANT)) {
        let target = folder.join(ASSISTANT);
        names.push(ASSISTANT.into());
        done = std::fs::write(&target, &payload.assistant)
            .with_context(|| format!("cannot write {}", target.display()))
            .map(|()| true);
    }
    let new: HashSet<&PathBuf> = names.iter().collect();
    let gone: Vec<&PathBuf> = old.iter().filter(|name| !new.contains(name)).collect();
    if !matches!(done, Ok(true)) {
        // Cancelled or failed: the next installation or removal knows them.
        let known: Vec<&PathBuf> = names.iter().chain(gone).collect();
        let written = write_list(folder, &known);
        return done.and_then(|_| written.map(|()| false));
    }
    for name in gone {
        let _ = std::fs::remove_file(folder.join(name));
    }
    write_list(folder, &names.iter().collect::<Vec<_>>())?;
    make_known(folder, places, on_desktop, language)?;
    Ok(true)
}

/// In the folder of the program: its files while an update replaces them.
const ASIDE: &str = ".before-update";
/// The program has so long to end before an update.
pub const ENDS_WITHIN: Duration = Duration::from_secs(60);

/// Replaces the installed program in `folder` with `payload` as soon as it has
/// ended. If anything goes wrong all of the old files are back. Shortcuts stay
/// as they are.
///
/// # Errors
/// Nothing is installed there, the program does not end `within` that time, or
/// see [`install`].
pub fn update(
    payload: &Payload,
    folder: &Path,
    places: &Places,
    language: UiLanguage,
    within: Duration,
) -> anyhow::Result<()> {
    ensure!(
        is_installed(folder),
        "no installation in {}",
        folder.display()
    );
    let mut names = listed(folder);
    // Also what is not ours.
    let before: HashSet<PathBuf> = files_in(folder)?.into_iter().collect();
    wait_until_ended(folder, &names, within)?;
    let aside = folder.join(ASIDE);
    if aside.exists() {
        std::fs::remove_dir_all(&aside)?;
    }
    names.push(LIST.into());
    let done = move_all(&names, folder, &aside).and_then(|()| {
        let on_desktop = is_on_desktop(places);
        let cancel = CancellationToken::new();
        install(payload, folder, places, on_desktop, language, &cancel).map(drop)
    });
    if let Err(err) = done {
        // What only the new version has.
        for name in files_in(folder).unwrap_or_default() {
            if !name.starts_with(ASIDE) && !before.contains(&name) {
                let _ = std::fs::remove_file(folder.join(name));
            }
        }
        move_all(&names, &aside, folder).context("the old version is not back")?;
        let _ = std::fs::remove_dir_all(&aside);
        return Err(err);
    }
    if let Err(err) = std::fs::remove_dir_all(&aside) {
        tracing::warn!(%err, "files of the old version stay");
    }
    Ok(())
}

/// Moves what there is of `names`, over what is there.
fn move_all(names: &[PathBuf], from: &Path, to: &Path) -> anyhow::Result<()> {
    for name in names {
        let (old, new) = (from.join(name), to.join(name));
        if !old.exists() {
            continue;
        }
        if let Some(parent) = new.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(&old, &new).with_context(|| format!("cannot move {}", old.display()))?;
    }
    Ok(())
}

/// A program that runs lets nobody write into its file. Appending would be
/// allowed, and so would be moving it.
fn wait_until_ended(folder: &Path, names: &[PathBuf], within: Duration) -> anyhow::Result<()> {
    let until = Instant::now() + within;
    for name in names {
        let path = folder.join(name);
        if path
            .extension()
            .is_none_or(|kind| !kind.eq_ignore_ascii_case("exe"))
            || !path.exists()
        {
            continue;
        }
        while let Err(err) = File::options().write(true).open(&path) {
            ensure!(
                Instant::now() < until,
                "{} is still in use: {err}",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(())
}

/// Whether the program in `folder` still runs.
#[must_use]
pub fn is_running(folder: &Path) -> bool {
    wait_until_ended(folder, &[PROGRAM.into()], Duration::ZERO).is_err()
}

fn write_list(folder: &Path, names: &[&PathBuf]) -> anyhow::Result<()> {
    let mut list = File::create(folder.join(LIST))?;
    for name in names {
        writeln!(list, "{}", name.to_string_lossy().replace('\\', "/"))?;
    }
    Ok(())
}

/// Files of an installation. Only plain paths inside the folder count.
fn listed(folder: &Path) -> Vec<PathBuf> {
    let list = std::fs::read_to_string(folder.join(LIST)).unwrap_or_default();
    list.lines()
        .map(PathBuf::from)
        .filter(|name| {
            let mut parts = name.components();
            name.components().next().is_some()
                && parts.all(|part| matches!(part, std::path::Component::Normal(_)))
        })
        .collect()
}

/// Whether Nudgeling was installed into `folder`.
#[must_use]
pub fn is_installed(folder: &Path) -> bool {
    listed(folder).iter().any(|name| name == Path::new(PROGRAM))
}

#[cfg(windows)]
fn links(places: &Places, language: UiLanguage) -> [(PathBuf, &'static str, &'static str); 2] {
    let assistant = language.pick(
        "Nudgeling einrichten.lnk",
        "Set up Nudgeling.lnk",
        "设置 Nudgeling.lnk",
    );
    [
        (
            places.start_menu.join("Nudgeling.lnk"),
            PROGRAM,
            "Nudgeling",
        ),
        (
            places.start_menu.join(assistant),
            ASSISTANT,
            "Nudgeling, Setup",
        ),
    ]
}

#[cfg(windows)]
fn make_known(
    folder: &Path,
    places: &Places,
    on_desktop: bool,
    language: UiLanguage,
) -> anyhow::Result<()> {
    use nudgeling_desktop::windows::installed::{ListedProgram, create_shortcut, list_program};

    // It may have been installed in another language before.
    for other in UiLanguage::ALL.into_iter().filter(|l| *l != language) {
        for (link, ..) in links(places, other) {
            let _ = std::fs::remove_file(link);
        }
    }
    let mut wanted = links(places, language).to_vec();
    let desktop = places.desktop.join("Nudgeling.lnk");
    if on_desktop {
        wanted.push((desktop, PROGRAM, "Nudgeling"));
    } else {
        // The user no longer wants the one of last time.
        let _ = std::fs::remove_file(desktop);
    }
    for (link, program, about) in wanted {
        if let Some(parent) = link.parent() {
            std::fs::create_dir_all(parent)?;
        }
        create_shortcut(&link, &folder.join(program), "", about)
            .with_context(|| format!("cannot write {}", link.display()))?;
    }
    let bytes: u64 = listed(folder)
        .iter()
        .filter_map(|name| std::fs::metadata(folder.join(name)).ok())
        .map(|m| m.len())
        .sum();
    let uninstall = format!("\"{}\" --uninstall", folder.join(ASSISTANT).display());
    list_program(
        &places.key,
        &ListedProgram {
            name: "Nudgeling",
            version: env!("CARGO_PKG_VERSION"),
            folder,
            program: &folder.join(PROGRAM),
            uninstall: &uninstall,
            kilobytes: u32::try_from(bytes / 1024).unwrap_or(u32::MAX),
        },
    )?;
    Ok(())
}

#[cfg(not(windows))]
fn make_known(_: &Path, _: &Places, _: bool, _: bool) -> anyhow::Result<()> {
    Ok(())
}

/// Removes what [`install`] brought and nothing else: a file the user put into
/// the folder stays, and so does the data directory.
///
/// # Errors
/// Files in use.
pub fn uninstall(folder: &Path, places: &Places) -> anyhow::Result<()> {
    ensure!(
        is_installed(folder),
        "no installation in {}",
        folder.display()
    );
    let mut folders = HashSet::new();
    for name in listed(folder) {
        let path = folder.join(&name);
        folders.extend(name.ancestors().skip(1).map(Path::to_owned));
        if !path.exists() {
            continue;
        }
        remove_file(&path).with_context(|| format!("cannot remove {}", path.display()))?;
    }
    std::fs::remove_file(folder.join(LIST))?;
    // What an update could not remove.
    let _ = std::fs::remove_dir_all(folder.join(ASIDE));
    let mut folders: Vec<PathBuf> = folders.into_iter().collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
    for inside in folders {
        // Only an empty one goes.
        let _ = std::fs::remove_dir(folder.join(inside));
    }
    #[cfg(windows)]
    {
        for language in UiLanguage::ALL {
            for (link, ..) in links(places, language) {
                let _ = std::fs::remove_file(link);
            }
        }
        let _ = std::fs::remove_file(places.desktop.join("Nudgeling.lnk"));
        // The user may have let it start with Windows.
        let started = places.autostart.program();
        if started.is_some_and(|p| p.starts_with(folder)) {
            places.autostart.set(None)?;
        }
        nudgeling_desktop::windows::installed::unlist_program(&places.key)?;
    }
    #[cfg(not(windows))]
    let _ = places;
    Ok(())
}

/// Waits a little for a program that is just ending: the assistant removes
/// itself through a copy, see `main`.
fn remove_file(path: &Path) -> std::io::Result<()> {
    let mut left = 50;
    loop {
        match std::fs::remove_file(path) {
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied && left > 0 => {
                left -= 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

/// Start of the name of the copy that removes the program.
pub const REMOVER: &str = "nudgeling-remove-";

/// Removes what earlier removals left in `folder`: such a copy cannot delete
/// itself while it runs.
pub fn clean_up(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let number = name
            .strip_prefix(REMOVER)
            .and_then(|rest| rest.strip_suffix(".exe"));
        if number.is_some_and(|n| n.parse::<u32>().is_ok()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The downloaded models and programs in the data directory, and their size.
#[must_use]
pub fn downloaded(data_dir: &Path) -> (Vec<PathBuf>, u64) {
    let models = MODELS.iter().map(|m| m.path(data_dir));
    let runtimes = RUNTIMES.iter().map(|r| r.folder(data_dir));
    // Updates have folders of their own.
    let updated = std::fs::read_dir(data_dir.join("runtimes"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(updates::is_ours))
        .map(|entry| entry.path())
        .filter(|path| !RUNTIMES.iter().any(|r| r.folder(data_dir) == *path));
    let found: Vec<PathBuf> = models
        .chain(runtimes)
        .chain(updated)
        .chain([data_dir.join("downloads")])
        .filter(|path| path.exists())
        .collect();
    let size = found
        .iter()
        .map(|path| {
            if path.is_file() {
                return std::fs::metadata(path).map_or(0, |m| m.len());
            }
            let inside = files_in(path).unwrap_or_default();
            inside
                .iter()
                .filter_map(|name| std::fs::metadata(path.join(name)).ok())
                .map(|m| m.len())
                .sum()
        })
        .sum();
    (found, size)
}

/// Deletes what [`downloaded`] found.
///
/// # Errors
/// Files in use.
pub fn remove_downloaded(data_dir: &Path) -> anyhow::Result<()> {
    for path in downloaded(data_dir).0 {
        let result = if path.is_file() {
            std::fs::remove_file(&path)
        } else {
            std::fs::remove_dir_all(&path)
        };
        result.with_context(|| format!("cannot remove {}", path.display()))?;
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn write(folder: &Path, files: &[(&str, &str)]) {
        for (name, content) in files {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
            std::fs::write(path, content).expect("file");
        }
    }

    #[test]
    fn packs_installs_updates_and_leaves_no_trace() {
        let base = std::env::temp_dir().join(format!("nudgeling-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dist = base.join("dist");
        write(
            &dist,
            &[
                (PROGRAM, "program"),
                (ASSISTANT, "assistant"),
                ("avatars/a.vrm", "figure"),
                ("old.dll", "old"),
            ],
        );
        write(&base, &[("tool.exe", "tool"), ("short", "x")]);
        let tool = base.join("tool.exe");
        let setup = base.join("setup.exe");
        assert!(payload(&base.join("short")).expect("read").is_none());
        pack(&tool, &dist, &setup).expect("packed");
        assert!(pack(&setup, &dist, &tool).is_err(), "not twice");
        let archive = payload(&setup).expect("read").expect("installer");

        let folder = base.join("programs/Nudgeling");
        let key = format!("Nudgeling-install-test-{}", std::process::id());
        let places = Places::inside(&base, &key);
        let cancel = CancellationToken::new();
        assert!(
            install(&archive, &folder, &places, true, UiLanguage::De, &cancel).expect("installed")
        );
        assert!(is_installed(&folder));
        assert!(base.join("start-menu/Nudgeling einrichten.lnk").is_file());
        assert!(base.join("desktop/Nudgeling.lnk").is_file());
        write(&folder, &[("avatars/mine.vrm", "mine")]);

        std::fs::remove_file(dist.join("old.dll")).expect("removed");
        write(&dist, &[(PROGRAM, "newer")]);
        pack(&tool, &dist, &setup).expect("packed");
        let archive = payload(&setup).expect("read").expect("installer");
        assert!(
            install(&archive, &folder, &places, false, UiLanguage::En, &cancel).expect("updated")
        );
        assert!(!folder.join("old.dll").exists());
        assert_eq!(std::fs::read(folder.join(PROGRAM)).expect("file"), b"newer");
        assert!(!base.join("start-menu/Nudgeling einrichten.lnk").exists());
        assert!(!base.join("desktop/Nudgeling.lnk").exists(), "unticked");
        let assistant = || std::fs::read(folder.join(ASSISTANT)).expect("file");
        assert_eq!(assistant(), b"assistant");

        // The installer is the assistant: it is packed only once.
        write(&dist, &[(ASSISTANT, "tool")]);
        pack(&tool, &dist, &setup).expect("packed");
        let archive = payload(&setup).expect("read").expect("installer");
        let zip = zip::ZipArchive::new(Cursor::new(&archive.archive)).expect("zip");
        assert!(zip.index_for_name(ASSISTANT).is_none());
        assert!(zip.index_for_name(PROGRAM).is_some());
        assert!(
            install(&archive, &folder, &places, true, UiLanguage::En, &cancel).expect("updated")
        );
        assert_eq!(assistant(), b"tool");
        assert!(listed(&folder).contains(&PathBuf::from(ASSISTANT)));

        let autostart = &places.autostart;
        autostart.set(Some(&folder.join(PROGRAM))).expect("set");
        uninstall(&folder, &places).expect("removed");
        assert_eq!(autostart.program(), None);
        assert!(folder.join("avatars/mine.vrm").is_file(), "the user's own");
        assert_eq!(files_in(&folder).expect("folder").len(), 1);
        assert_eq!(files_in(&base.join("start-menu")).expect("menu").len(), 0);
        assert_eq!(files_in(&base.join("desktop")).expect("desktop").len(), 0);
        assert!(uninstall(&folder, &places).is_err(), "nothing there");
        std::fs::remove_dir_all(base).expect("cleaned");
    }

    #[test]
    fn a_failed_installation_knows_what_it_wrote() {
        let base = std::env::temp_dir().join(format!("nudgeling-failed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["a.dll", "b.dll"] {
            zip.start_file(name, SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(b"x").expect("content");
        }
        let archive = Payload {
            archive: zip.finish().expect("archive").into_inner(),
            assistant: Vec::new(),
        };
        let folder = base.join("Nudgeling");
        // Something in the way of the second file.
        std::fs::create_dir_all(folder.join("b.dll")).expect("folder");
        let places = Places::inside(&base, "Nudgeling-failed-test");
        let cancel = CancellationToken::new();
        assert!(install(&archive, &folder, &places, false, UiLanguage::En, &cancel).is_err());
        assert!(folder.join("a.dll").is_file());
        assert!(listed(&folder).contains(&PathBuf::from("a.dll")));
        std::fs::remove_dir_all(base).expect("cleaned");
    }

    #[test]
    fn an_update_replaces_all_or_nothing() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let base = std::env::temp_dir().join(format!("nudgeling-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let key = format!("Nudgeling-update-test-{}", std::process::id());
        let places = Places::inside(&base, &key);
        let (dist, folder) = (base.join("dist"), base.join("Nudgeling"));
        write(&base, &[("tool.exe", "tool")]);
        let version = |name: &str| {
            write(&dist, &[(PROGRAM, name), (ASSISTANT, "a")]);
            let setup = base.join("setup.exe");
            pack(&base.join("tool.exe"), &dist, &setup).expect("packed");
            payload(&setup).expect("read").expect("installer")
        };
        let program = || std::fs::read_to_string(folder.join(PROGRAM)).expect("file");
        let soon = Duration::from_millis(300);
        write(&dist, &[("old.dll", "old")]);
        let first = version("1");
        assert!(update(&first, &folder, &places, UiLanguage::De, soon).is_err());
        assert!(!folder.exists(), "nothing was installed");
        let cancel = CancellationToken::new();
        assert!(
            install(&first, &folder, &places, false, UiLanguage::De, &cancel).expect("installed")
        );
        write(&folder, &[("avatars/mine.vrm", "mine")]);
        std::fs::remove_file(dist.join("old.dll")).expect("removed");
        write(&dist, &[("a new.dll", "new")]);
        let mut second = version("2");

        // As the system holds the file of a program that runs.
        let runs = File::options()
            .read(true)
            .share_mode(1)
            .open(folder.join(PROGRAM));
        assert!(update(&second, &folder, &places, UiLanguage::De, soon).is_err());
        assert!(is_running(&folder));
        drop(runs.expect("open"));
        assert!(!is_running(&folder));
        assert_eq!(program(), "1");
        let ping = Path::new(r"C:\Windows\System32\PING.EXE");
        let running = base.join("running.exe");
        std::fs::copy(ping, &running).expect("copied");
        let mut child = std::process::Command::new(&running)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("started");
        let names = ["running.exe".into()];
        assert!(wait_until_ended(&base, &names, soon).is_err());
        child.kill().expect("ended");
        child.wait().expect("ended");
        wait_until_ended(&base, &names, Duration::from_secs(5)).expect("free");

        let whole = second.archive.clone();
        second.archive.truncate(whole.len() / 2);
        assert!(update(&second, &folder, &places, UiLanguage::De, soon).is_err());
        assert_eq!(program(), "1");
        assert!(folder.join("old.dll").is_file() && is_installed(&folder));
        assert!(
            !folder.join("a new.dll").exists(),
            "only the new one has it"
        );
        assert!(folder.join("avatars/mine.vrm").is_file(), "the user's own");
        assert!(!folder.join(ASIDE).exists());

        second.archive = whole;
        update(&second, &folder, &places, UiLanguage::De, soon).expect("updated");
        assert_eq!(program(), "2");
        assert!(!folder.join("old.dll").exists() && !folder.join(ASIDE).exists());
        assert!(folder.join("avatars/mine.vrm").is_file(), "the user's own");
        assert!(!is_on_desktop(&places), "as before");
        uninstall(&folder, &places).expect("removed");
        std::fs::remove_dir_all(base).expect("cleaned");
    }

    #[test]
    fn cleans_up_after_removals() {
        let base = std::env::temp_dir().join(format!("nudgeling-clean-{}", std::process::id()));
        let others = ["nudgeling-remove-x.exe", "nudgeling-remove-1.txt", "a.exe"];
        write(&base, &others.map(|name| (name, "")));
        write(&base, &[("nudgeling-remove-12.exe", "")]);
        clean_up(&base);
        assert_eq!(files_in(&base).expect("folder").len(), others.len());
        std::fs::remove_dir_all(base).expect("cleaned");
    }

    #[test]
    fn a_strange_list_harms_nobody() {
        let base = std::env::temp_dir().join(format!("nudgeling-list-{}", std::process::id()));
        let list = "../a\nC:/Windows/x\n/etc/x\n\nNudgeling.exe\n";
        write(&base, &[(LIST, list)]);
        assert_eq!(listed(&base), [PathBuf::from(PROGRAM)]);
        std::fs::remove_dir_all(base).expect("cleaned");
    }

    #[test]
    fn removes_only_downloads() {
        let base = std::env::temp_dir().join(format!("nudgeling-models-{}", std::process::id()));
        let model = MODELS[0].path(&base);
        write(&base, &[("models/llm/mine.gguf", "mine")]);
        std::fs::write(&model, "12345").expect("model");
        write(&RUNTIMES[0].folder(&base), &[("a/b.dll", "123")]);
        let updated = [("runtimes/llama.cpp-b99999-vulkan/x.exe", "1234")];
        write(&base, &updated);
        assert_eq!(downloaded(&base).1, 12);
        remove_downloaded(&base).expect("removed");
        assert_eq!(
            files_in(&base).expect("left"),
            [PathBuf::from("models/llm/mine.gguf")]
        );
        std::fs::remove_dir_all(base).expect("cleaned");
    }
}

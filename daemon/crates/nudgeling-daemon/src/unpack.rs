//! Archives: complete or not at all.

use std::fs::File;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, ensure};
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;

/// Unpacks all archives into `folder`, which only gets its name when everything
/// is in it. `false` if cancelled.
///
/// # Errors
/// Damaged archives and a disk that cannot be written.
pub fn into_new_folder(
    archives: &[PathBuf],
    folder: &Path,
    cancel: &CancellationToken,
) -> anyhow::Result<bool> {
    let mut unfinished = folder.as_os_str().to_owned();
    unfinished.push(".part");
    let unfinished = PathBuf::from(unfinished);
    clear(&unfinished)?;
    for archive in archives {
        let file =
            File::open(archive).with_context(|| format!("cannot open {}", archive.display()))?;
        if !extract(file, &unfinished, cancel, &mut |_| {})? {
            clear(&unfinished)?;
            return Ok(false);
        }
    }
    clear(folder)?;
    std::fs::rename(&unfinished, folder)
        .with_context(|| format!("cannot create {}", folder.display()))?;
    Ok(true)
}

fn clear(folder: &Path) -> anyhow::Result<()> {
    if folder.exists() {
        std::fs::remove_dir_all(folder)
            .with_context(|| format!("cannot replace {}", folder.display()))?;
    }
    Ok(())
}

/// Unpacks over what is in `folder`; `each` hears every file. `false` if
/// cancelled.
///
/// # Errors
/// See [`into_new_folder`].
pub fn extract(
    archive: impl Read + Seek,
    folder: &Path,
    cancel: &CancellationToken,
    each: &mut dyn FnMut(&Path),
) -> anyhow::Result<bool> {
    let mut archive = ZipArchive::new(archive).context("the archive is damaged")?;
    for index in 0..archive.len() {
        if cancel.is_cancelled() {
            return Ok(false);
        }
        let mut entry = archive.by_index(index)?;
        // Never beside the folder, whatever the archive says.
        let name = entry.enclosed_name();
        ensure!(name.is_some(), "the archive leaves its folder");
        let name = name.unwrap_or_default();
        let target = folder.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Told before: half a file has to be cleared up as well.
        each(&name);
        create(&target)
            .and_then(|mut file| io::copy(&mut entry, &mut file))
            .with_context(|| format!("cannot write {}", target.display()))?;
    }
    Ok(true)
}

/// A virus scanner may still hold the file that is replaced for a moment.
fn create(target: &Path) -> io::Result<File> {
    let since = Instant::now();
    loop {
        match File::create(target) {
            Err(err) if is_in_use(&err) && since.elapsed() < IN_USE_FOR => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

/// So long it waits for a file that somebody else holds.
const IN_USE_FOR: Duration = Duration::from_secs(5);

/// Windows calls that a sharing violation.
fn is_in_use(err: &io::Error) -> bool {
    cfg!(windows) && err.raw_os_error() == Some(32)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            zip.start_file(*name, SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(content.as_bytes()).expect("content");
        }
        zip.finish().expect("archive").into_inner()
    }

    #[test]
    fn two_archives_become_one_folder() {
        let base = std::env::temp_dir().join(format!("nudgeling-unpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("folder");
        let paths = [base.join("a.zip"), base.join("b.zip")];
        std::fs::write(&paths[0], archive(&[("x/run.exe", "1")])).expect("a");
        std::fs::write(&paths[1], archive(&[("lib.dll", "2")])).expect("b");
        let folder = base.join("done");
        let cancel = CancellationToken::new();
        // The second time it replaces the first.
        for _ in 0..2 {
            assert!(into_new_folder(&paths, &folder, &cancel).expect("unpacked"));
        }
        assert_eq!(std::fs::read(folder.join("x/run.exe")).expect("file"), b"1");
        assert!(folder.join("lib.dll").is_file());
        cancel.cancel();
        let other = base.join("other");
        assert!(!into_new_folder(&paths, &other, &cancel).expect("stopped"));
        assert!(!other.exists());
        std::fs::remove_dir_all(base).expect("cleaned");
    }

    #[test]
    fn nothing_lands_beside_the_folder() {
        let base = std::env::temp_dir().join(format!("nudgeling-slip-{}", std::process::id()));
        let evil = Cursor::new(archive(&[("../../evil.txt", "x")]));
        let cancel = CancellationToken::new();
        assert!(extract(evil, &base, &cancel, &mut |_| {}).is_err());
        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(windows)]
    #[test]
    fn waits_for_a_file_that_is_held_for_a_moment() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let folder = std::env::temp_dir().join(format!("nudgeling-held-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let target = folder.join("held.txt");
        let held = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(&target)
            .expect("the file");
        assert!(File::create(&target).is_err_and(|err| is_in_use(&err)));
        let holder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        assert!(create(&target).is_ok());
        holder.join().expect("the holder");
        let _ = std::fs::remove_dir_all(&folder);
    }
}

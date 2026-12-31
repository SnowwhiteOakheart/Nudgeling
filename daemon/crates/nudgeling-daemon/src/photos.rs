//! Pictures of first times for the album: small files in the data directory,
//! drawn by the stage, with the figure and nothing of the desktop.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::Context as _;
use nudgeling_brain::companion::progress::First;
use nudgeling_protocol::{DaemonToStage, FirstPhoto, base64};

const FOLDER: &str = "photos";
/// Pictures of the stage are far smaller.
const MAX_BYTES: usize = 4 << 20;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The files; they are no part of the backups.
#[derive(Debug)]
pub struct Photos {
    folder: PathBuf,
    /// Those there are, so that nobody asks the disk every second.
    taken: Mutex<BTreeSet<First>>,
}

impl Photos {
    #[must_use]
    pub fn in_data(data_dir: &Path) -> Self {
        // The stage has to find them from its own folder.
        let data_dir = std::path::absolute(data_dir).unwrap_or_else(|_| data_dir.to_owned());
        let photos = Self {
            folder: data_dir.join(FOLDER),
            taken: Mutex::default(),
        };
        let is_there = |first: &First| photos.file(*first).is_file();
        let taken = First::ALL.into_iter().filter(is_there).collect();
        *photos.lock() = taken;
        photos
    }

    fn lock(&self) -> MutexGuard<'_, BTreeSet<First>> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, first: First) -> PathBuf {
        self.folder.join(format!("{}.png", first.id()))
    }

    /// Keeps what the stage has drawn.
    ///
    /// # Errors
    /// It is not one of ours, or it cannot be written.
    pub fn keep(&self, id: &str, png: &str) -> anyhow::Result<()> {
        let first = First::of_id(id).context("no first time")?;
        let png = base64::decode(png).context("no base64")?;
        anyhow::ensure!(png.starts_with(PNG) && png.len() <= MAX_BYTES, "no picture");
        std::fs::create_dir_all(&self.folder)?;
        let file = self.file(first);
        // Never half of one.
        let part = file.with_extension("part");
        std::fs::write(&part, png)?;
        std::fs::rename(&part, &file)?;
        self.lock().insert(first);
        Ok(())
    }

    /// The user does not want it any more.
    ///
    /// # Errors
    /// The file stays.
    pub fn remove(&self, id: &str) -> anyhow::Result<()> {
        let first = First::of_id(id).context("no first time")?;
        match std::fs::remove_file(self.file(first)) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
        self.lock().remove(&first);
        Ok(())
    }

    /// Puts them beside the entries of the album.
    pub fn stick_into(&self, album: &mut DaemonToStage) {
        let DaemonToStage::Album { firsts, .. } = album else {
            return;
        };
        let taken = self.lock();
        for (first, item) in First::ALL.into_iter().zip(firsts) {
            if item.day.is_some() && taken.contains(&first) {
                item.photo = Some(FirstPhoto {
                    id: first.id().to_owned(),
                    path: self.file(first).to_string_lossy().into_owned(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nudgeling_protocol::FirstItem;

    use super::*;

    fn album(done: First) -> DaemonToStage {
        DaemonToStage::Album {
            skills: Vec::new(),
            catches: Vec::new(),
            finds: Vec::new(),
            firsts: First::ALL
                .into_iter()
                .map(|first| FirstItem {
                    title: String::new(),
                    day: (first == done).then(|| "1.2.2026".to_owned()),
                    photo: None,
                })
                .collect(),
            pages: Vec::new(),
        }
    }

    fn seen(photos: &Photos, done: First) -> Vec<FirstPhoto> {
        let mut album = album(done);
        photos.stick_into(&mut album);
        let DaemonToStage::Album { firsts, .. } = album else {
            panic!("no album");
        };
        firsts.into_iter().filter_map(|f| f.photo).collect()
    }

    #[test]
    fn keeps_shows_and_removes_them() {
        let dir = std::env::temp_dir().join(format!("nudgeling-photos-{}", std::process::id()));
        let photos = Photos::in_data(&dir);
        let png = base64::encode(&[PNG, b"rest"].concat());
        photos.keep("handstand", &png).expect("kept");
        assert!(photos.keep("../handstand", &png).is_err());
        assert!(photos.keep("visit", &base64::encode(b"text")).is_err());

        let again = Photos::in_data(&dir);
        let all = seen(&again, First::Handstand);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "handstand");
        assert!(Path::new(&all[0].path).is_file());
        assert!(
            seen(&again, First::Visit).is_empty(),
            "it never happened, as an older backup is back"
        );
        again.remove("handstand").expect("removed");
        again.remove("handstand").expect("gone anyway");
        assert!(seen(&again, First::Handstand).is_empty());
        assert!(!Path::new(&all[0].path).exists());
        std::fs::remove_dir_all(dir).expect("clean up");
    }
}

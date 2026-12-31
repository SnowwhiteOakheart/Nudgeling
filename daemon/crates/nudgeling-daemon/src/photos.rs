//! Pictures of first times for the album and of the days in the diary: small
//! files in the data directory, drawn by the stage, with the figure and nothing
//! of the desktop.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::Context as _;
use jiff::civil::Date;
use nudgeling_brain::companion::progress::{Album, First};
use nudgeling_protocol::{DaemonToStage, DiaryPhoto, FirstPhoto, UiLanguage, base64};

const FOLDER: &str = "photos";
/// Pictures of the stage are far smaller.
const MAX_BYTES: usize = 4 << 20;
/// A day without a page after this many days never gets one.
const WAITS_DAYS: i64 = 3;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The files; they are no part of the backups.
#[derive(Debug)]
pub struct Photos {
    folder: PathBuf,
    /// Those there are, so that nobody asks the disk every second.
    taken: Mutex<BTreeSet<Shot>>,
}

/// What is in a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Shot {
    /// The day; `None`: it is the first time, which the album knows.
    day: Option<Date>,
    what: First,
}

impl Shot {
    /// `handstand` or `2026-12-31-handstand`.
    fn of_id(id: &str) -> Option<Self> {
        if let Some(what) = First::of_id(id) {
            return Some(Self { day: None, what });
        }
        let (day, what) = id.split_at_checked(10)?;
        let shot = Self {
            day: Some(day.parse().ok()?),
            what: First::of_id(what.strip_prefix('-')?)?,
        };
        // It becomes the name of a file, so there is one way to write it.
        (shot.id() == id).then_some(shot)
    }

    fn id(self) -> String {
        match self.day {
            None => self.what.id().to_owned(),
            Some(day) => format!("{day}-{}", self.what.id()),
        }
    }
}

/// Name of a picture of `what` on `day`.
#[must_use]
pub fn id_of_day(day: Date, what: First) -> String {
    Shot {
        day: Some(day),
        what,
    }
    .id()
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
        let names = std::fs::read_dir(&photos.folder).into_iter().flatten();
        let taken = names
            .filter_map(|file| {
                let name = file.ok()?.file_name();
                Shot::of_id(name.to_str()?.strip_suffix(".png")?)
            })
            .collect();
        *photos.lock() = taken;
        photos
    }

    fn lock(&self) -> MutexGuard<'_, BTreeSet<Shot>> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, shot: Shot) -> PathBuf {
        self.folder.join(format!("{}.png", shot.id()))
    }

    /// Keeps what the stage has drawn.
    ///
    /// # Errors
    /// It is not one of ours, or it cannot be written.
    pub fn keep(&self, id: &str, png: &str) -> anyhow::Result<()> {
        let shot = Shot::of_id(id).context("no picture of ours")?;
        let png = base64::decode(png).context("no base64")?;
        anyhow::ensure!(png.starts_with(PNG) && png.len() <= MAX_BYTES, "no picture");
        std::fs::create_dir_all(&self.folder)?;
        let file = self.file(shot);
        // Never half of one.
        let part = file.with_extension("part");
        std::fs::write(&part, png)?;
        std::fs::rename(&part, &file)?;
        self.lock().insert(shot);
        Ok(())
    }

    /// The user does not want it any more.
    ///
    /// # Errors
    /// The file stays.
    pub fn remove(&self, id: &str) -> anyhow::Result<()> {
        let shot = Shot::of_id(id).context("no picture of ours")?;
        self.discard(shot)
    }

    fn discard(&self, shot: Shot) -> anyhow::Result<()> {
        match std::fs::remove_file(self.file(shot)) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
        self.lock().remove(&shot);
        Ok(())
    }

    /// Removes the pictures of days on which nothing is in the diary, as the
    /// page was torn out or never written.
    pub fn tidy(&self, pages: &BTreeSet<Date>, today: Date) {
        let lost: Vec<Shot> = (self.lock().iter().copied())
            .filter(|shot| {
                let Some(day) = shot.day else { return false };
                let age = (today - day).get_days();
                !pages.contains(&day) && i64::from(age).abs() >= WAITS_DAYS
            })
            .collect();
        for shot in lost {
            if let Err(err) = self.discard(shot) {
                tracing::warn!("an old picture stays: {err:#}");
            }
        }
    }

    /// Removes the pictures of a day, as the user tore out its page.
    pub fn forget_day(&self, day: Date) {
        let all: Vec<Shot> = (self.lock().iter().copied())
            .filter(|shot| shot.day == Some(day))
            .collect();
        for shot in all {
            if let Err(err) = self.discard(shot) {
                tracing::warn!("a picture stays: {err:#}");
            }
        }
    }

    /// At most `most` pictures from `days`, first times before others, as they
    /// are stuck into the diary.
    #[must_use]
    pub fn between(
        &self,
        days: (Date, Date),
        album: &Album,
        most: usize,
        language: UiLanguage,
    ) -> Vec<DiaryPhoto> {
        let is_in = |day: Date| (days.0..=days.1).contains(&day);
        let mut all: Vec<(Shot, bool)> = Vec::new();
        for shot in self.lock().iter() {
            let is_first = shot.day.is_none();
            // An older backup knows less than there are pictures.
            if (shot.day.or_else(|| album.day(shot.what))).is_some_and(is_in) {
                all.push((*shot, is_first));
            }
        }
        // Many of the same would be dull.
        all.sort_by_key(|(_, is_first)| !is_first);
        let mut seen: BTreeSet<First> = BTreeSet::new();
        let (mut all, again): (Vec<_>, Vec<_>) = all
            .into_iter()
            .partition(|(shot, _)| seen.insert(shot.what));
        all.extend(again);
        all.truncate(most);
        all.into_iter()
            .map(|(shot, is_first)| DiaryPhoto {
                id: shot.id(),
                path: self.file(shot).to_string_lossy().into_owned(),
                caption: if is_first {
                    shot.what.title(language)
                } else {
                    shot.what.caption(language)
                }
                .to_owned(),
            })
            .collect()
    }

    /// Puts them beside the entries of the album.
    pub fn stick_into(&self, album: &mut DaemonToStage) {
        let DaemonToStage::Album { firsts, .. } = album else {
            return;
        };
        let taken = self.lock();
        for (first, item) in First::ALL.into_iter().zip(firsts) {
            let shot = Shot {
                day: None,
                what: first,
            };
            if item.day.is_some() && taken.contains(&shot) {
                item.photo = Some(FirstPhoto {
                    id: first.id().to_owned(),
                    path: self.file(shot).to_string_lossy().into_owned(),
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

    #[test]
    fn pictures_of_a_day_go_with_its_page() {
        let dir = std::env::temp_dir().join(format!("nudgeling-days-{}", std::process::id()));
        let photos = Photos::in_data(&dir);
        let png = base64::encode(&[PNG, b"rest"].concat());
        let day = |d: i8| jiff::civil::date(2026, 12, d);
        for id in [
            "danced",
            "2026-12-02-danced",
            "2026-12-02-ball",
            "2026-12-04-ball",
        ] {
            photos.keep(id, &png).expect(id);
        }
        for id in ["2026-12-2-ball", "2026-12-02-", "2026-12-02-../x", "ü"] {
            assert!(photos.keep(id, &png).is_err(), "{id}");
        }
        let mut album = Album::default();
        album.note(First::Danced, day(2));
        let photos = Photos::in_data(&dir);
        let ids = |from: i8, to: i8, most: usize| -> Vec<String> {
            let all = photos.between((day(from), day(to)), &album, most, UiLanguage::De);
            all.into_iter().map(|photo| photo.id).collect()
        };
        assert_eq!(ids(2, 2, 2), ["danced", "2026-12-02-ball"]);
        assert_eq!(ids(1, 31, 9).len(), 4);
        assert_eq!(ids(5, 31, 9), [""; 0]);

        photos.tidy(&BTreeSet::from([day(4)]), day(4));
        assert_eq!(ids(1, 31, 9).len(), 4, "its page may still come");
        photos.tidy(&BTreeSet::from([day(4)]), day(6));
        assert_eq!(ids(1, 31, 9), ["danced", "2026-12-04-ball"]);
        photos.forget_day(day(4));
        assert_eq!(ids(1, 31, 9), ["danced"]);
        std::fs::remove_dir_all(dir).expect("clean up");
    }
}

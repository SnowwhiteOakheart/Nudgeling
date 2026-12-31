//! Copies of the memory, in the folder `backups` of the data directory: one a
//! day by itself and whenever the user wants one.
//!
//! What the user deletes must not live on in them. So [`Backups::forget`]
//! throws all of them away and makes a new one.
//!
//! A copy is only put back while the memory is closed, at the next start. That
//! is also when a damaged memory is noticed and replaced by the newest copy.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use jiff::civil::{Date, DateTime};
use jiff::{ToSpan as _, ZonedDateTime};
use nudgeling_brain::memory::{MemoryError, MemoryStore, SqliteMemoryStore};
use nudgeling_protocol::UiLanguage;
use tokio::sync::{Mutex, Notify, watch};
use tokio_util::sync::CancellationToken;

const FOLDER: &str = "backups";
/// `strftime` pattern of the file names. In the order of time when sorted.
const NAME: &str = "memory-%Y-%m-%d_%H%M%S.sqlite3";
/// Holds the name of the copy to put back at the next start.
const WISH: &str = "put-back.txt";
/// The newest copy of each of the last days is kept ...
const DAYS: usize = 7;
/// ... and the newest ones, whatever day they are from.
const NEWEST: usize = 3;
/// How often to look whether there is one of today.
const LOOK_EVERY: Duration = Duration::from_secs(600);
/// By then the companion's state is stored without what was forgotten.
const SETTLED: Duration = Duration::from_secs(10);

/// A copy of the memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// File name.
    pub name: String,
    /// When it was made.
    pub made: DateTime,
}

impl Backup {
    fn of(name: &str) -> Option<Self> {
        let made = DateTime::strptime(NAME, name).ok()?;
        Some(Self {
            name: name.to_owned(),
            made,
        })
    }

    /// For the menu.
    #[must_use]
    pub fn label(&self, language: UiLanguage) -> String {
        let pattern = language.pick(
            "%d.%m.%Y, %H:%M Uhr",
            "%Y-%m-%d, %H:%M",
            "%Y年%-m月%-d日 %H:%M",
        );
        self.made.strftime(pattern).to_string()
    }
}

/// Where the copies of the memory are below `dir`: the data directory, or the
/// one for what is kept longer.
#[must_use]
pub fn folder_in(dir: &Path) -> PathBuf {
    dir.join(FOLDER)
}

/// All copies in `folder`, newest first.
fn list(folder: &Path) -> Vec<Backup> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<Backup> = files
        .filter_map(|file| Backup::of(file.file_name().to_str()?))
        .collect();
    all.sort_by_key(|backup| std::cmp::Reverse(backup.made));
    all
}

/// Those of `all` (newest first) that are not kept.
fn superfluous(all: &[Backup]) -> Vec<&Backup> {
    let mut days: Vec<Date> = Vec::new();
    let mut drop = Vec::new();
    for (i, backup) in all.iter().enumerate() {
        let day = backup.made.date();
        let is_newest_of_day = !days.contains(&day);
        if is_newest_of_day {
            days.push(day);
        }
        if i >= NEWEST && !(is_newest_of_day && days.len() <= DAYS) {
            drop.push(backup);
        }
    }
    drop
}

fn delete(folder: &Path, backup: &Backup) {
    if let Err(err) = std::fs::remove_file(folder.join(&backup.name)) {
        tracing::warn!(%err, name = backup.name, "backup not deleted");
    }
}

/// Makes a copy and returns its name.
fn make(folder: &Path, memory: &dyn MemoryStore) -> Result<String, MemoryError> {
    std::fs::create_dir_all(folder)?;
    // A second one within a second must not replace the first.
    let now = ZonedDateTime::now();
    let name = (0_i32..)
        .map(|s| (&now + i64::from(s).seconds()).strftime(NAME).to_string())
        .find(|name| !folder.join(name).exists())
        .ok_or_else(|| std::io::Error::other("no free name"))?;
    memory.back_up(&folder.join(&name))?;
    Ok(name)
}

/// The copies of an open memory. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Backups {
    folder: PathBuf,
    memory: Option<Arc<dyn MemoryStore>>,
    forgotten: Arc<Notify>,
    /// Only one thing at a time happens to the folder.
    work: Arc<Mutex<()>>,
    all: Arc<watch::Sender<Vec<Backup>>>,
}

impl Backups {
    /// Those in `folder`, see [`folder_in`].
    #[must_use]
    pub fn new(folder: PathBuf, memory: Option<Arc<dyn MemoryStore>>) -> Self {
        let all = list(&folder);
        Self {
            folder,
            memory,
            forgotten: Arc::default(),
            work: Arc::default(),
            all: Arc::new(watch::Sender::new(all)),
        }
    }

    /// All copies, newest first; also tells when there are others.
    #[must_use]
    pub fn all(&self) -> watch::Receiver<Vec<Backup>> {
        self.all.subscribe()
    }

    /// Makes one now.
    ///
    /// # Errors
    /// There is no memory, it is damaged or the disk is full.
    pub async fn make(&self) -> anyhow::Result<()> {
        let _guard = self.work.lock().await;
        self.make_one().await
    }

    async fn make_one(&self) -> anyhow::Result<()> {
        let memory = self
            .memory
            .clone()
            .ok_or_else(|| anyhow::anyhow!("there is no memory"))?;
        let folder = self.folder.clone();
        let all = tokio::task::spawn_blocking(move || {
            let name = make(&folder, memory.as_ref())?;
            tracing::info!(name, "memory backed up");
            for old in superfluous(&list(&folder)) {
                delete(&folder, old);
            }
            anyhow::Ok(list(&folder))
        })
        .await??;
        self.all.send_replace(all);
        Ok(())
    }

    /// The user deleted something for good: no copy may have it any longer.
    pub fn forget(&self) {
        self.forgotten.notify_one();
    }

    async fn throw_away(&self) {
        let folder = self.folder.clone();
        let left = tokio::task::spawn_blocking(move || {
            for backup in list(&folder) {
                delete(&folder, &backup);
            }
            list(&folder)
        });
        self.all.send_replace(left.await.unwrap_or_default());
    }

    /// At the next start the memory is as it was in the copy `name`.
    ///
    /// # Errors
    /// There is no such copy, it is damaged, or the wish cannot be written.
    pub async fn put_back(&self, name: &str) -> anyhow::Result<()> {
        let _guard = self.work.lock().await;
        let (folder, name) = (self.folder.clone(), name.to_owned());
        tokio::task::spawn_blocking(move || {
            // Also keeps out names that lead to another folder.
            let is_known = list(&folder).iter().any(|b| b.name == name);
            anyhow::ensure!(is_known, "there is no backup {name:?}");
            SqliteMemoryStore::check(folder.join(&name))?;
            std::fs::write(folder.join(WISH), &name)?;
            Ok(())
        })
        .await?
    }

    /// Makes one a day, and sees to what was forgotten, until `shutdown`.
    pub async fn run(self, shutdown: CancellationToken) {
        if self.memory.is_none() {
            return;
        }
        loop {
            let newest = self.all.borrow().first().map(|b| b.made.date());
            if newest != Some(ZonedDateTime::now().date())
                && let Err(err) = self.make().await
            {
                tracing::warn!("no backup of the memory: {err:#}");
            }
            tokio::select! {
                () = shutdown.cancelled() => return,
                () = tokio::time::sleep(LOOK_EVERY) => continue,
                () = self.forgotten.notified() => {}
            }
            loop {
                {
                    let _guard = self.work.lock().await;
                    self.throw_away().await;
                }
                // If the program ends now there is a new one at the next start.
                tokio::select! {
                    () = shutdown.cancelled() => return,
                    () = tokio::time::sleep(SETTLED) => break,
                    // The user goes on deleting.
                    () = self.forgotten.notified() => {}
                }
            }
            let _guard = self.work.lock().await;
            if let Err(err) = self.make_one().await {
                tracing::warn!("no backup of the memory: {err:#}");
            }
        }
    }
}

/// What happened to the memory before it was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repair {
    /// As the user wanted, it is as it was then.
    PutBack(Backup),
    /// It was damaged; now it is as it was then.
    Rescued(Backup),
    /// It was damaged and there is no copy: it starts from scratch.
    Lost,
}

impl Repair {
    /// What the user is told.
    #[must_use]
    pub fn words(&self, language: UiLanguage) -> String {
        let (de, en, zh, when) = match self {
            Self::PutBack(backup) => (
                "Meine Erinnerungen sind wieder die vom ",
                "My memories are again those of ",
                "我的记忆又回到了这个时候：",
                Some(backup),
            ),
            Self::Rescued(backup) => (
                "Mein Gedächtnis war beschädigt. Ich habe die Sicherung geholt vom ",
                "My memory was damaged. I took the backup of ",
                "我的记忆损坏了。我用了这个时候的备份：",
                Some(backup),
            ),
            Self::Lost => (
                "Mein Gedächtnis war beschädigt und es gab keine Sicherung. \
                 Ich fange von vorne an; die alte Datei habe ich aufgehoben",
                "My memory was damaged and there was no backup. \
                 I start from scratch; I kept the old file",
                "我的记忆损坏了，而且没有备份。我从头开始；旧文件我留着了",
                None,
            ),
        };
        let when = when.map(|b| b.label(language)).unwrap_or_default();
        let end = language.pick(".", ".", "。");
        format!("{}{when}{end}", language.pick(de, en, zh))
    }
}

/// The files that belong to a database.
fn parts(file: &Path) -> [PathBuf; 3] {
    ["", "-wal", "-shm"].map(|end| {
        let mut name = file.as_os_str().to_owned();
        name.push(end);
        name.into()
    })
}

/// Moves the database `file` out of the way, under a name with the time.
fn set_aside(file: &Path) -> std::io::Result<()> {
    let time = ZonedDateTime::now().strftime("%Y-%m-%d_%H%M%S");
    let aside = file.with_file_name(format!("memory-damaged-{time}.sqlite3"));
    for (from, to) in parts(file).iter().zip(parts(&aside)) {
        match std::fs::rename(from, to) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
    }
    tracing::warn!(aside = %aside.display(), "damaged memory set aside");
    Ok(())
}

/// Puts a copy of `backup` in the place of `file`. After a restart the program
/// before may need a moment until it lets go of it.
fn replace(file: &Path, backup: &Path) -> std::io::Result<()> {
    let mut tries = 20;
    loop {
        match replace_now(file, backup) {
            Err(err) if tries > 0 => {
                tracing::debug!(%err, "the memory is still in use");
                tries -= 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            done => return done,
        }
    }
}

fn replace_now(file: &Path, backup: &Path) -> std::io::Result<()> {
    let new = file.with_extension("new");
    std::fs::copy(backup, &new)?;
    // The log of the old database must not get into the new one.
    let [_, wal, shm] = parts(file);
    for old in [wal, shm] {
        match std::fs::remove_file(old) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
    }
    std::fs::rename(&new, file)
}

/// Fulfils the user's wish for an older memory.
fn put_back(file: &Path, folder: &Path) -> anyhow::Result<Option<Backup>> {
    let wish = folder.join(WISH);
    let name = match std::fs::read_to_string(&wish) {
        Ok(name) => name,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    // First of all, so that a failure does not come back at every start.
    std::fs::remove_file(&wish)?;
    let backup = list(folder)
        .into_iter()
        .find(|b| b.name == name.trim())
        .ok_or_else(|| anyhow::anyhow!("the backup {name:?} is gone"))?;
    let copy = folder.join(&backup.name);
    SqliteMemoryStore::check(&copy)?;
    if file.exists() {
        // The user may want to come back to what is there now.
        let kept = SqliteMemoryStore::open(file).and_then(|now| make(folder, &now));
        if let Err(err) = kept {
            tracing::warn!(%err, "the memory cannot be backed up");
            set_aside(file)?;
        }
    }
    replace(file, &copy)?;
    Ok(Some(backup))
}

/// Sees to the memory `file` before it is opened: puts a copy from `folder` back
/// if the user wants it or if the memory is damaged. Blocks.
pub fn look_after(folder: &Path, file: &Path) -> Option<Repair> {
    match put_back(file, folder) {
        Ok(Some(backup)) => {
            tracing::info!(name = backup.name, "an older memory is put back");
            return Some(Repair::PutBack(backup));
        }
        Ok(None) => {}
        Err(err) => tracing::warn!("the backup is not put back: {err:#}"),
    }
    if !file.exists() {
        return None;
    }
    let Err(MemoryError::Damaged(what)) = SqliteMemoryStore::check(file) else {
        // Sound, or nothing that a copy would help against.
        return None;
    };
    tracing::error!(what, "the memory is damaged");
    if let Err(err) = set_aside(file) {
        tracing::error!(%err, "the damaged memory stays where it is");
        return None;
    }
    for backup in list(folder) {
        let copy = folder.join(&backup.name);
        let done = SqliteMemoryStore::check(&copy)
            .and_then(|()| replace(file, &copy).map_err(MemoryError::from));
        match done {
            Ok(()) => {
                tracing::info!(name = backup.name, "the memory comes from a backup");
                return Some(Repair::Rescued(backup));
            }
            Err(err) => tracing::warn!(%err, name = backup.name, "useless backup"),
        }
    }
    Some(Repair::Lost)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let id = std::process::id();
            let dir = std::env::temp_dir().join(format!("nudgeling-backup-{name}-{id}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join(FOLDER)).expect("folder");
            Self(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("memory.sqlite3")
        }

        fn write(&self, value: &str) {
            let store = SqliteMemoryStore::open(self.file()).expect("open");
            store.set_fact("who", value).expect("fact");
        }

        fn read(&self) -> Option<String> {
            let store = SqliteMemoryStore::open(self.file()).expect("open");
            store.get_fact("who").expect("fact")
        }

        /// A copy of what is there now, made at `time`.
        fn copy(&self, time: &str) -> Backup {
            let backup = Backup::of(&format!("memory-{time}.sqlite3")).expect("name");
            let store = SqliteMemoryStore::open(self.file()).expect("open");
            let to = self.0.join(FOLDER).join(&backup.name);
            store.back_up(&to).expect("backup");
            backup
        }

        fn look_after(&self) -> Option<Repair> {
            look_after(&folder_in(&self.0), &self.file())
        }

        fn damage(&self) {
            std::fs::write(self.file(), "this is no database any more".repeat(99)).expect("write");
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn keeps_the_newest_of_each_day() {
        let of = |day: u32, hour: u32| {
            Backup::of(&format!("memory-2026-12-{day:02}_{hour:02}0000.sqlite3")).expect("name")
        };
        let mut all: Vec<Backup> = (1..=10).rev().map(|day| of(day, 9)).collect();
        all.splice(0..0, [of(10, 13), of(10, 12), of(10, 11), of(10, 10)]);
        let dropped = superfluous(&all);
        let expected = [of(10, 10), of(10, 9), of(3, 9), of(2, 9), of(1, 9)];
        assert_eq!(dropped, expected.iter().collect::<Vec<_>>());
        assert_eq!(Backup::of("memory.sqlite3"), None);
        assert_eq!(of(3, 9).label(UiLanguage::De), "03.12.2026, 09:00 Uhr");
    }

    #[test]
    fn a_damaged_memory_comes_from_the_newest_sound_backup() {
        let home = Home::new("damaged");
        assert_eq!(home.look_after(), None, "nothing there yet");
        home.write("old");
        let old = home.copy("2026-12-01_100000");
        let newer = home.copy("2026-12-02_100000");
        assert_eq!(home.look_after(), None, "all is well");
        std::fs::write(home.0.join(FOLDER).join(newer.name), "broken").expect("write");
        home.write("new");
        home.damage();
        assert_eq!(home.look_after(), Some(Repair::Rescued(old)));
        assert_eq!(home.read().as_deref(), Some("old"));
        let kept = std::fs::read_dir(&home.0).expect("folder").flatten();
        let kept = kept.filter(|f| f.file_name().to_string_lossy().contains("damaged"));
        assert_eq!(kept.count(), 1, "the damaged one is not thrown away");
    }

    #[test]
    fn without_a_backup_it_starts_from_scratch() {
        let home = Home::new("lost");
        home.damage();
        assert_eq!(home.look_after(), Some(Repair::Lost));
        assert_eq!(home.read(), None);
    }

    #[tokio::test]
    async fn puts_back_what_the_user_wants_and_keeps_the_present() {
        let home = Home::new("wish");
        home.write("old");
        let old = home.copy("2026-12-01_100000");
        home.write("new");
        let backups = Backups::new(folder_in(&home.0), None);
        assert!(backups.put_back("../memory.sqlite3").await.is_err());
        backups.put_back(&old.name).await.expect("wish");
        assert_eq!(home.read().as_deref(), Some("new"), "not while it runs");
        assert_eq!(home.look_after(), Some(Repair::PutBack(old)));
        assert_eq!(home.read().as_deref(), Some("old"));
        assert_eq!(home.look_after(), None, "only once");
        // Back again.
        let present = list(&home.0.join(FOLDER)).remove(0);
        backups.put_back(&present.name).await.expect("wish");
        assert!(matches!(home.look_after(), Some(Repair::PutBack(_))));
        assert_eq!(home.read().as_deref(), Some("new"));
    }

    #[tokio::test(start_paused = true)]
    async fn makes_one_a_day_and_none_has_what_was_forgotten() {
        let home = Home::new("forget");
        home.write("secret");
        home.copy("2026-12-01_100000");
        let store = Arc::new(SqliteMemoryStore::open(home.file()).expect("open"));
        let backups = Backups::new(folder_in(&home.0), Some(store.clone()));
        let mut all = backups.all();
        let shutdown = CancellationToken::new();
        let task = tokio::spawn(backups.clone().run(shutdown.clone()));
        let made = all.wait_for(|all| all.len() == 2).await.map(|_| ());
        made.expect("one of today");
        store.set_fact("who", "nobody").expect("fact");
        backups.forget();
        let gone = all.wait_for(Vec::is_empty).await.map(|_| ());
        gone.expect("all thrown away");
        let again = all.wait_for(|all| all.len() == 1).await.map(|_| ());
        again.expect("a new one");
        let name = list(&home.0.join(FOLDER)).remove(0).name;
        let bytes = std::fs::read(home.0.join(FOLDER).join(name)).expect("read");
        assert!(!bytes.windows(6).any(|part| part == b"secret"));
        shutdown.cancel();
        task.await.expect("ends");
        drop((store, backups));
    }
}

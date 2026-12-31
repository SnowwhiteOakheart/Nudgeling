//! Content that anybody can make without programming (docs/PACKS.md):
//!
//! ```text
//! <data dir>/packs/<name>/pack.toml       title, author, license
//!                         lines/de.json   more to say
//!                         dances/*.vrma   dances
//!                         things/*.glb    something to wear
//! ```
//!
//! Only data: nothing in such a folder is ever run. The files are read at the
//! start and when something changes in the menu ([`Shelf`]); whatever does not
//! fit is left out with a warning.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context as _, ensure};
use nudgeling_brain::companion::lines::{self, MoreLines};
use nudgeling_protocol::{DaemonToStage, Language, PackItem, Thing, WornAt};
use serde::Deserialize;

const MAX_LINES_BYTES: u64 = 1024 * 1024;
/// Per folder; more would be a mistake.
const MAX_FILES: usize = 100;

/// The file `pack.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    /// Name for the user.
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    license: String,
    /// By the name of the file without `.glb`; only for those that need it.
    #[serde(default)]
    things: BTreeMap<String, ThingInfo>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThingInfo {
    title: Option<String>,
    #[serde(default)]
    place: WornAt,
}

/// What all content folders bring.
#[derive(Debug, Default)]
pub struct Packs {
    /// More to say.
    pub lines: Vec<(Language, MoreLines)>,
    /// Full paths of VRM Animation files.
    pub dances: Vec<String>,
    /// To wear.
    pub things: Vec<Thing>,
    /// All folders, for the menu.
    pub items: Vec<PackItem>,
}

/// The content folders as the menu shows them: each can be switched off, and
/// new ones count at once. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Shelf {
    folder: Arc<Path>,
    shown: Arc<Mutex<Shown>>,
}

#[derive(Debug)]
struct Shown {
    /// Names of the folders the user switched off.
    off: BTreeSet<String>,
    things: Arc<[Thing]>,
    dances: Arc<[String]>,
    items: Vec<PackItem>,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            off: BTreeSet::new(),
            things: Arc::new([]),
            dances: Arc::new([]),
            items: Vec::new(),
        }
    }
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            folder: Path::new("").into(),
            shown: Arc::default(),
        }
    }
}

impl Shelf {
    /// Those in `folder`. `off`: see [`Self::switch`].
    #[must_use]
    pub fn open(folder: &Path, off: &str) -> Self {
        let shelf = Self {
            folder: folder.into(),
            shown: Arc::default(),
        };
        shelf.lock().off = off.lines().map(str::to_owned).collect();
        shelf.reads();
        shelf
    }

    /// Reads all folders again. Blocks.
    pub fn reads(&self) {
        let off = self.lock().off.clone();
        let packs = Packs::load(&self.folder, &off);
        lines::use_more(&packs.lines);
        let mut shown = self.lock();
        shown.things = packs.things.into();
        shown.dances = packs.dances.into();
        shown.items = packs.items;
    }

    /// The user wants what is in this folder, or not; returns what is to be
    /// kept for [`Self::open`]. Blocks.
    #[must_use]
    pub fn switch(&self, name: &str, on: bool) -> String {
        let off = {
            let mut shown = self.lock();
            if on {
                shown.off.remove(name);
            } else {
                shown.off.insert(name.to_owned());
            }
            let off: Vec<&str> = shown.off.iter().map(String::as_str).collect();
            off.join("\n")
        };
        self.reads();
        off
    }

    /// To wear.
    #[must_use]
    pub fn things(&self) -> Arc<[Thing]> {
        Arc::clone(&self.lock().things)
    }

    /// There is something to wear with this [`Thing::name`].
    #[must_use]
    pub fn has_thing(&self, name: &str) -> bool {
        self.lock().things.iter().any(|thing| thing.name == name)
    }

    /// Full paths of the dances.
    #[must_use]
    pub fn dances(&self) -> Arc<[String]> {
        Arc::clone(&self.lock().dances)
    }

    /// For the menu.
    #[must_use]
    pub fn for_stage(&self) -> DaemonToStage {
        DaemonToStage::Packs {
            items: self.lock().items.clone(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Only with these things to wear.
    #[cfg(test)]
    pub(crate) fn with_things(things: Vec<Thing>) -> Self {
        let shelf = Self::default();
        shelf.lock().things = things.into();
        shelf
    }
}

impl Packs {
    /// Reads all folders in `dir`, in the order of their names. Of those that
    /// are `off` only what they hold is told.
    #[must_use]
    pub fn load(dir: &Path, off: &BTreeSet<String>) -> Self {
        let mut packs = Self::default();
        for folder in sorted(dir, Path::is_dir) {
            let Some(name) = text(folder.file_name()) else {
                continue;
            };
            if !folder.join("pack.toml").is_file() {
                continue;
            }
            let mut one = Self::default();
            let manifest = one.add(&folder);
            let is_on = !off.contains(name);
            let count = |many: usize| u32::try_from(many).unwrap_or(u32::MAX);
            let lines = one.lines.iter().flat_map(|(_, lines)| lines.values());
            let mut item = PackItem {
                name: name.to_owned(),
                title: name.to_owned(),
                author: String::new(),
                license: String::new(),
                lines: count(lines.map(Vec::len).sum()),
                dances: count(one.dances.len()),
                things: count(one.things.len()),
                is_on,
                is_broken: manifest.is_err(),
            };
            match manifest {
                Ok(manifest) => {
                    tracing::info!(
                        pack = manifest.title,
                        author = manifest.author,
                        license = manifest.license,
                        is_on,
                        "content folder found"
                    );
                    item.title = manifest.title;
                    item.author = manifest.author;
                    item.license = manifest.license;
                }
                Err(err) => {
                    tracing::warn!(folder = %folder.display(), "content folder left out: {err:#}");
                }
            }
            packs.items.push(item);
            if is_on {
                packs.lines.extend(one.lines);
                packs.dances.extend(one.dances);
                packs.things.extend(one.things);
            }
        }
        packs
    }

    fn add(&mut self, folder: &Path) -> anyhow::Result<Manifest> {
        let manifest = std::fs::read_to_string(folder.join("pack.toml"))?;
        let manifest: Manifest = toml::from_str(&manifest)?;
        let name = text(folder.file_name()).context("no usable name")?;
        for language in Language::ALL {
            let file = folder.join(format!("lines/{}.json", language.code()));
            if !file.is_file() {
                continue;
            }
            match read_lines(&file) {
                Ok(lines) => self.lines.push((language, lines)),
                Err(err) => tracing::warn!(file = %file.display(), "lines left out: {err:#}"),
            }
        }
        self.dances.extend(
            files(&folder.join("dances"), "vrma")
                .iter()
                .map(|file| file.to_string_lossy().into_owned()),
        );
        for file in files(&folder.join("things"), "glb") {
            let Some(stem) = text(file.file_stem()) else {
                continue;
            };
            let info = manifest.things.get(stem).cloned().unwrap_or_default();
            self.things.push(Thing {
                name: format!("{name}/{stem}"),
                title: info.title.unwrap_or_else(|| stem.replace(['_', '-'], " ")),
                file: file.to_string_lossy().into_owned(),
                place: info.place,
            });
        }
        Ok(manifest)
    }
}

fn text(name: Option<&OsStr>) -> Option<&str> {
    name.and_then(OsStr::to_str)
}

fn read_lines(file: &Path) -> anyhow::Result<MoreLines> {
    ensure!(
        std::fs::metadata(file)?.len() <= MAX_LINES_BYTES,
        "larger than 1 MB"
    );
    let text = std::fs::read_to_string(file)?;
    // Some editors begin the file with this mark.
    Ok(serde_json::from_str(text.trim_start_matches('\u{feff}'))?)
}

fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let fits = |path: &Path| {
        path.is_file() && text(path.extension()).is_some_and(|e| e.eq_ignore_ascii_case(extension))
    };
    sorted(dir, fits)
}

fn sorted(dir: &Path, fits: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|e| e.path()).filter(|p| fits(p)).collect();
    paths.sort();
    paths.truncate(MAX_FILES);
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(path, text).expect("file");
    }

    #[test]
    fn reads_what_fits_and_leaves_out_the_rest() {
        let root = std::env::temp_dir().join(format!("nudgeling-packs-{}", std::process::id()));
        write(
            &root,
            "carnival/pack.toml",
            "title = \"Carnival\"\n[things.nose]\ntitle = \"Clown's nose\"\nplace = \"eyes\"\n",
        );
        write(
            &root,
            "carnival/lines/de.json",
            "\u{feff}{\"joke\": [\"Helau!\"]}",
        );
        write(&root, "carnival/lines/en.json", "{broken");
        write(&root, "carnival/lines/xx.json", "{}");
        write(&root, "carnival/dances/Polka.VRMA", "");
        write(&root, "carnival/dances/readme.txt", "");
        write(&root, "carnival/things/nose.glb", "");
        write(&root, "carnival/things/fools_cap.glb", "");
        write(&root, "broken/pack.toml", "titel = 3");
        write(&root, "broken/things/hat.glb", "");
        write(&root, "nothing/things/hat.glb", "");
        let packs = Packs::load(&root, &BTreeSet::new());
        let shelf = Shelf::open(&root, "");
        assert!(shelf.has_thing("carnival/nose") && shelf.dances().len() == 1);
        let off = shelf.switch("carnival", false);
        assert_eq!(off, "carnival");
        assert!(!shelf.has_thing("carnival/nose") && shelf.dances().is_empty());
        let shelf = Shelf::open(&root, &off);
        let DaemonToStage::Packs { items } = shelf.for_stage() else {
            panic!("what the menu shows");
        };
        let shown = |item: &PackItem| (item.title.clone(), item.is_on, item.is_broken);
        assert_eq!(
            items.iter().map(shown).collect::<Vec<_>>(),
            [
                ("broken".into(), true, true),
                ("Carnival".into(), false, false)
            ]
        );
        assert_eq!(
            (items[1].lines, items[1].dances, items[1].things),
            (1, 1, 2)
        );
        write(&root, "new/pack.toml", "title = \"New\"");
        write(&root, "new/things/hat.glb", "");
        shelf.reads();
        assert!(shelf.has_thing("new/hat"), "counts at once");
        assert_eq!(shelf.switch("carnival", true), "");
        let _ = std::fs::remove_dir_all(&root);
        lines::use_more(&[]);

        assert_eq!(packs.lines.len(), 1);
        assert_eq!(packs.lines[0].0, Language::De);
        assert_eq!(packs.lines[0].1["joke"], ["Helau!"]);
        assert_eq!(packs.dances.len(), 1);
        let things: Vec<_> = packs
            .things
            .iter()
            .map(|t| (t.name.as_str(), t.title.as_str(), t.place))
            .collect();
        assert_eq!(
            things,
            [
                ("carnival/fools_cap", "fools cap", WornAt::Head),
                ("carnival/nose", "Clown's nose", WornAt::Eyes),
            ]
        );
    }

    #[test]
    fn no_folder_is_fine() {
        assert!(
            Packs::load(Path::new("no-such-folder"), &BTreeSet::new())
                .things
                .is_empty()
        );
    }
}

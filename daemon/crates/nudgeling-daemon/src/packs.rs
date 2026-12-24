//! Content that anybody can make without programming (docs/PACKS.md):
//!
//! ```text
//! <data dir>/packs/<name>/pack.toml       title, author, license
//!                         lines/de.json   more to say
//!                         dances/*.vrma   dances
//!                         things/*.glb    something to wear
//! ```
//!
//! Only data: nothing in such a folder is ever run. The files are read once at
//! the start; whatever does not fit is left out with a warning.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, ensure};
use nudgeling_brain::companion::lines::MoreLines;
use nudgeling_protocol::{Language, Thing, WornAt};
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
}

impl Packs {
    /// Reads all folders in `dir`, in the order of their names.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        let mut packs = Self::default();
        for folder in sorted(dir, Path::is_dir) {
            if !folder.join("pack.toml").is_file() {
                continue;
            }
            match packs.add(&folder) {
                Ok(manifest) => tracing::info!(
                    pack = manifest.title,
                    author = manifest.author,
                    license = manifest.license,
                    "content folder found"
                ),
                Err(err) => {
                    tracing::warn!(folder = %folder.display(), "content folder left out: {err:#}");
                }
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
            match lines(&file) {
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

fn lines(file: &Path) -> anyhow::Result<MoreLines> {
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
        let packs = Packs::load(&root);
        let _ = std::fs::remove_dir_all(&root);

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
        assert!(Packs::load(Path::new("no-such-folder")).things.is_empty());
    }
}

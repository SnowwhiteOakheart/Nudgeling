//! The models the user can choose from: `.vrm` and `.glb` files in the data
//! directory (`avatars/`) and those that came with the program.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::paths::data_dir;
use crate::ui_model::Figure;

#[derive(Debug, Clone)]
pub struct Figures {
    /// Where the user puts own models.
    own: PathBuf,
    /// Those that came with the program; earlier folders win.
    bundled: Vec<PathBuf>,
}

impl Default for Figures {
    fn default() -> Self {
        Self::new(data_dir().join("avatars"))
    }
}

impl Figures {
    /// Own models in `own`, the others in the `avatars` folder beside the
    /// program or, for a program built in a checkout, above it.
    #[must_use]
    pub fn new(own: PathBuf) -> Self {
        let exe = std::env::current_exe().unwrap_or_default();
        let bundled = exe
            .ancestors()
            .skip(1)
            .map(|dir| dir.join("avatars"))
            .find(|dir| dir.is_dir());
        Self {
            own,
            bundled: bundled.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn own_dir(&self) -> &Path {
        &self.own
    }

    /// Path of the model called `file`.
    #[must_use]
    pub fn find(&self, file: &str) -> Option<PathBuf> {
        // Only a name, never a path.
        let mut parts = Path::new(file).components();
        let is_name = matches!((parts.next(), parts.next()), (Some(Component::Normal(name)), None) if name == file);
        if !is_name || !is_model(Path::new(file)) {
            return None;
        }
        self.dirs()
            .map(|dir| dir.join(file))
            .find(|path| path.is_file())
    }

    /// Model to start with if the user has not chosen one.
    #[must_use]
    pub fn first_bundled(&self) -> Option<PathBuf> {
        self.bundled.iter().find_map(|dir| {
            let default = dir.join("snowwhite_oakheart.vrm");
            if default.is_file() {
                Some(default)
            } else {
                models_in(dir).into_iter().min()
            }
        })
    }

    /// Sorted by name.
    #[must_use]
    pub fn available(&self) -> Vec<Figure> {
        let files = self.dirs().flat_map(models_in);
        let sorted: BTreeMap<String, Figure> = files
            .filter_map(|path| {
                let file = path.file_name()?.to_str()?.to_owned();
                Some((
                    file.to_lowercase(),
                    Figure {
                        title: title(&file),
                        file,
                    },
                ))
            })
            .collect();
        sorted.into_values().collect()
    }

    fn dirs(&self) -> impl Iterator<Item = &PathBuf> {
        std::iter::once(&self.own).chain(&self.bundled)
    }
}

fn is_model(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_lowercase);
    matches!(extension.as_deref(), Some("vrm" | "glb"))
}

fn models_in(dir: &PathBuf) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| is_model(path) && path.is_file())
        .collect()
}

/// `mira_falk.vrm` -> `Mira Falk`.
#[must_use]
pub fn title(file: &str) -> String {
    if file == "finn_flinkfuss.vrm" {
        return "Finn Flinkfuß".into();
    }
    let stem = Path::new(file)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or(file);
    let mut title = String::new();
    let mut before = ' ';
    for c in stem.chars() {
        let c = if matches!(c, '_' | '-' | '.') { ' ' } else { c };
        if c.is_uppercase() && before.is_lowercase() {
            title.push(' ');
        }
        if c != ' ' && !before.is_alphanumeric() {
            title.extend(c.to_uppercase());
        } else {
            title.push(c);
        }
        before = c;
    }
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_names() {
        assert_eq!(title("mira_falk.vrm"), "Mira Falk");
        assert_eq!(title("AliciaSolid.glb"), "Alicia Solid");
        assert_eq!(title("Dr. Idris Vale.vrm"), "Dr Idris Vale");
    }

    #[test]
    fn finds_models_by_their_name() {
        let root = std::env::temp_dir().join(format!("nudgeling-figures-{}", std::process::id()));
        let (own, bundled) = (root.join("own"), root.join("bundled"));
        for dir in [&own, &bundled] {
            std::fs::create_dir_all(dir).expect("folder");
        }
        for path in [
            own.join("zz_mine.VRM"),
            own.join("notes.txt"),
            bundled.join("came_along.glb"),
            root.join("x.vrm"),
        ] {
            std::fs::write(path, "not a model").expect("file");
        }
        let figures = Figures {
            own: own.clone(),
            bundled: vec![root.join("missing"), bundled.clone()],
        };
        for bad in [
            "",
            "../x.vrm",
            "a/b.vrm",
            "C:\\x.vrm",
            "nobody.vrm",
            "notes.txt",
            "..",
        ] {
            assert_eq!(figures.find(bad), None, "no figure called '{bad}'");
        }
        assert_eq!(figures.find("zz_mine.VRM"), Some(own.join("zz_mine.VRM")));
        assert_eq!(
            figures.first_bundled(),
            Some(bundled.join("came_along.glb"))
        );
        let files: Vec<_> = figures.available().into_iter().map(|f| f.file).collect();
        assert_eq!(files, ["came_along.glb", "zz_mine.VRM"]);
        let snow = bundled.join("snowwhite_oakheart.vrm");
        std::fs::write(&snow, "model").expect("file");
        assert_eq!(figures.first_bundled(), Some(snow));
        let _ = std::fs::remove_dir_all(&root);
    }
}

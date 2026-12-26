//! What a figure file or a content folder holds and what is missing. The menu
//! shows it and the example `inspect` prints it. Reading takes a moment, so it
//! belongs on a thread of its own.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::clip::Motion;
use crate::rig::Rig as _;
use crate::thing::{Place, Thing};
use crate::wings::Wings;
use crate::{Avatar, Garment, HumanBone, LoadError, Model};

/// The bones a figure should show where they are.
const KEY_BONES: [HumanBone; 4] = [
    HumanBone::Hips,
    HumanBone::Head,
    HumanBone::LeftHand,
    HumanBone::LeftFoot,
];
/// As in the daemon's `packs.rs`: larger lines files are left out.
const MAX_LINES_BYTES: u64 = 1024 * 1024;
/// As many files of one kind as the program reads from a folder.
const MAX_FILES: usize = 100;

/// Whether a figure has wings that move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WingClips {
    /// The file has no clips for wings.
    None,
    /// All of them are there.
    Complete,
    /// Some are missing, so none is played.
    Incomplete,
}

/// What a figure file holds.
#[derive(Debug, Clone)]
pub struct Figure {
    /// Size of the file.
    pub bytes: u64,
    /// Points of all surfaces.
    pub points: usize,
    /// Triangles of all surfaces.
    pub triangles: usize,
    /// Bones it has no bone for, of all a humanoid may have.
    pub missing: Vec<HumanBone>,
    /// Faces it can make.
    pub expressions: Vec<String>,
    /// What it brings to put on or take off.
    pub wardrobe: Vec<Garment>,
    /// Its wings.
    pub wings: WingClips,
    /// Why it cannot be used as a figure, though the file can be read.
    pub unusable: Option<String>,
    /// All the rest, for the details of [`Figure::describe`].
    pub model: Model,
}

/// Reads the figure in `path`.
///
/// # Errors
/// [`LoadError`] if the file cannot be read at all.
pub fn figure(path: &Path) -> Result<Figure, LoadError> {
    let bytes = std::fs::metadata(path)?.len();
    let model = crate::load_file(path)?;
    let points = model.primitives.iter().map(|p| p.positions.len()).sum();
    let triangles = model.primitives.iter().map(|p| p.indices.len() / 3).sum();
    let missing = (HumanBone::ALL.iter().copied())
        .filter(|b| model.bone(*b).is_none())
        .collect();
    let expressions = (model.expressions.iter())
        .filter(|(_, binds)| !binds.is_empty())
        .map(|(name, _)| name.clone())
        .collect();
    let wings = if model.motions.is_empty() {
        WingClips::None
    } else if Wings::new(&model.motions).is_some() {
        WingClips::Complete
    } else {
        WingClips::Incomplete
    };
    let (wardrobe, unusable) = match Avatar::new(model.clone()) {
        Ok(avatar) => (avatar.wardrobe(), None),
        Err(err) => (Vec::new(), Some(err.to_string())),
    };
    Ok(Figure {
        bytes,
        points,
        triangles,
        missing,
        expressions,
        wardrobe,
        wings,
        unusable,
        model,
    })
}

impl Figure {
    /// Everything about it as text, for who makes figures.
    #[must_use]
    pub fn describe(&self) -> String {
        let mut out = String::new();
        // Writing into a `String` cannot fail.
        let _ = self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) -> std::fmt::Result {
        let model = &self.model;
        let globals = model.rest_globals();
        writeln!(
            out,
            "  {} surfaces, {} points, {} materials, {} textures",
            model.primitives.len(),
            self.points,
            model.materials.len(),
            model.textures.len()
        )?;
        for bone in KEY_BONES {
            match model.bone(bone) {
                Some(node) => writeln!(
                    out,
                    "  {:<12} {:<20} {:.3}",
                    bone.name(),
                    model.nodes[node].name,
                    globals[node].translation
                )?,
                None => writeln!(out, "  {:<12} MISSING", bone.name())?,
            }
        }
        let missing: Vec<_> = self.missing.iter().map(|b| b.name()).collect();
        writeln!(out, "  without bones for: {missing:?}")?;
        writeln!(out, "  faces: {:?}", self.expressions)?;
        writeln!(out, "  gaze: {:?}", model.look)?;
        match &self.unusable {
            None => {
                for g in &self.wardrobe {
                    writeln!(out, "  wardrobe: {:?} {g:?}", g.id)?;
                }
            }
            Some(err) => writeln!(out, "  {err}")?,
        }
        for (name, e) in &model.expressions {
            let rules = (e.is_binary, e.blink, e.look, e.mouth);
            if !e.colors.is_empty() || !e.uvs.is_empty() || rules != Default::default() {
                writeln!(
                    out,
                    "  {name}: colors {:?}, pictures {:?}, binary and rules {rules:?}",
                    e.colors, e.uvs
                )?;
            }
        }
        for m in model.materials.iter().filter(|m| m.uv_animation.is_some()) {
            writeln!(out, "  {} moves: {:?}", m.name, m.uv_animation)?;
        }
        for c in model.collider_groups.iter().flatten() {
            writeln!(
                out,
                "  collider {:<20} {:.3} radius {:.3}",
                model.nodes[c.node].name,
                globals[c.node].transform_point3(c.offset),
                c.radius
            )?;
        }
        for s in &model.springs {
            let Some((first, last)) = s.joints.first().zip(s.joints.last()) else {
                continue;
            };
            writeln!(
                out,
                "  spring {:<18} {} joints to {:<18} stiffness {:.2} drag {:.2} gravity {:.2} radius {:.3}",
                model.nodes[first.node].name,
                s.joints.len(),
                model.nodes[last.node].name,
                first.stiffness,
                first.drag,
                first.gravity_power,
                first.hit_radius
            )?;
        }
        writeln!(
            out,
            "  toon materials: {}, constraints: {}",
            model.materials.iter().filter(|m| m.toon.is_some()).count(),
            model.constraints.len()
        )
    }
}

/// A file of a content folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackFile {
    /// Name of the file.
    pub name: String,
    /// Size of the file.
    pub bytes: u64,
    /// Why the program leaves it out.
    pub problem: Option<String>,
}

/// What a content folder holds, see `docs/PACKS.md`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pack {
    /// Name of the folder.
    pub folder: String,
    /// From `pack.toml`; empty if that cannot be read.
    pub title: String,
    /// From `pack.toml`.
    pub author: String,
    /// From `pack.toml`.
    pub license: String,
    /// Why the program leaves the whole folder out.
    pub problem: Option<String>,
    /// `things/*.glb`.
    pub things: Vec<PackFile>,
    /// `dances/*.vrma`.
    pub dances: Vec<PackFile>,
    /// `lines/*.json`.
    pub lines: Vec<PackFile>,
}

/// `pack.toml`, with the rules of the daemon's `packs.rs`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    license: String,
    #[serde(default)]
    things: BTreeMap<String, ThingInfo>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThingInfo {
    #[serde(default, rename = "title")]
    _title: Option<String>,
    #[serde(default)]
    place: Option<WornAt>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WornAt {
    Head,
    Eyes,
}

/// The folders in `packs` that look like content folders, sorted by name.
#[must_use]
pub fn pack_folders(packs: &Path) -> Vec<PathBuf> {
    files(packs, |path| {
        path.is_dir() && path.join("pack.toml").is_file()
    })
}

/// Reads the content folder `dir`; problems are part of the report.
#[must_use]
pub fn pack(dir: &Path) -> Pack {
    let mut pack = Pack {
        folder: name_of(dir),
        ..Pack::default()
    };
    let manifest = std::fs::read_to_string(dir.join("pack.toml"))
        .map_err(|err| err.to_string())
        .and_then(|text| toml::from_str::<Manifest>(&text).map_err(|e| e.message().to_owned()));
    let manifest = match manifest {
        Ok(manifest) => manifest,
        Err(err) => {
            pack.problem = Some(format!("pack.toml: {err}"));
            return pack;
        }
    };
    let with = |folder: &str, extension: &str| {
        let fits = |path: &Path| {
            path.is_file() && (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case(extension))
        };
        files(&dir.join(folder), fits)
    };
    pack.things = (with("things", "glb").iter())
        .map(|file| {
            let stem = file
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let place = match manifest.things.get(stem).and_then(|t| t.place) {
                Some(WornAt::Eyes) => Place::Eyes,
                _ => Place::Head,
            };
            checked(
                file,
                Thing::load(file, place)
                    .map(drop)
                    .map_err(|e| e.to_string()),
            )
        })
        .collect();
    pack.dances = (with("dances", "vrma").iter())
        .map(|file| {
            checked(
                file,
                Motion::load(file).map(drop).map_err(|e| e.to_string()),
            )
        })
        .collect();
    pack.lines = (with("lines", "json").iter())
        .map(|file| checked(file, check_lines(file)))
        .collect();
    pack.title = manifest.title;
    pack.author = manifest.author;
    pack.license = manifest.license;
    pack
}

fn check_lines(file: &Path) -> Result<(), String> {
    let about = std::fs::metadata(file).map_err(|e| e.to_string())?;
    if about.len() > MAX_LINES_BYTES {
        return Err("larger than 1 MB".to_owned());
    }
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    serde_json::from_str::<BTreeMap<String, Vec<String>>>(text.trim_start_matches('\u{feff}'))
        .map(drop)
        .map_err(|e| e.to_string())
}

fn checked(file: &Path, result: Result<(), String>) -> PackFile {
    PackFile {
        name: name_of(file),
        bytes: std::fs::metadata(file).map_or(0, |m| m.len()),
        problem: result.err(),
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn files(dir: &Path, fits: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|e| e.path()).filter(|p| fits(p)).collect();
    paths.sort();
    paths.truncate(MAX_FILES);
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("nudgeling-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("folder");
        root
    }

    fn write(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        std::fs::write(path, text).expect("file");
    }

    #[test]
    fn a_broken_figure_is_an_error() {
        let root = folder("inspect-figure");
        write(&root, "broken.vrm", "not a model");
        assert!(figure(&root.join("broken.vrm")).is_err());
        assert!(figure(&root.join("missing.vrm")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn says_what_is_wrong_with_a_content_folder() {
        let root = folder("inspect-pack");
        write(
            &root,
            "carnival/pack.toml",
            "title = \"Carnival\"\n[things.nose]\nplace = \"eyes\"\n",
        );
        write(&root, "carnival/lines/de.json", "{\"joke\": [\"Helau!\"]}");
        write(&root, "carnival/lines/en.json", "{broken");
        write(&root, "carnival/things/nose.glb", "nothing");
        write(&root, "carnival/dances/polka.vrma", "nothing");
        write(&root, "broken/pack.toml", "titel = 3");
        let found = pack_folders(&root);
        assert_eq!(found.len(), 2);
        let broken = pack(&found[0]);
        assert!(broken.problem.is_some() && broken.things.is_empty());
        let carnival = pack(&found[1]);
        assert_eq!(
            (carnival.title.as_str(), &carnival.problem),
            ("Carnival", &None)
        );
        let problems = |files: &[PackFile]| {
            (files.iter())
                .map(|f| (f.name.clone(), f.problem.is_some()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            problems(&carnival.lines),
            [("de.json".to_owned(), false), ("en.json".to_owned(), true)]
        );
        assert_eq!(problems(&carnival.things), [("nose.glb".to_owned(), true)]);
        assert_eq!(
            problems(&carnival.dances),
            [("polka.vrma".to_owned(), true)]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

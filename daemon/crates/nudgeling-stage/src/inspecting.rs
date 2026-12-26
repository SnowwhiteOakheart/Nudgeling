//! Looks into figure files and content folders for the menu. It reads files,
//! so [`run`] belongs on a thread.

use std::path::PathBuf;

use nudgeling_figure::inspect::{self, PackFile, WingClips};
use nudgeling_stage_ui as ui;

/// What is wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Also the names of the content folders in this folder.
    pub packs: Option<PathBuf>,
    /// And what is in this file or folder.
    pub look: Option<(ui::InspectTarget, PathBuf)>,
}

/// What came out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub packs: Option<Vec<String>>,
    pub found: Option<ui::Inspected>,
}

/// Reads what the job asks for.
#[must_use]
pub fn run(job: &Job) -> Outcome {
    let packs = job.packs.as_deref().map(|dir| {
        inspect::pack_folders(dir)
            .iter()
            .filter_map(|folder| folder.file_name()?.to_str().map(str::to_owned))
            .collect()
    });
    let found = job.look.as_ref().map(|(target, path)| {
        let report = if target.is_pack {
            ui::Report::Pack(pack(&inspect::pack(path)))
        } else {
            match inspect::figure(path) {
                Ok(figure) => ui::Report::Figure(report(&figure)),
                Err(err) => ui::Report::Broken(err.to_string()),
            }
        };
        ui::Inspected {
            target: target.clone(),
            report,
        }
    });
    Outcome { packs, found }
}

fn report(figure: &inspect::Figure) -> ui::FigureReport {
    ui::FigureReport {
        bytes: figure.bytes,
        triangles: figure.triangles,
        garments: (figure.wardrobe.iter())
            .map(|g| if g.title.is_empty() { &g.id } else { &g.title })
            .cloned()
            .collect(),
        wings: match figure.wings {
            WingClips::None => ui::WingClips::None,
            WingClips::Complete => ui::WingClips::Complete,
            WingClips::Incomplete => ui::WingClips::Incomplete,
        },
        expressions: figure.expressions.clone(),
        missing_bones: figure.missing.iter().map(|b| b.name().to_owned()).collect(),
        unusable: figure.unusable.clone(),
    }
}

fn pack(pack: &inspect::Pack) -> ui::PackReport {
    let files = |files: &[PackFile]| {
        (files.iter())
            .map(|f| ui::PackFile {
                name: f.name.clone(),
                bytes: f.bytes,
                problem: f.problem.clone(),
            })
            .collect()
    };
    ui::PackReport {
        title: if pack.title.is_empty() {
            pack.folder.clone()
        } else {
            pack.title.clone()
        },
        author: pack.author.clone(),
        license: pack.license.clone(),
        problem: pack.problem.clone(),
        things: files(&pack.things),
        dances: files(&pack.dances),
        lines: files(&pack.lines),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_said_so() {
        let dir = std::env::temp_dir().join(format!("nudgeling-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let path = dir.join("bad.vrm");
        std::fs::write(&path, "nothing").expect("file");
        let target = ui::InspectTarget {
            key: "bad.vrm".into(),
            is_pack: false,
        };
        let job = Job {
            packs: Some(dir.join("packs")),
            look: Some((target, path)),
        };
        let outcome = run(&job);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(outcome.packs, Some(Vec::new()));
        let report = outcome.found.map(|f| f.report);
        assert!(matches!(report, Some(ui::Report::Broken(why)) if !why.is_empty()));
    }
}

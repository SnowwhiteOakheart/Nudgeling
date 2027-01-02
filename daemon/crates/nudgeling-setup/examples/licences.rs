//! Writes the licences of everything inside the program, as `package.ps1` and
//! `package-linux.sh` put them beside it (from `daemon/`):
//! `cargo run -p nudgeling-setup --example licences -- <out.txt> [target]`.
//! The target is that of the Windows program unless another is named.
//!
//! Fails if a crate has no known licence, so that nothing slips through.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail, ensure};
use nudgeling_daemon::ear_packs::FROM as EAR_PACKS;
use nudgeling_setup::catalog::{LIBRARIES, LIBRARIES_TITLE, MODELS, RUNTIMES};
use serde_json::Value;

const WINDOWS: &str = "x86_64-pc-windows-msvc";
const PROGRAMS: [&str; 3] = ["nudgeling-daemon", "nudgeling-stage", "nudgeling-setup"];
const APACHE: &str = "Apache-2.0";
/// One of these is enough for a part of a crate.
const ALLOWED: [&str; 13] = [
    "MIT",
    APACHE,
    "ISC",
    "Zlib",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "Unicode-3.0",
    "Unlicense",
    "CC0-1.0",
    "0BSD",
    "OFL-1.1",
    "Ubuntu-font-1.0",
];
/// What is inside the programs and is no crate.
const DATA: [(&str, &str); 6] = [
    (
        "Silero VAD (weights), Silero Team, https://github.com/snakers4/silero-vad",
        include_str!("../../nudgeling-voice/assets/README.md"),
    ),
    (
        "Animations of the Universal Animation Library, Quaternius",
        include_str!("../../nudgeling-figure/assets/quaternius-ual/LICENSE.txt"),
    ),
    (
        "Eight dances of the motion capture database, Carnegie Mellon University, http://mocap.cs.cmu.edu",
        include_str!("../../nudgeling-figure/assets/cmu-dances/LICENSE.txt"),
    ),
    (
        "The look at the wrist, an animation of Uvi, https://github.com/uviapp/uvi",
        include_str!("../../nudgeling-figure/assets/uvi/LICENSE.txt"),
    ),
    (
        "Parts of BUA Dive (unprocessed microphone, controls of windows), https://github.com/AliSharjeell/BUADive",
        include_str!("../../nudgeling-desktop/src/windows/LICENSE-buadive.txt"),
    ),
    (
        "Parts of Uvi (vowels out of the sound), https://github.com/uviapp/uvi",
        include_str!("../../nudgeling-voice/src/LICENSE-uvi.txt"),
    ),
];

/// Crates without the file, and one from the same authors and repository that
/// has it: its text names them, so no other will do.
const SIBLINGS: [(&str, &str); 1] = [("alloc-stdlib v", "alloc-no-stdlib v")];

struct Part {
    name: String,
    licence: String,
    folder: PathBuf,
}

fn main() -> anyhow::Result<()> {
    let out = std::env::args().nth(1).context("which file?")?;
    let target = std::env::args().nth(2).unwrap_or_else(|| WINDOWS.into());
    // Each text once, with everybody who uses it.
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut without = Vec::new();
    let parts = parts(&target)?;
    ensure!(parts.len() > 100, "cargo lists too few crates");
    for part in &parts {
        ensure!(
            is_allowed(&part.licence),
            "look at the licence of {}: {:?}",
            part.name,
            part.licence
        );
        let title = format!("{} ({})", part.name, part.licence);
        let found = licence_files(&part.folder)?;
        if found.is_empty() {
            without.push((title.clone(), &part.licence));
        }
        for file in found {
            let bytes = std::fs::read(&file)?;
            let text = tidy(&String::from_utf8_lossy(&bytes));
            if text.trim_start().starts_with("GNU GENERAL PUBLIC LICENSE") {
                // Only one of several to choose from; we take another one.
                continue;
            }
            let users = texts.entry(text).or_default();
            if users.last() != Some(&title) {
                users.push(title.clone());
            }
        }
    }
    without.push((
        "Rust standard library, The Rust Project Developers (MIT OR Apache-2.0)".into(),
        &parts[0].licence,
    ));
    // Some crates forgot the file. These two texts name nobody, so they are
    // the same for all.
    for (title, licence) in without {
        if let Some((_, sibling)) = SIBLINGS.iter().find(|(name, _)| title.starts_with(name)) {
            let same = texts
                .values_mut()
                .find(|users| users.iter().any(|user| user.starts_with(sibling)))
                .with_context(|| format!("no text for {title}"))?;
            same.push(title);
            continue;
        }
        let is_apache = title.contains(APACHE);
        let mark = if is_apache {
            "END OF TERMS AND CONDITIONS"
        } else if licence == "BSL-1.0" {
            "Boost Software License - Version 1.0"
        } else {
            bail!("no text for {title}");
        };
        let same = texts
            .iter_mut()
            .filter(|(text, _)| text.contains(mark) && !text.contains("MIT License"))
            .min_by_key(|(text, _)| text.len())
            .with_context(|| format!("no text for {title}"))?;
        same.1.push(title);
    }
    for (title, text) in DATA {
        texts.entry(tidy(text)).or_default().push(title.into());
    }
    std::fs::write(&out, page(&texts)?).with_context(|| format!("cannot write {out}"))?;
    println!("{} crates, {} texts", parts.len(), texts.len());
    Ok(())
}

fn page(texts: &BTreeMap<String, Vec<String>>) -> anyhow::Result<String> {
    let mut page = String::from(
        "Nudgeling uses the work of many others. These are their licences.\n\
         Nudgeling itself: see LICENSE. The figures: see avatars/README.md.\n\n\
         Downloaded only if you choose them in the setup assistant, from their authors:\n\n",
    );
    for model in MODELS {
        writeln!(
            page,
            "* {} ({}): {}",
            model.title, model.licence, model.file.url
        )?;
    }
    // The page with the files instead of the address they are loaded from.
    let packs = EAR_PACKS.replace("/resolve/", "/tree/");
    writeln!(
        page,
        "* Language packs of TinyASR (Apache-2.0), chosen in the settings: {packs}"
    )?;
    for runtime in RUNTIMES {
        for file in runtime.archives {
            let licence = if file.url.contains("cudart") {
                "libraries of the NVIDIA CUDA Toolkit, NVIDIA Software License Agreement"
            } else if file.url.contains("crispasr") && file.url.contains("cuda") {
                "MIT, with libraries of the NVIDIA CUDA Toolkit, NVIDIA Software License Agreement"
            } else {
                "MIT"
            };
            writeln!(page, "* {} ({licence}): {}", runtime.title, file.url)?;
        }
    }
    writeln!(
        page,
        "* {LIBRARIES_TITLE} (Microsoft Software License Terms), only if Windows lacks it: {}",
        LIBRARIES.url
    )?;
    let mut sections: Vec<_> = texts.iter().collect();
    // What most use comes first.
    sections.sort_by_key(|(_, users)| std::cmp::Reverse(users.len()));
    for (text, users) in sections {
        writeln!(page, "\n{}\n", "=".repeat(78))?;
        for user in users {
            writeln!(page, "* {user}")?;
        }
        writeln!(page, "\n{}\n\n{text}", "-".repeat(78))?;
    }
    Ok(page)
}

/// All crates that end up in the programs, without our own.
fn parts(target: &str) -> anyhow::Result<Vec<Part>> {
    let mut tree = vec![
        "tree",
        "--locked",
        "-e",
        "normal",
        "--prefix",
        "none",
        "--no-dedupe",
    ];
    tree.extend(["--target", target, "--format", "{p}"]);
    tree.extend(PROGRAMS.iter().flat_map(|name| ["-p", *name]));
    let tree = cargo(&tree)?;
    let metadata = cargo(&[
        "metadata",
        "--locked",
        "--format-version=1",
        "--filter-platform",
        target,
    ])?;
    let metadata: Value = serde_json::from_str(&metadata)?;
    let mut parts = BTreeMap::new();
    for package in metadata["packages"].as_array().context("no packages")? {
        let text = |key: &str| package[key].as_str().unwrap_or_default().to_owned();
        let (name, manifest) = (text("name"), text("manifest_path"));
        let title = format!("{name} v{}", text("version"));
        let is_inside = tree.lines().any(|line| {
            line.strip_prefix(title.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        });
        if !is_inside || name.starts_with("nudgeling-") {
            continue;
        }
        let folder = Path::new(&manifest).parent().context("no folder")?;
        parts.insert(
            title.clone(),
            Part {
                name: title,
                licence: text("license"),
                folder: folder.to_owned(),
            },
        );
    }
    Ok(parts.into_values().collect())
}

fn cargo(arguments: &[&str]) -> anyhow::Result<String> {
    let output = Command::new("cargo").args(arguments).output()?;
    ensure!(
        output.status.success(),
        "cargo: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

/// Every part of an expression such as `(MIT OR Apache-2.0) AND ISC` offers a
/// licence we can take.
fn is_allowed(expression: &str) -> bool {
    expression.split(" AND ").all(|part| {
        part.replace(" OR ", "/")
            .split('/')
            .any(|one| ALLOWED.contains(&one.trim_matches(['(', ')', ' '])))
    })
}

/// Files with licences, also those of code and fonts that a crate brings.
fn licence_files(folder: &Path) -> anyhow::Result<Vec<PathBuf>> {
    const NAMES: [&str; 8] = [
        "licen",
        "copying",
        "copyright",
        "notice",
        "unlicense",
        "ofl",
        "ufl",
        "patents",
    ];
    let mut found = Vec::new();
    let mut left = vec![folder.to_owned()];
    while let Some(folder) = left.pop() {
        let entries: Vec<PathBuf> = std::fs::read_dir(&folder)?
            .map(|entry| entry.map(|e| e.path()))
            .collect::<Result<_, _>>()?;
        // Fonts have their licence beside them, under their own name.
        let has_fonts = entries
            .iter()
            .any(|p| p.extension().is_some_and(|e| e == "ttf"));
        for path in entries {
            let name = path.file_name().unwrap_or_default();
            let name = name.to_string_lossy().to_lowercase();
            let ending = path.extension().unwrap_or_default().to_string_lossy();
            let is_text = !["rs", "toml", "json", "py", "html", "hbs"].contains(&&*ending);
            if path.is_dir() {
                left.push(path);
            } else if is_text
                && (NAMES.iter().any(|start| name.starts_with(start))
                    || name.contains("license")
                    || (has_fonts && ending == "txt"))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Without differences nobody sees.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim_end)
        .collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

//! Programs the buddy may start: those in the user's start menu and those in
//! `<data dir>/apps.toml`, with full path and fixed arguments.
//!
//! The model only says a name. It is looked up in these two lists; nothing the
//! model writes ever reaches a command line.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::Context;
use nudgeling_desktop::StartMenuEntry;
use serde::Deserialize;

const TEMPLATE: &str = r#"# On Windows your Nudgeling finds the programs in your start menu by itself.
# Here you can add others, or give one a name of your own.
# It starts them when you ask for it. Full path, no shell, fixed arguments.
#
# [apps.Rechner]
# path = 'C:\Windows\System32\calc.exe'
#
# [apps.Musik]
# path = '/usr/bin/spotify'
# args = ["--minimized"]
"#;

/// Scripts that Windows would hand to a shell.
const SHELL_SCRIPTS: &[&str] = &["bat", "cmd", "ps1", "vbs", "js", "lnk"];

/// A program the user allowed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// Absolute path of the executable.
    pub path: PathBuf,
    /// Fixed arguments.
    #[serde(default)]
    pub args: Vec<String>,
}

/// The allowed programs by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppList {
    apps: BTreeMap<String, App>,
}

impl AppList {
    /// Reads the list; writes an empty one with an explanation if there is
    /// none. Entries that cannot be started safely are left out.
    ///
    /// # Errors
    /// Unreadable or malformed file.
    pub fn load_or_create(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, TEMPLATE)
                .with_context(|| format!("cannot write {}", path.display()))?;
        }
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("cannot parse {}", path.display()))
    }

    fn parse(text: &str) -> anyhow::Result<Self> {
        let mut list: Self = toml::from_str(text)?;
        list.apps.retain(|name, app| match app.problem() {
            None => true,
            Some(problem) => {
                tracing::warn!(app = %name, path = %app.path.display(), "not allowed: {problem}");
                false
            }
        });
        Ok(list)
    }

    /// Names for the model.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.apps.keys().map(String::as_str).collect()
    }

    /// The entry with this name, ignoring case.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<(&str, &App)> {
        let wanted = name.trim().to_lowercase();
        self.apps
            .iter()
            .find(|(name, _)| name.to_lowercase() == wanted)
            .map(|(name, app)| (name.as_str(), app))
    }
}

impl App {
    fn problem(&self) -> Option<&'static str> {
        if !self.path.is_absolute() {
            return Some("the path must be absolute");
        }
        is_script(&self.path).then_some("scripts and shortcuts are not started, only programs")
    }
}

/// Windows would hand it to a shell.
pub(crate) fn is_script(path: &Path) -> bool {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    SHELL_SCRIPTS.contains(&extension.as_str())
}

/// Starts programs. Replaced in tests, so that they never start any.
pub trait Launcher: Send + Sync + std::fmt::Debug {
    /// Starts `app` and returns without waiting for it.
    ///
    /// # Errors
    /// If it cannot be started.
    fn launch(&self, app: &App) -> std::io::Result<()>;

    /// What is in the user's start menu; may block for a moment.
    fn start_menu(&self) -> Vec<StartMenuEntry> {
        Vec::new()
    }

    /// Starts an entry of [`Self::start_menu`].
    ///
    /// # Errors
    /// If it cannot be started.
    fn launch_entry(&self, entry: &StartMenuEntry) -> anyhow::Result<()> {
        anyhow::bail!("no start menu for {}", entry.name)
    }
}

/// Starts real processes.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessLauncher;

impl Launcher for ProcessLauncher {
    fn launch(&self, app: &App) -> std::io::Result<()> {
        let mut child = Command::new(&app.path)
            .args(&app.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // Collects the exit status, else Unix keeps a zombie.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    fn start_menu(&self) -> Vec<StartMenuEntry> {
        nudgeling_desktop::start_menu().unwrap_or_else(|err| {
            tracing::warn!(%err, "start menu not read");
            Vec::new()
        })
    }

    fn launch_entry(&self, entry: &StartMenuEntry) -> anyhow::Result<()> {
        Ok(nudgeling_desktop::start_entry(&entry.id)?)
    }
}

/// Names of the same program, one group per line. The start menu speaks the
/// language of the system, the user maybe another one.
const SAME: &[&[&str]] = &[
    &["rechner", "taschenrechner", "calculator"],
    &["editor", "texteditor", "notepad"],
    &[
        "explorer",
        "dateiexplorer",
        "datei explorer",
        "dateimanager",
        "file explorer",
    ],
    &["einstellungen", "windows einstellungen", "settings"],
    &["systemsteuerung", "control panel"],
    &["fotos", "photos"],
    &["kamera", "camera"],
    &["uhr", "clock"],
    &["kurznotizen", "sticky notes"],
    &["audiorekorder", "sound recorder"],
    &["medienwiedergabe", "media player"],
    &["edge", "microsoft edge"],
    &["visual studio code", "vs code", "vscode"],
    &["terminal", "windows terminal"],
];

/// Words that belong to the sentence, not to the name.
const FILLERS: &[&str] = &[
    "das", "den", "die", "der", "the", "programm", "program", "app",
];

/// Small letters and digits, one space between words.
pub(crate) fn plain(name: &str) -> String {
    let lower = name.to_lowercase();
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Neither a document, a web page, a folder nor something that removes a
/// program.
fn is_program(entry: &StartMenuEntry) -> bool {
    const REMOVES: &[&str] = &[
        "uninstall",
        "deinstall",
        "désinstall",
        "desinstal",
        "disinstalla",
    ];
    let (name, id) = (entry.name.to_lowercase(), entry.id.to_lowercase());
    if REMOVES.iter().any(|word| name.contains(word)) {
        return false;
    }
    if let Some((scheme, _)) = id.split_once("://") {
        // Games of a store are started that way.
        return !matches!(scheme, "http" | "https" | "file" | "mailto");
    }
    // Only what is not known to the system otherwise is named by its path.
    !id.contains('\\') || id.ends_with(".exe") || id.ends_with(".msc")
}

/// How badly `name` fits `wanted`, both [`plain`]; `None` = not at all.
pub(crate) fn misfit(name: &str, wanted: &str) -> Option<u8> {
    let (solid, wanted_solid) = (name.replace(' ', ""), wanted.replace(' ', ""));
    if solid == wanted_solid {
        return Some(0);
    }
    if wanted_solid.chars().count() < 3 {
        return None;
    }
    let words: Vec<&str> = name.split(' ').collect();
    let starts = name.starts_with(wanted) && name[wanted.len()..].starts_with(' ');
    if starts {
        return Some(1);
    }
    if wanted.split(' ').all(|w| words.contains(&w)) {
        return Some(2);
    }
    if solid.starts_with(&wanted_solid) {
        return Some(3);
    }
    // Speech recognition writes names as it hears them.
    // "Blendr" is close to the beginning of "Blender 5.3" as well.
    let beginning = words[..words.len().min(wanted.split(' ').count())].concat();
    let is_close = |name: &str| {
        let length = name.chars().count().min(wanted_solid.chars().count());
        slips_between(name, &wanted_solid) * 5 <= length
    };
    if sounds_like(&solid, &wanted_solid) || sounds_like(&beginning, &wanted_solid) {
        return Some(4);
    }
    (is_close(&solid) || is_close(&beginning)).then_some(5)
}

/// Whether two names, both [`plain`], are spoken alike: "Diskort" and
/// "Discord". Short ones are too often another word, as "Wort" and "Word".
fn sounds_like(a: &str, b: &str) -> bool {
    const LEAST: usize = 5;
    a.chars().count().max(b.chars().count()) >= LEAST && sound(a) == sound(b)
}

/// Roughly how a name sounds to a German or an English ear: spellings of the
/// same sound become the same letters.
fn sound(name: &str) -> String {
    /// The longer ones first.
    #[rustfmt::skip]
    const SPELLINGS: &[(&str, &str)] = &[
        ("sch", "s"), ("tsch", "s"), ("sh", "s"), ("ph", "f"), ("th", "t"), ("ck", "k"), ("qu", "kf"),
        ("tz", "s"), ("ce", "se"), ("ci", "si"), ("ch", "k"), ("x", "ks"),
        ("ei", "i"), ("ey", "i"), ("ai", "i"), ("ay", "i"), ("ie", "i"), ("ee", "i"), ("ea", "i"),
        ("oo", "u"), ("ou", "u"), ("ä", "e"), ("ö", "o"), ("ü", "u"), ("ß", "s"),
        ("b", "p"), ("c", "k"), ("d", "t"), ("g", "k"), ("q", "k"), ("v", "f"), ("w", "f"), ("y", "i"),
        ("z", "s"),
    ];
    let mut rest = name;
    let mut heard = String::with_capacity(name.len());
    while let Some(first) = rest.chars().next() {
        let spelled = SPELLINGS.iter().find(|(from, _)| rest.starts_with(from));
        let own = &rest[..first.len_utf8()];
        let (from, to) = spelled.map_or((own, own), |(from, to)| (*from, *to));
        for letter in to.chars() {
            // Double letters sound like one.
            if !heard.ends_with(letter) {
                heard.push(letter);
            }
        }
        rest = &rest[from.len()..];
    }
    heard
}

/// Whether `wanted` sounds like some words of `title`.
pub(crate) fn is_heard_in(title: &str, wanted: &str) -> bool {
    let (title, wanted) = (plain(title), plain(wanted));
    let words: Vec<&str> = title.split(' ').collect();
    let (count, solid) = (wanted.split(' ').count(), wanted.replace(' ', ""));
    // "Foto Shop" may be one word in the title, and the other way round.
    (1..=count + 1).any(|n| {
        let mut parts = words.windows(n);
        parts.any(|part| sounds_like(&part.concat(), &solid))
    })
}

/// How many letters have to be changed, added or left out.
fn slips_between(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

/// The program in `menu` the user most likely means by `wanted`.
#[must_use]
pub fn best_match<'a>(menu: &'a [StartMenuEntry], wanted: &str) -> Option<&'a StartMenuEntry> {
    let mut wanted = plain(wanted);
    let kept: Vec<&str> = wanted.split(' ').filter(|w| !FILLERS.contains(w)).collect();
    if !kept.is_empty() {
        wanted = kept.join(" ");
    }
    if wanted.is_empty() {
        return None;
    }
    let mut names = vec![wanted.as_str()];
    if let Some(group) = SAME.iter().find(|group| group.contains(&wanted.as_str())) {
        names.extend(group.iter().filter(|name| **name != wanted));
    }
    menu.iter()
        .filter(|entry| is_program(entry))
        .filter_map(|entry| {
            let name = plain(&entry.name);
            // Another name only counts if it is exactly that one.
            let fits = names.iter().enumerate().filter_map(|(i, wanted)| {
                misfit(&name, wanted).filter(|misfit| i == 0 || *misfit == 0)
            });
            fits.min()
                .map(|misfit| ((misfit, name.chars().count()), entry))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, entry)| entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_program_the_user_means() {
        let menu: Vec<StartMenuEntry> = [
            ("Rechner", "Some.Calculator!App"),
            ("Editor", "Some.Notepad!App"),
            ("Registrierungs-Editor", r"{F38B}\regedit.exe"),
            ("Visual Studio", "VisualStudio.1"),
            ("Visual Studio Code", "Some.Code"),
            ("Deinstallieren Musik", r"C:\Musik\unins000.exe"),
            ("Musik Handbuch", r"C:\Musik\manual.pdf"),
            ("Musik im Netz", "https://example.com"),
            ("Blender 5.3", "blender.5.3"),
            ("Space Game® II", "steam://rungameid/1"),
            ("Word", "Some.Word"),
            ("Discord", "Some.Discord"),
            ("Spotify", "Some.Spotify"),
            ("Adobe Photoshop 2026", "Some.Photoshop"),
            ("Excel", "Some.Excel"),
        ]
        .map(|(name, id)| StartMenuEntry {
            name: name.into(),
            id: id.into(),
        })
        .into();
        let find = |wanted| best_match(&menu, wanted).map(|entry| entry.name.as_str());
        for (wanted, name) in [
            ("den Taschenrechner", "Rechner"),
            ("Calculator", "Rechner"),
            ("notepad", "Editor"),
            ("Editor", "Editor"),
            ("visual studio", "Visual Studio"),
            ("VS Code", "Visual Studio Code"),
            ("VisualStudioCode", "Visual Studio Code"),
            ("Blender", "Blender 5.3"),
            ("Blendr", "Blender 5.3"),
            ("space game", "Space Game® II"),
            ("Diskort", "Discord"),
            ("Spotifei", "Spotify"),
            ("Exzel", "Excel"),
            ("Adobe Fotoschopp", "Adobe Photoshop 2026"),
        ] {
            assert_eq!(find(wanted), Some(name), "{wanted}");
        }
        for nothing in ["Musik", "", "ab", "das Programm", "Paint", "Wort"] {
            assert_eq!(find(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn hears_names_in_titles() {
        for (title, wanted, is_there) in [
            ("#general - Discord", "Diskort", true),
            ("Entwurf.psd @ 50 % - Photoshop", "Foto Shop", true),
            ("Visual Studio Code", "Wischual", true),
            ("Der erste Schritt.docx - Word", "Schrift", false),
            ("Brief.docx - Word", "Wort", false),
            ("", "Discord", false),
            ("Discord", "", false),
        ] {
            assert_eq!(is_heard_in(title, wanted), is_there, "{title}: {wanted}");
        }
    }

    #[test]
    fn template_is_valid_and_empty() {
        assert!(AppList::parse(TEMPLATE).expect("parse").names().is_empty());
        let uncommented: String = TEMPLATE
            .lines()
            .skip(3)
            .map(|l| format!("{}\n", l.trim_start_matches("# ").trim_start_matches('#')))
            .collect();
        let list: AppList = toml::from_str(&uncommented).expect("examples parse");
        assert_eq!(list.names(), ["Musik", "Rechner"]);
    }

    #[test]
    fn only_absolute_programs_are_allowed() {
        let root = if cfg!(windows) { "C:/" } else { "/" };
        let list = AppList::parse(&format!(
            "[apps.Good]\npath = '{root}good.exe'\nargs = ['-x']\n\
             [apps.Relative]\npath = 'evil.exe'\n\
             [apps.Script]\npath = '{root}evil.CMD'\n"
        ))
        .expect("parse");
        assert_eq!(list.names(), ["Good"]);
        assert_eq!(list.find(" good ").expect("found").1.args, ["-x"]);
        assert!(list.find("Script").is_none());
        assert!(AppList::parse("[apps.X]\npath = '/x'\nshell = true").is_err());
    }
}

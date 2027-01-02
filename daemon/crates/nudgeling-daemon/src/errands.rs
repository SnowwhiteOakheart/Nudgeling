//! Small errands without a language model: starting programs, moving windows,
//! notes, things to remember and looking something up. German and English.
//!
//! What acts on the system goes through the same tools, limits and questions as
//! the calls of a model ([`VoiceTools`]).

use std::sync::{Arc, OnceLock};

use nudgeling_brain::memory::{MemoryQuery, MemoryStore};
use nudgeling_protocol::{Language, PromptLanguage};
use serde_json::{Value, json};

use crate::notepad::Notepad;
use crate::reflexes::{has, words};
use crate::settings::SharedSettings;
use crate::song_info::Library;
use crate::tools::VoiceTools;
use crate::voice_tools::{SHOW_TOOL, WATCH_TOOL};
use crate::watching::Until;
use crate::web_search;

/// Longer sentences ask for something else, unless they are to be kept.
const MOST_CHARS: usize = 90;
/// Names of programs, windows and things to look up are short.
const NAME_WORDS: usize = 6;
/// So many windows are named aloud.
const NAMED_WINDOWS: usize = 5;
/// So much it says about a memory.
const MOST_MEMORIES: usize = 3;
/// A window's title can be very long.
const TITLE_CHARS: usize = 50;
/// What its own memories begin with, in both languages.
const SAID: [&str; 2] = ["Der Nutzer hat gesagt: „", "The user said: “"];
/// Words in the titles of browsers.
#[rustfmt::skip]
const BROWSERS: &[&str] = &["firefox", "chrome", "edge", "opera", "brave", "vivaldi", "librewolf", "chromium"];

/// How a window should change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Bigger,
    Smaller,
    Maximum,
}

/// What the user wants done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Errand {
    /// `is_sure`: it cannot mean anything but a program.
    Launch {
        app: String,
        is_sure: bool,
    },
    Push {
        window: String,
        left: bool,
        distance: &'static str,
        pulls: bool,
    },
    Resize {
        window: String,
        size: Size,
    },
    /// Side by side; without names the two in front, or `all`.
    Arrange {
        windows: Vec<String>,
        all: bool,
    },
    Windows,
    /// `is_sure`: they said that it is a button or the like.
    Show {
        name: String,
        is_sure: bool,
    },
    Watch {
        window: String,
        until: Until,
    },
    StopWatching,
    Jot(String),
    ReadPad,
    Remember(String),
    /// `looks_up`: if it remembers nothing, the encyclopedia may know.
    Recall {
        about: String,
        looks_up: bool,
    },
    Forget(String),
    LookUp(String),
}

impl Errand {
    /// Whether the words say it so clearly that nothing else can be meant.
    pub(crate) const fn is_clear(&self) -> bool {
        !matches!(
            self,
            Self::Launch { is_sure: false, .. }
                | Self::Show { is_sure: false, .. }
                | Self::Watch { .. }
                | Self::Recall { .. }
                | Self::Forget(_)
                | Self::LookUp(_)
        )
    }
}

/// What came of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// To say to the user.
    Says(String),
    /// Others are watching.
    NotInPublic,
}

/// The user's words with the same words in small letters, both cut alike.
#[derive(Clone, Copy)]
struct Said<'a> {
    text: &'a str,
    lower: &'a str,
}

impl<'a> Said<'a> {
    fn trimmed(self) -> Self {
        const AROUND: &[char] = &[' ', ',', ':', ';', '-', '–'];
        let text = self.text.trim_start_matches(AROUND);
        let from = self.text.len() - text.len();
        let text = text.trim_end_matches(AROUND);
        Self {
            text,
            lower: &self.lower[from..from + text.len()],
        }
    }

    /// Without `start`, if whole words of it stand there.
    fn after(self, start: &str) -> Option<Self> {
        let rest = self.lower.strip_prefix(start)?;
        if rest.starts_with(char::is_alphanumeric) {
            return None;
        }
        let from = start.len();
        let rest = Self {
            text: &self.text[from..],
            lower: rest,
        };
        Some(rest.trimmed())
    }

    fn before(self, end: &str) -> Option<Self> {
        let rest = self.lower.strip_suffix(end)?;
        if rest.ends_with(char::is_alphanumeric) {
            return None;
        }
        let rest = Self {
            text: &self.text[..rest.len()],
            lower: rest,
        };
        Some(rest.trimmed())
    }

    fn after_any(self, starts: &[&str]) -> Option<Self> {
        starts.iter().find_map(|start| self.after(start))
    }

    fn before_any(self, ends: &[&str]) -> Option<Self> {
        ends.iter().find_map(|end| self.before(end))
    }

    /// Without any number of such words in front.
    fn without(mut self, starts: &[&str]) -> Self {
        while let Some(rest) = self.after_any(starts) {
            self = rest;
        }
        self
    }

    /// Without quotation marks around it.
    fn unquoted(self) -> Self {
        const QUOTES: &[char] = &['"', '„', '“', '”', '‚', '‘', '’', '\'', '»', '«'];
        let text = self.text.trim_start_matches(QUOTES);
        let from = self.text.len() - text.len();
        let text = text.trim_end_matches(QUOTES);
        Self {
            text,
            lower: &self.lower[from..from + text.len()],
        }
        .trimmed()
    }

    /// A name: a few words that say something.
    fn name(self) -> Option<String> {
        let count = self.lower.split_whitespace().count();
        (1..=NAME_WORDS)
            .contains(&count)
            .then(|| self.text.to_owned())
    }
}

#[rustfmt::skip]
const POLITE: &[&str] = &[
    "nudgeling", "hey", "bitte", "mal", "jetzt", "kannst du", "könntest du", "würdest du", "magst du",
    "du sollst", "ich möchte dass du", "please", "can you", "could you", "would you", "will you", "now",
];
#[rustfmt::skip]
const POLITE_ENDS: &[&str] = &["bitte", "please", "mal", "danke", "thanks", "for me", "jetzt", "now"];
#[rustfmt::skip]
const ARTICLES: &[&str] = &[
    "das programm", "die app", "die anwendung", "the program", "the app", "bitte", "mal", "mir", "uns",
    "den", "das", "die", "dem", "der", "ein", "eine", "einen", "mein", "meine", "meinen", "the", "a", "an",
    "my", "up", "me", "please",
];
/// Itself, the user, or nothing with a name.
#[rustfmt::skip]
const NO_THING: &[&str] = &[
    "dich", "dir", "mich", "mir", "uns", "sich", "yourself", "me", "you", "myself", "us", "tür", "augen",
    "mund", "door", "eyes", "mouth", "deine", "deinen", "dein", "your",
];

/// Such questions are about here and now, not about the world.
#[rustfmt::skip]
const NEAR: &[&str] = &[
    "ich", "du", "er", "sie", "es", "wir", "ihr", "das", "dies", "dieses", "dieser", "da", "hier", "los",
    "jetzt", "heute", "morgen", "gestern", "gerade", "passiert", "mein", "meine", "meinen", "dein", "deine",
    "deinen", "sein", "seine", "unser", "unsere", "mit", "mich", "dich", "neu", "neues", "falsch", "wichtig",
    "i", "you", "he", "she", "it", "we", "they", "this", "that", "here", "there", "now", "today", "up",
    "wrong", "new", "my", "your", "his", "her", "our", "me", "important", "happening", "going", "besser",
    "better", "denn", "so", "schon", "für", "schlimmer", "schöner", "wichtiger", "mehr", "worse", "more", "for",
    "yourself",
];

/// What `text` asks for.
pub(crate) fn hear(text: &str) -> Option<Errand> {
    let text = text.trim().trim_end_matches(['.', '!', ' ']);
    let is_question = text.ends_with('?');
    let text = text.trim_end_matches(['?', '!', ' ']);
    let lower = text.to_lowercase();
    // Lower case may take another number of bytes.
    if lower.len() != text.len()
        || (0..text.len()).any(|i| text.is_char_boundary(i) != lower.is_char_boundary(i))
    {
        return None;
    }
    let whole = Said {
        text,
        lower: &lower,
    }
    .trimmed();
    let said = whole.without(POLITE);
    let asked = said.lower.len() < whole.lower.len();
    if (!is_question || asked)
        && let Some(errand) = keeps(said)
    {
        return Some(errand);
    }
    if text.chars().count() > MOST_CHARS {
        return None;
    }
    let mut short = said;
    while let Some(rest) = short.before_any(POLITE_ENDS) {
        short = rest;
    }
    if let Some(errand) = watches(short) {
        return Some(errand);
    }
    let all = words(&lower);
    if !has(&all, &["nicht", "not", "don", "never", "nie"]) {
        let acts = pushes(short)
            .or_else(|| resizes(short))
            .or_else(|| arranges(short))
            .or_else(|| launches(short));
        // "Do you open files?" is a question.
        if let Some(errand) = acts.filter(|_| !is_question || asked) {
            return Some(errand);
        }
        if reads_pad(&all) {
            return Some(Errand::ReadPad);
        }
        let about_windows = has(&all, &["fenster", "windows", "programme", "programs"]);
        if about_windows
            && has(&all, &["welche", "which", "what"])
            && has(&all, &["offen", "geöffnet", "auf", "open"])
        {
            return Some(Errand::Windows);
        }
    }
    shows(short).or_else(|| asks(short))
}

/// Where something is in a window.
fn shows(said: Said<'_>) -> Option<Errand> {
    #[rustfmt::skip]
    const WHERE: &[&str] = &[
        "wo finde ich", "wo kann ich", "wo steht", "wo ist", "wo sind", "where do i find", "where can i find",
        "where can i", "where is", "where's", "where are",
    ];
    const SHOWS: &[&str] = &["zeige", "zeig", "show"];
    #[rustfmt::skip]
    const KNOBS: &[&str] = &[
        "knopf", "button", "schaltfläche", "menüpunkt", "menü", "menu", "reiter", "tab", "feld", "field", "link",
        "symbol", "icon", "schalter", "switch",
    ];
    #[rustfmt::skip]
    const LITTLE: &[&str] = &[
        "mir", "me", "hier", "here", "bitte", "mal", "denn", "der", "die", "das", "den", "dem", "the", "ein",
        "eine", "einen", "an", "a",
    ];
    const FOR: &[&str] = &[
        "zum", "zur", "für", "mit", "namens", "to", "for", "called", "named",
    ];
    let (rest, only_knobs) = match said.after_any(WHERE) {
        Some(rest) => (rest, false),
        None => {
            let rest = said.after_any(SHOWS)?.without(LITTLE);
            match rest.after_any(&["wo", "where"]) {
                Some(rest) => (
                    rest.before_any(&["ist", "sind", "steht", "is", "are"])?,
                    false,
                ),
                None => (rest, true),
            }
        }
    };
    let rest = rest.without(LITTLE);
    let knob = rest
        .after_any(KNOBS)
        .map(|rest| rest.without(FOR).without(LITTLE))
        .or_else(|| rest.before_any(KNOBS));
    let is_sure = knob.is_some();
    let rest = knob.unwrap_or(rest);
    let rest = rest.before_any(&["hier", "here", "denn"]).unwrap_or(rest);
    if !is_sure && (only_knobs || has(&words(rest.lower), NEAR)) {
        return None;
    }
    let name = rest.unquoted().name()?;
    Some(Errand::Show { name, is_sure })
}

/// What it should tell the user as soon as it is so.
fn watches(said: Said<'_>) -> Option<Errand> {
    #[rustfmt::skip]
    const STOPS: &[&str] = &[
        "hör auf aufzupassen", "pass nicht mehr auf", "du musst nicht mehr aufpassen",
        "du brauchst nicht mehr aufzupassen", "stop watching", "you can stop watching",
    ];
    #[rustfmt::skip]
    const TELLS: &[&str] = &[
        "sag mir bescheid", "sag bescheid", "sage mir bescheid", "sage bescheid", "gib mir bescheid",
        "gib bescheid", "melde dich", "meld dich", "sag es mir", "sag mir", "let me know", "tell me", "notify me",
    ];
    const WHEN: &[&str] = &["wenn", "sobald", "when", "as soon as", "once"];
    #[rustfmt::skip]
    const FINISHED: &[&str] = &[
        "fertig geladen ist", "fertig ist", "fertig sind", "abgeschlossen ist", "durch ist", "is finished",
        "has finished", "finishes", "is done", "are done", "is complete", "is ready",
    ];
    #[rustfmt::skip]
    const GONE: &[&str] = &[
        "nicht mehr da steht", "nicht mehr da ist", "nicht mehr zu sehen ist", "weg ist", "verschwunden ist",
        "verschwindet", "is gone", "disappears", "has disappeared",
    ];
    const APPEARS: &[&str] = &[
        "zu sehen ist",
        "da steht",
        "erscheint",
        "auftaucht",
        "appears",
        "shows up",
    ];
    /// They have no window of that name.
    #[rustfmt::skip]
    const WORK: &[&str] = &[
        "download", "der download", "installation", "die installation", "update", "das update", "export",
        "der export", "upload", "der upload", "kopieren", "das kopieren", "laden", "das laden", "rendern",
        "das rendern", "das video", "die datei", "das", "the download", "the installation", "the update",
        "the export", "the upload", "the copy", "copying", "rendering", "the file", "this", "that",
    ];
    #[rustfmt::skip]
    const LITTLE: &[&str] = &["das wort", "der text", "die meldung", "the word", "the text", "the message"];
    if STOPS.contains(&said.lower) {
        return Some(Errand::StopWatching);
    }
    let rest = said
        .after_any(TELLS)?
        .without(&["bitte", "mal", "please"])
        .after_any(WHEN)?;
    if let Some(what) = rest.before_any(FINISHED) {
        let window = if WORK.contains(&what.lower) {
            "focused".into()
        } else {
            window(what)?
        };
        return Some(Errand::Watch {
            window,
            until: Until::Finished,
        });
    }
    let named = |words: Said<'_>| words.without(LITTLE).unquoted().name();
    let until = if let Some(words) = rest.before_any(GONE) {
        Until::Gone(named(words)?)
    } else {
        let words = rest
            .before_any(APPEARS)
            .or_else(|| rest.after_any(&["da", "dort"])?.before("steht"))?;
        Until::Appears(named(words)?)
    };
    Some(Errand::Watch {
        window: "focused".into(),
        until,
    })
}

/// Something to write down or to remember, word for word.
fn keeps(said: Said<'_>) -> Option<Errand> {
    #[rustfmt::skip]
    const JOTS: &[&str] = &[
        "notiere", "notier", "notiz", "neue notiz", "schreib dir auf", "schreib mir auf", "schreib mal auf",
        "schreib bitte auf", "schreibe auf", "schreib auf", "note down", "note", "take a note", "make a note",
        "write down", "jot down", "new note",
    ];
    #[rustfmt::skip]
    const REMEMBERS: &[&str] = &[
        "merk dir", "merke dir", "merk es dir", "vergiss nicht", "behalte im kopf", "remember that",
        "keep in mind", "don't forget that", "remember",
    ];
    #[rustfmt::skip]
    const LITTLE: &[&str] = &["dir", "mir", "bitte", "mal", "auf dem notizblock", "auf den notizblock", "please"];
    let kept = |rest: Said<'_>| {
        let has_words = rest.lower.chars().any(char::is_alphanumeric);
        has_words.then(|| rest.text.to_owned())
    };
    if let Some(rest) = said.after_any(JOTS) {
        // "Note that ..." and "Notier das" name nothing to write.
        let rest = rest.without(LITTLE);
        let rest = rest.after_any(&["dass", "that"]).unwrap_or(rest);
        return (!matches!(rest.lower, "das" | "es" | "it" | "this"))
            .then(|| kept(rest))?
            .map(Errand::Jot);
    }
    let rest = said
        .after_any(REMEMBERS)?
        .without(&["bitte", "mal", "please"]);
    let rest = rest.after("that").unwrap_or(rest);
    // "Remember me", "Merk dir das".
    let is_something = rest.lower.split_whitespace().count() >= 2;
    is_something.then(|| kept(rest))?.map(Errand::Remember)
}

/// Which window is meant, as the tools want it.
fn window(said: Said<'_>) -> Option<String> {
    let said = said
        .without(ARTICLES)
        .without(&["dieses", "diese", "this", "that", "aktuelle", "current"]);
    if has(&words(said.lower), NO_THING) {
        return None;
    }
    if matches!(said.lower, "fenster" | "window" | "es" | "it" | "") {
        return Some("focused".into());
    }
    let ends = ["-fenster", "fenster", " window"];
    let bare = ends.iter().find_map(|end| said.lower.strip_suffix(end));
    let text = bare.map_or(said.text, |bare| &said.text[..bare.len()]);
    let starts = ["fenster von ", "window of "];
    let from = starts
        .iter()
        .find(|s| said.lower.starts_with(**s))
        .map_or(0, |s| s.len());
    let name = text.get(from..)?.trim();
    let count = name.split_whitespace().count();
    (1..=NAME_WORDS).contains(&count).then(|| name.to_owned())
}

/// How far a window goes: "ein bisschen nach links", "nach links, ganz weit".
fn measured(said: Said<'_>) -> (Said<'_>, Option<&'static str>) {
    #[rustfmt::skip]
    const LITTLE: &[&str] = &[
        "ein kleines stück", "ein bisschen", "ein stückchen", "ein stück", "ein wenig", "etwas",
        "a little bit", "a little", "a bit", "slightly",
    ];
    const FAR: &[&str] = &["ganz weit", "ganz", "weit", "far", "all the way"];
    if let Some(rest) = said.before_any(LITTLE) {
        return (rest, Some("small"));
    }
    said.before_any(FAR)
        .map_or((said, None), |rest| (rest, Some("large")))
}

fn pushes(said: Said<'_>) -> Option<Errand> {
    #[rustfmt::skip]
    const PUSHES: &[&str] = &["schiebe", "schieb", "rücke", "rück", "bewege", "beweg", "push", "move", "shove", "slide"];
    const PULLS: &[&str] = &["ziehe", "zieh", "pull", "drag"];
    const ENDS: &[&str] = &["schieben", "rücken", "bewegen"];
    #[rustfmt::skip]
    const SIDES: &[(&str, bool)] = &[
        ("nach links", true), ("nach rechts", false), ("to the left", true), ("to the right", false),
        ("left", true), ("right", false),
    ];
    let (rest, pulls) = said
        .after_any(PUSHES)
        .map(|rest| (rest, false))
        .or_else(|| Some((said.after_any(PULLS)?, true)))
        .or_else(|| Some((said.before_any(ENDS)?, false)))
        .or_else(|| Some((said.before("ziehen")?, true)))?;
    let (rest, after) = measured(rest);
    let (rest, left) = SIDES
        .iter()
        .find_map(|(side, left)| Some((rest.before(side)?, *left)))?;
    let (rest, before) = measured(rest);
    // "Move to the left" is meant for the figure.
    if rest.lower.is_empty() {
        return None;
    }
    let distance = after.or(before).unwrap_or("medium");
    Some(Errand::Push {
        window: window(rest)?,
        left,
        distance,
        pulls,
    })
}

fn resizes(said: Said<'_>) -> Option<Errand> {
    const MAKES: &[&str] = &["mache", "mach", "make"];
    #[rustfmt::skip]
    const SIZES: &[(&str, Size)] = &[
        ("so groß wie möglich", Size::Maximum), ("ganz groß", Size::Maximum), ("auf vollbild", Size::Maximum),
        ("as big as possible", Size::Maximum), ("full screen", Size::Maximum), ("fullscreen", Size::Maximum),
        ("ein bisschen größer", Size::Bigger), ("etwas größer", Size::Bigger), ("größer", Size::Bigger),
        ("ein bisschen kleiner", Size::Smaller), ("etwas kleiner", Size::Smaller), ("kleiner", Size::Smaller),
        ("a bit bigger", Size::Bigger), ("a little bigger", Size::Bigger), ("bigger", Size::Bigger),
        ("larger", Size::Bigger), ("a bit smaller", Size::Smaller), ("a little smaller", Size::Smaller),
        ("smaller", Size::Smaller),
    ];
    #[rustfmt::skip]
    const VERBS: &[(&str, Size)] = &[
        ("vergrößere", Size::Bigger), ("vergrößer", Size::Bigger), ("verkleinere", Size::Smaller),
        ("verkleiner", Size::Smaller), ("maximiere", Size::Maximum), ("maximier", Size::Maximum),
        ("enlarge", Size::Bigger), ("shrink", Size::Smaller), ("maximize", Size::Maximum),
        ("maximise", Size::Maximum),
    ];
    let made = said.after_any(MAKES).and_then(|rest| {
        let sized = |(name, size): &(&str, Size)| Some((rest.before(name)?, *size));
        SIZES.iter().find_map(sized)
    });
    let (rest, size) = made.or_else(|| {
        let sized = |(verb, size): &(&str, Size)| Some((said.after(verb)?, *size));
        VERBS.iter().find_map(sized)
    })?;
    Some(Errand::Resize {
        window: window(rest)?,
        size,
    })
}

/// Windows side by side: "Stell Word und den Browser nebeneinander".
fn arranges(said: Said<'_>) -> Option<Errand> {
    #[rustfmt::skip]
    const PUTS: &[&str] = &[
        "stelle", "stell", "schiebe", "schieb", "ordne", "lege", "leg", "packe", "pack", "mache", "mach",
        "put", "place", "arrange", "move", "push",
    ];
    const BESIDE: &[&str] = &["nebeneinander", "side by side", "next to each other"];
    const ENDS: &[&str] = &["stellen", "schieben", "anordnen", "legen"];
    #[rustfmt::skip]
    const BOTH: &[&str] = &[
        "fenster", "beiden fenster", "zwei fenster", "windows", "two windows", "both windows", "both", "beide",
    ];
    #[rustfmt::skip]
    const TIDIES: &[&str] = &[
        "räume", "räum", "ordne", "sortiere", "sortier", "tidy up", "tidy", "arrange", "clean up", "organize",
    ];
    const ALL: &[&str] = &[
        "fenster",
        "alle fenster",
        "windows",
        "all windows",
        "all my windows",
    ];
    const MINE: &[&str] = &["all the", "all of my"];
    if let Some(rest) = said.after_any(TIDIES) {
        let rest = rest.before_any(&["auf", "up"]).unwrap_or(rest);
        if ALL.contains(&rest.without(MINE).without(ARTICLES).lower) {
            return Some(Errand::Arrange {
                windows: Vec::new(),
                all: true,
            });
        }
    }
    let said = said.before_any(ENDS).unwrap_or(said);
    let rest = said.before_any(BESIDE)?;
    let rest = rest.after_any(PUTS).unwrap_or(rest);
    if BOTH.contains(&rest.without(ARTICLES).lower) {
        return Some(Errand::Arrange {
            windows: Vec::new(),
            all: false,
        });
    }
    let (at, and) =
        ([" und ", " and "].iter()).find_map(|and| Some((rest.lower.find(and)?, and)))?;
    let part = |from: usize, to: usize| {
        window(
            Said {
                text: &rest.text[from..to],
                lower: &rest.lower[from..to],
            }
            .trimmed(),
        )
    };
    let windows = vec![part(0, at)?, part(at + and.len(), rest.text.len())?];
    Some(Errand::Arrange {
        windows,
        all: false,
    })
}

fn launches(said: Said<'_>) -> Option<Errand> {
    let sure = said
        .after_any(&["öffne", "open", "launch"])
        .or_else(|| said.before("öffnen"));
    let is_sure = sure.is_some();
    let rest = sure.or_else(|| {
        said.after_any(&["starte", "start"])
            .or_else(|| said.before_any(&["starten", "aufmachen"]))
            .or_else(|| said.after_any(&["mache", "mach"])?.before("auf"))
    })?;
    let rest = rest.without(ARTICLES);
    if has(&words(rest.lower), NO_THING) {
        return None;
    }
    let app = rest.name()?;
    Some(Errand::Launch { app, is_sure })
}

fn reads_pad(all: &[&str]) -> bool {
    #[rustfmt::skip]
    const PADS: &[&str] = &["blatt", "notizblock", "zettel", "notiz", "notizen", "notepad", "sheet", "note", "notes"];
    has(all, PADS)
        && (has(all, &["vor", "vorlesen"]) && has(all, &["lies", "lese", "vorlesen", "liest"])
            || has(all, &["read"]))
}

/// What it knows, or an encyclopedia does.
fn asks(said: Said<'_>) -> Option<Errand> {
    #[rustfmt::skip]
    const RECALLS: &[(&str, &str, bool)] = &[
        ("was habe ich dir über", "gesagt", false), ("was hab ich dir über", "gesagt", false),
        ("was habe ich dir über", "erzählt", false), ("was hab ich dir über", "erzählt", false),
        ("was habe ich über", "gesagt", false), ("was hast du dir über", "gemerkt", false),
        ("was hast du dir zu", "gemerkt", false), ("erinnerst du dich an", "", false),
        ("was weißt du über", "", true), ("was weißt du von", "", true),
        ("what did i tell you about", "", false), ("what did i say about", "", false),
        ("do you remember", "", false), ("what do you remember about", "", false),
        ("what do you know about", "", true),
    ];
    #[rustfmt::skip]
    const FORGETS: &[(&str, &str)] = &[
        ("vergiss alles über", ""), ("vergiss was du über", "weißt"), ("vergiss was ich über", "gesagt habe"),
        ("vergiss was ich dir über", "gesagt habe"), ("vergiss das mit", ""), ("vergiss, dass", ""),
        ("vergiss dass", ""), ("forget everything about", ""), ("forget what i said about", ""),
        ("forget what i told you about", ""), ("forget about", ""), ("forget that", ""),
    ];
    #[rustfmt::skip]
    const LOOKS_UP: &[(&str, &str)] = &[
        ("was ist", ""), ("was sind", ""), ("was war", ""), ("was waren", ""), ("wer ist", ""), ("wer war", ""),
        ("wer sind", ""), ("wer waren", ""), ("was bedeutet", ""), ("was heißt", ""),
        ("was versteht man unter", ""), ("erzähl mir was über", ""), ("erzähl mir etwas über", ""),
        ("erkläre mir", ""), ("erklär mir", ""), ("schlag", "nach"), ("schlage", "nach"),
        ("what is", ""), ("what's", ""), ("what are", ""), ("what was", ""), ("what were", ""), ("who is", ""),
        ("who's", ""), ("who was", ""), ("who are", ""), ("who were", ""), ("what does", "mean"),
        ("tell me something about", ""), ("tell me about", ""), ("explain", ""), ("look up", ""),
    ];
    const ARTICLES: &[&str] = &[
        "einen", "einem", "einer", "eine", "ein", "der", "die", "den", "dem", "the", "an", "a",
    ];
    let between = |start: &str, end: &str| {
        let rest = said.after(start)?;
        let rest = if end.is_empty() {
            rest
        } else {
            rest.before(end)?
        };
        // "Was ist das" has no name in it, "was ist das Internet" does.
        let bare = rest
            .after_any(ARTICLES)
            .or_else(|| rest.after("das"))
            .unwrap_or(rest);
        let name = bare.name()?;
        (!has(&words(bare.lower), NEAR)).then_some(name)
    };
    for (start, end, looks_up) in RECALLS {
        if let Some(about) = between(start, end) {
            return Some(Errand::Recall {
                about,
                looks_up: *looks_up,
            });
        }
    }
    if let Some(about) = FORGETS.iter().find_map(|(start, end)| between(start, end)) {
        return Some(Errand::Forget(about));
    }
    LOOKS_UP
        .iter()
        .find_map(|(start, end)| between(start, end))
        .map(Errand::LookUp)
}

/// Does the errands. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub(crate) struct Errands {
    /// Come later than the rest.
    tools: Arc<OnceLock<Arc<dyn VoiceTools>>>,
    pub(crate) notepad: Option<Notepad>,
    pub(crate) memory: Option<Arc<dyn MemoryStore>>,
    pub(crate) library: Library,
}

/// A title that can be said aloud.
fn short_title(title: &str) -> String {
    let title = title.trim();
    if title.chars().count() <= TITLE_CHARS {
        return title.to_owned();
    }
    let cut: String = title.chars().take(TITLE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

impl Errands {
    /// It acts with these from now on.
    pub(crate) fn gets_tools(&self, tools: Arc<dyn VoiceTools>) {
        // The first ones stay: there is only one set of them.
        let _ = self.tools.set(tools);
    }

    async fn call(&self, name: &str, args: Value) -> Option<String> {
        Some(self.tools.get()?.call(name, &args).await)
    }

    /// Does `errand`. `None`: it cannot, or the user meant something else.
    pub(crate) async fn run(
        &self,
        errand: Errand,
        language: PromptLanguage,
        settings: &SharedSettings,
    ) -> Option<Outcome> {
        let says = |german: String, english: String| {
            Some(Outcome::Says(match language {
                PromptLanguage::De => german,
                PromptLanguage::En => english,
            }))
        };
        let result = match errand {
            Errand::Launch { app, is_sure } => {
                let result = self.call("launch_app", json!({"app": app})).await?;
                if let Some(name) = result.strip_prefix("started ") {
                    return says(
                        format!("{name} kommt sofort!"),
                        format!("{name} is coming up!"),
                    );
                }
                if result.contains("no program of that name") {
                    return is_sure.then(|| {
                        says(
                            format!("Ein Programm namens {app} finde ich im Startmenü nicht."),
                            format!("I cannot find a program called {app} in the start menu."),
                        )
                    })?;
                }
                result
            }
            Errand::Push {
                window,
                left,
                distance,
                pulls,
            } => {
                let args = json!({
                    "target": self.window(&window).await,
                    "direction": if left { "left" } else { "right" },
                    "distance": distance,
                    "style": if pulls { "pull" } else { "push" },
                });
                let result = self.call("move_window", args).await?;
                if result.starts_with("started") {
                    return says("Mach ich! Hau ruck!".into(), "On it! Heave-ho!".into());
                }
                if result.contains("is maximized") {
                    return says(
                        "Das Fenster ist maximiert, so kann ich es nicht schieben.".into(),
                        "That window is maximized, I cannot push it like that.".into(),
                    );
                }
                if result.contains("no visible window") {
                    return says(
                        format!("Ich sehe kein Fenster, das {window} heißt."),
                        format!("I see no window called {window}."),
                    );
                }
                result
            }
            Errand::Resize { window, size } => {
                let size = match size {
                    Size::Bigger => "bigger",
                    Size::Smaller => "smaller",
                    Size::Maximum => "maximum",
                };
                let args = json!({"target": self.window(&window).await, "size": size});
                let result = self.call("resize_window", args).await?;
                if result.starts_with("started") || result.starts_with("done") {
                    return says("Schon dabei!".into(), "On it!".into());
                }
                // "Mach die Schrift größer" is about something else.
                if result.contains("no visible window") {
                    return None;
                }
                result
            }
            Errand::Arrange { windows, all } => {
                let mut named = Vec::new();
                for window in &windows {
                    named.push(self.window(window).await);
                }
                let args = json!({"windows": named, "all": all});
                let result = self.call("arrange_windows", args).await?;
                if result.starts_with("started") {
                    return says(
                        "Ich schiebe sie zurecht!".into(),
                        "I'll push them into place!".into(),
                    );
                }
                if result.contains("already") {
                    return says(
                        "Die stehen doch schon nebeneinander.".into(),
                        "They stand side by side already.".into(),
                    );
                }
                if result.contains("only one window") {
                    return says(
                        "Hier ist nur ein Fenster.".into(),
                        "There is only one window here.".into(),
                    );
                }
                // "Stell Tisch und Stuhl nebeneinander" is about something else.
                if result.contains("no visible window") {
                    return None;
                }
                result
            }
            Errand::Windows => {
                let result = self.call("list_windows", json!({})).await?;
                let titles: Vec<String> = result
                    .lines()
                    .filter_map(|line| line.strip_prefix("- "))
                    .map(|line| short_title(line.trim_end_matches(" (active)")))
                    .collect();
                if !titles.is_empty() {
                    let named = titles
                        .iter()
                        .take(NAMED_WINDOWS)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ");
                    let more = titles.len().saturating_sub(NAMED_WINDOWS);
                    return if more == 0 {
                        says(
                            format!("Offen sind: {named}."),
                            format!("Open are: {named}."),
                        )
                    } else {
                        says(
                            format!("Offen sind: {named} und noch {more} mehr."),
                            format!("Open are: {named} and {more} more."),
                        )
                    };
                }
                if result.starts_with("no visible") {
                    return says(
                        "Gerade ist kein Fenster offen.".into(),
                        "No window is open right now.".into(),
                    );
                }
                result
            }
            Errand::Show { name, is_sure } => {
                let args = json!({"name": name, "strict": !is_sure});
                let result = self.call(SHOW_TOOL, args).await?;
                if result.starts_with("started") {
                    return if result.contains("greyed out") {
                        says(
                            "Da ist es, aber gerade ist es ausgegraut.".into(),
                            "There it is, but it is greyed out right now.".into(),
                        )
                    } else {
                        says("Da ist es, schau!".into(), "There it is, look!".into())
                    };
                }
                if !is_sure {
                    // Maybe it was about something else in the world.
                    return None;
                }
                if result.contains("nothing visible") {
                    return says(
                        format!(
                            "{name} sehe ich in dem Fenster nicht. Vielleicht steckt es in einem Menü."
                        ),
                        format!("I do not see {name} in that window. It may be inside a menu."),
                    );
                }
                return Some(Outcome::Says(cannot_look(&result, language)));
            }
            Errand::Watch { window, until } => {
                let (kind, text) = match &until {
                    Until::Finished => ("finished", ""),
                    Until::Gone(words) => ("gone", words.as_str()),
                    Until::Appears(words) => ("appears", words.as_str()),
                };
                let is_named = window != "focused";
                let args = json!({
                    "until": kind,
                    "text": text,
                    "window": self.window(&window).await,
                });
                let result = self.call(WATCH_TOOL, args).await?;
                if result.starts_with("started") {
                    return says(
                        "Mach ich, ich behalte das Fenster im Auge.".into(),
                        "Will do, I am keeping an eye on that window.".into(),
                    );
                }
                // "Sag Bescheid, wenn das Essen fertig ist".
                if result.contains("no visible window") && is_named {
                    return None;
                }
                let line = if result.contains("no progress bar") {
                    (
                        "In dem Fenster sehe ich keinen Fortschrittsbalken. Sag mir lieber, welches \
                         Wort am Ende da steht.",
                        "I see no progress bar in that window. Better tell me which word will be \
                         there in the end.",
                    )
                } else if result.contains("are not in that window") {
                    (
                        "Das sehe ich in dem Fenster gar nicht.",
                        "I do not see that in the window at all.",
                    )
                } else if result.contains("in that window already") {
                    ("Das steht doch schon da!", "That is there already!")
                } else if result.contains("enough windows") {
                    (
                        "Ich passe schon auf drei Fenster auf, mehr schaffe ich nicht.",
                        "I am watching three windows already, that is all I can do.",
                    )
                } else {
                    return Some(Outcome::Says(cannot_look(&result, language)));
                };
                return says(line.0.into(), line.1.into());
            }
            Errand::StopWatching => {
                let result = self.call(WATCH_TOOL, json!({"until": "stop"})).await?;
                return if result.starts_with("done") {
                    says(
                        "Gut, ich passe nicht mehr auf.".into(),
                        "Fine, I stopped watching.".into(),
                    )
                } else {
                    says(
                        "Ich passe gerade auf kein Fenster auf.".into(),
                        "I am not watching any window.".into(),
                    )
                };
            }
            Errand::ReadPad => {
                let result = self.call("read_notepad", json!({})).await?;
                if result.starts_with("started") {
                    return says("Gern, hör zu!".into(), "Sure, listen!".into());
                }
                if result.contains("empty") {
                    return says(
                        "Auf dem Blatt steht noch nichts.".into(),
                        "There is nothing on the sheet yet.".into(),
                    );
                }
                result
            }
            Errand::Jot(text) => {
                let title = language.pick("Notizen", "Notes");
                return if self.notepad.as_ref()?.jot(title, &text) {
                    says(
                        "Steht auf dem Notizblock.".into(),
                        "It is on the notepad.".into(),
                    )
                } else {
                    says(
                        "Der Notizblock ist voll. Wirf erst ein Blatt weg.".into(),
                        "The notepad is full. Throw a sheet away first.".into(),
                    )
                };
            }
            Errand::Remember(what) => {
                let fact = match language {
                    PromptLanguage::De => format!("{}{what}“", SAID[0]),
                    PromptLanguage::En => format!("{}{what}”", SAID[1]),
                };
                let args = json!({"fact": fact, "kind": "fact", "importance": 0.8});
                let result = self.call("remember", args).await?;
                if result.starts_with("stored") {
                    return says(
                        "Hab ich mir gemerkt!".into(),
                        "I will remember that!".into(),
                    );
                }
                result
            }
            Errand::Recall { about, looks_up } => {
                let known = self.remembers(&about).await;
                if !known.is_empty() {
                    let known = known.join(" ");
                    return says(
                        format!("Das weiß ich noch: {known}"),
                        format!("This is what I remember: {known}"),
                    );
                }
                if looks_up {
                    return self.looks_up(&about, language, settings).await;
                }
                return says(
                    format!("Über {about} habe ich mir nichts gemerkt."),
                    format!("I do not remember anything about {about}."),
                );
            }
            Errand::Forget(about) => {
                let result = self.call("forget", json!({"about": about})).await?;
                if result.starts_with("forgotten") {
                    return says("Schon vergessen.".into(), "Already forgotten.".into());
                }
                if result.contains("you remember nothing") {
                    return says(
                        "Darüber weiß ich gar nichts.".into(),
                        "I know nothing about that anyway.".into(),
                    );
                }
                if result.contains("said no") {
                    return says(
                        "Gut, dann behalte ich es.".into(),
                        "Fine, I will keep it then.".into(),
                    );
                }
                result
            }
            Errand::LookUp(what) => return self.looks_up(&what, language, settings).await,
        };
        if result.contains("others are watching") {
            return Some(Outcome::NotInPublic);
        }
        tracing::info!("an errand was not done");
        if result.contains("enough") {
            return says(
                "Puh, ich brauche kurz eine Pause. Gleich wieder!".into(),
                "Phew, I need a short break. Back in a moment!".into(),
            );
        }
        says(
            "Das hat gerade nicht geklappt.".into(),
            "That did not work just now.".into(),
        )
    }

    /// "Browser" stands in no title.
    async fn window(&self, name: &str) -> String {
        if name.to_lowercase() != "browser" {
            return name.to_owned();
        }
        let open = self
            .call("list_windows", json!({}))
            .await
            .unwrap_or_default();
        let found = open.lines().find_map(|line| {
            let line = line.to_lowercase();
            BROWSERS.iter().find(|browser| line.contains(**browser))
        });
        found.map_or_else(|| name.to_owned(), |browser| (*browser).to_owned())
    }

    /// Memories in which a word of `about` really stands.
    async fn remembers(&self, about: &str) -> Vec<String> {
        let Some(memory) = self.memory.clone() else {
            return Vec::new();
        };
        let query = MemoryQuery {
            text: Some(about.to_owned()),
            limit: 8,
            ..MemoryQuery::default()
        };
        let found = tokio::task::spawn_blocking(move || memory.recall(&query)).await;
        let found = match found {
            Ok(Ok(found)) => found,
            Ok(Err(err)) => {
                tracing::warn!("the memory cannot be searched: {err}");
                return Vec::new();
            }
            Err(_) => return Vec::new(),
        };
        let lower = about.to_lowercase();
        let wanted: Vec<&str> = words(&lower)
            .into_iter()
            .filter(|w| w.chars().count() >= 3)
            .collect();
        let fits = |content: &str| {
            let content = content.to_lowercase();
            wanted.iter().any(|word| content.contains(word))
        };
        found
            .into_iter()
            .filter(|memory| fits(&memory.content))
            .take(MOST_MEMORIES)
            .map(|memory| told(&memory.content))
            .collect()
    }

    async fn looks_up(
        &self,
        what: &str,
        language: PromptLanguage,
        settings: &SharedSettings,
    ) -> Option<Outcome> {
        let said = |german: &str, english: &str| {
            Some(Outcome::Says(language.pick(german, english).to_owned()))
        };
        if !settings.get().looks_up {
            return said(
                "Dafür müsste ich nachschlagen, aber das ist in den Einstellungen ausgeschaltet.",
                "I would have to look that up, but that is switched off in the settings.",
            );
        }
        let what = web_search::question(what)?;
        let spoken = match language {
            PromptLanguage::De => Language::De,
            PromptLanguage::En => Language::En,
        };
        match self.library.explain(&what, spoken).await {
            Ok(text) => {
                let text = text?;
                Some(Outcome::Says(match language {
                    PromptLanguage::De => format!("Laut Wikipedia: {text}"),
                    PromptLanguage::En => format!("Wikipedia says: {text}"),
                }))
            }
            Err(err) => {
                tracing::warn!("nothing looked up: {err}");
                said(
                    "Ich komme gerade nicht an mein Lexikon.",
                    "I cannot reach my encyclopedia right now.",
                )
            }
        }
    }
}

/// Why it does not know what is inside a window.
fn cannot_look(result: &str, language: PromptLanguage) -> String {
    let (german, english) = if result.contains("does not want you to read") {
        (
            "Dafür müsste ich lesen dürfen, was in Fenstern steht. Das ist in den Einstellungen \
             ausgeschaltet.",
            "For that I would have to read what windows show. That is switched off in the settings.",
        )
    } else {
        (
            "Dieses Fenster verrät mir leider nicht, was darin steht.",
            "That window does not tell me what is in it, sorry.",
        )
    };
    language.pick(german, english).to_owned()
}

/// A memory as it can be said to the user.
fn told(content: &str) -> String {
    let quote = SAID.iter().find_map(|start| content.strip_prefix(start));
    match quote {
        Some(quote) => format!("„{}“.", quote.trim_end_matches(['“', '”'])),
        None => content.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use nudgeling_brain::llm::ToolSpec;
    use nudgeling_brain::memory::{MemoryKind, NewMemory, SqliteMemoryStore};

    use crate::ipc::StageHub;
    use crate::settings::Settings;

    fn launch(app: &str, is_sure: bool) -> Option<Errand> {
        Some(Errand::Launch {
            app: app.into(),
            is_sure,
        })
    }

    fn push(window: &str, left: bool, distance: &'static str, pulls: bool) -> Option<Errand> {
        Some(Errand::Push {
            window: window.into(),
            left,
            distance,
            pulls,
        })
    }

    #[test]
    fn hears_programs() {
        for (text, wanted) in [
            ("Öffne Spotify", launch("Spotify", true)),
            (
                "Kannst du bitte mal Firefox öffnen?",
                launch("Firefox", true),
            ),
            (
                "Hey Nudgeling, starte Visual Studio Code!",
                launch("Visual Studio Code", false),
            ),
            ("Mach den Rechner auf", launch("Rechner", false)),
            ("Open the calculator please", launch("calculator", true)),
            ("Öffne deine Augen", None),
            ("Öffne nicht Spotify", None),
            ("Mach auf", None),
            ("Mach die Tür auf", None),
        ] {
            assert_eq!(hear(text), wanted, "{text}");
        }
    }

    #[test]
    fn hears_windows() {
        for (text, wanted) in [
            (
                "Schieb den Browser nach links",
                push("Browser", true, "medium", false),
            ),
            (
                "Schieb das Fenster ein bisschen nach rechts",
                push("focused", false, "small", false),
            ),
            (
                "Kannst du Discord ganz weit nach links schieben?",
                push("Discord", true, "large", false),
            ),
            (
                "Zieh das Editor-Fenster nach rechts!",
                push("Editor", false, "medium", true),
            ),
            (
                "Push the window to the left",
                push("focused", true, "medium", false),
            ),
            (
                "Move the browser right a little",
                push("browser", false, "small", false),
            ),
            ("Beweg dich nach links", None),
            ("Move to the left", None),
            ("Zieh nach links", None),
            ("Geh nach links", None),
            ("Welche Fenster sind offen?", Some(Errand::Windows)),
            ("Which windows are open?", Some(Errand::Windows)),
        ] {
            assert_eq!(hear(text), wanted, "{text}");
        }
        for (text, window, size) in [
            ("Mach das Fenster größer", "focused", Size::Bigger),
            ("Mach Firefox so groß wie möglich", "Firefox", Size::Maximum),
            ("Verkleinere den Editor", "Editor", Size::Smaller),
            ("Make this window a bit smaller", "focused", Size::Smaller),
            ("Maximize the browser", "browser", Size::Maximum),
        ] {
            let window = window.into();
            assert_eq!(hear(text), Some(Errand::Resize { window, size }), "{text}");
        }
        assert_eq!(hear("Mach dich größer"), None);
        for (text, windows, all) in [
            ("Stell die Fenster nebeneinander", vec![], false),
            (
                "Kannst du die beiden Fenster nebeneinander stellen?",
                vec![],
                false,
            ),
            (
                "Stell Word und den Browser nebeneinander",
                vec!["Word", "Browser"],
                false,
            ),
            (
                "Put the editor and Firefox side by side",
                vec!["editor", "Firefox"],
                false,
            ),
            ("Put the windows side by side, please", vec![], false),
            ("Räum bitte die Fenster auf", vec![], true),
            ("Räum meine Fenster auf", vec![], true),
            ("Tidy up my windows", vec![], true),
        ] {
            let windows = windows.into_iter().map(String::from).collect();
            assert_eq!(hear(text), Some(Errand::Arrange { windows, all }), "{text}");
        }
        for text in [
            "Räum dein Zimmer auf",
            "Räum auf",
            "Setzt euch nebeneinander",
        ] {
            assert_eq!(hear(text), None, "{text}");
        }
    }

    #[test]
    fn hears_what_to_keep() {
        let jot = |t: &str| Some(Errand::Jot(t.into()));
        let remember = |t: &str| Some(Errand::Remember(t.into()));
        for (text, wanted) in [
            (
                "Notier: Milch und Brot kaufen",
                jot("Milch und Brot kaufen"),
            ),
            ("Notiere dir bitte, dass Anna anruft.", jot("Anna anruft")),
            ("Schreib auf: Passwort ändern!", jot("Passwort ändern")),
            ("Write down call Mum", jot("call Mum")),
            ("Notier das", None),
            (
                "Merk dir, dass ich am Dienstag Zahnarzt habe",
                remember("dass ich am Dienstag Zahnarzt habe"),
            ),
            (
                "Remember that my key is under the mat",
                remember("my key is under the mat"),
            ),
            ("Merk dir das", None),
            ("Remember me", None),
            ("Lies mir das Blatt vor", Some(Errand::ReadPad)),
            ("Kannst du mir die Notizen vorlesen?", Some(Errand::ReadPad)),
            ("Read me the notepad", Some(Errand::ReadPad)),
            ("Schreib mir ein Gedicht", None),
        ] {
            assert_eq!(hear(text), wanted, "{text}");
        }
    }

    #[test]
    fn hears_what_to_show() {
        let show = |name: &str, is_sure| {
            Some(Errand::Show {
                name: name.into(),
                is_sure,
            })
        };
        for (text, wanted) in [
            ("Wo ist Speichern?", show("Speichern", false)),
            ("Wo ist der Knopf zum Speichern?", show("Speichern", true)),
            (
                "Wo finde ich hier die Einstellungen?",
                show("Einstellungen", false),
            ),
            ("Zeig mir den Knopf „Senden“", show("Senden", true)),
            ("Zeig mir bitte, wo Drucken ist", show("Drucken", false)),
            ("Where is the save button?", show("save", true)),
            ("Can you show me the Export menu?", show("Export", true)),
            ("Wo ist mein Handy?", None),
            ("Wo bist du?", None),
            ("Wo ist der Knopf?", None),
            ("Zeig mir einen Tanz", None),
            ("Zeig dich", None),
            ("Show me your moves", None),
        ] {
            assert_eq!(hear(text), wanted, "{text}");
        }
    }

    #[test]
    fn hears_what_to_watch() {
        let watch = |window: &str, until| {
            Some(Errand::Watch {
                window: window.into(),
                until,
            })
        };
        let appears = |words: &str| Until::Appears(words.into());
        for (text, wanted) in [
            (
                "Sag Bescheid, wenn der Download fertig ist",
                watch("focused", Until::Finished),
            ),
            (
                "Sag mir Bescheid, sobald es fertig ist!",
                watch("focused", Until::Finished),
            ),
            (
                "Sag mir Bescheid, wenn Blender fertig ist",
                watch("Blender", Until::Finished),
            ),
            (
                "Sag Bescheid, wenn „Bitte warten“ verschwindet",
                watch("focused", Until::Gone("Bitte warten".into())),
            ),
            (
                "Sag mir, wenn da Fertig steht",
                watch("focused", appears("Fertig")),
            ),
            (
                "Let me know when it is done",
                watch("focused", Until::Finished),
            ),
            (
                "Tell me when Ready appears",
                watch("focused", appears("Ready")),
            ),
            ("Pass nicht mehr auf", Some(Errand::StopWatching)),
            ("Sag mir Bescheid, wenn es regnet", None),
            ("Sag mir, wie es dir geht", None),
        ] {
            assert_eq!(hear(text), wanted, "{text}");
        }
    }

    #[test]
    fn hears_questions() {
        let up = |t: &str| Some(Errand::LookUp(t.into()));
        let recall = |about: &str, looks_up| {
            Some(Errand::Recall {
                about: about.into(),
                looks_up,
            })
        };
        for (text, wanted) in [
            ("Was ist ein Axolotl?", up("Axolotl")),
            ("Wer war Marie Curie?", up("Marie Curie")),
            ("What is the Eiffel Tower?", up("Eiffel Tower")),
            ("Erzähl mir was über Pinguine", up("Pinguine")),
            ("Was ist los?", None),
            ("Was ist das?", None),
            ("Was ist mein Lieblingsessen?", None),
            ("Wer ist da?", None),
            ("What are you doing?", None),
            ("Was ist schon dabei?", None),
            ("Was ist das für ein Lied?", None),
            ("Was ist schlimmer, Regen oder Schnee?", None),
            ("Tell me about yourself", None),
            (
                "Was habe ich dir über den Zahnarzt gesagt?",
                recall("Zahnarzt", false),
            ),
            ("Was weißt du über Pinguine?", recall("Pinguine", true)),
            ("Was weißt du über mich?", None),
            (
                "Vergiss das mit dem Zahnarzt",
                Some(Errand::Forget("Zahnarzt".into())),
            ),
            ("Vergiss es", None),
            ("Ich gehe jetzt schlafen", None),
            ("İstanbul", None),
            ("", None),
        ] {
            assert_eq!(hear(text), wanted, "{text}");
        }
    }

    /// Answers every call with the same words and notes it.
    #[derive(Debug)]
    struct Played(&'static str, std::sync::Mutex<Vec<(String, Value)>>);

    #[async_trait]
    impl VoiceTools for Played {
        fn specs(&self) -> Vec<ToolSpec> {
            Vec::new()
        }
        async fn call(&self, name: &str, args: &Value) -> String {
            let mut calls = self.1.lock().expect("lock");
            calls.push((name.to_owned(), args.clone()));
            if name == "list_windows" {
                return "- Notes (active)\n- News - Mozilla Firefox".into();
            }
            self.0.to_owned()
        }
    }

    async fn run(text: &str, result: &'static str) -> (Option<Outcome>, Vec<(String, Value)>) {
        let errands = Errands::default();
        let tools = Arc::new(Played(result, std::sync::Mutex::default()));
        errands.gets_tools(Arc::clone(&tools) as Arc<dyn VoiceTools>);
        let errand = hear(text).expect("an errand");
        let settings = SharedSettings::default();
        let outcome = errands.run(errand, PromptLanguage::De, &settings).await;
        let calls = tools.1.lock().expect("lock").clone();
        (outcome, calls)
    }

    fn line(outcome: Option<Outcome>) -> String {
        match outcome {
            Some(Outcome::Says(line)) => line,
            other => panic!("no line: {other:?}"),
        }
    }

    #[tokio::test]
    async fn acts_through_the_tools() {
        let (outcome, calls) = run("Öffne Spotify", "started Spotify").await;
        assert_eq!(line(outcome), "Spotify kommt sofort!");
        assert_eq!(
            calls,
            [("launch_app".to_owned(), json!({"app": "Spotify"}))]
        );
        let missing = "error: no program of that name is installed; tell the user";
        assert!(line(run("Öffne Quatsch", missing).await.0).contains("Quatsch"));
        assert_eq!(run("Starte durch", missing).await.0, None);
        let (outcome, calls) = run("Schieb den Browser nach links", "started: you walk").await;
        assert!(!line(outcome).is_empty());
        assert_eq!(calls.last().expect("a call").1["target"], "firefox");
        let watched = "not done: others are watching the screen right now";
        assert_eq!(
            run("Merk dir: der Schlüssel klemmt", watched).await.0,
            Some(Outcome::NotInPublic)
        );
        assert!(line(run("Welche Fenster sind offen?", "").await.0).contains("Notes, News"));
        let nothing = "not done: nothing visible in that window is called that";
        assert_eq!(run("Wo ist Berlin?", nothing).await.0, None);
        assert!(line(run("Wo ist der Knopf Senden?", nothing).await.0).contains("Senden"));
        let (outcome, calls) = run("Wo ist Speichern?", "started: you found it").await;
        assert!(!line(outcome).is_empty());
        assert_eq!(calls[0].1, json!({"name": "Speichern", "strict": true}));
        let no_window = "error: no visible window matches 'Essen'";
        let food = "Sag Bescheid, wenn das Essen fertig ist";
        assert_eq!(run(food, no_window).await.0, None);
        let no_bar = "not done: that window shows no progress bar";
        let said = run("Sag Bescheid, wenn es fertig ist", no_bar).await.0;
        assert!(line(said).contains("Fortschrittsbalken"));
        // Without tools nothing is claimed.
        let errand = hear("Öffne Spotify").expect("an errand");
        let settings = SharedSettings::default();
        assert_eq!(
            Errands::default()
                .run(errand, PromptLanguage::De, &settings)
                .await,
            None
        );
    }

    #[tokio::test]
    async fn remembers_and_jots() {
        let memory = SqliteMemoryStore::open_in_memory().expect("open");
        let content = format!("{}dass ich am Dienstag Zahnarzt habe“", SAID[0]);
        memory
            .remember(&NewMemory {
                kind: MemoryKind::Fact,
                content,
                importance: 0.8,
                tags: vec![],
            })
            .expect("remember");
        let errands = Errands {
            memory: Some(Arc::new(memory)),
            notepad: Some(Notepad::load(StageHub::new(), None)),
            ..Errands::default()
        };
        let settings = SharedSettings::new(Settings {
            looks_up: false,
            ..Settings::default()
        });
        let ask = async |text: &str| {
            let errand = hear(text).expect("an errand");
            line(errands.run(errand, PromptLanguage::De, &settings).await)
        };
        let said = ask("Was habe ich dir über den Zahnarzt gesagt?").await;
        assert!(
            said.contains("„dass ich am Dienstag Zahnarzt habe“"),
            "{said}"
        );
        assert!(
            ask("Was habe ich dir über Bruno erzählt?")
                .await
                .contains("nichts gemerkt")
        );
        assert!(ask("Was ist ein Axolotl?").await.contains("Einstellungen"));
        assert!(ask("Notier: Milch").await.contains("Notizblock"));
        ask("Notier: Brot").await;
        let pad = errands.notepad.as_ref().expect("a notepad");
        let id = pad.top().expect("a sheet");
        assert_eq!(
            pad.read(id, None).expect("words").pieces.join(" "),
            "Notizen Milch Brot"
        );
    }
}

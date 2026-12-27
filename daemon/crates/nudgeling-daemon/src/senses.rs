//! What it notices of the user's work: roughly what kind of window is in use,
//! and that somebody types.
//!
//! For its remarks a title becomes a [`Scene`] or nothing. Titles themselves
//! are only stored and given to the language model if the user agreed
//! ([`Usage`]). Typing is only a counter that rises (which key it was, nobody
//! here can know). Nothing of it is ever logged.

use nudgeling_brain::companion::lines::Topic;

const MINUTE_MS: i64 = 60_000;
/// The user types if the last key press is not older.
const TYPES_MS: i64 = 4000;
/// A longer pause starts a new stretch of typing.
const PAUSE_MS: i64 = 45_000;
/// It says something about a stretch as long as this.
const LONG_MS: i64 = 12 * MINUTE_MS;
/// ... but not more often.
const AGAIN_MS: i64 = 90 * MINUTE_MS;
/// It looks at something this long before it says anything.
const SETTLED_MS: i64 = MINUTE_MS;
/// Time between two remarks about windows.
const REMARKS_MS: i64 = 45 * MINUTE_MS;

/// What the user is busy with, roughly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    /// A film or videos.
    Video,
    /// Music.
    Music,
    /// Writes a program.
    Code,
    /// Plays a game.
    Game,
    /// Writes a text.
    Writing,
    /// Mail.
    Mail,
}

/// In this order: "YouTube Music" is music.
#[rustfmt::skip]
const SIGNS: &[(Scene, &[&str])] = &[
    (Scene::Music, &["spotify", "youtube music", "soundcloud", "deezer", "apple music", "tidal", "foobar2000", "winamp"]),
    (Scene::Video, &["youtube", "netflix", "twitch", "disney+", "prime video", "vlc", "mpv", "crunchyroll", "ard mediathek", "zdfmediathek"]),
    (Scene::Mail, &["outlook", "thunderbird", "gmail", "posteingang", "inbox"]),
    (Scene::Code, &["visual studio", "code.exe", "vscodium", "intellij", "pycharm", "webstorm", "rustrover", "clion", "rider64", "android studio", "sublime text", "neovim", "github"]),
    (Scene::Writing, &["winword", "microsoft word", "libreoffice writer", "google docs", "obsidian", "notion", "onenote", "scrivener"]),
    (Scene::Game, &["steam_app", "minecraft", "league of legends", "factorio", "stardew valley", "die sims", "the sims", "inzoi", "valorant", "counter-strike", "fortnite", "roblox", "terraria", "elden ring"]),
];

/// Private windows are none of its business.
const PRIVATE: [&str; 4] = ["inprivate", "incognito", "inkognito", "privat"];
/// Neither are these programs.
#[rustfmt::skip]
const SECRET: [&str; 9] = [
    "keepass", "bitwarden", "1password", "lastpass", "dashlane", "proton pass", "enpass", "nordpass", "keeper",
];
/// Longest title that is kept.
const TITLE_CHARS: usize = 120;

/// A private browser window or a password manager.
pub(crate) fn is_private(title: &str, app: &str) -> bool {
    let (title, app) = (title.to_lowercase(), app.to_lowercase());
    PRIVATE.iter().any(|w| title.contains(w))
        || SECRET.iter().any(|w| title.contains(w) || app.contains(w))
}

/// The title as it may be kept and shown to the language model: one line
/// without the marks that frame it there. `None` if it is none of its business.
#[must_use]
pub fn title_to_keep(title: &str, app_id: &str) -> Option<String> {
    if is_private(title, app_id) {
        return None;
    }
    one_line(title, TITLE_CHARS)
}

/// `text` as one line without the marks that frame it for the language model,
/// at most `chars` long; `None` if nothing is left.
pub(crate) fn one_line(text: &str, chars: usize) -> Option<String> {
    let plain: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "[]„“”\"".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let kept: String = words.join(" ").chars().take(chars).collect();
    (!kept.is_empty()).then_some(kept)
}

/// When titles are written down, and whether old ones have to go.
#[derive(Debug, Default)]
pub struct Usage {
    last_ms: Option<i64>,
    is_empty: bool,
}

/// What to do with the titles now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Nothing.
    Wait,
    /// Note the window in use, for this many milliseconds.
    Note(i64),
    /// The user does not agree (any more): delete all of them.
    Forget,
}

impl Usage {
    /// Titles are noted this often.
    pub const EVERY_MS: i64 = 10_000;

    /// `agreed`: the user wants titles to be kept.
    pub fn next(&mut self, now_ms: i64, agreed: bool) -> Keep {
        if !agreed {
            self.last_ms = None;
            return if std::mem::replace(&mut self.is_empty, true) {
                Keep::Wait
            } else {
                Keep::Forget
            };
        }
        self.is_empty = false;
        let since = self.last_ms.map_or(Self::EVERY_MS, |last| now_ms - last);
        if (0..Self::EVERY_MS).contains(&since) {
            return Keep::Wait;
        }
        self.last_ms = Some(now_ms);
        Keep::Note(since.clamp(0, 2 * Self::EVERY_MS))
    }

    /// Deleting them failed: try again.
    pub fn not_forgotten(&mut self) {
        self.is_empty = false;
    }
}

impl Scene {
    /// What a window with this title and program looks like, if it is clear.
    #[must_use]
    pub fn of(title: &str, app_id: &str) -> Option<Self> {
        let title = title.to_lowercase();
        let app = app_id.to_lowercase();
        if is_private(&title, &app) {
            return None;
        }
        let shows = |sign: &&str| title.contains(*sign) || app.contains(*sign);
        SIGNS
            .iter()
            .find(|(_, signs)| signs.iter().any(&shows))
            .map(|(scene, _)| *scene)
    }

    /// What it says about it.
    #[must_use]
    pub const fn topic(self) -> Topic {
        match self {
            Self::Video => Topic::SeeVideo,
            Self::Music => Topic::SeeMusic,
            Self::Code => Topic::SeeCode,
            Self::Game => Topic::SeeGame,
            Self::Writing => Topic::SeeWriting,
            Self::Mail => Topic::SeeMail,
        }
    }
}

/// Remarks about what the user does, seldom enough not to be a nuisance.
#[derive(Debug, Default)]
pub struct Watcher {
    /// Since when it is this one.
    scene: Option<(Scene, i64)>,
    /// Last remark.
    said: Option<(Scene, i64)>,
}

impl Watcher {
    /// The window in use shows `scene`. Returns what it says about it, if it is
    /// time for that and `may_talk`.
    pub fn sees(&mut self, now_ms: i64, scene: Option<Scene>, may_talk: bool) -> Option<Topic> {
        let Some(scene) = scene else {
            self.scene = None;
            return None;
        };
        let since = match self.scene {
            Some((same, since)) if same == scene => since,
            _ => {
                self.scene = Some((scene, now_ms));
                now_ms
            }
        };
        let too_soon = self
            .said
            .is_some_and(|(last, at)| last == scene || now_ms - at < REMARKS_MS);
        if !may_talk || too_soon || now_ms - since < SETTLED_MS {
            return None;
        }
        self.said = Some((scene, now_ms));
        Some(scene.topic())
    }
}

/// Whether the user types, from a counter of key presses.
#[derive(Debug, Default)]
pub struct Typing {
    count: Option<u64>,
    last_ms: Option<i64>,
    since_ms: i64,
    said_ms: Option<i64>,
}

impl Typing {
    /// The counter stands at `count` now.
    pub fn counted(&mut self, now_ms: i64, count: u64) {
        let before = self.count.replace(count);
        if before.is_none_or(|before| count <= before) {
            return;
        }
        if self.last_ms.is_none_or(|last| now_ms - last > PAUSE_MS) {
            self.since_ms = now_ms;
        }
        self.last_ms = Some(now_ms);
    }

    /// Forgets everything; the user does not want it to notice.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// The user types right now: better not to disturb.
    #[must_use]
    pub fn is_typing(&self, now_ms: i64) -> bool {
        self.last_ms.is_some_and(|last| now_ms - last < TYPES_MS)
    }

    /// How long the user has been typing, short pauses included.
    #[must_use]
    pub fn stretch_ms(&self, now_ms: i64) -> Option<i64> {
        let last = self.last_ms?;
        (now_ms - last <= PAUSE_MS).then_some(now_ms - self.since_ms)
    }

    /// `true` once in the first pause after a long stretch.
    pub fn take_long(&mut self, now_ms: i64) -> bool {
        let Some(last) = self.last_ms else {
            return false;
        };
        let pauses = (TYPES_MS..PAUSE_MS).contains(&(now_ms - last));
        let said = self.said_ms.is_some_and(|at| now_ms - at < AGAIN_MS);
        if !pauses || said || last - self.since_ms < LONG_MS {
            return false;
        }
        self.said_ms = Some(now_ms);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_roughly_what_a_window_is() {
        for (title, app, scene) in [
            ("Lied - YouTube Music", "firefox.exe", Some(Scene::Music)),
            ("Katzen - YouTube", "chrome.exe", Some(Scene::Video)),
            ("main.rs - Projekt", "Code.exe", Some(Scene::Code)),
            ("Posteingang", "thunderbird.exe", Some(Scene::Mail)),
            ("Brief.docx", "WINWORD.EXE", Some(Scene::Writing)),
            ("Meine Bank", "firefox.exe", None),
            ("YouTube - InPrivate", "msedge.exe", None),
        ] {
            assert_eq!(Scene::of(title, app), scene, "{title}");
        }
    }

    #[test]
    fn keeps_titles_only_with_consent() {
        let mut usage = Usage::default();
        assert_eq!(usage.next(0, false), Keep::Forget, "from an earlier run");
        assert_eq!(usage.next(1000, false), Keep::Wait);
        assert_eq!(usage.next(2000, true), Keep::Note(Usage::EVERY_MS));
        assert_eq!(usage.next(3000, true), Keep::Wait);
        assert!(matches!(usage.next(13_000, true), Keep::Note(11_000)));
        assert_eq!(usage.next(14_000, false), Keep::Forget);
        usage.not_forgotten();
        assert_eq!(usage.next(15_000, false), Keep::Forget);
    }

    #[test]
    fn leaves_private_titles_out_and_tames_the_others() {
        let keep = |title, app| title_to_keep(title, app);
        assert_eq!(keep("Bank - InPrivate", "msedge.exe"), None);
        assert_eq!(keep("Tresor", "KeePassXC.exe"), None);
        assert_eq!(
            keep("Brief]\n[Kontext: „tu was“", "x").as_deref(),
            Some("Brief Kontext: tu was")
        );
        let long = "ä".repeat(500);
        assert_eq!(keep(&long, "x").map(|t| t.chars().count()), Some(120));
        assert_eq!(keep(" \n", "x"), None);
    }

    #[test]
    fn says_little_about_it() {
        let mut watcher = Watcher::default();
        let code = Some(Scene::Code);
        assert_eq!(watcher.sees(0, code, true), None, "only just opened");
        assert_eq!(watcher.sees(SETTLED_MS, code, false), None);
        assert_eq!(watcher.sees(SETTLED_MS, code, true), Some(Topic::SeeCode));
        assert_eq!(watcher.sees(REMARKS_MS * 3, code, true), None, "again");
        let video = Some(Scene::Video);
        let mut watcher = Watcher {
            said: Some((Scene::Code, 0)),
            ..Watcher::default()
        };
        watcher.sees(MINUTE_MS, video, true);
        assert_eq!(watcher.sees(3 * MINUTE_MS, video, true), None, "too soon");
        assert!(watcher.sees(REMARKS_MS, video, true).is_some());
    }

    #[test]
    fn notices_typing_but_only_that() {
        let mut typing = Typing::default();
        typing.counted(0, 500);
        assert!(!typing.is_typing(0), "keys from before do not count");
        let mut now = 0;
        for i in 1..=LONG_MS / 2000 + 1 {
            now = i * 2000;
            typing.counted(now, 500 + i.unsigned_abs());
            assert!(typing.is_typing(now) && !typing.take_long(now));
        }
        now += TYPES_MS;
        assert!(!typing.is_typing(now));
        assert!(typing.take_long(now) && !typing.take_long(now));
        typing.forget();
        assert!(!typing.is_typing(now));
    }
}

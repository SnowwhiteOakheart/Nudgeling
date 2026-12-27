//! Every figure keeps its own voice and pace.
//!
//! What the settings say counts for the figure on screen. With another figure
//! they change to what the user chose for that one; a figure that was never
//! there takes over what is set.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::{FigureVoice, Language};
use serde::{Deserialize, Serialize};

use crate::settings::Settings;

const KEY: &str = "figure_voices";
/// Nobody has more figures.
const MOST: usize = 200;

/// How a figure speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Speaks {
    /// `None` if the speech server never offered a choice.
    #[serde(default)]
    voice: Option<FigureVoice>,
    pace: u8,
}

/// For a figure whose voice nobody chose yet. Those that come along with
/// Nudgeling have one that suits them; any other gets always the same one.
fn suits(file: &str) -> FigureVoice {
    let name = file
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(file)
        .to_lowercase();
    match name.trim_end_matches(".vrm") {
        "nia_quill" => FigureVoice::Vivian,
        "lyra_sternenhain" => FigureVoice::Serena,
        "snowwhite_oakheart" => FigureVoice::Sohee,
        "finn_flinkfuss" => FigureVoice::Dylan,
        "leo_winter" => FigureVoice::Aiden,
        other => {
            let sum = other
                .bytes()
                .fold(7_usize, |sum, byte| (sum * 31 + usize::from(byte)) % 9973);
            FigureVoice::ALL[sum % FigureVoice::ALL.len()]
        }
    }
}

/// Some voices are at home in Chinese and slip into it in other languages, above
/// all in short sentences. A visitor gets such a one only if the user chose it.
const fn is_clear(voice: FigureVoice, language: Language) -> bool {
    matches!(language, Language::Zh)
        || !matches!(
            voice,
            FigureVoice::Serena | FigureVoice::Dylan | FigureVoice::Eric
        )
}

/// Another voice of the same kind, a woman's or a man's, that is clear in every
/// language.
fn another(voice: FigureVoice) -> FigureVoice {
    match voice {
        FigureVoice::Vivian => FigureVoice::Sohee,
        FigureVoice::Serena => FigureVoice::Sohee,
        FigureVoice::OnoAnna => FigureVoice::Sohee,
        FigureVoice::Sohee => FigureVoice::Vivian,
        FigureVoice::Ryan => FigureVoice::Aiden,
        FigureVoice::Aiden => FigureVoice::Ryan,
        FigureVoice::Dylan => FigureVoice::Ryan,
        FigureVoice::Eric => FigureVoice::Aiden,
        FigureVoice::UncleFu => FigureVoice::Ryan,
    }
}

#[derive(Debug, Default)]
struct State {
    /// By the file of the figure.
    all: BTreeMap<String, Speaks>,
    /// File of the one on screen; `None` until the stage told.
    now: Option<String>,
}

impl State {
    /// Keeps what `settings` say for the figure on screen; `false` if nothing
    /// is new.
    fn keep(&mut self, settings: &Settings) -> bool {
        let Some(file) = &self.now else { return false };
        let before = self.all.get(file).copied();
        if before.is_none() && self.all.len() >= MOST {
            return false;
        }
        let speaks = Speaks {
            // Another speech server without a choice changes nothing.
            voice: (settings.figure_voice).or(before.and_then(|before| before.voice)),
            pace: settings.pace,
        };
        self.all.insert(file.clone(), speaks);
        before != Some(speaks)
    }
}

/// See the module. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct FigureVoices {
    state: Arc<Mutex<State>>,
    memory: Option<Arc<dyn MemoryStore>>,
}

impl FigureVoices {
    /// With what is kept in `memory` (blocking).
    #[must_use]
    pub fn load(memory: Option<Arc<dyn MemoryStore>>) -> Self {
        let stored = memory.as_ref().and_then(|memory| {
            memory
                .get_fact(KEY)
                .inspect_err(|err| tracing::warn!(%err, "voices of the figures not read"))
                .ok()?
        });
        let all = stored.and_then(|json| {
            serde_json::from_str(&json)
                .inspect_err(|err| tracing::warn!(%err, "unreadable voices of the figures"))
                .ok()
        });
        Self {
            state: Arc::new(Mutex::new(State {
                all: all.unwrap_or_default(),
                now: None,
            })),
            memory,
        }
    }

    /// The figure of `file` is on screen: gives `settings` its voice and pace,
    /// or keeps theirs for it. Returns whether [`Self::store`] has something to
    /// write.
    pub fn shown(&self, file: &str, settings: &mut Settings) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.now = Some(file.to_owned());
        let Some(speaks) = state.all.get(file).copied() else {
            return state.keep(settings);
        };
        settings.figure_voice = settings.figure_voice.map(|now| speaks.voice.unwrap_or(now));
        settings.pace = speaks.pace;
        *settings = settings.in_range();
        false
    }

    /// Voice and pace of the figure of `file` while it visits the one that
    /// speaks as `settings` say. Never the same voice: a figure that was once on
    /// screen may only have taken over what was set. `None` if there is no choice.
    #[must_use]
    pub fn of_guest(&self, file: &str, settings: &Settings) -> (Option<FigureVoice>, u8) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let stored = state.all.get(file);
        let pace = Settings {
            pace: stored.map_or(100, |speaks| speaks.pace),
            ..*settings
        }
        .in_range()
        .pace;
        let voice = settings.figure_voice.map(|host| {
            let chosen = stored.and_then(|speaks| speaks.voice);
            if let Some(chosen) = chosen.filter(|voice| *voice != host) {
                return chosen;
            }
            let mut voice = suits(file);
            if !is_clear(voice, settings.figure_language) {
                voice = another(voice);
            }
            if voice == host { another(voice) } else { voice }
        });
        (voice, pace)
    }

    /// The user chose something: the figure on screen keeps it. Returns whether
    /// [`Self::store`] has something to write.
    pub fn chosen(&self, settings: &Settings) -> bool {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keep(settings)
    }

    /// Writes them down (blocking).
    ///
    /// # Errors
    /// If the memory cannot be written.
    pub fn store(&self) -> anyhow::Result<()> {
        let Some(memory) = &self.memory else {
            return Ok(());
        };
        // Held while writing: whoever writes last writes the latest.
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        memory.set_fact(KEY, &serde_json::to_string(&state.all)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::memory::SqliteMemoryStore;

    fn settings(voice: Option<FigureVoice>, pace: u8) -> Settings {
        Settings {
            figure_voice: voice,
            pace,
            ..Settings::default()
        }
    }

    fn how(settings: &Settings) -> (Option<FigureVoice>, u8) {
        (settings.figure_voice, settings.pace)
    }

    #[test]
    fn every_figure_keeps_its_own() {
        let memory: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
        let voices = FigureVoices::load(Some(Arc::clone(&memory)));
        let mut now = settings(Some(FigureVoice::Eric), 100);
        assert!(!voices.chosen(&now), "no figure is there yet");
        assert!(voices.shown("a.vrm", &mut now), "takes what is set");
        assert_eq!(how(&now), (Some(FigureVoice::Eric), 100));

        assert!(voices.shown("b.vrm", &mut now));
        now.figure_voice = Some(FigureVoice::Ryan);
        now.pace = 120;
        assert!(voices.chosen(&now));
        assert!(!voices.chosen(&now), "nothing new");
        voices.store().expect("store");

        // After the next start.
        let voices = FigureVoices::load(Some(memory));
        assert!(!voices.shown("a.vrm", &mut now));
        assert_eq!(how(&now), (Some(FigureVoice::Eric), 100));
        assert!(!voices.shown("b.vrm", &mut now));
        assert_eq!(how(&now), (Some(FigureVoice::Ryan), 120));
    }

    #[test]
    fn a_guest_never_speaks_like_the_figure_it_visits() {
        let voices = FigureVoices::default();
        for host in FigureVoice::ALL {
            let mut now = settings(Some(host), 120);
            // It only took over what was set.
            voices.shown("leo_winter.vrm", &mut now);
            for file in ["leo_winter.vrm", "nia_quill.vrm", "Rin.vrm", ""] {
                let (voice, _) = voices.of_guest(file, &settings(Some(host), 100));
                assert!(voice.is_some_and(|voice| voice != host), "{file} {host:?}");
            }
            assert_ne!(another(host), host);
        }
        assert_eq!(
            voices.of_guest("Rin.vrm", &settings(None, 120)),
            (None, 100)
        );
    }

    #[test]
    fn nobody_gave_a_guest_a_voice_with_an_accent() {
        let voices = FigureVoices::default();
        let files: Vec<String> = (0..60).map(|n| format!("own{n}.vrm")).collect();
        for host in FigureVoice::ALL {
            for file in files
                .iter()
                .map(String::as_str)
                .chain(["lyra_sternenhain.vrm", "finn_flinkfuss.vrm"])
            {
                let (voice, _) = voices.of_guest(file, &settings(Some(host), 100));
                let voice = voice.expect("a voice");
                assert!(voice != host && is_clear(voice, Language::De), "{voice:?}");
            }
        }
        let chinese = Settings {
            figure_language: Language::Zh,
            ..settings(Some(FigureVoice::Ryan), 100)
        };
        let (voice, _) = voices.of_guest("lyra_sternenhain.vrm", &chinese);
        assert_eq!(voice, Some(FigureVoice::Serena), "at home there");
    }

    #[test]
    fn a_guest_keeps_what_the_user_chose_for_it() {
        let voices = FigureVoices::default();
        voices.shown("a.vrm", &mut settings(Some(FigureVoice::Eric), 85));
        let host = settings(Some(FigureVoice::Vivian), 110);
        let expected = (Some(FigureVoice::Eric), 85);
        assert_eq!(voices.of_guest("a.vrm", &host), expected);
    }

    #[test]
    fn a_server_without_a_choice_forgets_no_voice() {
        let voices = FigureVoices::default();
        let mut now = settings(Some(FigureVoice::Ryan), 100);
        voices.shown("a.vrm", &mut now);
        let mut other = settings(None, 100);
        voices.shown("a.vrm", &mut other);
        assert_eq!(how(&other), (None, 100));
        other.pace = 90;
        voices.chosen(&other);
        voices.shown("a.vrm", &mut now);
        assert_eq!(how(&now), (Some(FigureVoice::Ryan), 90));
    }

    #[test]
    fn nonsense_in_the_memory_is_put_right() {
        let memory: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
        let store = |json: &str| memory.set_fact(KEY, json).expect("fact");
        store(r#"{"a.vrm": {"pace": 250}}"#);
        let mut now = settings(Some(FigureVoice::Ryan), 100);
        FigureVoices::load(Some(Arc::clone(&memory))).shown("a.vrm", &mut now);
        assert_eq!(now, now.in_range());
        assert_eq!(now.figure_voice, Some(FigureVoice::Ryan));
        store("[]");
        assert!(FigureVoices::load(Some(Arc::clone(&memory))).shown("a.vrm", &mut now));
    }
}

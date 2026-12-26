//! Every figure keeps its own voice and pace.
//!
//! What the settings say counts for the figure on screen. With another figure
//! they change to what the user chose for that one; a figure that was never
//! there takes over what is set.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::FigureVoice;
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

//! The speakers and the microphone the user chose, kept in the memory's fact
//! table. Without a choice it uses those of the system.

use std::sync::Arc;

use anyhow::Context as _;
use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::{AudioDevice, AudioUse, DaemonToStage};
use nudgeling_voice::devices::{self, AudioChoices};

const fn key(what: AudioUse) -> &'static str {
    match what {
        AudioUse::Output => "audio_output",
        AudioUse::Input => "audio_input",
    }
}

/// What the user chose, with the memory it is kept in. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct AudioSettings {
    choices: AudioChoices,
    memory: Option<Arc<dyn MemoryStore>>,
}

impl AudioSettings {
    /// Reads the choices from `memory` (blocking).
    #[must_use]
    pub fn load(memory: Option<Arc<dyn MemoryStore>>) -> Self {
        let choices = AudioChoices::default();
        for what in [AudioUse::Output, AudioUse::Input] {
            let stored = memory
                .as_ref()
                .and_then(|m| m.get_fact(key(what)).ok().flatten())
                .and_then(|json| serde_json::from_str(&json).ok());
            choices.of(what).set(stored);
        }
        Self { choices, memory }
    }

    /// For whoever opens the devices.
    #[must_use]
    pub const fn choices(&self) -> &AudioChoices {
        &self.choices
    }

    /// Uses the device `id` for `what` from now on, or that of the system.
    /// Blocks shortly.
    ///
    /// # Errors
    /// There is no such device, or the choice cannot be stored; then it counts
    /// until the next start.
    pub fn choose(&self, what: AudioUse, id: Option<&str>) -> anyhow::Result<()> {
        let device = match id {
            Some(id) => {
                let mut all = devices::list(what).into_iter();
                Some(
                    all.find(|d| d.id == id)
                        .context("this device is not there any more")?,
                )
            }
            None => None,
        };
        self.take(what, device)
    }

    fn take(&self, what: AudioUse, device: Option<AudioDevice>) -> anyhow::Result<()> {
        // `null` for that of the system.
        let json = serde_json::to_string(&device)?;
        self.choices.of(what).set(device);
        if let Some(memory) = &self.memory {
            memory.set_fact(key(what), &json)?;
        }
        Ok(())
    }

    /// Everything there is to choose from, for the menu. Blocks shortly.
    #[must_use]
    pub fn for_stage(&self) -> DaemonToStage {
        DaemonToStage::AudioDevices {
            outputs: devices::list(AudioUse::Output),
            inputs: devices::list(AudioUse::Input),
            output: self.choices.of(AudioUse::Output).get(),
            input: self.choices.of(AudioUse::Input).get(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::memory::SqliteMemoryStore;

    #[test]
    fn the_choice_survives_a_restart() {
        let memory: Arc<dyn MemoryStore> =
            Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
        let load = || AudioSettings::load(Some(Arc::clone(&memory)));
        let chosen = |what| load().choices().of(what).get();
        assert_eq!(chosen(AudioUse::Input), None);
        let headset = AudioDevice {
            id: "wasapi:1".into(),
            name: "Headset".into(),
        };
        load()
            .take(AudioUse::Input, Some(headset.clone()))
            .expect("stored");
        assert_eq!(chosen(AudioUse::Input), Some(headset.clone()));
        assert_eq!(chosen(AudioUse::Output), None);
        // One that is not there changes nothing.
        let unknown = load().choose(AudioUse::Input, Some("wasapi:nonsense"));
        assert!(unknown.is_err());
        assert_eq!(chosen(AudioUse::Input), Some(headset));
        load().choose(AudioUse::Input, None).expect("stored");
        assert_eq!(chosen(AudioUse::Input), None);
    }
}

//! What the user can switch on and off, kept in the memory's fact table.

use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::DaemonToStage;
use serde::{Deserialize, Serialize};

const KEY: &str = "settings";

/// The user's switches. Unknown or missing ones fall back to the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Dropped by the user, the avatar tumbles as a ragdoll before it gets
    /// up instead of landing on its feet.
    pub ragdoll_falls: bool,
    /// Bored, it may push a window a little to get attention.
    pub nudges_windows: bool,
    /// From when to when (minutes of the day) it does nothing unasked.
    pub quiet_hours: (u16, u16),
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ragdoll_falls: false,
            nudges_windows: false,
            quiet_hours: (22 * 60, 8 * 60),
        }
    }
}

impl Settings {
    /// Reads the stored settings; unreadable ones count as not set.
    #[must_use]
    pub fn load(memory: Option<&dyn MemoryStore>) -> Self {
        let Some(memory) = memory else {
            return Self::default();
        };
        match memory.get_fact(KEY) {
            Ok(Some(json)) => serde_json::from_str(&json).unwrap_or_else(|err| {
                tracing::warn!(%err, "unreadable settings, using the defaults");
                Self::default()
            }),
            Ok(None) => Self::default(),
            Err(err) => {
                tracing::warn!(%err, "cannot load the settings");
                Self::default()
            }
        }
    }

    /// Stores them (blocking).
    ///
    /// # Errors
    /// If the memory cannot be written.
    pub fn save(&self, memory: &dyn MemoryStore) -> anyhow::Result<()> {
        memory.set_fact(KEY, &serde_json::to_string(self)?)?;
        Ok(())
    }

    /// The part the stage needs to know.
    #[must_use]
    pub const fn for_stage(&self) -> DaemonToStage {
        DaemonToStage::StageSettings {
            ragdoll_falls: self.ragdoll_falls,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::memory::SqliteMemoryStore;

    #[test]
    fn survive_a_restart_and_old_versions() {
        let memory = SqliteMemoryStore::open_in_memory().expect("memory");
        assert_eq!(Settings::load(Some(&memory)), Settings::default());
        let on = Settings {
            ragdoll_falls: true,
            nudges_windows: true,
            quiet_hours: (0, 0),
        };
        on.save(&memory).expect("save");
        assert_eq!(Settings::load(Some(&memory)), on);
        memory.set_fact(KEY, r#"{"other": 1}"#).expect("set");
        assert_eq!(Settings::load(Some(&memory)), Settings::default());
        memory.set_fact(KEY, "{broken").expect("set");
        assert_eq!(Settings::load(Some(&memory)), Settings::default());
    }
}

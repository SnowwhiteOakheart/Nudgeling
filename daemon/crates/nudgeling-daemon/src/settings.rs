//! What the user can switch on and off, kept in the memory's fact table.

use nudgeling_brain::memory::MemoryStore;
use nudgeling_protocol::{DaemonToStage, QuietHours};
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
    /// The microphone may listen (if `voice.toml` has one at all).
    pub microphone: bool,
    /// It writes down what conversations were about (`recollection.rs`).
    pub remembers_talks: bool,
    /// The stage uses the leaner renderer.
    pub lean_graphics: bool,
    /// When it does nothing unasked.
    pub quiet_hours: QuietHours,
    /// It wears a blossom in its hair, once the bond brought one.
    pub blossom: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ragdoll_falls: false,
            nudges_windows: false,
            microphone: true,
            remembers_talks: true,
            lean_graphics: false,
            quiet_hours: QuietHours {
                from: 22 * 60,
                to: 8 * 60,
            },
            blossom: false,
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

    /// As shown in the stage's menu; `has_blossom`: the bond brought one.
    #[must_use]
    pub const fn for_stage(&self, has_blossom: bool) -> DaemonToStage {
        DaemonToStage::StageSettings {
            ragdoll_falls: self.ragdoll_falls,
            nudges_windows: self.nudges_windows,
            microphone: self.microphone,
            remembers_talks: self.remembers_talks,
            lean_graphics: self.lean_graphics,
            quiet_hours: self.quiet_hours,
            blossom: if has_blossom {
                Some(self.blossom)
            } else {
                None
            },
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
            microphone: false,
            remembers_talks: false,
            lean_graphics: true,
            quiet_hours: QuietHours { from: 0, to: 0 },
            blossom: true,
        };
        on.save(&memory).expect("save");
        assert_eq!(Settings::load(Some(&memory)), on);
        memory.set_fact(KEY, r#"{"other": 1}"#).expect("set");
        assert_eq!(Settings::load(Some(&memory)), Settings::default());
        memory.set_fact(KEY, "{broken").expect("set");
        assert_eq!(Settings::load(Some(&memory)), Settings::default());
    }
}

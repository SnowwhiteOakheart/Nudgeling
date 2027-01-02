//! What the user can switch on and off, kept in the memory's fact table.

use nudgeling_brain::companion::bond::Gifts;
use nudgeling_brain::memory::MemoryStore;
use std::sync::{Arc, Mutex, PoisonError};

use nudgeling_brain::companion::rests::Every;
use nudgeling_desktop::KeyChord;
use nudgeling_protocol::{
    Accessory, BlossomColor, DaemonToStage, Ears, FigureVoice, KeyUse, Language, MakesRoom,
    QuietHours, ScreenRect, Temperament, UiLanguage,
};
use nudgeling_voice::stretch::PACES;
use serde::{Deserialize, Serialize};

use crate::voice_config::VoiceConfig;

const KEY: &str = "settings";

/// The working day ends at half past eleven at the latest.
const LAST_CLOSING: u16 = 23 * 60 + 30;
/// Reminders to drink, to rest the eyes and to move come this many minutes
/// apart, if at all.
const REST_MINUTES: std::ops::RangeInclusive<u16> = 15..=240;
/// Sizes of the figure to choose from, in percent.
const FIGURE_SIZE: std::ops::RangeInclusive<u8> = 60..=160;

/// Switched off by the user although it has full access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[expect(clippy::struct_excessive_bools, reason = "four switches of the menu")]
pub struct Spared {
    /// Window titles.
    pub titles: bool,
    /// That the user types.
    pub typing: bool,
    /// Storing window titles.
    pub kept_titles: bool,
    /// Counting songs.
    pub kept_songs: bool,
}

impl Spared {
    /// It notices and keeps everything.
    pub const NOTHING: Self = Self {
        titles: false,
        typing: false,
        kept_titles: false,
        kept_songs: false,
    };
}

/// New positions of the switches for what it notices and keeps.
#[derive(Debug, Clone, Copy, Default)]
pub struct Noticing {
    /// Window titles.
    pub titles: Option<bool>,
    /// That the user types.
    pub typing: Option<bool>,
    /// Storing window titles.
    pub kept_titles: Option<bool>,
    /// Counting songs.
    pub kept_songs: Option<bool>,
}

/// The user's switches. Unknown or missing ones fall back to the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Dropped by the user, the avatar tumbles as a ragdoll before it gets
    /// up instead of landing on its feet.
    pub ragdoll_falls: bool,
    /// Bored, it may push a window a little to get attention.
    pub nudges_windows: bool,
    /// It runs after windows the user drags, and is caught between two.
    pub follows_windows: bool,
    /// A window the user drags against it shoves it aside in front of the
    /// windows as well, not only behind them.
    pub shoved_in_front: bool,
    /// It comes closer, watches and jumps about by itself.
    pub lively: bool,
    /// The microphone may listen (if `voice.toml` has one at all).
    pub microphone: bool,
    /// It writes down what conversations were about (`recollection.rs`).
    pub remembers_talks: bool,
    /// The stage uses the leaner renderer.
    pub lean_graphics: bool,
    /// When it does nothing unasked.
    pub quiet_hours: QuietHours,
    /// How loud it speaks, in percent.
    pub volume: u8,
    /// How fast it speaks, in percent. Goes with the figure, as `figure_voice`.
    pub pace: u8,
    /// One hears what it does (`foley.rs`). Off unless the user wants it.
    pub foley: bool,
    /// How loud that is, in percent.
    pub foley_volume: u8,
    /// It giggles, sighs and huffs with its voice (`noises.rs`).
    pub noises: bool,
    /// How loud that is, in percent of its voice.
    pub noises_volume: u8,
    /// Size of the figure, in percent.
    pub figure_size: u8,
    /// The user may interrupt it by speaking.
    pub barge_in: bool,
    /// The microphone is only answered after its name.
    pub needs_name: bool,
    /// It wears a blossom in its hair, once the bond brought one.
    pub blossom: bool,
    /// Its color, once the bond lets the user choose.
    pub blossom_color: BlossomColor,
    /// Language of the menu, of questions and of messages.
    pub ui_language: UiLanguage,
    /// Language the figure speaks and understands.
    pub figure_language: Language,
    /// Its character.
    pub temperament: Temperament,
    /// It can starve and feel neglected, and the bond fades. Off unless the
    /// user wants it.
    pub strict_needs: bool,
    /// It looks at window titles to tell roughly what the user does.
    pub reads_titles: bool,
    /// It notices that the user types, never what.
    pub notices_typing: bool,
    /// The user agreed that window titles are stored and given to the language
    /// model. Off until then.
    pub remembers_titles: bool,
    /// The user agreed that the songs they play are counted, stored and given
    /// to the language model. Off until then.
    pub remembers_songs: bool,
    /// For how many days whole conversations are kept (`talks.rs`), 0: not at
    /// all. Off unless the user wants it.
    pub kept_talk_days: u16,
    /// It dances when the computer plays music.
    pub dances_along: bool,
    /// Hearts, notes and the like rise from it.
    pub comic_effects: bool,
    /// What it collected lies about at its favourite spot.
    pub keepsakes: bool,
    /// It finds small things while the user works.
    pub finds: bool,
    /// Every day something small and new: a question or an early find, and a
    /// look back at the end of a month.
    pub daily: bool,
    /// It watches the user play a game.
    pub watches_games: bool,
    /// It takes pictures of the game by itself and says something about them.
    pub comments_games: bool,
    /// The user switched off everything that keeps it from seeing: it looks at
    /// the screen and into files without a question, and by itself. Counts only
    /// where nothing but a model on this machine answers, see
    /// [`Self::has_full_access`].
    pub full_access: bool,
    /// What the user switched off all the same while it has full access.
    pub spared: Spared,
    /// No model on the internet is set up. Known from `voice.toml`.
    #[serde(skip)]
    pub thinks_here: bool,
    /// It notices the battery and how busy the computer is.
    pub notices_computer: bool,
    /// It notices which program flashes in the taskbar and goes there. Off
    /// unless the user wants it: it tells that somebody wants something.
    pub notices_flashing: bool,
    /// What it wears, if the bond brought it.
    pub accessory: Accessory,
    /// A friend visits now and then. Off unless the user wants it: a second
    /// figure needs memory.
    pub has_visitors: bool,
    /// It may play harmless pranks.
    pub mischief: bool,
    /// When the models leave the graphics card to a game.
    pub makes_room: MakesRoom,
    /// Who understands the user. The light one only once the user chose it:
    /// its pack comes from the internet.
    pub ears: Ears,
    /// It may look up a song on the internet when the user asks about it.
    pub looks_up: bool,
    /// It hears the microphone without what the driver does to the sound.
    pub raw_microphone: bool,
    /// It looks for newer versions of Nudgeling, llama.cpp and CrispASR and asks whether to load them.
    pub looks_for_updates: bool,
    /// Its voice; `None` if the speech server has none to choose from.
    pub figure_voice: Option<FigureVoice>,
    /// The key that hides it works. Also switched at the icon beside the clock.
    pub shortcut: bool,
    /// Hides the figure or lets it come back, while `shortcut` is on.
    pub hide_key: Option<KeyChord>,
    /// Opens the microphone while it is held.
    pub talk_key: Option<KeyChord>,
    /// Puts the figure behind the windows or back in front.
    pub layer_key: Option<KeyChord>,
    /// The figure is behind the windows.
    pub is_behind: bool,
    /// A meeting put it there; it comes back afterwards.
    pub behind_for_meeting: bool,
    /// The first greeting of a day says what is ahead. Off unless the user
    /// wants it.
    pub morning_summary: bool,
    /// It asks in the evening how the day was. Off unless the user wants it.
    pub evening_chat: bool,
    /// Minute of the day at which it ends the user's working day; 0 = never.
    pub closes_at: u16,
    /// It reminds the user to drink after so many minutes at the computer. 0, off,
    /// unless the user wants it.
    pub drink_minutes: u16,
    /// The same for a rest of the eyes.
    pub eyes_minutes: u16,
    /// The same for a minute of exercises.
    pub moves_minutes: u16,
    /// It does not change to another monitor by itself.
    pub stays_on_monitor: bool,
    /// Only until the program ends: the user said so instead of switching it on
    /// in the menu.
    #[serde(skip)]
    pub stays_for_now: bool,
    /// The monitor it stays on; `None` until it knows where it stands.
    pub home: Option<ScreenRect>,
    /// Others watch, as in a stream or a presentation.
    pub in_public: bool,
    /// While others watch it stays where it is.
    pub still_in_public: bool,
}

/// Ctrl+Alt+U, "under" the windows.
const LAYER_KEY: KeyChord = KeyChord {
    ctrl: true,
    alt: true,
    ..KeyChord::only(0x55)
};

/// Ctrl+Alt+N, as it was before it could be chosen.
const HIDE_KEY: KeyChord = KeyChord {
    ctrl: true,
    alt: true,
    ..KeyChord::only(0x4E)
};

/// The settings as everybody sees them, changes included.
#[derive(Debug, Clone, Default)]
pub struct SharedSettings(Arc<Mutex<Settings>>);

impl SharedSettings {
    /// Starts with `settings`.
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self(Arc::new(Mutex::new(settings)))
    }

    /// The settings right now.
    #[must_use]
    pub fn get(&self) -> Settings {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes them; returns what they were and what they are.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> (Settings, Settings) {
        let mut settings = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let before = *settings;
        change(&mut settings);
        (before, *settings)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ragdoll_falls: false,
            nudges_windows: false,
            follows_windows: true,
            shoved_in_front: false,
            lively: true,
            microphone: true,
            remembers_talks: true,
            lean_graphics: false,
            quiet_hours: QuietHours {
                from: 22 * 60,
                to: 8 * 60,
            },
            volume: 100,
            pace: 100,
            foley: false,
            foley_volume: 50,
            noises: true,
            noises_volume: 80,
            figure_size: 100,
            barge_in: true,
            needs_name: false,
            blossom: false,
            blossom_color: BlossomColor::Pink,
            ui_language: UiLanguage::De,
            figure_language: Language::De,
            temperament: Temperament::default(),
            strict_needs: false,
            reads_titles: true,
            notices_typing: true,
            remembers_titles: false,
            remembers_songs: false,
            kept_talk_days: 0,
            dances_along: true,
            comic_effects: true,
            keepsakes: true,
            finds: true,
            daily: true,
            watches_games: true,
            // Pictures without a question need a yes first.
            comments_games: false,
            full_access: false,
            spared: Spared::NOTHING,
            thinks_here: false,
            notices_computer: true,
            notices_flashing: false,
            accessory: Accessory::None,
            has_visitors: false,
            mischief: false,
            makes_room: MakesRoom::default(),
            ears: Ears::default(),
            looks_up: true,
            raw_microphone: false,
            looks_for_updates: true,
            figure_voice: None,
            shortcut: true,
            hide_key: Some(HIDE_KEY),
            talk_key: None,
            layer_key: Some(LAYER_KEY),
            is_behind: false,
            behind_for_meeting: false,
            morning_summary: false,
            evening_chat: false,
            closes_at: 0,
            drink_minutes: 0,
            eyes_minutes: 0,
            moves_minutes: 0,
            stays_on_monitor: false,
            stays_for_now: false,
            home: None,
            in_public: false,
            still_in_public: false,
        }
    }
}

impl Settings {
    /// The user agreed that window titles are kept and given to the model.
    #[must_use]
    pub const fn keeps_titles(&self) -> bool {
        self.sees_titles() && self.wants_titles_kept()
    }

    /// The user agreed that their songs are counted and given to the model.
    #[must_use]
    pub const fn keeps_songs(&self) -> bool {
        self.sees_titles() && self.wants_songs_kept()
    }

    /// How that switch stands, whether or not it sees titles.
    const fn wants_titles_kept(&self) -> bool {
        self.counts(self.remembers_titles, self.spared.kept_titles)
    }

    /// The same for songs.
    const fn wants_songs_kept(&self) -> bool {
        self.counts(self.remembers_songs, self.spared.kept_songs)
    }

    /// With full access everything is on that the user did not spare, and
    /// their `own` choice waits for the time after it.
    const fn counts(&self, own: bool, spared: bool) -> bool {
        if self.has_full_access() { !spared } else { own }
    }

    /// The user changed what it notices and keeps; `None`: as it was.
    pub fn notice(&mut self, change: Noticing) {
        let is_full = self.has_full_access();
        for (new, own, spared) in [
            (
                change.titles,
                &mut self.reads_titles,
                &mut self.spared.titles,
            ),
            (
                change.typing,
                &mut self.notices_typing,
                &mut self.spared.typing,
            ),
            (
                change.kept_titles,
                &mut self.remembers_titles,
                &mut self.spared.kept_titles,
            ),
            (
                change.kept_songs,
                &mut self.remembers_songs,
                &mut self.spared.kept_songs,
            ),
        ] {
            match new {
                Some(on) if is_full => *spared = !on,
                Some(on) => *own = on,
                None => {}
            }
        }
    }

    /// Switched on anew it means everything again.
    pub const fn give_full_access(&mut self, on: bool) {
        let on = on && self.thinks_here;
        if on && !self.full_access {
            self.spared = Spared::NOTHING;
        }
        self.full_access = on;
    }

    /// It may see everything, and nothing of it can leave this machine.
    #[must_use]
    pub const fn has_full_access(&self) -> bool {
        self.full_access && self.thinks_here
    }

    /// It looks without asking. While others watch it asks as always.
    #[must_use]
    pub const fn looks_freely(&self) -> bool {
        self.has_full_access() && !self.in_public
    }

    /// It looks at the titles of windows.
    #[must_use]
    pub const fn sees_titles(&self) -> bool {
        self.counts(self.reads_titles, self.spared.titles)
    }

    /// It notices that the user types.
    #[must_use]
    pub const fn sees_typing(&self) -> bool {
        self.counts(self.notices_typing, self.spared.typing)
    }

    /// It takes pictures of the game and talks about them.
    #[must_use]
    pub const fn talks_about_games(&self) -> bool {
        self.looks_freely() || self.comments_games
    }

    /// It stays on the monitor where it stands now, or goes where it likes.
    pub const fn stay(&mut self, on: bool) {
        if !(on && self.stays_on_monitor) {
            self.home = None;
        }
        self.stays_on_monitor = on;
        self.stays_for_now = false;
    }

    /// The same until the program ends, unless that is switched on anyway.
    pub const fn stay_for_now(&mut self) {
        if !self.stays_on_monitor {
            self.stay(true);
            self.stays_for_now = true;
        }
    }

    /// What counts as long as the user has not changed anything in the menu:
    /// `voice.toml` has a say in it.
    #[must_use]
    pub fn from_config(config: &VoiceConfig) -> Self {
        Self {
            barge_in: config.barge_in,
            needs_name: !config.wake_words.is_empty(),
            figure_language: config.language(),
            figure_voice: config.tts.figure_voice(),
            thinks_here: config.thinks_only_here(),
            ..Self::default()
        }
    }

    /// Reads the stored settings; what is missing or unreadable is taken from
    /// `defaults`.
    #[must_use]
    pub fn load(memory: Option<&dyn MemoryStore>, defaults: Self) -> Self {
        let Some(memory) = memory else {
            return defaults;
        };
        match memory.get_fact(KEY) {
            Ok(Some(json)) => defaults.overlaid(&json).unwrap_or_else(|err| {
                tracing::warn!(%err, "unreadable settings, using the defaults");
                defaults
            }),
            Ok(None) => defaults,
            Err(err) => {
                tracing::warn!(%err, "cannot load the settings");
                defaults
            }
        }
    }

    /// These settings with everything that `json` has.
    fn overlaid(self, json: &str) -> serde_json::Result<Self> {
        type Map = serde_json::Map<String, serde_json::Value>;
        let stored: Map = serde_json::from_str(json)?;
        let knows_hide_key = stored.contains_key("hide_key");
        let all: Map = serde_json::from_value(serde_json::to_value(self)?)?;
        let read = |all: Map| serde_json::from_value::<Self>(all.into());
        let mut whole = all.clone();
        whole.extend(stored.clone());
        let mut stored = read(whole)
            .or_else(|_| {
                // One value it does not know must not cost all the others.
                let mut good = all;
                for (key, value) in stored {
                    let mut with = good.clone();
                    with.insert(key.clone(), value);
                    match read(with.clone()) {
                        Ok(_) => good = with,
                        Err(err) => tracing::warn!(%err, key, "unreadable setting left out"),
                    }
                }
                read(good)
            })?
            .in_range();
        if !knows_hide_key && [stored.talk_key, stored.layer_key].contains(&stored.hide_key) {
            // Chosen for something else before this one could be chosen.
            stored.hide_key = None;
        }
        Ok(Self {
            // The user may have another speech server by now.
            figure_voice: self.figure_voice.and(stored.figure_voice),
            thinks_here: self.thinks_here,
            ..stored
        })
    }

    /// The key that hides the figure right now.
    #[must_use]
    pub fn hides_with(&self) -> Option<KeyChord> {
        self.hide_key.filter(|_| self.shortcut)
    }

    /// Takes `key` for `what`, or none. No key can be for two things.
    pub fn assign_key(&mut self, what: KeyUse, key: Option<KeyChord>) {
        if key.is_some() {
            for other in [&mut self.talk_key, &mut self.layer_key, &mut self.hide_key] {
                if *other == key {
                    *other = None;
                }
            }
        }
        match what {
            KeyUse::Talk => self.talk_key = key,
            KeyUse::Layer => self.layer_key = key,
            KeyUse::Hide => {
                self.shortcut = key.is_some();
                // Dropped it is only off, so the icon can switch it on again.
                self.hide_key = key.or(self.hide_key);
            }
        }
    }

    /// When it reminds of what is good for the user.
    #[must_use]
    pub const fn rests_every(&self) -> Every {
        Every {
            drink: self.drink_minutes,
            eyes: self.eyes_minutes,
            moves: self.moves_minutes,
        }
    }

    /// With every number where the menu could have put it.
    #[must_use]
    pub fn in_range(self) -> Self {
        let minutes = |every: u16| match every {
            0 => 0,
            _ => every.clamp(*REST_MINUTES.start(), *REST_MINUTES.end()),
        };
        Self {
            volume: self.volume.min(100),
            closes_at: self.closes_at.min(LAST_CLOSING),
            drink_minutes: minutes(self.drink_minutes),
            eyes_minutes: minutes(self.eyes_minutes),
            moves_minutes: minutes(self.moves_minutes),
            kept_talk_days: self.kept_talk_days.min(crate::talks::MOST_DAYS),
            pace: self.pace.clamp(*PACES.start(), *PACES.end()),
            foley_volume: self.foley_volume.min(100),
            noises_volume: self.noises_volume.min(100),
            figure_size: self
                .figure_size
                .clamp(*FIGURE_SIZE.start(), *FIGURE_SIZE.end()),
            ..self
        }
    }

    /// Stores them (blocking).
    ///
    /// # Errors
    /// If the memory cannot be written.
    pub fn save(&self, memory: &dyn MemoryStore) -> anyhow::Result<()> {
        let mut lasting = *self;
        if lasting.stays_for_now {
            lasting.stay(false);
        }
        memory.set_fact(KEY, &serde_json::to_string(&lasting)?)?;
        Ok(())
    }

    /// As shown in the stage's menu; `gifts`: what the bond brought,
    /// `starts_with_system`: `None` where that is impossible.
    #[must_use]
    pub fn for_stage(&self, gifts: Gifts, starts_with_system: Option<bool>) -> DaemonToStage {
        let accessories = gifts.accessories();
        DaemonToStage::StageSettings {
            ragdoll_falls: self.ragdoll_falls,
            nudges_windows: self.nudges_windows,
            follows_windows: self.follows_windows,
            shoved_in_front: self.shoved_in_front,
            lively: self.lively,
            microphone: self.microphone,
            remembers_talks: self.remembers_talks,
            lean_graphics: self.lean_graphics,
            quiet_hours: self.quiet_hours,
            volume: self.volume,
            pace: self.pace,
            foley: self.foley,
            foley_volume: self.foley_volume,
            noises: self.noises,
            noises_volume: self.noises_volume,
            figure_size: self.figure_size,
            barge_in: self.barge_in,
            needs_name: self.needs_name,
            blossom: gifts.blossom.then_some(self.blossom),
            blossom_color: gifts.blossom_colors.then_some(self.blossom_color),
            ui_language: self.ui_language,
            figure_language: self.figure_language,
            strict_needs: self.strict_needs,
            reads_titles: self.sees_titles(),
            notices_typing: self.sees_typing(),
            remembers_titles: self.wants_titles_kept(),
            remembers_songs: self.wants_songs_kept(),
            kept_talk_days: self.kept_talk_days,
            dances_along: self.dances_along,
            comic_effects: self.comic_effects,
            keepsakes: self.keepsakes,
            finds: self.finds,
            daily: self.daily,
            watches_games: self.watches_games,
            comments_games: self.comments_games,
            full_access: self.thinks_here.then_some(self.full_access),
            notices_computer: self.notices_computer,
            notices_flashing: self.notices_flashing,
            starts_with_system,
            accessory: if accessories.contains(&self.accessory) {
                self.accessory
            } else {
                Accessory::None
            },
            accessories: accessories.to_vec(),
            has_visitors: self.has_visitors,
            mischief: self.mischief,
            makes_room: self.makes_room,
            ears: self.ears,
            looks_up: self.looks_up,
            raw_microphone: nudgeling_desktop::RawMicrophone::is_supported()
                .then_some(self.raw_microphone),
            looks_for_updates: self.looks_for_updates,
            figure_voice: self.figure_voice,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_brain::memory::SqliteMemoryStore;

    #[test]
    fn full_access_needs_a_mind_that_is_only_here() {
        let mut config = VoiceConfig::default();
        config.llm.enabled = false;
        assert!(!config.thinks_only_here(), "there is none at all");
        config.llm.enabled = true;
        config.llm.server = "llama-server".into();
        config.llm.model = "model.gguf".into();
        assert!(config.thinks_only_here());
        let on = Settings {
            full_access: true,
            ..Settings::from_config(&config)
        };
        assert!(
            on.looks_freely() && on.keeps_titles() && on.keeps_songs() && on.talks_about_games()
        );
        let public = Settings {
            in_public: true,
            ..on
        };
        assert!(!public.looks_freely(), "others watch");
        config.remote.policy = nudgeling_brain::llm::RoutingPolicy::PreferLocal;
        config.remote.first.url = "https://api.example.com/v1".into();
        config.remote.first.model = "big".into();
        assert!(!config.thinks_only_here(), "it could go there");
        let on = Settings {
            full_access: true,
            ..Settings::from_config(&config)
        };
        assert!(!on.has_full_access() && !on.keeps_titles());
        let told = on.for_stage(Gifts::default(), None);
        assert!(matches!(
            told,
            DaemonToStage::StageSettings {
                full_access: None,
                ..
            }
        ));
    }

    #[test]
    fn single_things_stay_off_with_full_access() {
        let mut settings = Settings {
            thinks_here: true,
            reads_titles: true,
            ..Settings::default()
        };
        settings.give_full_access(true);
        assert!(settings.keeps_songs() && settings.keeps_titles() && settings.sees_typing());
        let off = Some(false);
        settings.notice(Noticing {
            typing: off,
            kept_songs: off,
            ..Noticing::default()
        });
        assert!(!settings.keeps_songs() && !settings.sees_typing());
        assert!(
            settings.keeps_titles() && settings.looks_freely(),
            "the rest stays"
        );
        let told = settings.for_stage(Gifts::default(), None);
        assert!(matches!(
            told,
            DaemonToStage::StageSettings {
                reads_titles: true,
                notices_typing: false,
                remembers_titles: true,
                remembers_songs: false,
                ..
            }
        ));
        settings.notice(Noticing {
            titles: off,
            ..Noticing::default()
        });
        assert!(!settings.sees_titles() && !settings.keeps_titles());
        settings.give_full_access(true);
        assert!(!settings.sees_titles(), "it was on already");

        // After it, what the user chose before counts again.
        settings.give_full_access(false);
        assert!(settings.sees_titles() && settings.sees_typing());
        assert!(!settings.keeps_titles() && !settings.keeps_songs());
        settings.give_full_access(true);
        assert!(settings.keeps_songs(), "everything again");
    }

    #[test]
    fn survive_a_restart_and_old_versions() {
        let memory = SqliteMemoryStore::open_in_memory().expect("memory");
        let config = VoiceConfig {
            barge_in: false,
            wake_words: vec!["Mia".into()],
            language: "en".into(),
            tts: crate::voice_config::SpeechServerConfig {
                backend: "qwen3-tts-1.7b-customvoice".into(),
                voice: "vivian".into(),
                ..VoiceConfig::default().tts
            },
            ..VoiceConfig::default()
        };
        let defaults = Settings::from_config(&config);
        assert!(!defaults.barge_in && defaults.needs_name);
        assert_eq!(defaults.figure_language, Language::En);
        assert_eq!(defaults.ui_language, UiLanguage::De);
        let load = || Settings::load(Some(&memory), defaults);
        assert_eq!(load(), defaults);
        let unasked = defaults.strict_needs
            || defaults.remembers_titles
            || defaults.remembers_songs
            || defaults.notices_flashing
            || defaults.ears != Ears::Whisper
            || defaults.full_access;
        assert!(!unasked, "only if the user wants it");
        let on = Settings {
            ragdoll_falls: true,
            nudges_windows: true,
            follows_windows: false,
            shoved_in_front: true,
            lively: false,
            microphone: false,
            remembers_talks: false,
            lean_graphics: true,
            quiet_hours: QuietHours { from: 0, to: 0 },
            volume: 30,
            pace: 110,
            foley: true,
            foley_volume: 70,
            noises: false,
            noises_volume: 40,
            figure_size: 120,
            barge_in: true,
            needs_name: false,
            blossom: true,
            blossom_color: BlossomColor::Blue,
            ui_language: UiLanguage::En,
            figure_language: Language::Ko,
            temperament: Temperament::Shy,
            strict_needs: true,
            reads_titles: false,
            notices_typing: false,
            remembers_titles: true,
            remembers_songs: true,
            kept_talk_days: 90,
            dances_along: false,
            comic_effects: false,
            keepsakes: false,
            finds: false,
            daily: false,
            watches_games: false,
            comments_games: true,
            full_access: true,
            spared: Spared {
                kept_songs: true,
                ..Spared::NOTHING
            },
            thinks_here: defaults.thinks_here,
            notices_computer: false,
            notices_flashing: true,
            accessory: Accessory::Crown,
            has_visitors: true,
            mischief: true,
            makes_room: MakesRoom::Never,
            ears: Ears::Light,
            looks_up: false,
            raw_microphone: true,
            looks_for_updates: false,
            figure_voice: Some(FigureVoice::Sohee),
            shortcut: false,
            hide_key: Some(KeyChord::only(0x7B)),
            talk_key: Some(KeyChord::only(5)),
            layer_key: None,
            is_behind: true,
            behind_for_meeting: true,
            morning_summary: true,
            evening_chat: true,
            closes_at: 17 * 60,
            drink_minutes: 45,
            eyes_minutes: 20,
            moves_minutes: 60,
            stays_on_monitor: true,
            stays_for_now: false,
            home: Some(ScreenRect::new(-1920, 0, 1920, 1080)),
            in_public: true,
            still_in_public: true,
        };
        on.save(&memory).expect("save");
        assert_eq!(load(), on);
        let without_choice = Settings {
            figure_voice: None,
            ..defaults
        };
        let voice = Settings::load(Some(&memory), without_choice).figure_voice;
        assert_eq!(voice, None, "another speech server");
        memory.set_fact(KEY, r#"{"other": 1}"#).expect("set");
        assert_eq!(load(), defaults);
        memory
            .set_fact(KEY, r#"{"volume": 200, "figure_size": 5, "pace": 250}"#)
            .expect("set");
        assert_eq!((load().volume, load().figure_size), (100, 60));
        assert_eq!(load().pace, *PACES.end());
        assert!(!load().foley, "nobody asked for it");
        memory.set_fact(KEY, "{broken").expect("set");
        assert_eq!(load(), defaults);
    }

    #[test]
    fn no_key_is_for_two_things() {
        let mut s = Settings::default();
        assert_eq!(s.hides_with(), Some(HIDE_KEY));
        s.assign_key(KeyUse::Talk, Some(HIDE_KEY));
        assert_eq!((s.talk_key, s.hides_with()), (Some(HIDE_KEY), None));
        s.assign_key(KeyUse::Hide, Some(LAYER_KEY));
        assert_eq!((s.layer_key, s.hides_with()), (None, Some(LAYER_KEY)));
        s.assign_key(KeyUse::Hide, None);
        assert_eq!((s.hides_with(), s.hide_key), (None, Some(LAYER_KEY)));
        // Off, but the icon would bring it back: still only one of them.
        s.assign_key(KeyUse::Layer, Some(LAYER_KEY));
        assert_eq!((s.layer_key, s.hide_key), (Some(LAYER_KEY), None));
    }

    #[test]
    fn an_unreadable_setting_does_not_cost_the_others() {
        let json = r#"{"volume": 37, "temperament": "from the future", "pace": "fast"}"#;
        let read = Settings::default().overlaid(json).expect("settings");
        assert_eq!(read.volume, 37);
        let usual = Settings::default();
        assert_eq!(
            (read.temperament, read.pace),
            (usual.temperament, usual.pace)
        );
        assert!(Settings::default().overlaid("[]").is_err());
    }

    #[test]
    fn old_settings_keep_their_keys() {
        let old = |json: &str| Settings::default().overlaid(json).expect("settings");
        assert_eq!(old("{}").hides_with(), Some(HIDE_KEY));
        assert_eq!(old(r#"{"shortcut": false}"#).hides_with(), None);
        let taken = old(r#"{"talk_key": {"ctrl": true, "alt": true, "key": 78}}"#);
        assert_eq!((taken.talk_key, taken.hide_key), (Some(HIDE_KEY), None));
    }
}

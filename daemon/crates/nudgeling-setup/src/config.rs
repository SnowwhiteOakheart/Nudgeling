//! Writes the choice where Nudgeling reads it: `voice.toml`, the settings and
//! figure in the memory, the key in the system's password store.

use std::path::{Path, PathBuf};

use anyhow::Context;
use nudgeling_brain::llm::RoutingPolicy;
use nudgeling_brain::memory::{MemoryStore, SqliteMemoryStore};
use nudgeling_daemon::app::{AVATAR_KEY, MEMORY_FILE};
use nudgeling_daemon::settings::Settings;
use nudgeling_daemon::voice_config::{RemoteApi, SpeechServerConfig, VoiceConfig};
use nudgeling_protocol::{Language, UiLanguage};

use crate::catalog::{Brain, Model, Plan, Role, Voice};

/// Name of the voice configuration in the data directory.
pub const VOICE_FILE: &str = "voice.toml";

/// A language model of a third party.
#[derive(Clone, PartialEq, Eq)]
pub struct Provider {
    pub api: RemoteApi,
    /// Only for `openai`.
    pub url: String,
    pub model: String,
    /// Empty: the one that is stored already.
    pub key: String,
}

/// Never shows the key.
impl std::fmt::Debug for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Provider")
            .field("api", &self.api)
            .field("url", &self.url)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

/// A sensible model of each provider, where there is one for sure.
#[must_use]
pub const fn suggested_model(api: RemoteApi) -> &'static str {
    match api {
        RemoteApi::Anthropic => "claude-haiku-5-5",
        RemoteApi::Openai | RemoteApi::Gemini => "",
    }
}

impl Provider {
    /// It can be asked.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.model.trim().is_empty()
            && (self.api != RemoteApi::Openai || self.url.trim().starts_with("https://"))
    }
}

/// The settings the assistant asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wishes {
    pub ui_language: UiLanguage,
    pub figure_language: Language,
    pub microphone: bool,
    pub nudges_windows: bool,
    pub lively: bool,
    pub reads_titles: bool,
    pub notices_typing: bool,
    /// Consent, see [`Settings::remembers_titles`].
    pub remembers_titles: bool,
}

impl Wishes {
    /// What is set already, or how it starts out.
    #[must_use]
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            ui_language: settings.ui_language,
            figure_language: settings.figure_language,
            microphone: settings.microphone,
            nudges_windows: settings.nudges_windows,
            lively: settings.lively,
            reads_titles: settings.reads_titles,
            notices_typing: settings.notices_typing,
            remembers_titles: settings.remembers_titles,
        }
    }

    const fn apply(&self, settings: Settings) -> Settings {
        Settings {
            ui_language: self.ui_language,
            figure_language: self.figure_language,
            microphone: self.microphone,
            nudges_windows: self.nudges_windows,
            lively: self.lively,
            reads_titles: self.reads_titles,
            notices_typing: self.notices_typing,
            remembers_titles: self.remembers_titles,
            ..settings
        }
    }
}

/// What a previous setup left.
#[derive(Debug, Default)]
pub struct Before {
    pub voice: Option<VoiceConfig>,
    pub settings: Option<Settings>,
    /// File name of the figure.
    pub figure: Option<String>,
}

impl Before {
    /// Reads it; what is missing or broken counts as not there.
    #[must_use]
    pub fn read(data_dir: &Path) -> Self {
        let voice = std::fs::read_to_string(data_dir.join(VOICE_FILE))
            .ok()
            .and_then(|text| toml::from_str(&text).ok());
        let path = data_dir.join(MEMORY_FILE);
        // Opening would create it.
        let memory = path
            .is_file()
            .then(|| SqliteMemoryStore::open(path).ok())
            .flatten();
        let Some(memory) = memory else {
            return Self {
                voice,
                ..Self::default()
            };
        };
        let defaults = voice
            .as_ref()
            .map_or_else(Settings::default, Settings::from_config);
        Self {
            voice,
            settings: Some(Settings::load(Some(&memory), defaults)),
            figure: memory.get_fact(AVATAR_KEY).ok().flatten(),
        }
    }

    /// Where the file for `role` is so far.
    #[must_use]
    pub fn path_of(&self, role: Role) -> Option<PathBuf> {
        let voice = self.voice.as_ref()?;
        let path = match role {
            Role::Mind => &voice.llm.model,
            Role::Eyes => &voice.llm.mmproj,
            Role::Voice => &voice.tts.model,
            Role::Codec => &voice.tts.codec_model,
            Role::Ears => &voice.stt.model,
        };
        (!path.is_empty()).then(|| PathBuf::from(path))
    }
}

impl Before {
    /// What runs now, as far as it is something that can be chosen here;
    /// `best` for the rest and for somebody new.
    #[must_use]
    pub fn plan(&self, best: Plan) -> Plan {
        let Some(voice) = &self.voice else {
            return best;
        };
        let name = |role| {
            let path = self.path_of(role)?;
            Some(path.file_name()?.to_string_lossy().into_owned())
        };
        let (mind, speech, ears) = (name(Role::Mind), name(Role::Voice), name(Role::Ears));
        let is_remote = voice.remote.is_allowed() && !voice.remote.first.model.is_empty();
        let is_untouched = mind.is_none() && speech.is_none() && ears.is_none() && !is_remote;
        if is_untouched && voice.llm.enabled {
            return best;
        }
        let brings = |plan: &Plan, role: Role, name: &str| {
            let models = plan.models();
            models.iter().any(|m| m.role == role && m.name == name)
        };
        let brain = match mind {
            Some(name) => Brain::LOCAL
                .into_iter()
                .find(|brain| {
                    brings(
                        &Plan {
                            brain: *brain,
                            ..best
                        },
                        Role::Mind,
                        &name,
                    )
                })
                .unwrap_or(best.brain),
            None if is_remote => Brain::Provider,
            None if voice.llm.enabled => best.brain,
            None => Brain::None,
        };
        let speech = speech.map_or(Voice::Off, |name| {
            [Voice::Large, Voice::Small]
                .into_iter()
                .find(|voice| {
                    brings(
                        &Plan {
                            voice: *voice,
                            ..best
                        },
                        Role::Voice,
                        &name,
                    )
                })
                .unwrap_or(best.voice)
        });
        Plan {
            brain,
            voice: speech,
            ears: ears.is_some(),
            ..best
        }
    }
}

/// Everything that is written at the end.
#[derive(Debug)]
pub struct Outcome<'a> {
    pub plan: Plan,
    pub provider: Option<&'a Provider>,
    pub wishes: Wishes,
    pub figure: Option<&'a str>,
    /// Every model of the plan and where it is.
    pub models: Vec<(&'static Model, PathBuf)>,
    /// See [`VoiceConfig`], only for Vulkan. Each program counts the cards in
    /// its own order.
    pub mind_card: Option<u32>,
    pub speech_card: Option<u32>,
}

impl Outcome<'_> {
    fn path(&self, role: Role) -> String {
        self.models
            .iter()
            .find(|(model, _)| model.role == role)
            .map(|(_, path)| text(path))
            .unwrap_or_default()
    }

    /// `before` with everything the user chose; the rest stays as it is.
    #[must_use]
    pub fn voice_config(&self, before: VoiceConfig, data_dir: &Path) -> VoiceConfig {
        let fresh = VoiceConfig::default();
        let mut config = before;
        config.enabled = true;
        config.language = self.wishes.figure_language.code().into();
        config.microphone = self.wishes.microphone;
        let plan = &self.plan;
        let port = |now: u16, usual: u16| if now == 0 { usual } else { now };

        // A provider beside a local model was the user's own doing.
        let keeps_remote = plan.has_mind() && !config.llm.model.is_empty();

        let llm = &mut config.llm;
        llm.enabled = plan.brain != Brain::None;
        llm.server = plan
            .mind_runtime()
            .map(|r| text(&r.program(data_dir)))
            .unwrap_or_default();
        llm.model = self.path(Role::Mind);
        llm.mmproj = self.path(Role::Eyes);
        llm.n_cpu_moe = 0;
        // Port 0 without a server: there is none.
        llm.port = if plan.has_mind() {
            port(llm.port, fresh.llm.port)
        } else {
            0
        };
        llm.card = self.mind_card;

        let remote = &mut config.remote;
        if !keeps_remote {
            remote.policy = RoutingPolicy::LocalOnly;
        }
        if let Some(provider) = self.provider.filter(|_| plan.brain == Brain::Provider) {
            remote.policy = RoutingPolicy::PreferRemote;
            remote.first.api = provider.api;
            remote.first.url = if provider.api == RemoteApi::Openai {
                provider.url.trim().into()
            } else {
                String::new()
            };
            provider.model.trim().clone_into(&mut remote.first.model);
            remote.first.effort = String::new();
        }

        let server = plan
            .speech_runtime()
            .map(|r| text(&r.program(data_dir)))
            .unwrap_or_default();
        config.tts = if plan.voice == Voice::Off {
            SpeechServerConfig::default()
        } else {
            SpeechServerConfig {
                server: server.clone(),
                backend: match plan.voice {
                    Voice::Small => "qwen3-tts-customvoice".into(),
                    _ => fresh.tts.backend,
                },
                model: self.path(Role::Voice),
                codec_model: self.path(Role::Codec),
                voice: Some(config.tts.voice)
                    .filter(|voice| !voice.is_empty())
                    .unwrap_or(fresh.tts.voice),
                port: port(config.tts.port, fresh.tts.port),
                card: self.speech_card,
            }
        };
        config.stt = if plan.ears {
            SpeechServerConfig {
                server,
                model: self.path(Role::Ears),
                port: port(config.stt.port, fresh.stt.port),
                card: self.speech_card,
                ..SpeechServerConfig::default()
            }
        } else {
            SpeechServerConfig::default()
        };
        config
    }

    /// Writes all of it. A `voice.toml` that changes is kept beside it.
    ///
    /// # Errors
    /// Files that cannot be written, no password store.
    pub fn write(&self, before: Before, data_dir: &Path, stamp: &str) -> anyhow::Result<()> {
        std::fs::create_dir_all(data_dir)
            .with_context(|| format!("cannot create {}", data_dir.display()))?;
        if let Some(provider) = self.provider.filter(|p| !p.key.trim().is_empty()) {
            nudgeling_daemon::api_key::save(provider.key.trim())?;
        }

        let memory = SqliteMemoryStore::open(data_dir.join(MEMORY_FILE))?;
        let settings = self.wishes.apply(before.settings.unwrap_or_default());
        settings.save(&memory)?;
        if let Some(figure) = self.figure {
            memory.set_fact(AVATAR_KEY, figure)?;
        }

        let path = data_dir.join(VOICE_FILE);
        let config = self.voice_config(before.voice.unwrap_or_default(), data_dir);
        let new = toml::to_string_pretty(&config)?;
        match std::fs::read_to_string(&path) {
            Ok(old) if old == new => return Ok(()),
            Ok(old) => {
                std::fs::write(data_dir.join(format!("{VOICE_FILE}.bak-{stamp}")), old)?;
            }
            Err(_) => {}
        }
        std::fs::write(&path, new).with_context(|| format!("cannot write {}", path.display()))
    }
}

/// With slashes, as TOML likes it.
fn text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Backend;

    const GIB: u64 = 1 << 30;

    fn outcome(plan: Plan, provider: Option<&Provider>) -> Outcome<'_> {
        Outcome {
            plan,
            provider,
            wishes: Wishes {
                figure_language: Language::Fr,
                remembers_titles: true,
                ..Wishes::from_settings(&Settings::default())
            },
            figure: Some("mira_falk.vrm"),
            models: plan
                .models()
                .into_iter()
                .map(|m| (m, m.path(Path::new("D:/data"))))
                .collect(),
            mind_card: None,
            speech_card: None,
        }
    }

    #[test]
    fn everything_local_is_complete() {
        for (gib, backend) in [(24, "1.7b"), (8, "qwen3-tts-customvoice")] {
            let plan = Plan::recommended(gib * GIB, Backend::Cuda);
            let config =
                outcome(plan, None).voice_config(VoiceConfig::default(), Path::new("D:/data"));
            assert_eq!(config.llm_lacks(), None);
            assert_eq!((config.tts_lacks(), config.stt_lacks()), (None, None));
            assert!(config.tts.backend.contains(backend));
            assert!(config.llm.server.ends_with("/llama-server.exe"));
            assert!(config.llm.model.starts_with("D:/data/models/llm/"));
            assert_eq!(config.llm.mmproj.is_empty(), gib == 8);
            assert_eq!(config.language, "fr");
        }
    }

    #[test]
    fn a_provider_replaces_the_local_model_and_back() {
        let provider = Provider {
            api: RemoteApi::Anthropic,
            url: "ignored".into(),
            model: " claude-haiku-5-5 ".into(),
            key: "geheim".into(),
        };
        assert!(provider.is_complete());
        assert!(!format!("{provider:?}").contains("geheim"));
        let plan = Plan {
            brain: Brain::Provider,
            voice: Voice::Off,
            ears: false,
            ..Plan::recommended(24 * GIB, Backend::Cuda)
        };
        let mut before = VoiceConfig::default();
        before.persona.name = "Mia".into();
        before.tts.voice = "ryan".into();
        let folder = Path::new("D:/data");
        let config = outcome(plan, Some(&provider)).voice_config(before, folder);
        assert!(config.llm.enabled && config.remote.is_allowed());
        assert_eq!(config.remote.first.model, "claude-haiku-5-5");
        assert_eq!(config.remote_lacks(), None);
        assert!(config.llm_lacks().is_some());
        assert!(config.tts_lacks().is_some() && config.stt_lacks().is_some());

        let plan = Plan::recommended(24 * GIB, Backend::Cuda);
        let config = outcome(plan, None).voice_config(config, folder);
        assert!(!config.remote.is_allowed(), "nothing leaves the computer");
        assert_eq!((config.llm.port, config.tts.port), (47_830, 47_831));
        assert_eq!(config.persona.name, "Mia");
    }

    #[test]
    fn what_was_chosen_stays_chosen() {
        let best = Plan::recommended(24 * GIB, Backend::Cuda);
        assert_eq!(Before::default().plan(best), best);
        let folder = Path::new("D:/data");
        let provider = Provider {
            api: RemoteApi::Anthropic,
            url: String::new(),
            model: "m".into(),
            key: String::new(),
        };
        for (brain, voice, ears) in [
            (Brain::Qwen, Voice::Small, true),
            (Brain::GemmaSmall, Voice::Off, false),
            (Brain::GemmaUncensored, Voice::Large, true),
            (Brain::GemmaSmallUncensored, Voice::Small, true),
            (Brain::QwenUncensored, Voice::Small, false),
            (Brain::None, Voice::Off, false),
            (Brain::None, Voice::Large, false),
            (Brain::Provider, Voice::Off, true),
        ] {
            let plan = Plan {
                brain,
                voice,
                ears,
                ..best
            };
            let provider = (brain == Brain::Provider).then_some(&provider);
            let config = outcome(plan, provider).voice_config(VoiceConfig::default(), folder);
            let before = Before {
                voice: Some(config),
                ..Before::default()
            };
            assert_eq!(before.plan(best), plan);
        }
        // Nobody has chosen anything here yet.
        let before = Before {
            voice: Some(VoiceConfig::default()),
            ..Before::default()
        };
        assert_eq!(before.plan(best), best);
    }

    #[test]
    fn an_openai_address_must_be_encrypted() {
        let mut provider = Provider {
            api: RemoteApi::Openai,
            url: "http://api.example.com".into(),
            model: "m".into(),
            key: String::new(),
        };
        assert!(!provider.is_complete());
        provider.url = "https://api.example.com/v1".into();
        assert!(provider.is_complete());
    }

    #[test]
    fn writes_and_reads_it_again() {
        let folder = std::env::temp_dir().join(format!("nudgeling-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join(VOICE_FILE), "# mine\nlanguage = \"en\"\n").expect("old");
        let plan = Plan::recommended(24 * GIB, Backend::Cuda);
        for stamp in ["1", "2"] {
            let before = Before::read(&folder);
            outcome(plan, None)
                .write(before, &folder, stamp)
                .expect("written");
        }
        let now = Before::read(&folder);
        assert_eq!(now.figure.as_deref(), Some("mira_falk.vrm"));
        let settings = now.settings.expect("settings");
        assert!(settings.remembers_titles && settings.figure_language == Language::Fr);
        assert_eq!(
            now.path_of(Role::Ears),
            Some(PathBuf::from(
                "D:/data/models/stt/ggml-large-v3-turbo-q5_0.bin"
            ))
        );
        let kept = std::fs::read_to_string(folder.join("voice.toml.bak-1")).expect("kept");
        assert!(kept.starts_with("# mine"));
        assert!(!folder.join("voice.toml.bak-2").exists(), "nothing changed");
        std::fs::remove_dir_all(folder).expect("cleaned");
    }
}

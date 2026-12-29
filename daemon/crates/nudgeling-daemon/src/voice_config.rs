//! Voice pipeline configuration (`<data dir>/voice.toml`).
//!
//! On first start a template is written. Runtime paths are pre-filled from an
//! OtakuSoul installation if one exists (it manages llama.cpp and CrispASR
//! builds under `%APPDATA%\snowwhite\otakusoul\data\runtimes`); model paths
//! must be set by the user. The voice pipeline only starts when the
//! configuration is complete.

use std::path::{Path, PathBuf};

use anyhow::Context;
use nudgeling_brain::llm::{Price, RoutingPolicy};
use nudgeling_brain::{anthropic, gemini};
use nudgeling_protocol::{FigureVoice, Language};
use serde::{Deserialize, Serialize};

use crate::kartoffel;

/// Complete voice configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VoiceConfig {
    /// Master switch.
    pub enabled: bool,
    /// Language of the figure until another one is chosen in the menu, as a
    /// code (`de`, `en`, `fr`, `es`, `it`, `pt`, `ru`, `zh`, `ja`, `ko`).
    pub language: String,
    /// Listen to the microphone (otherwise text input only).
    pub microphone: bool,
    /// Let the user interrupt the buddy by speaking. Set to `false` if the
    /// microphone picks up the speakers (no headset): the microphone is then
    /// ignored while the buddy speaks.
    pub barge_in: bool,
    /// Names that wake the buddy. If any is set, the microphone is only
    /// answered after one of them, or shortly after the last turn. Empty = the
    /// buddy answers everything it hears.
    pub wake_words: Vec<String>,
    /// Local LLM server.
    pub llm: LlmServerConfig,
    /// Language model of a third party, if the local one does not answer.
    pub remote: RemoteLlmConfig,
    /// Finds memories by meaning.
    pub embedding: EmbeddingConfig,
    /// Text-to-speech server.
    pub tts: SpeechServerConfig,
    /// Another voice instead of the one in `tts` as long as the figure speaks
    /// German.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub german_voice: Option<GermanVoiceConfig>,
    /// Speech-to-text server.
    pub stt: SpeechServerConfig,
    /// Character.
    pub persona: PersonaConfig,
}

/// Optional small model that finds memories by meaning, not only by words. It
/// runs on the processor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EmbeddingConfig {
    /// GGUF embedding model for `llm.server` (empty = off).
    pub model: String,
    /// Port of its server.
    pub port: u16,
    /// Goes in front of what the user said, if the model wants an instruction.
    pub query_prefix: String,
    /// Cosine similarity from which on a memory is related; depends on the
    /// model.
    pub min_similarity: f32,
}

impl Default for EmbeddingConfig {
    fn default() -> Self {
        Self {
            model: String::new(),
            port: 47_833,
            query_prefix: String::new(),
            min_similarity: 0.5,
        }
    }
}

/// llama-server settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LlmServerConfig {
    /// Without it the buddy only understands fixed phrases.
    pub enabled: bool,
    /// Path to `llama-server` (empty = use an already running server at `port`).
    pub server: String,
    /// GGUF model.
    pub model: String,
    /// Vision projector (`--mmproj`), optional.
    pub mmproj: String,
    /// Loopback port.
    pub port: u16,
    /// Context size.
    pub context: u32,
    /// MoE expert layers kept in system RAM (`--n-cpu-moe`), frees VRAM.
    pub n_cpu_moe: u32,
    /// Sampling temperature.
    pub temperature: f32,
    /// Max tokens per reply.
    pub max_tokens: u32,
    /// Which graphics card a Vulkan build uses, as it counts them; without it
    /// the build decides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<u32>,
}

/// How a provider wants to be asked.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RemoteApi {
    /// `/chat/completions`, which many providers offer.
    #[default]
    Openai,
    /// Anthropic's Messages API.
    Anthropic,
    /// Google's `generateContent`.
    Gemini,
}

/// Language models of third parties. Off by default: when one answers, the
/// conversation and what the buddy remembers go to that provider. Pictures
/// never do.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RemoteLlmConfig {
    /// `local_only` (never used), `prefer_local` (if the local model does not
    /// answer), `prefer_remote`, `fastest` or `cheapest`.
    pub policy: RoutingPolicy,
    /// Seconds a model may take to begin before the next one is asked.
    pub patience_secs: u32,
    /// The first one.
    #[serde(flatten)]
    pub first: RemoteModel,
    /// `[[remote.more]]`: others with the same settings as the first one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<RemoteModel>,
}

/// Holds the key of the first remote model unless the file names another one.
const DEFAULT_KEY_ENV: &str = "NUDGELING_API_KEY";

/// One model of a third party.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RemoteModel {
    /// `openai` (any compatible provider), `anthropic` or `gemini`.
    pub api: RemoteApi,
    /// Address with version, e.g. `https://api.openai.com/v1`. May be empty
    /// for `anthropic` and `gemini`.
    pub url: String,
    /// Model name there.
    pub model: String,
    /// Environment variable that holds the key, instead of the one stored with
    /// `set-key`; the key itself never goes into this file.
    pub key_env: String,
    /// How long `anthropic` and `gemini` models think: empty = `low`, `none` =
    /// leave it to the model (needed for those that do not know the setting).
    pub effort: String,
    /// Dollars per million tokens of the prompt, for `cheapest`.
    pub price_in: f64,
    /// Dollars per million tokens of the answer, for `cheapest`.
    pub price_out: f64,
}

impl RemoteModel {
    /// Where to ask.
    #[must_use]
    pub fn address(&self) -> &str {
        match self.api {
            _ if !self.url.is_empty() => &self.url,
            RemoteApi::Openai => "",
            RemoteApi::Anthropic => anthropic::DEFAULT_URL,
            RemoteApi::Gemini => gemini::DEFAULT_URL,
        }
    }

    /// The server's name; its key is stored under it.
    #[must_use]
    pub fn host(&self) -> &str {
        let address = self.address();
        let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
        rest.split(['/', '?', '#']).next().unwrap_or_default()
    }

    /// `None` = leave it to the model.
    #[must_use]
    pub fn thinking(&self) -> Option<String> {
        match self.effort.as_str() {
            "" => Some("low".into()),
            "none" => None,
            effort => Some(effort.into()),
        }
    }

    /// `None` if nothing was given.
    #[must_use]
    pub fn price(&self) -> Option<Price> {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let thousandths = |dollars: f64| (dollars * 1000.0).round() as u32;
        (self.price_in > 0.0 || self.price_out > 0.0).then(|| Price {
            input: thousandths(self.price_in),
            output: thousandths(self.price_out),
        })
    }

    fn is_complete(&self) -> bool {
        !self.address().is_empty() && !self.model.is_empty()
    }
}

impl Default for RemoteLlmConfig {
    fn default() -> Self {
        Self {
            policy: RoutingPolicy::LocalOnly,
            patience_secs: 15,
            first: RemoteModel {
                key_env: DEFAULT_KEY_ENV.into(),
                ..RemoteModel::default()
            },
            more: Vec::new(),
        }
    }
}

impl RemoteLlmConfig {
    /// Environment variable with the first model's key.
    #[must_use]
    pub fn first_key_env(&self) -> &str {
        Some(self.first.key_env.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(DEFAULT_KEY_ENV)
    }

    /// Whether a remote model may be used at all.
    #[must_use]
    pub fn is_allowed(&self) -> bool {
        self.policy != RoutingPolicy::LocalOnly
    }
}

/// CrispASR server settings (used for both TTS and STT).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SpeechServerConfig {
    /// Path to `crispasr` (empty = use an already running server at `port`).
    pub server: String,
    /// `--backend` (TTS: `qwen3-tts-1.7b-customvoice`; STT: empty = whisper).
    pub backend: String,
    /// Main model (`-m`).
    pub model: String,
    /// Codec model (`--codec-model`, Qwen3-TTS tokenizer).
    pub codec_model: String,
    /// Preset voice (TTS only), e.g. `vivian`.
    pub voice: String,
    /// Loopback port.
    pub port: u16,
    /// See [`LlmServerConfig::card`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<u32>,
}

impl SpeechServerConfig {
    /// The voice it begins with, if the user can choose one in the menu.
    #[must_use]
    pub fn figure_voice(&self) -> Option<FigureVoice> {
        if !(self.backend.starts_with("qwen3-tts") && self.backend.contains("customvoice")) {
            return None;
        }
        if self.voice.is_empty() {
            Some(FigureVoice::Vivian)
        } else {
            FigureVoice::from_code(&self.voice)
        }
    }
}

/// A German voice that runs in the program, on the port and on the card of
/// `tts`, so that only one of the two takes graphics memory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GermanVoiceConfig {
    /// `false` = back to the voice in `tts`.
    pub enabled: bool,
    /// `--backend`: [`kartoffel::SYNTHETIC`] or [`kartoffel::NATURAL`].
    pub backend: String,
    /// Main model (`-m`).
    pub model: String,
    /// Codec model (`--codec-model`, SNAC).
    pub codec_model: String,
    /// One of [`kartoffel::speakers`]; empty = the first of them.
    pub voice: String,
}

impl Default for GermanVoiceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            backend: kartoffel::SYNTHETIC.into(),
            model: String::new(),
            codec_model: String::new(),
            voice: String::new(),
        }
    }
}

impl GermanVoiceConfig {
    /// The file that is not there, if any.
    #[must_use]
    pub fn lacks(&self) -> Option<&'static str> {
        if !Path::new(&self.model).is_file() {
            return Some("german_voice.model");
        }
        (!Path::new(&self.codec_model).is_file()).then_some("german_voice.codec_model")
    }

    /// The settings of `tts` with this voice. The server would refuse every
    /// sentence of a speaker it does not know.
    #[must_use]
    pub fn instead_of(&self, tts: &SpeechServerConfig) -> SpeechServerConfig {
        let speakers = kartoffel::speakers(&self.backend);
        let known = speakers
            .iter()
            .find(|name| name.eq_ignore_ascii_case(self.voice.trim()));
        if known.is_none() && !self.voice.is_empty() && !speakers.is_empty() {
            tracing::warn!(voice = %self.voice, ?speakers, "unknown speaker, using the first one");
        }
        let voice = known.or(speakers.first());
        SpeechServerConfig {
            backend: self.backend.clone(),
            model: self.model.clone(),
            codec_model: self.codec_model.clone(),
            voice: voice.map_or_else(|| self.voice.clone(), |&name| name.to_owned()),
            ..tts.clone()
        }
    }
}

/// Who it is unless `voice.toml` says otherwise.
const GERMAN_PERSONA: &str = "Du bist Nudgeling, ein kleiner, verspielter 3D-Begleiter, der auf \
    dem Desktop des Nutzers lebt. Du kannst Fenster schieben, schaust dem Mauszeiger nach und hast \
    echte Launen. Du sprichst mit dem Nutzer per Stimme: antworte kurz und natürlich in ein bis \
    drei Sätzen, ohne Emojis, Aufzählungen oder Markdown. Duze den Nutzer.";
/// The same for a figure that speaks another language.
const ENGLISH_PERSONA: &str = "You are Nudgeling, a small, playful 3D companion who lives on the \
    user's desktop. You can push windows around, you follow the mouse pointer with your eyes and \
    you have real moods. You talk with the user by voice: answer briefly and naturally in one to \
    three sentences, without emojis, lists or Markdown. Talk to the user like a close friend, in \
    the informal form if the language has one.";

/// What a figure without a name is called. In a prompt it stands for the name,
/// see [`crate::identity::Identity::prompt`].
pub const DEFAULT_NAME: &str = "Nudgeling";

/// Character settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PersonaConfig {
    /// Name the buddy uses for itself, unless the user gave it one in the menu.
    /// As long as it is [`DEFAULT_NAME`] the one in the figure's file counts.
    pub name: String,
    /// Base system prompt (mood and memories are appended).
    pub system_prompt: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            language: "de".into(),
            microphone: true,
            barge_in: true,
            wake_words: Vec::new(),
            llm: LlmServerConfig::default(),
            remote: RemoteLlmConfig::default(),
            embedding: EmbeddingConfig::default(),
            tts: SpeechServerConfig {
                backend: "qwen3-tts-1.7b-customvoice".into(),
                voice: "vivian".into(),
                port: 47_831,
                ..SpeechServerConfig::default()
            },
            german_voice: None,
            stt: SpeechServerConfig {
                port: 47_832,
                ..SpeechServerConfig::default()
            },
            persona: PersonaConfig::default(),
        }
    }
}

impl Default for LlmServerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            server: String::new(),
            model: String::new(),
            mmproj: String::new(),
            port: 47_830,
            context: 16_384,
            n_cpu_moe: 0,
            temperature: 0.8,
            max_tokens: 320,
            card: None,
        }
    }
}

impl Default for PersonaConfig {
    fn default() -> Self {
        Self {
            name: DEFAULT_NAME.into(),
            system_prompt: GERMAN_PERSONA.into(),
        }
    }
}

impl PersonaConfig {
    /// The prompt for a figure that speaks `language`. The user's own prompt
    /// stays as it is, whatever language it is written in.
    #[must_use]
    pub fn prompt_in(&self, language: Language) -> &str {
        if language != Language::De && self.system_prompt == GERMAN_PERSONA {
            ENGLISH_PERSONA
        } else {
            &self.system_prompt
        }
    }
}

impl VoiceConfig {
    /// Roughly how much graphics memory the models of the servers it starts
    /// take, in bytes. May block shortly.
    #[must_use]
    pub fn graphics_need(&self) -> u64 {
        let llm = &self.llm;
        let mut files: Vec<&str> = Vec::new();
        if llm.enabled && !llm.server.is_empty() {
            files.extend([llm.model.as_str(), &llm.mmproj]);
        }
        for speech in [&self.tts, &self.stt] {
            if !speech.server.is_empty() {
                files.extend([speech.model.as_str(), &speech.codec_model]);
            }
        }
        let bytes: u64 = files
            .iter()
            .filter_map(|file| std::fs::metadata(file).ok())
            .map(|about| about.len())
            .sum();
        // Context and scratch space come on top.
        bytes + bytes / 4
    }

    /// The language the figure starts with; English if it cannot speak the one
    /// in the file.
    #[must_use]
    pub fn language(&self) -> Language {
        Language::from_code(&self.language).unwrap_or_else(|| {
            tracing::warn!(language = %self.language, "unknown language, using English");
            Language::En
        })
    }

    /// These settings for a figure that speaks `language`: with
    /// [`Self::german_voice`] in the place of `tts` if that is wanted and
    /// there. Looks for its files.
    #[must_use]
    pub fn speaking(mut self, language: Language) -> Self {
        let Some(german) = self.german_voice.as_ref().filter(|voice| voice.enabled) else {
            return self;
        };
        if language != Language::De {
            return self;
        }
        if let Some(what) = german.lacks() {
            tracing::warn!("{what} is no file, using the voice in [tts]");
            return self;
        }
        self.tts = german.instead_of(&self.tts);
        self
    }

    /// Loads the config, writing a template (with detected runtimes) if missing.
    ///
    /// # Errors
    /// Unreadable or invalid TOML.
    pub fn load_or_create(path: &Path) -> anyhow::Result<Self> {
        if path.exists() {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("reading {}", path.display()))?;
            return toml::from_str(&text).with_context(|| format!("parsing {}", path.display()));
        }
        let mut config = Self::default();
        if let Some(llama) = otakusoul_runtime("llama.cpp") {
            config.llm.server = llama.display().to_string();
        }
        if let Some(crispasr) = otakusoul_runtime("crispasr") {
            config.tts.server = crispasr.display().to_string();
            config.stt.server = crispasr.display().to_string();
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(&config)?)
            .with_context(|| format!("writing {}", path.display()))?;
        tracing::info!(path = %path.display(), "wrote voice config template");
        Ok(config)
    }

    /// What the local language model still needs, if anything.
    #[must_use]
    pub const fn llm_lacks(&self) -> Option<&'static str> {
        if self.llm.server.is_empty() && self.llm.port == 0 {
            return Some("llm.server or llm.port");
        }
        if !self.llm.server.is_empty() && self.llm.model.is_empty() {
            return Some("llm.model");
        }
        None
    }

    /// Only a model on this machine can ever answer.
    #[must_use]
    pub fn thinks_only_here(&self) -> bool {
        let is_here = self.llm.enabled && self.llm_lacks().is_none();
        // `remote_lacks` says nothing where none is allowed.
        is_here && (!self.remote.is_allowed() || self.remote_lacks().is_some())
    }

    /// What the models of others still need, if they are allowed at all.
    #[must_use]
    pub fn remote_lacks(&self) -> Option<&'static str> {
        if !self.remote.is_allowed() {
            return None;
        }
        if !self.remote.first.is_complete() {
            return Some("remote.url and remote.model");
        }
        let complete = self.remote.more.iter().all(RemoteModel::is_complete);
        (!complete).then_some("url and model of every remote.more")
    }

    /// What the voice still needs.
    #[must_use]
    pub const fn tts_lacks(&self) -> Option<&'static str> {
        if self.tts.server.is_empty() && self.tts.port == 0 {
            return Some("tts.server or tts.port");
        }
        if !self.tts.server.is_empty() && self.tts.model.is_empty() {
            return Some("tts.model");
        }
        None
    }

    /// What the ears still need.
    #[must_use]
    pub const fn stt_lacks(&self) -> Option<&'static str> {
        if self.stt.server.is_empty() && self.stt.port == 0 {
            return Some("stt.server or stt.port");
        }
        if !self.stt.server.is_empty() && self.stt.model.is_empty() {
            return Some("stt.model");
        }
        None
    }
}

/// Server path from OtakuSoul's `runtimes/<name>/current.json`, if present.
fn otakusoul_runtime(name: &str) -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let current = PathBuf::from(appdata)
        .join("snowwhite/otakusoul/data/runtimes")
        .join(name)
        .join("current.json");
    let text = std::fs::read_to_string(current).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let path = PathBuf::from(value.get("server_path")?.as_str()?);
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_through_toml() {
        let config = VoiceConfig::default();
        let text = toml::to_string_pretty(&config).expect("serialize");
        let back: VoiceConfig = toml::from_str(&text).expect("parse");
        assert_eq!(back, config);
    }

    #[test]
    fn partial_file_uses_defaults() {
        let config: VoiceConfig =
            toml::from_str("language = \"en\"\n[llm]\nport = 9000\n").expect("parse");
        assert_eq!(config.language, "en");
        assert_eq!(config.llm.port, 9000);
        assert_eq!(config.llm.context, 16_384);
        assert_eq!(config.tts.voice, "vivian");
        assert!(!config.remote.is_allowed());
        let config: VoiceConfig =
            toml::from_str("[remote]\npolicy = \"prefer_local\"\n").expect("parse");
        assert!(config.remote.is_allowed());
        assert_eq!(config.remote.first_key_env(), "NUDGELING_API_KEY");
    }

    #[test]
    fn several_remote_models() {
        let config: VoiceConfig = toml::from_str(
            r#"
            [remote]
            policy = "cheapest"
            url = "https://api.example.com/v1"
            model = "big"
            [[remote.more]]
            api = "anthropic"
            model = "small"
            effort = "none"
            price_in = 0.1
            price_out = 0.5
            [[remote.more]]
            api = "gemini"
            "#,
        )
        .expect("parse");
        assert_eq!(config.remote.first.host(), "api.example.com");
        let [small, unfinished] = config.remote.more.as_slice() else {
            panic!("two more");
        };
        assert_eq!(small.host(), "api.anthropic.com");
        // Never the first one's key.
        assert!(small.key_env.is_empty());
        assert_eq!(small.thinking(), None);
        assert_eq!(unfinished.thinking().as_deref(), Some("low"));
        let price = Price {
            input: 100,
            output: 500,
        };
        assert_eq!(small.price(), Some(price));
        assert_eq!(
            config.remote_lacks(),
            Some("url and model of every remote.more")
        );
    }

    #[test]
    fn german_has_a_voice_of_its_own_if_wanted() {
        let file = std::env::current_exe().expect("a file");
        let file = file.to_string_lossy();
        let text = format!(
            "[tts]\nserver = 'crispasr'\nmodel = 'qwen.gguf'\n\
             [german_voice]\nmodel = '{file}'\ncodec_model = '{file}'\nvoice = 'emma'\n"
        );
        let config: VoiceConfig = toml::from_str(&text).expect("parse");
        for language in Language::ALL.into_iter().filter(|l| *l != Language::De) {
            assert_eq!(config.clone().speaking(language), config);
        }
        let german = config.clone().speaking(Language::De);
        assert_eq!(german.tts.backend, kartoffel::SYNTHETIC);
        assert_eq!(
            (german.tts.voice.as_str(), &*german.tts.model),
            ("Emma", &*file)
        );
        // The same program at the same place, so that updates reach it.
        assert_eq!(german.tts.server, config.tts.server);
        assert_eq!(german.tts.port, config.tts.port);
        assert_eq!(german.tts.figure_voice(), None, "not one of the menu");

        let change = |change: fn(&mut GermanVoiceConfig)| {
            let mut config = config.clone();
            change(config.german_voice.as_mut().expect("voice"));
            config
        };
        let off = change(|voice| voice.enabled = false);
        assert_eq!(off.clone().speaking(Language::De), off);
        let missing = change(|voice| voice.codec_model = "nowhere.gguf".into());
        assert_eq!(missing.clone().speaking(Language::De), missing);
        let natural = change(|voice| {
            voice.backend = kartoffel::NATURAL.into();
            voice.voice = "Anne".into();
        });
        let speaks = natural.speaking(Language::De).tts.voice;
        assert_eq!(speaks, "Sophie", "Anne is not in that model");
    }

    #[test]
    fn reports_missing_models() {
        let mut config = VoiceConfig::default();
        assert!(config.llm.enabled);
        config.llm.server = "llama-server".into();
        config.tts.server = "crispasr".into();
        config.stt.server = "crispasr".into();
        assert_eq!(config.llm_lacks(), Some("llm.model"));
        assert_eq!(config.tts_lacks(), Some("tts.model"));
        assert_eq!(config.stt_lacks(), Some("stt.model"));
        // One of them ready does not depend on the others.
        config.tts.model = "voice.gguf".into();
        assert_eq!((config.tts_lacks(), config.remote_lacks()), (None, None));
        // Port 0 switches it off.
        config.stt = SpeechServerConfig::default();
        assert_eq!(config.stt_lacks(), Some("stt.server or stt.port"));
    }
}

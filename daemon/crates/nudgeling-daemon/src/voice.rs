//! Assembles the voice loop: servers, speaker, conversation, microphone.
//! Each part starts on its own: without a language model it still speaks and
//! obeys, without a voice it writes, without ears the user types.
//!
//! ```text
//! mic ─► Vad (Silero) ─► Recognizer ─► Conversation::respond ─► llama-server (stream)
//!          │ barge-in (louder threshold while speaking)          │ sentence chunks
//!          └──────────► Conversation::interrupt                  ▼
//!                                         CrispASR TTS ─► Speaker ─► speak_viseme → stage
//! ```

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::api_key;
use anyhow::bail;
use nudgeling_brain::anthropic::AnthropicProvider;
use nudgeling_brain::companion::lines;
use nudgeling_brain::embedding::EmbeddingClient;
use nudgeling_brain::gemini::GeminiProvider;
use nudgeling_brain::llm::{LlmProvider, LlmRouter, RoutedProvider};
use nudgeling_brain::memory::{MemoryQuery, MemoryStore};
use nudgeling_brain::mood::DefaultMoodEngine;
use nudgeling_brain::openai::OpenAiCompatibleProvider;
use nudgeling_protocol::{Attention, AudioUse, Language};
use nudgeling_voice::audio::{MicCapture, Speaker};
use nudgeling_voice::devices::{AudioChoices, DeviceChoice};
use nudgeling_voice::speech::{SttClient, TtsClient};
use nudgeling_voice::vad::{VAD_SAMPLE_RATE, Vad, VadConfig, VadEvent};
use nudgeling_voice::wav::resample;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{oneshot, watch};
use tokio_util::sync::CancellationToken;

use crate::association::Associations;
use crate::card_room::{self, Fit};
use crate::conversation::{Conversation, ConversationParts, Rest, Voice};
use crate::eyes::Eyes;
use crate::gist::Gist;
use crate::hearing;
use crate::ipc::StageHub;
use crate::life::SharedCompanion;
use crate::recognizer::{LightWhen, Recognizer};
use crate::recollection;
use crate::reflexes::Reflexes;
use crate::servers::{self, ManagedServer, ModelProcess};
use crate::settings::SharedSettings;
use crate::talk_over::{Heard, Looks, TalkOver, Words};
use crate::tools::VoiceTools;
use crate::voice_config::{RemoteApi, RemoteModel, VoiceConfig};
use crate::wake_word::WakeWord;

/// Running voice stack. Dropping it stops servers and audio.
#[derive(Debug)]
pub struct VoiceStack {
    /// The conversation (text entry point).
    pub conversation: Arc<Conversation>,
    /// Understands the user (None without microphone).
    pub stt: Option<Recognizer>,
    /// Whisper is set up.
    has_whisper: bool,
    /// The graphics memory is given away.
    is_resting: bool,
    /// TTS client (None without a voice).
    pub tts: Option<TtsClient>,
    servers: Vec<ManagedServer>,
    /// Names of the servers that were stopped to make room.
    stopped: Vec<&'static str>,
    /// Not all models fit on the graphics card.
    is_cramped: bool,
    config: VoiceConfig,
    data_dir: PathBuf,
    /// Whoever needs the model on this machine: for pictures, and for files.
    eyes: Vec<(Eyes, Arc<dyn LlmProvider>)>,
    model_process: ModelProcess,
    /// Ends with the stack.
    _upkeep: tokio::task::JoinSet<()>,
}

impl VoiceStack {
    /// Server names and URLs, for logs.
    #[must_use]
    pub fn server_urls(&self) -> Vec<(&'static str, String, bool)> {
        self.servers
            .iter()
            .map(|s| (s.name, s.url.clone(), s.is_owned()))
            .collect()
    }

    /// Stops the servers on the graphics card, at the latest a moment after the
    /// turn that is going on. Those that were running before stay. `false` if
    /// there was nothing to give back.
    pub async fn make_room(&mut self) -> bool {
        let is_ours = |s: &ManagedServer| s.is_owned() && ON_THE_CARD.contains(&s.name);
        if !self.servers.iter().any(is_ours) {
            self.is_resting = !self.stopped.is_empty();
            if self.is_resting {
                self.settle_ears().await;
            }
            return self.is_resting;
        }
        let deadline = Instant::now() + FINISHES_WITHIN;
        while self.conversation.is_busy() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let (ours, others) = std::mem::take(&mut self.servers)
            .into_iter()
            .partition::<Vec<_>, _>(is_ours);
        self.servers = others;
        self.stopped.extend(ours.iter().map(|s| s.name));
        self.is_cramped = false;
        self.is_resting = true;
        let stand_in = {
            let config = self.config.clone();
            tokio::task::spawn_blocking(move || route(&config, None)).await
        };
        self.tell(stand_in.ok().flatten());
        // Whatever still asks one of them would only get an error.
        self.conversation.interrupt();
        if let Some(ears) = &self.stt {
            ears.set_light(ears.light_when() != LightWhen::Never);
        }
        for server in ours {
            server.stop().await;
        }
        tracing::info!(stopped = ?self.stopped, "graphics memory is free");
        true
    }

    /// Starts the stopped servers again; `false` if one did not come back.
    /// Dropped before it is done, nothing has changed.
    pub async fn come_back(&mut self) -> bool {
        let started = Instant::now();
        let (config, data_dir) = (&self.config, self.data_dir.as_path());
        let logs = data_dir.join("logs");
        let mut wanted = self.stopped.clone();
        if self.has_whisper && !self.runs(STT) && !wanted.contains(&STT) {
            // The light one listened so far; maybe there is room again.
            wanted.push(STT);
        }
        let (fit, is_light) = plan(config, &wanted, FREES_WITHIN, self.stt.as_ref()).await;
        let is_only_ears = wanted == [STT];
        wanted.retain(|name| *name != STT || !is_light);
        let starting = wanted.iter().map(|&name| {
            let (logs, fit) = (&logs, &fit);
            async move {
                let language = config.language.as_str();
                or_without(
                    name,
                    match name {
                        LLM => servers::start_llm(&config.llm, fit, logs).await,
                        TTS => {
                            servers::start_speech(name, &config.tts, fit, language, data_dir).await
                        }
                        _ => {
                            servers::start_speech(name, &config.stt, fit, language, data_dir).await
                        }
                    },
                )
            }
        });
        let back = futures_util::future::join_all(starting).await;
        self.servers.extend(back.into_iter().flatten());
        self.is_cramped |= fit.is_cramped();
        self.is_resting = false;
        wanted.retain(|name| !self.runs(name));
        self.stopped = wanted;
        if let Some(ears) = &self.stt {
            // Better than nobody, if Whisper did not come.
            let is_light = is_light || ears.light_when() != LightWhen::Never && !self.runs(STT);
            ears.set_light(is_light);
            if is_light {
                self.stopped.retain(|name| *name != STT);
            }
        }
        if is_only_ears {
            warm_hearing(self.stt.as_ref()).await;
            return self.stopped.is_empty();
        }
        let stand_in = self.conversation.llm().filter(|_| self.lacks(LLM));
        self.tell(stand_in);
        let (warmed, (), ()) = tokio::join!(
            self.conversation.warm_up(),
            self.conversation.warm_voice(),
            warm_hearing(self.stt.as_ref()),
        );
        self.conversation.measures_voice().await;
        self.conversation.prepares_noises();
        if let Err(err) = warmed {
            tracing::warn!("prompt cache warm-up failed: {err:#}");
        }
        let secs = started.elapsed().as_secs_f32();
        tracing::info!(secs, missing = ?self.stopped, "the models are back");
        self.stopped.is_empty()
    }

    /// Lets the speech recognition listen that the user wants now: after another
    /// choice, another language, or when its pack has come. Dropped before it is
    /// done, it can be called again.
    pub async fn settle_ears(&mut self) {
        let Some(ears) = self.stt.clone() else {
            return;
        };
        let when = ears.light_when();
        if self.is_resting {
            ears.set_light(when != LightWhen::Never);
            return;
        }
        let is_light = match when {
            LightWhen::Always => true,
            LightWhen::Cramped if !self.has_whisper => true,
            LightWhen::Cramped => self.is_cramped && (self.runs(STT) || ears.is_light()),
            LightWhen::Never => false,
        };
        if is_light {
            ears.set_light(true);
            warm_hearing(Some(&ears)).await;
            let is_ours = |s: &mut ManagedServer| s.name == STT && s.is_owned();
            let whisper: Vec<_> = self.servers.extract_if(.., is_ours).collect();
            for server in whisper {
                server.stop().await;
            }
            self.stopped.retain(|name| *name != STT);
        } else if self.runs(STT) || !self.has_whisper {
            ears.set_light(false);
        } else {
            // Whisper, if there is room, or the light one after all.
            self.come_back().await;
        }
    }

    fn runs(&self, name: &str) -> bool {
        self.servers.iter().any(|server| server.name == name)
    }

    /// Nobody understands the user.
    #[must_use]
    pub fn is_deaf(&self) -> bool {
        !(self.stt.as_ref()).is_some_and(|ears| ears.is_light() || self.runs(STT))
    }

    /// Runs the models in the programs of `config` from now on. `false` if they
    /// do not work: then the ones from before are back.
    pub async fn change_programs(&mut self, config: VoiceConfig) -> bool {
        let before = std::mem::replace(&mut self.config, config);
        self.make_room().await;
        if self.come_back().await && self.answers().await {
            return true;
        }
        tracing::warn!("the new programs do not work, back to the old ones");
        self.make_room().await;
        self.config = before;
        self.come_back().await;
        false
    }

    /// Whether the models do their work, not only their servers.
    async fn answers(&self) -> bool {
        if self.servers.iter().any(|s| s.name == LLM)
            && let Err(err) = self.conversation.warm_up().await
        {
            tracing::warn!("the language model does not answer: {err:#}");
            return false;
        }
        if let Some(tts) = &self.tts {
            match tts.synthesize("Hallo!", &self.config.language, None).await {
                Ok(pcm) if !pcm.samples.is_empty() => {}
                result => {
                    let err = result.err();
                    tracing::warn!(?err, "the voice says nothing");
                    return false;
                }
            }
        }
        if let Some(stt) = self.stt.as_ref().filter(|_| !self.is_deaf())
            && let Err(err) = stt.warm_up().await
        {
            tracing::warn!("the ears hear nothing: {err:#}");
            return false;
        }
        true
    }

    /// Whether some of the models run on the processor, for lack of graphics
    /// memory.
    #[must_use]
    pub const fn is_cramped(&self) -> bool {
        self.is_cramped
    }

    /// The server `name` was stopped and is not back yet.
    #[must_use]
    pub fn lacks(&self, name: &str) -> bool {
        self.stopped.contains(&name)
    }

    /// Tells conversation and eyes what is missing.
    fn tell(&self, stand_in: Option<Arc<dyn LlmProvider>>) {
        let mind = self.lacks(LLM);
        let model = self.servers.iter().find(|server| server.name == LLM);
        self.model_process
            .set(model.and_then(ManagedServer::process_id));
        for (eyes, llm) in &self.eyes {
            if mind {
                eyes.close();
            } else {
                eyes.open(Arc::clone(llm));
            }
        }
        self.conversation.set_rest(Rest {
            mind,
            voice: self.lacks(TTS),
            stand_in,
        });
    }
}

/// Names of the servers.
pub(crate) const LLM: &str = "llm";
/// See [`LLM`].
pub const TTS: &str = "tts";
/// See [`LLM`].
pub const STT: &str = "stt";
/// They hold graphics memory; the embedding model does not.
const ON_THE_CARD: [&str; 3] = [LLM, TTS, STT];
/// A program that just ended may hold graphics memory for this long, and a game
/// or the models from before an update for longer.
const CLEARS_WITHIN: Duration = Duration::from_secs(6);
const FREES_WITHIN: Duration = Duration::from_secs(20);
/// A turn may go on this long before it is cut off to make room.
const FINISHES_WITHIN: Duration = Duration::from_secs(8);

/// Shared inputs for [`start`].
#[derive(Debug, Clone)]
pub struct VoiceDeps {
    /// Stage fan-out.
    pub hub: StageHub,
    /// Shared mood.
    pub mood: Arc<Mutex<DefaultMoodEngine>>,
    /// Long-term memory.
    pub memory: Option<Arc<dyn MemoryStore>>,
    /// Tools the model may call (window actions, memory).
    pub tools: Option<Arc<dyn VoiceTools>>,
    /// Bond, needs and alarms.
    pub companion: Option<SharedCompanion>,
    /// Does what the user asks for, and answers without a language model.
    pub reflexes: Reflexes,
    /// Have the language it speaks.
    pub settings: SharedSettings,
    /// Speakers and microphone the user chose.
    pub audio: AudioChoices,
    /// Opened if the model can see.
    pub eyes: Eyes,
    /// Gets the model on this machine, whether it sees pictures or not.
    pub reader: Eyes,
}

/// Where the models of the servers `names` go, see [`card_room::look`], and
/// whether the light speech recognition takes the place of Whisper.
async fn plan(
    config: &VoiceConfig,
    names: &[&'static str],
    patience: Duration,
    ears: Option<&Recognizer>,
) -> (Fit, bool) {
    let without: Vec<_> = names.iter().copied().filter(|name| *name != STT).collect();
    let when = ears.map_or(LightWhen::Never, Recognizer::light_when);
    if when == LightWhen::Always {
        return (card_room::look(config, &without, patience).await, true);
    }
    let fit = card_room::look(config, names, patience).await;
    if when == LightWhen::Never || !fit.is_cramped() || without.len() == names.len() {
        return (fit, false);
    }
    // What Whisper would take goes to the others.
    let fit = card_room::look(config, &without, Duration::ZERO).await;
    (fit, true)
}

/// A part that may be missing: says why in the log.
fn or_without<T>(part: &str, started: anyhow::Result<T>) -> Option<T> {
    started
        .inspect_err(|err| tracing::warn!("no {part}: {err:#}"))
        .ok()
}

/// Whether a part has everything it needs in `voice.toml`.
fn is_ready(part: &str, lacks: Option<&str>) -> bool {
    if let Some(what) = lacks {
        tracing::warn!("no {part}: set {what} in voice.toml");
    }
    lacks.is_none()
}

/// Starts servers (in parallel), the speaker and the conversation. What cannot
/// be started is left out.
///
/// # Errors
/// If a client cannot be set up at all.
pub async fn start(
    config: &VoiceConfig,
    data_dir: &Path,
    deps: VoiceDeps,
    with_stt: bool,
) -> anyhow::Result<VoiceStack> {
    let logs = data_dir.join("logs");
    let has_whisper = with_stt && is_ready("Whisper", config.stt_lacks());
    let ears = with_stt
        .then(|| recognizer(config, deps.settings.clone(), data_dir, has_whisper))
        .transpose()?;
    let wanted = if has_whisper {
        &ON_THE_CARD[..]
    } else {
        &[LLM, TTS]
    };
    let (fit, is_light) = plan(config, wanted, CLEARS_WITHIN, ears.as_ref()).await;
    let llm = async {
        if !config.llm.enabled {
            tracing::info!("the language model is switched off in voice.toml");
            return None;
        }
        if !is_ready("local language model", config.llm_lacks()) {
            return None;
        }
        or_without(
            "local language model",
            servers::start_llm(&config.llm, &fit, &logs).await,
        )
    };
    let embedding = async {
        if config.embedding.model.is_empty() {
            return None;
        }
        or_without(
            "memories by meaning, only by words",
            servers::start_embedding(&config.llm.server, &config.embedding, &logs).await,
        )
    };
    let tts = async {
        if !is_ready("voice", config.tts_lacks()) {
            return None;
        }
        or_without(
            "voice",
            servers::start_speech(TTS, &config.tts, &fit, &config.language, data_dir).await,
        )
    };
    let stt = async {
        if !has_whisper || is_light {
            return None;
        }
        or_without(
            "Whisper",
            servers::start_speech(STT, &config.stt, &fit, &config.language, data_dir).await,
        )
    };
    let (llm, tts, stt, embedding) = tokio::join!(llm, tts, stt, embedding);
    let client = embedding
        .as_ref()
        .map(|server| EmbeddingClient::new(&server.url, config.embedding.query_prefix.as_str()))
        .transpose()?;
    let mut upkeep = tokio::task::JoinSet::new();
    if let Some(client) = &client {
        let gist = Gist::new(client.clone());
        deps.reflexes.gets_gist(gist.clone());
        upkeep.spawn(gist.learn());
    }
    let associations =
        client.map(|client| Associations::new(client, config.embedding.min_similarity));
    if let (Some(associations), Some(memory)) = (&associations, &deps.memory) {
        let model = config.embedding.model.clone();
        upkeep.spawn(associations.clone().keep_up(Arc::clone(memory), model));
    }

    let speaker = tts.as_ref().and_then(|_| {
        let choice = deps.audio.of(AudioUse::Output).clone();
        or_without("audio output", Speaker::start(choice).map_err(Into::into))
    });
    let (speaker, playback) = match speaker {
        Some((speaker, playback)) => (Some(speaker), playback),
        // Nothing is ever played.
        None => (None, tokio::sync::mpsc::unbounded_channel().1),
    };
    let can_see = !config.llm.mmproj.is_empty();
    let local_llm = llm
        .as_ref()
        .map(|server| OpenAiCompatibleProvider::llama_server(&server.url, can_see))
        .transpose()?
        .map(|provider| Arc::new(provider) as Arc<dyn LlmProvider>);
    // Pictures only ever go to the model on this machine.
    let eyes: Vec<_> = local_llm
        .iter()
        .flat_map(|local| {
            let seeing = can_see.then(|| (deps.eyes.clone(), Arc::clone(local)));
            seeing
                .into_iter()
                .chain([(deps.reader.clone(), Arc::clone(local))])
        })
        .collect();
    for (eyes, local) in &eyes {
        eyes.open(Arc::clone(local));
    }
    let provider = {
        let (config, local) = (config.clone(), local_llm.clone());
        // The password store may ask the user to unlock it.
        tokio::task::spawn_blocking(move || route(&config, local)).await?
    };
    let voice = Some(config.tts.voice.clone()).filter(|v| !v.is_empty());
    let tts_client = tts
        .as_ref()
        .map(|server| TtsClient::new(&server.url, voice))
        .transpose()?
        .map(|client| client.in_pieces(config.tts.backend.starts_with("qwen3-tts")));
    let voice = tts_client.clone().zip(speaker).map(|(tts, speaker)| Voice {
        tts,
        speaker: Arc::new(speaker),
    });
    if let Some(ears) = &ears {
        // Better than nobody, if Whisper does not run.
        ears.set_light(is_light || ears.light_when() != LightWhen::Never && stt.is_none());
    }
    let model_process = ModelProcess::default();
    model_process.set(llm.as_ref().and_then(ManagedServer::process_id));
    let conversation = Conversation::new(
        ConversationParts {
            hub: deps.hub,
            llm: provider,
            local_llm,
            voice,
            persona: config.persona.clone(),
            settings: deps.settings,
            mood: deps.mood,
            memory: deps.memory,
            tools: deps.tools,
            companion: deps.companion,
            reflexes: deps.reflexes,
            temperature: config.llm.temperature,
            max_tokens: config.llm.max_tokens,
            associations,
            model_process: model_process.clone(),
        },
        playback,
    );
    // Evaluate the static prompt prefix now, not on the user's first turn.
    let (warmed, (), ()) = tokio::join!(
        conversation.warm_up(),
        conversation.warm_voice(),
        warm_hearing(ears.as_ref()),
    );
    conversation.measures_voice().await;
    conversation.prepares_noises();
    match warmed {
        Ok(took) => tracing::info!(ms = took.as_millis(), "prompt cache warmed"),
        Err(e) => tracing::warn!("prompt cache warm-up failed: {e:#}"),
    }
    let all = llm
        .into_iter()
        .chain(tts)
        .chain(stt)
        .chain(embedding)
        .collect();
    Ok(VoiceStack {
        conversation,
        stt: ears,
        has_whisper,
        is_resting: false,
        tts: tts_client,
        servers: all,
        stopped: Vec::new(),
        is_cramped: fit.is_cramped(),
        config: config.clone(),
        data_dir: data_dir.to_owned(),
        eyes,
        model_process,
        _upkeep: upkeep,
    })
}

/// Whisper, if it is set up, and the light one.
fn recognizer(
    config: &VoiceConfig,
    settings: SharedSettings,
    data_dir: &Path,
    has_whisper: bool,
) -> anyhow::Result<Recognizer> {
    let whisper = has_whisper
        .then(|| SttClient::new(servers::base_url(config.stt.port)))
        .transpose()?;
    let names = config.wake_words.iter().map(String::as_str);
    Ok(Recognizer::new(whisper, settings, data_dir)
        .with_names(names.chain([config.persona.name.as_str()])))
}

/// Lets it listen to silence: the first time takes a second.
async fn warm_hearing(stt: Option<&Recognizer>) {
    if let Some(stt) = stt {
        let _ = stt.warm_up().await;
    }
}

/// The local model, the remote one or both, as `config.remote` wants it.
fn route(
    config: &VoiceConfig,
    local: Option<Arc<dyn LlmProvider>>,
) -> Option<Arc<dyn LlmProvider>> {
    if !config.llm.enabled || !config.remote.is_allowed() {
        return local;
    }
    if !is_ready("remote language model", config.remote_lacks()) {
        return local;
    }
    let routed = with_remote(config, local.clone());
    or_without("remote language model", routed).or(local)
}

fn with_remote(
    config: &VoiceConfig,
    local: Option<Arc<dyn LlmProvider>>,
) -> anyhow::Result<Arc<dyn LlmProvider>> {
    let remote = &config.remote;
    let patience = Duration::from_secs(u64::from(remote.patience_secs.max(1)));
    let mut router = LlmRouter::new(remote.policy).with_patience(patience);
    if let Some(local) = local {
        router.register(local);
    }
    for (i, model) in std::iter::once(&remote.first)
        .chain(&remote.more)
        .enumerate()
    {
        // No other model gets the key of the first one.
        let key = if i == 0 {
            api_key::find(remote.first_key_env(), None)
        } else {
            api_key::find(&model.key_env, Some(model.host()))
        };
        if key.is_none() {
            tracing::warn!(host = model.host(), "no key for the remote model");
        }
        let id = format!("remote-{}", i + 1);
        router.register_priced(remote_provider(id, model, key)?, model.price());
    }
    Ok(Arc::new(RoutedProvider::new(router)))
}

fn remote_provider(
    id: String,
    model: &RemoteModel,
    key: Option<String>,
) -> anyhow::Result<Arc<dyn LlmProvider>> {
    let (url, name) = (model.address(), model.model.as_str());
    Ok(match model.api {
        RemoteApi::Openai => Arc::new(OpenAiCompatibleProvider::remote(id, url, name, key)?),
        RemoteApi::Anthropic => Arc::new(AnthropicProvider::new(
            id,
            url,
            name,
            model.thinking(),
            key,
        )?),
        RemoteApi::Gemini => Arc::new(GeminiProvider::new(id, url, name, model.thinking(), key)?),
    })
}

/// Options for [`self_test`].
#[derive(Debug, Clone)]
pub struct SelfTest {
    /// Lines to send as user turns. `@en` changes the figure's language.
    pub turns: Vec<String>,
    /// Synthesize a sentence and transcribe it again (TTS → STT check).
    pub roundtrip: bool,
    /// Let the model read each turn ahead, as with the microphone.
    pub read_ahead: bool,
    /// No sound, everything else as usual.
    pub muted: bool,
    /// Write an episode about the turns into this memory and print it.
    pub diary: Option<Arc<dyn MemoryStore>>,
    /// Then stop the models as for a game, start them again and talk once more.
    pub make_room: bool,
    /// Change the programs of the models, also for some that do not work.
    pub change_programs: bool,
    /// Talk to it while it speaks, and make noises. Not with the microphone.
    pub talk_over: bool,
    /// Say something with the key to talk. Not with the microphone.
    pub hold_key: bool,
    /// Listen to the microphone for this many seconds afterwards.
    pub listen_secs: u64,
}

/// Starts the voice stack, runs scripted turns and prints timings.
///
/// # Errors
/// Startup failures or a failed turn.
pub async fn self_test(
    config: &VoiceConfig,
    data_dir: &Path,
    deps: VoiceDeps,
    test: SelfTest,
) -> anyhow::Result<()> {
    let with_stt = test.roundtrip || test.talk_over || test.hold_key || test.listen_secs > 0;
    let settings = deps.settings.clone();
    let started = Instant::now();
    let mut stack = start(config, data_dir, deps, with_stt).await?;
    stack.conversation.set_muted(test.muted);
    println!(
        "servers ready after {:.1}s:",
        started.elapsed().as_secs_f32()
    );
    for (name, url, owned) in stack.server_urls() {
        println!(
            "  {name:<4} {url} {}",
            if owned { "(started)" } else { "(existing)" }
        );
    }

    if test.roundtrip {
        let (Some(stt), Some(tts)) = (&stack.stt, &stack.tts) else {
            bail!("no STT or no TTS server")
        };
        // Mix of commands, names, compounds and numbers that weak models garble.
        const GERMAN: [&str; 4] = [
            "Soll ich das Fenster ein Stück nach rechts schieben?",
            "Kannst du bitte das Visual-Studio-Fenster zweihundert Pixel nach links ziehen?",
            "Ich habe gestern eine Monstera gekauft, die braucht ziemlich viel Licht.",
            "Erinnerst du dich, dass mein Bruder Maximilian am dritten März Geburtstag hat?",
        ];
        let language = stack.conversation.language();
        let own = lines::of(language);
        let sentences = match language {
            Language::De => GERMAN,
            _ => [
                own.blossom.as_str(),
                &own.colors,
                &own.agree_in_bubble,
                &own.level_up,
            ],
        };
        let own_language = language;
        let language = language.code();
        let wake_word = WakeWord::new(&config.wake_words);
        for name in &config.wake_words {
            for sentence in [
                format!("Hey {name}, wie spät ist es?"),
                format!("{name}, tanz mal!"),
                format!("Sag mal, {name}, bist du müde?"),
            ] {
                let pcm = tts.synthesize(&sentence, language, None).await?;
                let heard = stt
                    .transcribe(&pcm.samples, pcm.sample_rate, own_language)
                    .await?
                    .text;
                let woke = wake_word.accepts(&heard, Instant::now());
                println!("wake word: said: {sentence}  heard: {heard}  woke: {woke}");
            }
        }
        for sentence in sentences {
            let t = Instant::now();
            let pcm = tts.synthesize(sentence, language, None).await?;
            let tts_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let heard = stt
                .transcribe(&pcm.samples, pcm.sample_rate, own_language)
                .await?;
            let is_user = hearing::accept(&heard, own_language, &stt.names).is_some();
            println!(
                "roundtrip: TTS {tts_ms} ms ({:.1}s audio) → STT {} ms\n  said:  {sentence}\n  heard: {} (sure: {:?}, taken as the user: {is_user})",
                pcm.duration_secs(),
                t.elapsed().as_millis(),
                heard.text,
                heard.confidence,
            );
        }
    }

    for turn in &test.turns {
        if let Some(language) = turn.strip_prefix('@').and_then(Language::from_code) {
            settings.change(|s| s.figure_language = language);
            stack.conversation.prompt_changed().await;
            println!("\nnow in {}", language.name());
            continue;
        }
        println!("\nyou: {turn}");
        if test.read_ahead {
            // As with the microphone: the user speaks for a while, then the text
            // is there about 100 ms into the 440 ms between the first pause and
            // the end of the utterance.
            let conversation = Arc::clone(&stack.conversation);
            tokio::spawn(async move { conversation.wake().await });
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
            let conversation = Arc::clone(&stack.conversation);
            let text = turn.clone();
            tokio::spawn(async move { conversation.prime(&text).await });
            tokio::time::sleep(std::time::Duration::from_millis(340)).await;
        }
        let report = stack.conversation.respond(turn).await;
        if report.without_model && stack.conversation.thinks() {
            bail!("the language model did not answer");
        }
        println!("buddy: {}", report.reply);
        println!(
            "  first token {} ms, first audio {} ms, {} chunk(s){}",
            report
                .first_token
                .map_or(-1, |d| i64::try_from(d.as_millis()).unwrap_or(-1)),
            report
                .first_audio
                .map_or(-1, |d| i64::try_from(d.as_millis()).unwrap_or(-1)),
            report.chunks,
            if report.interrupted {
                ", interrupted"
            } else {
                ""
            }
        );
    }

    if test.change_programs {
        let t = Instant::now();
        let works = stack.change_programs(config.clone()).await;
        println!("same programs: {works} ({:.1}s)", t.elapsed().as_secs_f32());
        let mut broken = config.clone();
        broken.tts.server = data_dir.join("no-such-program").display().to_string();
        let t = Instant::now();
        let works = stack.change_programs(broken).await;
        let is_back = stack.stopped.is_empty() && stack.answers().await;
        println!(
            "broken voice: {works}, the old one is back: {is_back} ({:.1}s)",
            t.elapsed().as_secs_f32()
        );
    }

    if test.make_room {
        let free = || nudgeling_desktop::graphics_memory().map(|m| m.free >> 20);
        println!("\nfree graphics memory: {:?} MiB", free());
        let t = Instant::now();
        anyhow::ensure!(stack.make_room().await, "there is nothing to stop");
        println!("room made after {} ms", t.elapsed().as_millis());
        println!("free graphics memory: {:?} MiB", free());
        println!("deaf meanwhile: {}", stack.is_deaf());
        println!(
            "the models need about {} MiB",
            stack.config.graphics_need() >> 20
        );
        let report = stack.conversation.respond("Wie geht es dir?").await;
        println!("without models: {}", report.reply);
        tokio::time::sleep(Duration::from_secs(5)).await;
        let t = Instant::now();
        anyhow::ensure!(stack.come_back().await, "not every model came back");
        println!("back after {:.1} s", t.elapsed().as_secs_f32());
        let report = stack
            .conversation
            .respond("Worüber haben wir eben geredet?")
            .await;
        anyhow::ensure!(!report.without_model, "the language model did not answer");
        println!("buddy: {}", report.reply);
    }

    if let Some(memory) = &test.diary {
        let talk = stack.conversation.talk().take_all();
        let t = Instant::now();
        let Some(llm) = stack.conversation.llm() else {
            bail!("no language model for the diary")
        };
        let llm = llm.as_ref();
        let language = stack.conversation.language();
        let now = jiff::ZonedDateTime::now();
        let written = recollection::write_episode(llm, memory, &talk, now.date(), language).await?;
        let facts = "- Einer meiner Wünsche ging in Erfüllung. (zum ersten Mal!)\n- Wir haben Ball \
                     gespielt. (3-mal)\n- Es gab etwas zu essen.";
        let today = now.date();
        let own = Some(Arc::clone(memory));
        let page = recollection::page(llm, own, today, facts, language).await?;
        println!("\nits page: {page:?}");
        let yesterday = today - jiff::ToSpan::days(1);
        let mut pages: Vec<_> = page.into_iter().map(|page| (yesterday, page)).collect();
        for m in memory.recall(&MemoryQuery::default())? {
            pages.push((yesterday, m.content));
        }
        let own = Arc::clone(memory);
        let greeting = recollection::picks_up(llm, own, pages, today, language).await?;
        println!("\nits greeting on the next day: {greeting:?}");
        println!("\ndiary after {} ms:", t.elapsed().as_millis());
        if !written {
            println!("  nothing worth keeping");
        }
        for m in memory.recall(&MemoryQuery::default())? {
            println!("  [{}] {}", m.kind.as_str(), m.content);
        }
    }

    if test.talk_over {
        Box::pin(talk_over_test(&stack)).await?;
    }

    if test.hold_key {
        Box::pin(held_talk_test(&stack)).await?;
    }

    if test.listen_secs > 0 {
        let Some(stt) = stack.stt.clone() else {
            bail!("no STT server")
        };
        let shutdown = CancellationToken::new();
        let (_always, listening) = watch::channel(Listening {
            on: true,
            barge_in: config.barge_in,
            needs_name: !config.wake_words.is_empty(),
            held: false,
        });
        let task = spawn_microphone(
            Arc::clone(&stack.conversation),
            stt,
            watch::channel(config.wake_words.clone()).1,
            listening,
            DeviceChoice::default(),
            shutdown.clone(),
        )?;
        println!("\nlistening for {} s — speak now", test.listen_secs);
        tokio::time::sleep(std::time::Duration::from_secs(test.listen_secs)).await;
        shutdown.cancel();
        let _ = task.await;
    }
    Ok(())
}

/// Says something while the key to talk is held and the microphone is off
/// otherwise, and prints whether it was answered.
async fn held_talk_test(stack: &VoiceStack) -> anyhow::Result<()> {
    let (Some(stt), Some(tts)) = (&stack.stt, &stack.tts) else {
        bail!("no STT or no TTS server")
    };
    let conversation = &stack.conversation;
    let pcm = tts.synthesize("Wie geht es dir heute?", "de", None).await?;
    let said = resample(&pcm.samples, pcm.sample_rate, VAD_SAMPLE_RATE);
    let off = Listening {
        on: false,
        barge_in: false,
        needs_name: true,
        held: false,
    };
    let (how, listening) = watch::channel(off);
    let microphone = Arc::new(Mutex::new(None));
    let opened = Arc::clone(&microphone);
    let shutdown = CancellationToken::new();
    let task = listen(
        Arc::clone(conversation),
        stt.clone(),
        Known {
            names: watch::channel(vec!["Nia".to_owned()]).1,
            heard: None,
        },
        listening,
        shutdown.clone(),
        move || {
            let (sender, chunks) = unbounded_channel();
            *opened.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
            Ok(((), chunks))
        },
    )?;
    let sender = || {
        let microphone = microphone.lock().unwrap_or_else(PoisonError::into_inner);
        microphone.clone()
    };
    conversation.interrupt();
    anyhow::ensure!(sender().is_none(), "open before the key was held");
    how.send_replace(Listening { held: true, ..off });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let open = sender().ok_or_else(|| anyhow::anyhow!("not opened by the key"))?;
    hear(&open, &said, audio_time(&said)).await;
    how.send_replace(off);
    let released = Instant::now();
    while !conversation.is_speaking() && released.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    println!(
        "key to talk: answered {} after {} ms, microphone closed: {}",
        conversation.is_speaking(),
        released.elapsed().as_millis(),
        open.is_closed()
    );
    shutdown.cancel();
    let _ = task.await;
    conversation.interrupt();
    Ok(())
}

/// What the ears make of short calls in different voices, as they reach it
/// while it speaks: with a little silence around them.
async fn calls_test(stt: &Recognizer, tts: &TtsClient) -> anyhow::Result<()> {
    const CALLS: [&str; 8] = [
        "Stopp!",
        "Halt!",
        "Still!",
        "Ruhe!",
        "Sei still!",
        "Hör auf!",
        "Stopp, stopp!",
        "Kannst du bitte mal still sein?",
    ];
    let quiet = |ms: usize| vec![0.0; VAD_SAMPLE_RATE as usize * ms / 1000];
    for voice in ["vivian", "serena", "ryan", "aiden"] {
        let tts = tts.for_another(voice);
        for said in CALLS {
            let pcm = tts.synthesize(said, "de", None).await?;
            let sound = resample(&pcm.samples, pcm.sample_rate, VAD_SAMPLE_RATE);
            let samples = [quiet(300), sound, quiet(260)].concat();
            let heard = stt
                .transcribe_expecting(
                    &samples,
                    VAD_SAMPLE_RATE,
                    Language::De,
                    hearing::calls(Language::De),
                )
                .await?;
            let is_halt = hearing::accept(&heard, Language::De, &stt.names)
                .is_some_and(|text| hearing::is_a_halt(&text));
            let verdict = if is_halt { "ok" } else { "WRONG" };
            println!(
                "call: {voice}: {said} → {} ({:?})  {verdict}",
                heard.text, heard.confidence
            );
        }
    }
    Ok(())
}

/// Plays sentences and noises into a made-up microphone while it speaks, and
/// prints when it fell silent.
async fn talk_over_test(stack: &VoiceStack) -> anyhow::Result<()> {
    const LONG: &str = "Es war einmal ein kleiner Eisbär, der wohnte ganz allein auf einer großen Scholle \
        und zählte jeden Abend die Sterne, bis ihm vor lauter Zahlen die Augen zufielen.";
    let (Some(stt), Some(tts)) = (&stack.stt, &stack.tts) else {
        bail!("no STT or no TTS server")
    };
    calls_test(stt, tts).await?;
    let conversation = &stack.conversation;
    let mut sounds = Vec::new();
    for said in [
        "Stopp, warte mal kurz.",
        "Kannst du bitte mal still sein?",
        "Stopp!",
        "Halt!",
    ] {
        let pcm = tts.synthesize(said, "de", None).await?;
        let mut samples = resample(&pcm.samples, pcm.sample_rate, VAD_SAMPLE_RATE);
        let first = samples.iter().position(|s| s.abs() > 0.02).unwrap_or(0);
        let last = samples.iter().rposition(|s| s.abs() > 0.02).unwrap_or(0);
        samples.truncate(last + 1);
        samples.drain(..first);
        sounds.push((said, true, samples));
    }
    sounds.push(("(a hum)", false, buzz(130.0, 0.4, 100.0)));
    sounds.push(("(a grunt)", false, buzz(95.0, 0.3, 0.1)));
    sounds.push(("(a buzz)", false, buzz(180.0, 0.6, 100.0)));
    let (sender, chunks) = unbounded_channel();
    let chunks = Mutex::new(Some(chunks));
    let shutdown = CancellationToken::new();
    let (_always, listening) = watch::channel(Listening {
        on: true,
        barge_in: true,
        needs_name: false,
        held: false,
    });
    let task = listen(
        Arc::clone(conversation),
        stt.clone(),
        Known {
            names: watch::channel(Vec::new()).1,
            heard: None,
        },
        listening,
        shutdown.clone(),
        move || {
            let chunks = chunks.lock().unwrap_or_else(PoisonError::into_inner).take();
            Ok(((), chunks.ok_or_else(|| anyhow::anyhow!("open already"))?))
        },
    )?;
    hear(&sender, &[], Duration::from_secs(1)).await;
    for (what, is_user, sound) in &sounds {
        // Its answer to the last one does not matter here.
        hear(&sender, &[], Duration::from_millis(500)).await;
        while conversation.is_busy() {
            conversation.interrupt();
            hear(&sender, &[], Duration::from_millis(100)).await;
        }
        let speaker = Arc::clone(conversation);
        let line = tokio::spawn(async move { speaker.say(LONG).await });
        while !conversation.is_speaking() {
            anyhow::ensure!(!line.is_finished(), "it did not speak");
            hear(&sender, &[], Duration::from_millis(20)).await;
        }
        hear(&sender, &[], Duration::from_millis(600)).await;
        let started = Instant::now();
        let silent = async {
            while conversation.is_speaking() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            started.elapsed().as_millis()
        };
        let (silent_after, ()) = tokio::join!(
            async {
                tokio::time::timeout(Duration::from_millis(2500), silent)
                    .await
                    .ok()
            },
            hear(&sender, sound, Duration::from_millis(2600)),
        );
        let verdict = if silent_after.is_some() == *is_user {
            "ok"
        } else {
            "WRONG"
        };
        let loudest = sound.iter().fold(0.0, |max: f32, s| max.max(s.abs()));
        let ms = audio_time(sound).as_millis();
        println!(
            "talked over: {what} ({ms} ms, {loudest:.2})  silent after ms: {silent_after:?}  {verdict}"
        );
        line.abort();
    }
    conversation.interrupt();
    shutdown.cancel();
    let _ = task.await;
    Ok(())
}

/// A deep sound like a voice without words, for `secs`; it fades within `fade`.
fn buzz(pitch: f32, secs: f32, fade: f32) -> Vec<f32> {
    #[allow(clippy::cast_precision_loss)]
    let rate = VAD_SAMPLE_RATE as f32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let samples = (secs * rate) as u16;
    (0..samples)
        .map(|i| f32::from(i) / rate)
        .map(|t| {
            let wave = |n: f32| (std::f32::consts::TAU * pitch * n * t).sin() / n;
            let swell = (std::f32::consts::PI * t / secs).sin();
            0.2 * swell
                * (-t / fade).exp()
                * [1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(wave).iter().sum::<f32>()
        })
        .collect()
}

/// Sends `sound` as a microphone would, in real time and with a quiet hiss, for
/// `time`.
async fn hear(microphone: &UnboundedSender<Vec<f32>>, sound: &[f32], time: Duration) {
    const CHUNK: usize = 320;
    let mut tick = tokio::time::interval(Duration::from_millis(20));
    let mut hiss: u32 = 1;
    let mut sound = sound.chunks(CHUNK);
    for _ in 0..time.as_millis() / 20 {
        tick.tick().await;
        let mut chunk = sound.next().unwrap_or_default().to_vec();
        chunk.resize(CHUNK, 0.0);
        for sample in &mut chunk {
            hiss = hiss.wrapping_mul(1_103_515_245).wrapping_add(12345);
            *sample += f32::from((hiss >> 16) as i16) / 32768.0 * 0.001;
        }
        let _ = microphone.send(chunk);
    }
}

/// Whoever talks for longer says more than "Stopp!" or "Sei still!".
const CALL: Duration = Duration::from_millis(2500);

/// A transcription started before the user was certainly done. Dropping it
/// cancels the request.
struct Draft {
    text: oneshot::Receiver<Option<String>>,
    task: tokio::task::JoinSet<()>,
}

impl Draft {
    /// With `reader` the language model reads the text ahead. If the user wants
    /// to talk, the buddy falls silent in `talk_over` before anything else.
    fn start(
        stt: Recognizer,
        samples: Vec<f32>,
        language: Language,
        reader: Option<Arc<Conversation>>,
        talk_over: Option<(TalkOver, Heard)>,
    ) -> Self {
        let (sender, text) = oneshot::channel();
        let mut task = tokio::task::JoinSet::new();
        task.spawn(async move {
            let calls = match talk_over {
                // Only what may be a command: sentences are understood anyway.
                Some(_) if audio_time(&samples) < CALL => hearing::calls(language),
                _ => &[],
            };
            let heard = stt
                .transcribe_expecting(&samples, VAD_SAMPLE_RATE, language, calls)
                .await
                .inspect_err(|e| tracing::warn!(%e, "transcription failed"))
                .ok();
            let said = heard.and_then(|heard| {
                let said = hearing::accept(&heard, language, &stt.names)
                    .filter(|said| talk_over.is_none() || !hearing::is_only_a_sound(said));
                // Never the words, only how it was decided.
                let (confidence, letters) = (heard.confidence, heard.text.chars().count());
                tracing::info!(confidence, letters, is_user = said.is_some(), "transcribed");
                said
            });
            if let Some((talk_over, heard)) = talk_over {
                let words = match &said {
                    Some(said) if hearing::is_a_halt(said) => Words::Halt,
                    Some(said) if hearing::is_a_call(said, &stt.names) => Words::Call,
                    Some(_) => Words::Some,
                    None => Words::None,
                };
                talk_over.looked(heard, words, audio_time(&samples));
            }
            let _ = sender.send(said.clone());
            if let (Some(reader), Some(text)) = (reader, said) {
                reader.prime(&text).await;
            }
        });
        Self { text, task }
    }

    /// What the user said; `None` if it was only a noise.
    async fn finish(mut self) -> Option<String> {
        let text = (&mut self.text).await.ok().flatten();
        // The model may still be reading; its turn waits for that.
        self.task.detach_all();
        text
    }
}

/// Shows that it listens while the user speaks. After sounds that were nothing
/// for it, such as a film, it does not look up any more until it is talked to.
#[derive(Default)]
struct Ears {
    /// Of the utterance that goes on, for [`Conversation::let_go`].
    attended: Option<u64>,
    /// Utterances in a row that were nothing for it.
    in_vain: Arc<AtomicU32>,
}

impl Ears {
    /// So many of them and it stops looking up.
    const PATIENCE: u32 = 2;

    /// The user begins to speak, or goes on.
    fn listen(&mut self, conversation: &Conversation) {
        if self.in_vain.load(Ordering::Relaxed) < Self::PATIENCE {
            self.attended = Some(conversation.attend(Attention::Listens));
        }
    }

    /// The user pauses.
    fn pause(&mut self, conversation: &Conversation) {
        if self.attended.is_some() {
            self.attended = Some(conversation.attend(Attention::Pauses));
        }
    }

    /// Nothing more comes.
    fn stop(&mut self, conversation: &Conversation) {
        if let Some(attended) = self.attended.take() {
            conversation.let_go(attended);
        }
    }

    /// The utterance is over: whoever finds out what it was gets this.
    fn over(&mut self) -> Heed {
        Heed {
            attended: self.attended.take(),
            in_vain: Arc::clone(&self.in_vain),
        }
    }
}

/// What it showed for one utterance.
struct Heed {
    attended: Option<u64>,
    in_vain: Arc<AtomicU32>,
}

impl Heed {
    /// `is_meant`: it answers. Otherwise it looks away again.
    fn settle(self, conversation: &Conversation, is_meant: bool) {
        if is_meant {
            self.in_vain.store(0, Ordering::Relaxed);
            return;
        }
        self.in_vain.fetch_add(1, Ordering::Relaxed);
        if let Some(attended) = self.attended {
            conversation.let_go(attended);
        }
    }
}

/// What the user threw in while it talked. It finishes first and answers then.
#[derive(Clone, Default)]
struct Asides(Arc<Mutex<Vec<String>>>);

impl Asides {
    /// A "ja" this shortly before its end answers what it said.
    const LAST_WORDS: Duration = Duration::from_millis(1500);
    /// So long without a sound it waits for the user, although it is not done.
    const SILENCE: Duration = Duration::from_millis(1200);

    fn lock(&self) -> MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until it has finished. What there is to answer then; `None` if
    /// nothing, because the user only agreed, cut it short after all, or
    /// somebody else answers it together with something newer.
    async fn after(&self, conversation: &Conversation, text: String) -> Option<String> {
        let cuts = conversation.cuts();
        let agrees = hearing::is_agreement(&text);
        if !agrees {
            self.lock().push(text.clone());
        }
        let begun = Instant::now();
        let mut heard = begun;
        loop {
            if conversation.cuts() != cuts {
                self.lock().retain(|aside| *aside != text);
                return None;
            }
            if conversation.is_heard() {
                heard = Instant::now();
            }
            if !conversation.is_busy() || heard.elapsed() >= Self::SILENCE {
                break;
            }
            if agrees && begun.elapsed() >= Self::LAST_WORDS {
                tracing::info!("the user only agreed, it goes on");
                return None;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if agrees {
            return Some(text);
        }
        let asides = std::mem::take(&mut *self.lock());
        (!asides.is_empty()).then(|| asides.join(" "))
    }
}

/// How to listen; the user may change it at any time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listening {
    /// The microphone is open.
    pub on: bool,
    /// The user can interrupt the buddy.
    pub barge_in: bool,
    /// It has to be called first, see [`WakeWord`].
    pub needs_name: bool,
    /// The user holds the key to talk: everything until it is up again is for
    /// the buddy. The microphone is open then, even if it is not `on`.
    pub held: bool,
}

/// What the user says while they hold the key to talk.
#[derive(Debug, Default)]
struct HeldTalk {
    samples: Vec<f32>,
    /// The key is up; the last word may still be on its way.
    ends: Option<Instant>,
}

impl HeldTalk {
    /// People let go a little early.
    const TAIL: Duration = Duration::from_millis(250);
    /// Shorter is a slip.
    const SHORTEST: Duration = Duration::from_millis(500);
    /// What the speech recognition takes in one piece.
    const LONGEST: Duration = Duration::from_secs(30);

    fn hear(&mut self, chunk: &[f32]) {
        if audio_time(&self.samples) < Self::LONGEST {
            self.samples.extend_from_slice(chunk);
        }
    }

    /// Waits until it is over; forever while the key is down.
    async fn over(held: Option<&Self>) {
        match held.and_then(|held| held.ends) {
            Some(end) => tokio::time::sleep_until(end.into()).await,
            None => std::future::pending().await,
        }
    }

    fn into_speech(self) -> Option<Vec<f32>> {
        (audio_time(&self.samples) >= Self::SHORTEST).then_some(self.samples)
    }
}

/// Listens to the microphone until `shutdown`: VAD → STT → conversation.
///
/// With [`Listening::barge_in`] the user can interrupt the buddy (louder threshold while
/// it speaks): it lowers its voice at once and falls silent when somebody goes
/// on talking, see [`TalkOver`]. Without it the microphone is ignored while the buddy speaks
/// and for a short tail afterwards (half duplex) — the safe choice when the
/// microphone hears the speakers.
///
/// `names` are those it answers to if it has to be called, and those the speech
/// recognition should know.
///
/// `device` is the microphone; a change of the choice counts at once.
///
/// While it is neither [`Listening::on`] nor [`Listening::held`] the device is
/// closed, not only ignored.
///
/// Without a device it waits until there is one, see [`DeviceChoice::is_there`].
///
/// # Errors
/// The microphone cannot be used at all.
pub fn spawn_microphone(
    conversation: Arc<Conversation>,
    stt: Recognizer,
    names: watch::Receiver<Vec<String>>,
    listening: watch::Receiver<Listening>,
    device: DeviceChoice,
    shutdown: CancellationToken,
) -> anyhow::Result<tokio::task::JoinHandle<()>> {
    let open = move || Ok(MicCapture::start(device.clone())?);
    let known = Known { names, heard: None };
    listen(conversation, stt, known, listening, shutdown, open)
}

/// The microphone of a device: `sender` takes what it hears (mono,
/// [`VAD_SAMPLE_RATE`]) while somebody listens.
#[derive(Debug, Clone, Default)]
pub struct FarMicrophone {
    sender: Arc<Mutex<Option<UnboundedSender<Vec<f32>>>>>,
}

impl FarMicrophone {
    /// It heard this.
    pub fn hears(&self, samples: Vec<f32>) {
        let sender = self.sender.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(sender) = sender.as_ref() {
            let _ = sender.send(samples);
        }
    }

    fn open(&self) -> UnboundedReceiver<Vec<f32>> {
        let (sender, chunks) = unbounded_channel();
        *self.sender.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
        chunks
    }
}

/// [`spawn_microphone`] with that of a device. `heard` gets the user's words
/// that it answers.
///
/// # Errors
/// Never so far.
pub fn spawn_far_microphone(
    conversation: Arc<Conversation>,
    stt: Recognizer,
    names: watch::Receiver<Vec<String>>,
    heard: UnboundedSender<String>,
    listening: watch::Receiver<Listening>,
    microphone: FarMicrophone,
    shutdown: CancellationToken,
) -> anyhow::Result<tokio::task::JoinHandle<()>> {
    let open = move || Ok(((), microphone.open()));
    let heard = Some(heard);
    let known = Known { names, heard };
    listen(conversation, stt, known, listening, shutdown, open)
}

/// Who talks with it, and who reads along.
struct Known {
    /// Those it answers to if it has to be called, and those the speech
    /// recognition should know.
    names: watch::Receiver<Vec<String>>,
    /// Gets the user's words that it answers.
    heard: Option<UnboundedSender<String>>,
}

/// [`spawn_microphone`] with whatever `open` listens to; that ends when the
/// first of the two is dropped.
fn listen<M: Send + 'static>(
    conversation: Arc<Conversation>,
    mut stt: Recognizer,
    known: Known,
    mut listening: watch::Receiver<Listening>,
    shutdown: CancellationToken,
    open: impl Fn() -> anyhow::Result<(M, UnboundedReceiver<Vec<f32>>)> + Send + Sync + 'static,
) -> anyhow::Result<tokio::task::JoinHandle<()>> {
    const ECHO_TAIL: std::time::Duration = std::time::Duration::from_millis(400);
    let Known { mut names, heard } = known;
    let mut how = *listening.borrow_and_update();
    let mut mic = if how.on || how.held {
        Some(open()?)
    } else {
        None
    };
    let open = Arc::new(open);
    let known = names.borrow_and_update().clone();
    let mut wake_word = WakeWord::new(&known);
    if !known.is_empty() {
        stt = stt.with_names(known.iter().map(String::as_str));
    }
    wake_word.set_required(how.needs_name);
    let wake_word = Arc::new(Mutex::new(wake_word));
    let lock = |wake_word: &Mutex<WakeWord>| {
        wake_word
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    };
    Ok(tokio::spawn(async move {
        let mut vad = Vad::neural(VadConfig::default());
        let mut draft: Option<Draft> = None;
        let mut talk_over: Option<(TalkOver, Looks)> = None;
        // A look at an utterance that still goes on.
        let mut part = tokio::task::JoinSet::new();
        let mut held: Option<HeldTalk> = None;
        let mut ears = Ears::default();
        let asides = Asides::default();
        let mut is_pausing = false;
        let mut was_speaking = false;
        let mut quiet_since = Instant::now();
        loop {
            let chunk = tokio::select! {
                () = shutdown.cancelled() => return,
                changed = listening.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    how = *listening.borrow_and_update();
                    wake_word
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .set_required(how.needs_name);
                    match &mut held {
                        Some(talk) if how.held => talk.ends = None,
                        Some(talk) => {
                            talk.ends.get_or_insert(Instant::now() + HeldTalk::TAIL);
                        }
                        None if how.held => {
                            held = Some(HeldTalk::default());
                            draft = None;
                            talk_over = None;
                            part.abort_all();
                            vad.reset();
                            conversation.interrupt();
                            // The key says for whom it is.
                            ears.in_vain.store(0, Ordering::Relaxed);
                            ears.listen(&conversation);
                            let conversation = Arc::clone(&conversation);
                            tokio::spawn(async move { conversation.wake().await });
                        }
                        None => {}
                    }
                    let is_wanted = how.on || held.is_some();
                    if is_wanted != mic.is_some() {
                        if !is_wanted {
                            ears.stop(&conversation);
                        }
                        close(mic.take()).await;
                        draft = None;
                        talk_over = None;
                        part.abort_all();
                        vad.reset();
                        if is_wanted {
                            let open = Arc::clone(&open);
                            mic = tokio::task::spawn_blocking(move || open())
                                .await
                                .unwrap_or_else(|err| Err(err.into()))
                                .inspect_err(|e| tracing::warn!(%e, "microphone unavailable"))
                                .ok();
                        } else {
                            tracing::info!("microphone closed");
                        }
                    }
                    continue;
                }
                () = changed(&mut names) => {
                    let known = names.borrow_and_update().clone();
                    stt = stt.with_names(known.iter().map(String::as_str));
                    wake_word
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .set_names(&known);
                    continue;
                }
                () = HeldTalk::over(held.as_ref()) => {
                    if !how.on {
                        close(mic.take()).await;
                        tracing::info!("microphone closed");
                    }
                    let speech = held.take().and_then(HeldTalk::into_speech);
                    if speech.is_none() {
                        ears.stop(&conversation);
                    }
                    if let Some(samples) = speech {
                        let heed = ears.over();
                        let conversation = Arc::clone(&conversation);
                        let wake_word = Arc::clone(&wake_word);
                        let reader = heard.clone();
                        let language = conversation.language();
                        let draft = Draft::start(stt.clone(), samples, language, None, None);
                        tokio::spawn(async move {
                            let text = draft.finish().await;
                            heed.settle(&conversation, text.is_some());
                            if let Some(text) = text {
                                answer(&conversation, &wake_word, reader.as_ref(), &text).await;
                            }
                        });
                    }
                    continue;
                }
                chunk = async {
                    match &mut mic {
                        Some((_, chunks)) => chunks.recv().await,
                        None => std::future::pending().await,
                    }
                } => match chunk { Some(c) => c, None => return },
            };
            if let Some(held) = &mut held {
                held.hear(&chunk);
                continue;
            }
            let speaking = conversation.is_heard();
            if was_speaking && !speaking {
                // Drop the echo tail of our own voice, but not what the user
                // is saying.
                if talk_over.is_none() {
                    vad.reset();
                }
                quiet_since = Instant::now();
                // Also after a typed turn, an alarm or a greeting.
                wake_word
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .talked(quiet_since);
            }
            was_speaking = speaking;
            if !how.barge_in && (speaking || quiet_since.elapsed() < ECHO_TAIL) {
                talk_over = None;
                part.abort_all();
                vad.reset();
                ears.stop(&conversation);
                continue;
            }
            vad.set_barge_in(speaking);
            for event in vad.push(&chunk) {
                match event {
                    VadEvent::SpeechStarted => {
                        if speaking {
                            let moment = TalkOver::start(conversation.clone());
                            talk_over = Some((moment, Looks::default()));
                        }
                        is_pausing = false;
                        if lock(&wake_word).is_attentive(Instant::now()) {
                            // Talked over it goes on until it is sure.
                            if !speaking {
                                ears.listen(&conversation);
                            }
                            let conversation = Arc::clone(&conversation);
                            tokio::spawn(async move { conversation.wake().await });
                        }
                    }
                    // Transcribed while waiting whether the user goes on.
                    VadEvent::Pause(samples) => {
                        is_pausing = true;
                        ears.pause(&conversation);
                        draft = Some(Draft::start(
                            stt.clone(),
                            samples,
                            conversation.language(),
                            lock(&wake_word)
                                .is_attentive(Instant::now())
                                .then(|| Arc::clone(&conversation)),
                            talk_over
                                .as_ref()
                                .map(|(moment, _)| (moment.clone(), Heard::Whole)),
                        ));
                    }
                    VadEvent::Utterance { samples, settled } => {
                        let conversation = Arc::clone(&conversation);
                        let early = draft.take().filter(|_| settled);
                        let moment = talk_over.take().map(|(moment, _)| moment);
                        is_pausing = false;
                        let heed = ears.over();
                        // All of it is more important than a piece.
                        part.abort_all();
                        let stt = stt.clone();
                        let wake_word = Arc::clone(&wake_word);
                        let reader = heard.clone();
                        let ended = Instant::now();
                        let asides = asides.clone();
                        tokio::spawn(async move {
                            let transcript = match early {
                                Some(draft) => draft.finish().await,
                                None => {
                                    let language = conversation.language();
                                    let whole = moment.clone().map(|moment| (moment, Heard::Whole));
                                    Draft::start(stt, samples, language, None, whole)
                                        .finish()
                                        .await
                                }
                            };
                            let Some(text) = transcript else {
                                heed.settle(&conversation, false);
                                return;
                            };
                            let thrown_in = moment.as_ref().is_some_and(|m| !m.is_decided());
                            // An answer is as loud as ever.
                            drop(moment);
                            let is_meant = lock(&wake_word).accepts(&text, ended);
                            let is_meant = is_meant || conversation.is_awaited(&text);
                            heed.settle(&conversation, is_meant);
                            if !is_meant {
                                tracing::debug!("not called by name");
                                return;
                            }
                            let text = if thrown_in && !conversation.is_awaited(&text) {
                                let Some(text) = asides.after(&conversation, text).await else {
                                    return;
                                };
                                text
                            } else {
                                text
                            };
                            answer(&conversation, &wake_word, reader.as_ref(), &text).await;
                        });
                    }
                }
            }
            if ears.attended.is_none()
                && vad.so_far().is_some()
                && (talk_over.as_ref()).is_some_and(|(moment, _)| moment.is_decided())
            {
                // It fell silent to hear the rest.
                ears.listen(&conversation);
            }
            if is_pausing && vad.is_voiced() {
                is_pausing = false;
                if ears.attended.is_some() {
                    ears.listen(&conversation);
                }
            }
            while part.try_join_next().is_some() {}
            // Does not wait until the user has finished.
            if let (Some((moment, looks)), Some(heard)) = (&mut talk_over, vad.so_far())
                && !moment.is_decided()
                // One at a time: a slow computer must not fall behind.
                && part.is_empty()
                && looks.is_due(audio_time(heard))
            {
                let look = Draft::start(
                    stt.clone(),
                    heard.to_vec(),
                    conversation.language(),
                    None,
                    Some((moment.clone(), Heard::Part)),
                );
                part.spawn(look.finish());
            }
        }
    }))
}

/// Closes the microphone, which waits for its thread.
async fn close<M: Send + 'static>(mic: Option<M>) {
    if let Some(mic) = mic {
        let _ = tokio::task::spawn_blocking(move || drop(mic)).await;
    }
}

/// Waits for another value; forever if there will be none.
async fn changed<T>(value: &mut watch::Receiver<T>) {
    if value.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Answers what the user said to it.
async fn answer(
    conversation: &Arc<Conversation>,
    wake_word: &Mutex<WakeWord>,
    reader: Option<&UnboundedSender<String>>,
    text: &str,
) {
    if let Some(reader) = reader {
        let _ = reader.send(text.to_owned());
    }
    tracing::info!(letters = text.chars().count(), "heard");
    let talked = || {
        wake_word
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .talked(Instant::now());
    };
    // Before too: the user may interrupt it.
    talked();
    conversation.respond(text).await;
    talked();
}

fn audio_time(samples: &[f32]) -> Duration {
    let ms = samples.len() * 1000 / VAD_SAMPLE_RATE as usize;
    Duration::from_millis(u64::try_from(ms).unwrap_or(u64::MAX))
}

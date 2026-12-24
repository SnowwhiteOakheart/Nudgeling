//! Spoken conversation: user text → streaming LLM → sentence chunks →
//! TTS → speaker + lip-sync on the stage, with barge-in.
//!
//! Pipelining: the LLM keeps streaming while finished sentences are already
//! synthesized and queued; the first sentence plays as soon as it exists.
//! Visemes are sent to the stage when a clip *actually starts playing*
//! (speaker callback), so the mouth stays in sync with what is heard.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use chrono::Local;
use futures_util::StreamExt;
use nudgeling_brain::companion::{Now, lines};
use nudgeling_brain::llm::{
    ChatMessage, ChatRequest, ContentPart, LlmChunk, LlmProvider, Role, ToolCallRequest,
};
use nudgeling_brain::memory::{Likeness, MemoryQuery, MemoryStore};
use nudgeling_brain::mood::{DefaultMoodEngine, MoodEngine, Stimulus};
use nudgeling_protocol::{DaemonToStage, Expression, Gesture, Language, MoodLabel, VisemeFrame};
use nudgeling_voice::audio::{PlaybackEvent, Speaker};
use nudgeling_voice::chunker::{SentenceChunker, speakable};
use nudgeling_voice::speech::TtsClient;
use nudgeling_voice::visemes;
use nudgeling_voice::wav::Pcm;
use tokio::sync::{Notify, mpsc};
use tokio_util::sync::CancellationToken;

use crate::association::Associations;
use crate::dice::Throw;
use crate::guessing;
use crate::ipc::StageHub;
use crate::life::{self, SharedCompanion};
use crate::plugins;
use crate::recollection::Talk;
use crate::rps::{self, Game};
use crate::settings::SharedSettings;
use crate::tools::VoiceTools;
use crate::voice_config::PersonaConfig;

/// Most past turns in the prompt (a turn = user message, tool exchange, reply);
/// beyond that only the newer half stays.
const HISTORY_TURNS: usize = 24;
/// Most text in them (bytes, very roughly three to a token).
const HISTORY_CHARS: usize = 16_000;
/// Tool call rounds per turn (call → result → reaction).
const MAX_TOOL_ROUNDS: usize = 2;

/// Outcome of one turn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TurnReport {
    /// Spoken reply (sentences that reached the speaker).
    pub reply: String,
    /// Number of spoken chunks.
    pub chunks: usize,
    /// Time from request to the first audible sample.
    pub first_audio: Option<Duration>,
    /// Time from request to the first LLM token.
    pub first_token: Option<Duration>,
    /// Barge-in or a newer turn cut this one short.
    pub interrupted: bool,
}

/// Shared state of the spoken conversation.
#[derive(Debug)]
pub struct Conversation {
    hub: StageHub,
    llm: Arc<dyn LlmProvider>,
    local_llm: Option<Arc<dyn LlmProvider>>,
    tts: TtsClient,
    persona: PersonaConfig,
    settings: SharedSettings,
    mood: Arc<Mutex<DefaultMoodEngine>>,
    memory: Option<Arc<dyn MemoryStore>>,
    speaker: Arc<Speaker>,
    temperature: f32,
    max_tokens: u32,
    tools: Option<Arc<dyn VoiceTools>>,
    companion: Option<SharedCompanion>,
    associations: Option<Associations>,
    /// Last fixed line, told to the model once so it knows what an answer
    /// like "danke" refers to.
    last_line: Mutex<Option<String>>,
    history: Mutex<Vec<Vec<ChatMessage>>>,
    talk: Mutex<Talk>,
    game: Mutex<Game>,
    guessing: Mutex<guessing::Game>,
    /// User text and the message built for it by [`Self::prime`].
    primed: Mutex<Option<(String, ChatMessage)>>,
    current: Mutex<Option<(u64, CancellationToken)>>,
    next_turn: AtomicU64,
    next_clip: AtomicU64,
    /// Visemes waiting for their clip to start playing.
    pending_visemes: Mutex<HashMap<u64, Vec<VisemeFrame>>>,
    /// clip id -> started instant, for latency measurement.
    started_at: Mutex<HashMap<u64, Instant>>,
    finished: Notify,
}

/// Construction parameters.
#[derive(Debug)]
pub struct ConversationParts {
    /// Stage fan-out.
    pub hub: StageHub,
    /// LLM backend.
    pub llm: Arc<dyn LlmProvider>,
    /// The one on this machine; only it reads ahead, that costs nothing.
    pub local_llm: Option<Arc<dyn LlmProvider>>,
    /// TTS client.
    pub tts: TtsClient,
    /// Character.
    pub persona: PersonaConfig,
    /// Has the language it speaks.
    pub settings: SharedSettings,
    /// Shared mood.
    pub mood: Arc<Mutex<DefaultMoodEngine>>,
    /// Long-term memory.
    pub memory: Option<Arc<dyn MemoryStore>>,
    /// Audio output.
    pub speaker: Arc<Speaker>,
    /// Sampling temperature.
    pub temperature: f32,
    /// Max tokens per reply.
    pub max_tokens: u32,
    /// Tools the model may call.
    pub tools: Option<Arc<dyn VoiceTools>>,
    /// Bond, needs and alarms, for the context note.
    pub companion: Option<SharedCompanion>,
    /// Finds memories by meaning.
    pub associations: Option<Associations>,
}

fn tts_style(label: MoodLabel) -> &'static str {
    match label {
        MoodLabel::Cheerful => "cheerful, friendly",
        MoodLabel::Playful => "playful, lively",
        MoodLabel::Excited => "excited, energetic",
        MoodLabel::Calm => "calm, relaxed",
        MoodLabel::Sleepy => "sleepy, soft and slow",
        MoodLabel::Bored => "a little bored",
        MoodLabel::Grumpy => "grumpy, slightly annoyed",
    }
}

/// Explains the per-turn context block in user messages.
const CONTEXT_GUIDE: &str = "\n\nJede Nutzernachricht beginnt mit einem [Kontext: …]-Block \
    (Uhrzeit, deine aktuelle Stimmung, was du über den Nutzer weißt). Er stammt nicht vom Nutzer: \
    lass ihn deinen Ton färben, zitiere ihn aber nie und erwähne ihn nicht.";

const CONTEXT_GUIDE_EN: &str = "\n\nEvery user message begins with a [Context: …] block (time, \
    your current mood, what you know about the user). It does not come from the user: let it color \
    your tone, but never quote or mention it.";

/// Appended to the system prompt when tools are available.
const TOOL_GUIDE: &str = "\n\nWerkzeuge: Wenn der Nutzer dich bittet, ein Fenster zu schieben, \
    zu ziehen oder zu bewegen, rufe move_window auf (target 'focused' für das aktive Fenster, \
    sonst ein Teil des Fenstertitels). Wenn der Nutzer dir etwas Persönliches erzählt (Name, \
    Vorlieben, Termine, Erlebnisse) oder dich bittet, dir etwas zu merken, rufe IMMER remember \
    auf, bevor du antwortest; behaupte nie, dir etwas gemerkt zu haben, ohne remember aufzurufen. \
    Behaupte nie, ein Fenster bewegt zu haben, ohne move_window in DIESER Antwort aufzurufen. \
    Für Wecker, Timer und Erinnerungen zu einer Uhrzeit rufe set_alarm auf; ohne diesen Aufruf ist kein Wecker gestellt. Wenn der Nutzer \
    dich bittet zu tanzen, zu winken oder dich zu strecken, rufe play_gesture auf. \
    Wenn ein Ergebnis mit 'not done' beginnt, ist nichts passiert: sag das ehrlich. \
    Nach einem Werkzeugaufruf kommentierst du das Ergebnis kurz und natürlich.";

const TOOL_GUIDE_EN: &str = "\n\nTools: when the user asks you to push, pull or move a window, call \
    move_window (target 'focused' for the active window, otherwise a part of the window title). \
    When the user tells you something personal (name, preferences, dates, experiences) or asks you \
    to remember something, ALWAYS call remember before you answer; never claim to have remembered \
    something without calling remember. Never claim to have moved a window without calling \
    move_window in THIS answer. For alarms, timers and reminders at a time call set_alarm; without \
    that call no alarm is set. When the user asks you to dance, wave or stretch, call play_gesture. \
    If a result begins with 'not done', nothing happened: say so honestly. After a tool call you \
    comment on the result briefly and naturally.";

/// Added to an explicit request: early in a conversation the model promised to
/// remember without calling the tool (seen with Qwen3-VL-30B).
const REMEMBER_NOW: &str = "[Rufe jetzt zuerst remember auf, sonst ist es nicht gemerkt.]";
const REMEMBER_NOW_EN: &str = "[Call remember first now, otherwise it is not remembered.]";

/// Whether the user explicitly asks to keep something in mind.
fn asks_to_remember(text: &str) -> bool {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.windows(2).any(|w| {
        matches!(
            w,
            ["merk" | "merke", "dir"]
                | ["vergiss", "nicht"]
                | ["remember", "that" | "this" | "my"]
                | ["t", "forget"]
        )
    })
}

/// What the user can ask the body for: gesture, imperatives and infinitive.
const MOVES: [(Gesture, &[&str], &str, &str); 5] = [
    (
        Gesture::Dance,
        &["tanz", "tanze", "dance"],
        "tanzen",
        "tanzt",
    ),
    (
        Gesture::Wave,
        &["wink", "winke", "wave"],
        "winken",
        "winkst",
    ),
    (
        Gesture::Bow,
        &["verbeug", "verbeuge"],
        "verbeugen",
        "verbeugst dich",
    ),
    (
        Gesture::Stretch,
        &["streck", "strecke"],
        "strecken",
        "streckst dich",
    ),
    (Gesture::Cheer, &["jubel", "juble"], "jubeln", "jubelst"),
];

/// Recognises "Tanz mal!", "Kannst du tanzen?" and "Can you dance?". The model
/// often only claims to do it, so the body starts without waiting for it.
/// Returns the gesture and a note for the model.
fn asked_move(text: &str, language: Language) -> Option<(Gesture, String)> {
    if language == Language::De {
        let (gesture, now) = asked_in_german(text)?;
        let note = format!(
            "[Du {now} schon, dein Körper macht es gerade. Rufe play_gesture nicht auf, sag nur \
             einen kurzen Satz dazu.]"
        );
        return Some((gesture, note));
    }
    let (gesture, now) = asked_in_english(text)
        .or_else(|| asked_in_german(text).map(|(gesture, _)| (gesture, "are already doing it")))?;
    let note = format!(
        "[You {now}, your body does it right now. Do not call play_gesture, only say one short \
         sentence about it.]"
    );
    Some((gesture, note))
}

fn asked_in_english(text: &str) -> Option<(Gesture, &'static str)> {
    const MOVES: [(Gesture, &str, &str); 5] = [
        (Gesture::Dance, "dance", "are already dancing"),
        (Gesture::Wave, "wave", "are already waving"),
        (Gesture::Bow, "bow", "are already bowing"),
        (Gesture::Stretch, "stretch", "are already stretching"),
        (Gesture::Cheer, "cheer", "are already cheering"),
    ];
    const BEFORE: [&str; 17] = [
        "please",
        "now",
        "and",
        "then",
        "hey",
        "hi",
        "hello",
        "ok",
        "okay",
        "so",
        "yes",
        "again",
        "just",
        "come",
        "on",
        "nudgeling",
        "s",
    ];
    /// Longer sentences are about something else.
    const MAX_WORDS: usize = 9;
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let no_request = [
        "not", "don", "never", "no", "stop", "without", "why", "how", "when", "where", "did",
    ];
    if words.len() > MAX_WORDS || has(&no_request) {
        return None;
    }
    MOVES.iter().find_map(|(gesture, word, now)| {
        let at = words.iter().position(|w| w == word)?;
        let before = at.checked_sub(1).map(|i| words[i]);
        let commanded = before.is_none_or(|w| BEFORE.contains(&w));
        let asked = has(&["can", "could", "would", "will"])
            && before.is_some_and(|w| matches!(w, "you" | "please" | "to" | "a"));
        let shown = has(&["do", "show"]) && before == Some("a");
        (commanded || asked || shown).then_some((*gesture, *now))
    })
}

fn asked_in_german(text: &str) -> Option<(Gesture, &'static str)> {
    const BEFORE: [&str; 17] = [
        "bitte",
        "mal",
        "los",
        "komm",
        "jetzt",
        "und",
        "dann",
        "doch",
        "hey",
        "hallo",
        "ok",
        "okay",
        "so",
        "ja",
        "nochmal",
        "nudgeling",
        "please",
    ];
    const ASKS: [&str; 10] = [
        "kannst",
        "könntest",
        "kannste",
        "sollst",
        "solltest",
        "würdest",
        "willst",
        "magst",
        "lass",
        "darfst",
    ];
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    if has(&[
        "nicht", "nie", "kein", "keine", "keinen", "ohne", "stopp", "hör",
    ]) {
        return None;
    }
    MOVES
        .iter()
        .find_map(|(gesture, imperatives, infinitive, now)| {
            let commanded = words.iter().enumerate().any(|(i, w)| {
                imperatives.contains(w)
                    && (i == 0
                        || BEFORE.contains(&words[i - 1])
                        || (*gesture == Gesture::Dance && has(&["zeig", "mach", "führ"])))
            });
            let asked = words.contains(infinitive)
                && has(&ASKS)
                && has(&["du", "kannste", "uns", "dich"])
                && !has(&["ich", "wo", "wann", "warum", "wie"]);
            (commanded || asked).then_some((*gesture, *now))
        })
}

/// Without this the model makes up what a window shows (seen with
/// Qwen3-VL-30B).
const LOOK_GUIDE: &str = " Du bist blind für den Bildschirm: Was in einem Fenster steht oder zu \
    sehen ist, weißt du nur durch look_at_window in DIESER Antwort. Fragt der Nutzer danach oder \
    sollst du dir etwas ansehen, rufe IMMER zuerst look_at_window auf und erfinde nie einen \
    Inhalt.";

const LOOK_GUIDE_EN: &str = " You are blind to the screen: you only know what is written or shown \
    in a window through look_at_window in THIS answer. If the user asks about that or wants you to \
    look at something, ALWAYS call look_at_window first and never make up any content.";

/// The same for the webcam.
const CAMERA_GUIDE: &str = " Genauso siehst du den Nutzer und sein Zimmer nur durch \
    look_through_camera. Zeigt er dir etwas oder fragt, wie etwas bei ihm aussieht, rufe es zuerst \
    auf.";

const CAMERA_GUIDE_EN: &str = " In the same way you see the user and their room only through \
    look_through_camera. If they show you something or ask how something looks at their place, call \
    it first.";

/// What the diary gets to see of a reply: never the contents of a window, they
/// would stay in the memory for good.
const fn diary_line(reply: &str, outside: bool, language: Language) -> &str {
    if outside {
        language.of_prompts().pick(
            "(hat dafür etwas angesehen oder ein Plugin benutzt)",
            "(looked at something for it or used a plugin)",
        )
    } else {
        reply
    }
}

/// Forgets the oldest turns once there are too many; `true` if it did. A
/// block at a time: every cut makes the model read the whole rest again (two
/// seconds and more), so it must not happen every turn.
fn trim_history(history: &mut Vec<Vec<ChatMessage>>) -> bool {
    let chars = |turn: &Vec<ChatMessage>| -> usize {
        let text = turn.iter().flat_map(|m| &m.content).map(|part| match part {
            ContentPart::Text { text } => text.len(),
            ContentPart::Image { .. } => 0,
        });
        let calls = turn.iter().flat_map(|m| &m.tool_calls);
        text.sum::<usize>() + calls.map(|c| c.arguments.to_string().len()).sum::<usize>()
    };
    let mut total: usize = history.iter().map(chars).sum();
    if history.len() <= HISTORY_TURNS && total <= HISTORY_CHARS {
        return false;
    }
    let mut dropped = 0;
    while history.len() - dropped > HISTORY_TURNS / 2 || total > HISTORY_CHARS / 2 {
        total -= chars(&history[dropped]);
        dropped += 1;
    }
    history.drain(..dropped);
    dropped > 0
}

/// Drops calls identical (name + arguments) to an earlier one in the list.
fn dedup_calls(calls: &mut Vec<ToolCallRequest>) {
    let mut seen: Vec<(String, String)> = Vec::new();
    calls.retain(|c| {
        let key = (c.name.clone(), c.arguments.to_string());
        if seen.contains(&key) {
            tracing::info!(tool = %c.name, "dropping duplicate tool call");
            false
        } else {
            seen.push(key);
            true
        }
    });
}

/// Short line spoken immediately when a tool call starts.
fn acknowledgement(tool: &str, round: usize, language: Language) -> Option<&'static str> {
    if round > 0 {
        return None;
    }
    let lines = lines::of(language);
    match tool {
        "move_window" => Some(&lines.will_do),
        "remember" => Some(&lines.will_remember),
        "set_alarm" | "play_gesture" => Some(&lines.all_right),
        "launch_app" | "forget" | "look_at_window" | "look_through_camera" => {
            Some(&lines.agree_in_bubble)
        }
        plugin if plugins::is_plugin(plugin) => Some(&lines.agree_in_bubble),
        _ => None,
    }
}

/// Whisper hallucinates these on silence/noise (TV subtitles etc.).
fn is_hallucination(text: &str) -> bool {
    let lower = text.to_lowercase();
    // One Chinese character can be an answer, one letter cannot.
    let letters = lower.chars().filter(|c| c.is_alphanumeric());
    if letters
        .map(|c| if c >= '\u{3040}' { 2 } else { 1 })
        .sum::<usize>()
        < 2
    {
        return true;
    }
    // Captions of sounds: "*Rain*", "[Musik]", "(Applaus)".
    if [('*', '*'), ('[', ']'), ('(', ')')]
        .iter()
        .any(|&(open, close)| lower.trim().starts_with(open) && lower.trim().ends_with(close))
    {
        return true;
    }
    const MARKERS: &[&str] = &[
        "untertitel",
        "vielen dank fürs zuschauen",
        "danke fürs zuschauen",
        "copyright",
        "amara.org",
        "thanks for watching",
        "thank you for watching",
        "subtitles by",
        "sous-titr",
        "subtítulos",
        "sottotitoli",
        "legendas pela",
        "субтитры",
        "продолжение следует",
        "字幕",
        "点赞",
        "ご視聴ありがとうございました",
        "시청해 주셔서 감사합니다",
    ];
    lower.len() < 80 && MARKERS.iter().any(|m| lower.contains(m))
}

impl Conversation {
    /// Creates the conversation and starts the playback-event forwarder.
    #[must_use]
    pub fn new(
        parts: ConversationParts,
        mut playback: mpsc::UnboundedReceiver<PlaybackEvent>,
    ) -> Arc<Self> {
        let this = Arc::new(Self {
            hub: parts.hub,
            llm: parts.llm,
            local_llm: parts.local_llm,
            tts: parts.tts,
            persona: parts.persona,
            settings: parts.settings,
            mood: parts.mood,
            memory: parts.memory,
            speaker: parts.speaker,
            temperature: parts.temperature,
            max_tokens: parts.max_tokens,
            tools: parts.tools,
            companion: parts.companion,
            associations: parts.associations,
            last_line: Mutex::new(None),
            history: Mutex::new(Vec::new()),
            talk: Mutex::default(),
            game: Mutex::default(),
            guessing: Mutex::default(),
            primed: Mutex::default(),
            current: Mutex::new(None),
            next_turn: AtomicU64::new(1),
            next_clip: AtomicU64::new(1),
            pending_visemes: Mutex::new(HashMap::new()),
            started_at: Mutex::new(HashMap::new()),
            finished: Notify::new(),
        });
        let weak = Arc::downgrade(&this);
        tokio::spawn(async move {
            while let Some(event) = playback.recv().await {
                let Some(this) = weak.upgrade() else { return };
                match event {
                    PlaybackEvent::Started(id) => {
                        this.lock_started().insert(id, Instant::now());
                        let frames = this.lock_visemes().remove(&id).unwrap_or_default();
                        if !frames.is_empty() {
                            tracing::debug!(clip = id, frames = frames.len(), "lip-sync sent");
                            this.hub.send(DaemonToStage::SpeakViseme {
                                utterance_id: id,
                                frames,
                            });
                        }
                    }
                    PlaybackEvent::Finished(_) => this.finished.notify_waiters(),
                }
            }
        });
        this
    }

    fn lock_visemes(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Vec<VisemeFrame>>> {
        self.pending_visemes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_started(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Instant>> {
        self.started_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `true` while audio is queued or playing.
    #[must_use]
    pub fn is_speaking(&self) -> bool {
        !self.speaker.is_idle()
    }

    /// `true` while a turn or a fixed line is prepared or spoken.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.is_speaking()
            || self
                .current
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_some()
    }

    /// The language it speaks.
    #[must_use]
    pub fn language(&self) -> Language {
        self.settings.get().figure_language
    }

    /// The language is another one: lets the model read the new prompt.
    pub async fn language_changed(&self) {
        *self.lock_primed() = None;
        if let Err(err) = self.warm_up().await {
            tracing::debug!("reading the prompt in the new language failed: {err:#}");
        }
    }

    /// TTS style for the current mood.
    fn style(&self) -> &'static str {
        tts_style(
            self.mood
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .snapshot()
                .label,
        )
    }

    /// Speaks without sound (tests).
    pub fn set_muted(&self, muted: bool) {
        self.speaker.set_muted(muted);
    }

    /// How loud it speaks, in percent.
    pub fn set_volume(&self, percent: u8) {
        self.speaker.set_volume(percent);
    }

    /// What was said since the last episode.
    pub fn talk(&self) -> MutexGuard<'_, Talk> {
        self.talk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The language model.
    pub(crate) const fn llm(&self) -> &Arc<dyn LlmProvider> {
        &self.llm
    }

    /// Queues synthesized speech; returns its clip id.
    fn enqueue(&self, pcm: &Pcm, text: &str) -> u64 {
        let id = self.next_clip.fetch_add(1, Ordering::Relaxed);
        self.lock_visemes()
            .insert(id, visemes::from_audio(pcm, text));
        self.speaker.enqueue(id, pcm);
        id
    }

    /// Forgets the current turn if it is still `turn`.
    fn clear_current(&self, turn: u64) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref().is_some_and(|(id, _)| *id == turn) {
            *current = None;
        }
    }

    /// Speaks a fixed line without the language model. Never cuts into a
    /// conversation: returns `false` if one is going on or starts before the
    /// line is ready.
    ///
    /// # Errors
    /// TTS failure.
    pub async fn say(&self, text: &str) -> anyhow::Result<bool> {
        let cancel = CancellationToken::new();
        let turn = self.next_turn.fetch_add(1, Ordering::Relaxed);
        {
            let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
            if current.is_some() || self.is_speaking() {
                return Ok(false);
            }
            *current = Some((turn, cancel.clone()));
        }
        let language = self.language().code();
        let pcm = tokio::select! {
            () = cancel.cancelled() => return Ok(false),
            pcm = self.tts.synthesize(text, language, Some(self.style())) => pcm,
        };
        let spoken = match pcm {
            Ok(_) if cancel.is_cancelled() => Ok(false),
            Ok(pcm) => {
                let clip = self.enqueue(&pcm, text);
                tracing::debug!(clip, "fixed line queued");
                *self
                    .last_line
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(text.to_owned());
                Ok(true)
            }
            Err(e) => Err(e.into()),
        };
        self.clear_current(turn);
        spoken
    }

    /// Barge-in: stops the current turn, audio and lip-sync immediately.
    pub fn interrupt(&self) {
        if let Some((_, token)) = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            token.cancel();
        }
        for id in self.speaker.stop_all() {
            self.hub
                .send(DaemonToStage::StopSpeaking { utterance_id: id });
        }
        self.lock_visemes().clear();
        self.finished.notify_waiters();
    }

    /// Filters STT output; returns `None` for noise/hallucinations.
    #[must_use]
    pub fn accept_transcript(text: &str) -> Option<String> {
        let text = text.trim();
        (!is_hallucination(text)).then(|| text.to_owned())
    }

    /// Static system prompt. Must not change between turns: llama-server
    /// reuses the KV cache only for an unchanged prompt prefix, and the tool
    /// schemas plus the whole history follow it (measured: 700–900 tokens
    /// re-evaluated per turn when the mood hint lived here).
    fn system_prompt(&self) -> String {
        let language = self.language();
        let prompts = language.of_prompts();
        let mut prompt = self.persona.prompt_in(language).to_owned();
        prompt.push_str(prompts.pick(CONTEXT_GUIDE, CONTEXT_GUIDE_EN));
        if let Some(tools) = &self.tools {
            prompt.push_str(prompts.pick(TOOL_GUIDE, TOOL_GUIDE_EN));
            let specs = tools.specs();
            for (tool, guide) in [
                ("look_at_window", prompts.pick(LOOK_GUIDE, LOOK_GUIDE_EN)),
                (
                    "look_through_camera",
                    prompts.pick(CAMERA_GUIDE, CAMERA_GUIDE_EN),
                ),
            ] {
                if specs.iter().any(|t| t.name == tool) {
                    prompt.push_str(guide);
                }
            }
        }
        if language != Language::De {
            let name = language.name();
            prompt.push_str(&format!(
                "\n\nYou speak {name}. Always answer in {name}, whatever language the user, your \
                 memories or earlier messages are in."
            ));
        }
        prompt
    }

    /// Per-turn context (mood, recalled memories), prepended to the user
    /// message so it sits at the *end* of the prompt.
    fn context_note(&self, user_text: &str, like: Option<Likeness>) -> String {
        let hint = self
            .mood
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .prompt_hint();
        let language = self.language();
        let prompts = language.of_prompts();
        let mut note = String::from(prompts.pick("[Kontext: ", "[Context: "));
        if let Some(companion) = &self.companion {
            note.push_str(&life::lock(companion).prompt_note(&Local::now()));
            note.push(' ');
        }
        note.push_str(&hint);
        let last_line = self
            .last_line
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(line) = last_line {
            let label = prompts.pick(
                "Zuletzt hast du von dir aus gesagt",
                "The last thing you said on your own",
            );
            note.push_str(&format!(" {label}: „{line}“"));
        }
        if let Some(memory) = &self.memory {
            let recalled = memory
                .recall(&MemoryQuery {
                    text: Some(user_text.to_owned()),
                    kinds: vec![],
                    limit: 4,
                    like,
                })
                .unwrap_or_default();
            if !recalled.is_empty() {
                note.push_str(prompts.pick(
                    " Was du über den Nutzer weißt:",
                    " What you know about the user:",
                ));
                for m in recalled {
                    note.push(' ');
                    note.push_str(m.content.trim_end_matches('.'));
                    note.push('.');
                }
            }
        }
        // Right before the answer: otherwise it follows the user or an
        // earlier part of the conversation into another language.
        match language {
            Language::De => note.push_str(" Antworte auf Deutsch."),
            other => note.push_str(&format!(" Answer in {}.", other.name())),
        }
        note.push(']');
        note
    }

    /// Pre-fills llama-server's KV cache with the prompt prefix (system
    /// prompt, tool schemas, history) so the next turn does not pay
    /// for evaluating it. Generates a single token; nothing is spoken or
    /// stored in the history.
    ///
    /// # Errors
    /// LLM unreachable.
    pub async fn warm_up(&self) -> anyhow::Result<Duration> {
        let started = Instant::now();
        let Some(llm) = &self.local_llm else {
            return Ok(Duration::ZERO);
        };
        let hello = self
            .language()
            .of_prompts()
            .pick("[Kontext: Start]\nHallo", "[Context: start]\nHello");
        let request = self.request(ChatMessage::text(Role::User, hello), 1);
        let mut stream = llm.stream_chat(request).await?;
        while let Some(chunk) = stream.next().await {
            if matches!(chunk, Ok(LlmChunk::Done { .. }) | Err(_)) {
                break;
            }
        }
        Ok(started.elapsed())
    }

    /// The user starts to speak: gets the graphics card out of its idle clocks
    /// while they do, so that the answer does not wait for that.
    pub async fn wake(&self) {
        if self.is_busy() {
            return;
        }
        if let Err(err) = self.warm_up().await {
            tracing::debug!("waking the model failed: {err:#}");
        }
    }

    /// Everything the model gets for `user_message`.
    fn request(&self, user_message: ChatMessage, max_tokens: u32) -> ChatRequest {
        let mut messages = vec![ChatMessage::text(Role::System, self.system_prompt())];
        messages.extend(
            self.history
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .flatten()
                .cloned(),
        );
        messages.push(user_message);
        ChatRequest {
            messages,
            tools: self.tools.as_ref().map(|t| t.specs()).unwrap_or_default(),
            temperature: self.temperature,
            max_tokens,
        }
    }

    /// What was read in a window stays on this machine if a model here can
    /// answer; it is the one that did the reading.
    fn model_for(&self, outside: bool) -> &Arc<dyn LlmProvider> {
        self.local_llm
            .as_ref()
            .filter(|_| outside)
            .unwrap_or(&self.llm)
    }

    /// The games that run without the model; what it has to know about them.
    fn play_along(&self, user_text: &str) -> Option<String> {
        self.guess_along(user_text)
            .or_else(|| self.show_hand(user_text))
            .or_else(|| self.throw(user_text))
    }

    /// Tosses a coin or rolls dice.
    fn throw(&self, user_text: &str) -> Option<String> {
        let language = self.language();
        let throw = Throw::hear(user_text, language)?;
        if let Some(gesture) = throw.gesture() {
            self.hub.send(DaemonToStage::PlayGesture { gesture });
        }
        self.hub.send(DaemonToStage::ShowBubble {
            text: throw.bubble(language),
            duration_ms: 4000,
        });
        Some(throw.note(language))
    }

    /// Takes a guess at the buddy's number.
    fn guess_along(&self, user_text: &str) -> Option<String> {
        let language = self.language();
        let event = self
            .guessing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hear(user_text, language)?;
        if let Some(gesture) = event.gesture() {
            self.hub.send(DaemonToStage::PlayGesture { gesture });
        }
        self.hub.send(DaemonToStage::ShowBubble {
            text: event.bubble(language),
            duration_ms: 4000,
        });
        if let (guessing::Event::Found { .. }, Some(companion)) = (event, &self.companion) {
            life::lock(companion).played(Now::at(&Local::now()));
        }
        Some(event.note(language))
    }

    /// Plays a round of rock-paper-scissors if the user showed a hand.
    fn show_hand(&self, user_text: &str) -> Option<String> {
        let language = self.language();
        let round = {
            let mut game = self.game.lock().unwrap_or_else(PoisonError::into_inner);
            match game.hear(user_text, language) {
                Some(round) => round,
                None => {
                    let waits = game.waits_for_hand();
                    return waits.then(|| rps::invitation(language).to_owned());
                }
            }
        };
        tracing::info!(?round, "rock-paper-scissors");
        self.hub.send(DaemonToStage::PlayGesture {
            gesture: round.gesture(),
        });
        self.hub.send(DaemonToStage::ShowBubble {
            text: lines::fill(
                &lines::of(language).shows_hand,
                &[("{hand}", round.buddy.name(language))],
            ),
            duration_ms: 4000,
        });
        if let Some(companion) = &self.companion {
            life::lock(companion).played(Now::at(&Local::now()));
        }
        Some(round.note(language))
    }

    fn lock_primed(&self) -> MutexGuard<'_, Option<(String, ChatMessage)>> {
        self.primed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets the model read `user_text` before it is certain that the user is
    /// done. If a turn with the same text follows, its prompt is in the
    /// server's cache already. Changes nothing else and may be dropped.
    pub async fn prime(&self, user_text: &str) {
        let Some(llm) = self.local_llm.as_ref().filter(|_| !self.is_busy()) else {
            return;
        };
        let message = self.user_message(user_text).await;
        *self.lock_primed() = Some((user_text.to_owned(), message.clone()));
        match llm.stream_chat(self.request(message, 1)).await {
            Ok(mut stream) => while stream.next().await.is_some() {},
            Err(err) => tracing::debug!(%err, "reading ahead failed"),
        }
    }

    async fn user_message(&self, user_text: &str) -> ChatMessage {
        let like = match &self.associations {
            Some(associations) => associations.of(user_text).await,
            None => None,
        };
        let note = self.context_note(user_text, like);
        ChatMessage::text(Role::User, format!("{note}\n{user_text}"))
    }

    /// Runs one turn. A newer turn or [`Self::interrupt`] cancels it.
    ///
    /// # Errors
    /// LLM or TTS failures before anything was spoken.
    pub async fn respond(self: &Arc<Self>, user_text: &str) -> anyhow::Result<TurnReport> {
        self.interrupt();
        let cancel = CancellationToken::new();
        let turn = self.next_turn.fetch_add(1, Ordering::Relaxed);
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = Some((turn, cancel.clone()));
        let started = Instant::now();
        self.mood
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(Stimulus::ConversationTurn);
        if let Some(companion) = &self.companion {
            life::lock(companion).talked(Now::at(&Local::now()));
        }
        self.hub.send(DaemonToStage::SetExpression {
            expression: Expression::Focused,
            weight: 0.4,
            fade_ms: 200,
        });

        let language = self.language();
        // Sent and stored identically, so the next turn hits the KV cache.
        let primed = self.lock_primed().take();
        let mut user_message = match primed {
            Some((text, message)) if text == user_text => message,
            _ => self.user_message(user_text).await,
        };
        if let Some(note) = self.play_along(user_text) {
            // At the end: what was read ahead stays valid.
            let text = format!("\n{note}");
            user_message.content.push(ContentPart::Text { text });
        } else if let Some((gesture, note)) = asked_move(user_text, language) {
            tracing::info!(?gesture, "moves as asked");
            self.hub.send(DaemonToStage::PlayGesture { gesture });
            if let (Gesture::Dance, Some(companion)) = (gesture, &self.companion) {
                life::lock(companion).played(Now::at(&Local::now()));
            }
            let text = format!("\n{note}");
            user_message.content.push(ContentPart::Text { text });
        } else if self.tools.is_some() && asks_to_remember(user_text) {
            let now = language.of_prompts().pick(REMEMBER_NOW, REMEMBER_NOW_EN);
            let text = format!("\n{now}");
            user_message.content.push(ContentPart::Text { text });
        }
        *self
            .last_line
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        let mut request = self.request(user_message.clone(), self.max_tokens);

        // TTS worker: synthesizes sentences in order and queues them.
        let (sentence_tx, mut sentence_rx) = mpsc::unbounded_channel::<String>();
        let worker = {
            let this = Arc::clone(self);
            let cancel = cancel.clone();
            tokio::spawn(async move {
                let style = this.style();
                let mut spoken: Vec<(u64, String)> = Vec::new();
                while let Some(sentence) = sentence_rx.recv().await {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let pcm = tokio::select! {
                        () = cancel.cancelled() => break,
                        pcm = this.tts.synthesize(&sentence, language.code(), Some(style)) => pcm,
                    };
                    match pcm {
                        Ok(pcm) => {
                            if cancel.is_cancelled() {
                                break;
                            }
                            spoken.push((this.enqueue(&pcm, &sentence), sentence));
                        }
                        Err(e) => tracing::warn!(%e, %sentence, "TTS failed, skipping sentence"),
                    }
                }
                spoken
            })
        };

        // LLM stream → sentence chunks. Tool calls run between rounds; the
        // follow-up round streams the spoken reaction to their results.
        let mut chunker = SentenceChunker::default();
        let mut first_token = None;
        let mut full_text = String::new();
        let mut said_anything = false;
        let mut tool_exchange: Vec<ChatMessage> = Vec::new();
        // Something others wrote is in this turn: no more tools.
        let mut outside = false;
        for round in 0..=MAX_TOOL_ROUNDS {
            let llm = self.model_for(outside);
            let asked = tokio::select! {
                () = cancel.cancelled() => break,
                asked = llm.stream_chat(request.clone()) => asked,
            };
            let mut stream = match asked {
                Ok(s) => s,
                Err(e) if round == 0 => {
                    drop(sentence_tx);
                    let _ = worker.await;
                    self.clear_current(turn);
                    self.hub.send(DaemonToStage::SetExpression {
                        expression: Expression::Neutral,
                        weight: 1.0,
                        fade_ms: 300,
                    });
                    return Err(e.into());
                }
                Err(e) => {
                    tracing::warn!(%e, "follow-up after tool call failed");
                    break;
                }
            };
            let mut round_text = String::new();
            let mut calls: Vec<ToolCallRequest> = Vec::new();
            loop {
                let chunk = tokio::select! {
                    () = cancel.cancelled() => break,
                    chunk = stream.next() => chunk,
                };
                match chunk {
                    Some(Ok(LlmChunk::TextDelta { text })) => {
                        first_token.get_or_insert_with(|| started.elapsed());
                        full_text.push_str(&text);
                        round_text.push_str(&text);
                        for sentence in chunker.push(&text) {
                            if let Some(s) = speakable(&sentence) {
                                said_anything = true;
                                let _ = sentence_tx.send(s);
                            }
                        }
                    }
                    Some(Ok(LlmChunk::ToolCall {
                        id,
                        name,
                        arguments,
                        signature,
                    })) => {
                        first_token.get_or_insert_with(|| started.elapsed());
                        // Say something right away; the follow-up round
                        // after the tool result takes a while.
                        if !said_anything && let Some(ack) = acknowledgement(&name, round, language)
                        {
                            said_anything = true;
                            let _ = sentence_tx.send(ack.to_owned());
                        }
                        calls.push(ToolCallRequest {
                            id,
                            name,
                            arguments,
                            signature,
                        });
                    }
                    Some(Ok(LlmChunk::Done { .. })) | None => break,
                    Some(Err(e)) => {
                        tracing::warn!(%e, "LLM stream error");
                        break;
                    }
                }
            }
            if cancel.is_cancelled() || calls.is_empty() || round == MAX_TOOL_ROUNDS {
                break;
            }
            let Some(tools) = &self.tools else { break };
            // Models sometimes emit the same call twice in one round; running
            // it twice would push the window twice as far.
            dedup_calls(&mut calls);
            // Speak what was said before the call ("Klar, ich schieb!") right away.
            if let Some(rest) = chunker.finish().as_deref().and_then(speakable) {
                let _ = sentence_tx.send(rest);
            }
            let call_message = ChatMessage::assistant_tool_calls(round_text, calls.clone());
            tool_exchange.push(call_message.clone());
            request.messages.push(call_message);
            for call in calls {
                // Talking over it also takes back a question to the user.
                let result = if outside {
                    tracing::warn!(tool = %call.name, "refused after content of others");
                    "not done: no other tools after a look or a plugin, the user has to ask again"
                        .into()
                } else {
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => "not done: the user interrupted you".into(),
                        result = tools.call(&call.name, &call.arguments) => result,
                    }
                };
                // Later turns can run tools again, so they only see that it
                // looked, and what it said about it.
                let kept = if tools.is_outside(&call.name) {
                    outside = true;
                    "this is over, you told the user about it".to_owned()
                } else {
                    result.clone()
                };
                tool_exchange.push(ChatMessage::tool_result(call.id.clone(), kept));
                request
                    .messages
                    .push(ChatMessage::tool_result(call.id, result));
            }
        }
        if !cancel.is_cancelled()
            && let Some(rest) = chunker.finish().as_deref().and_then(speakable)
        {
            let _ = sentence_tx.send(rest);
        }
        drop(sentence_tx);
        let spoken = worker.await.unwrap_or_default();
        self.hub.send(DaemonToStage::SetExpression {
            expression: Expression::Focused,
            weight: 0.0,
            fade_ms: 300,
        });

        // Wait until everything queued was heard (or the turn got cut).
        while !cancel.is_cancelled() && !self.speaker.is_idle() {
            tokio::select! {
                () = cancel.cancelled() => {}
                () = self.finished.notified() => {}
                () = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
        }

        let interrupted = cancel.is_cancelled();
        let started_map = self.lock_started();
        let first_audio = spoken
            .first()
            .and_then(|(id, _)| started_map.get(id))
            .map(|t| t.duration_since(started));
        let heard: Vec<&str> = spoken
            .iter()
            .filter(|(id, _)| started_map.contains_key(id))
            .map(|(_, s)| s.as_str())
            .collect();
        drop(started_map);
        let mut reply = heard.join(" ");
        if interrupted && !reply.is_empty() {
            reply.push_str(" —");
        }

        {
            // Keep tool calls and results in the history: without them the
            // model learns to *claim* actions ("das Fenster ist verschoben")
            // without calling the tool. Whole turns are dropped together so
            // no tool result is left without its call.
            let mut turn_messages = vec![user_message];
            turn_messages.extend(tool_exchange);
            turn_messages.push(ChatMessage::text(
                Role::Assistant,
                if reply.is_empty() {
                    full_text.trim().to_owned()
                } else {
                    reply.clone()
                },
            ));
            let mut history = self.history.lock().unwrap_or_else(PoisonError::into_inner);
            history.push(turn_messages);
            if trim_history(&mut history) {
                let this = Arc::clone(self);
                // Read the shorter history now, not when the user talks again.
                tokio::spawn(async move {
                    if let Err(err) = this.warm_up().await {
                        tracing::debug!("reading the shorter history failed: {err:#}");
                    }
                });
            }
        }
        if !reply.is_empty() {
            self.talk()
                .add(user_text, diary_line(&reply, outside, language));
        }
        self.clear_current(turn);
        let report = TurnReport {
            reply,
            chunks: spoken.len(),
            first_audio,
            first_token,
            interrupted,
        };
        tracing::info!(
            first_token_ms = report.first_token.map(|d| d.as_millis()),
            first_audio_ms = report.first_audio.map(|d| d.as_millis()),
            chunks = report.chunks,
            interrupted,
            "turn finished"
        );
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_tool_calls_are_dropped() {
        let call = |id: &str, dir: &str| ToolCallRequest {
            id: id.into(),
            name: "move_window".into(),
            arguments: serde_json::json!({"direction": dir}),
            signature: None,
        };
        let mut calls = vec![call("a", "right"), call("b", "right"), call("c", "left")];
        dedup_calls(&mut calls);
        let ids: Vec<&str> = calls.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
    }

    #[test]
    fn diary_never_sees_what_was_in_a_window() {
        assert_eq!(diary_line("Hallo!", false, Language::De), "Hallo!");
        assert!(
            !diary_line("Da steht: Kontostand 12 Euro", true, Language::De).contains("Kontostand")
        );
    }

    #[test]
    fn noise_is_not_answered() {
        for text in ["Untertitelung des ZDF, 2020", "*Rain*", "[Musik]", " . "] {
            assert!(is_hallucination(text), "{text}");
        }
        assert!(!is_hallucination("Spiel mal Musik (aber leise)."));
    }

    #[test]
    fn hears_a_request_to_remember() {
        for text in [
            "Merk dir bitte: Ich trinke gern Tee.",
            "Und merke dir, dass Mimi eine Katze ist.",
            "Vergiss nicht, dass ich morgens jogge.",
        ] {
            assert!(asks_to_remember(text), "{text}");
        }
        for text in [
            "Ich trinke gern Tee.",
            "Vergiss das wieder.",
            "Was merkst du?",
        ] {
            assert!(!asks_to_remember(text), "{text}");
        }
    }

    #[test]
    fn hears_when_it_should_move() {
        for text in [
            "Tanz!",
            "Tanz mal für mich",
            "Bitte tanze",
            "Kannst du tanzen?",
            "Lass uns tanzen",
            "Zeig mir einen Tanz",
            "Hey Nudgeling, tanz mal!",
        ] {
            assert_eq!(
                asked_move(text, Language::De).map(|m| m.0),
                Some(Gesture::Dance),
                "{text}"
            );
        }
        assert_eq!(
            asked_move("Wink mal", Language::De).map(|m| m.0),
            Some(Gesture::Wave)
        );
        assert_eq!(
            asked_move("Verbeuge dich", Language::De).map(|m| m.0),
            Some(Gesture::Bow)
        );
        for text in [
            "Tanz nicht!",
            "Hör auf zu tanzen",
            "Der Tanz war schön",
            "Ich war gestern tanzen",
            "Kannst du mir sagen, wo ich tanzen lernen kann?",
            "Ich winke dir",
        ] {
            assert_eq!(asked_move(text, Language::De), None, "{text}");
        }
    }

    #[test]
    fn hears_english_unless_it_speaks_german() {
        let moves = |text, language| asked_move(text, language).map(|m| m.0);
        for (text, gesture) in [
            ("Dance!", Gesture::Dance),
            ("Can you dance for me?", Gesture::Dance),
            ("Could you please wave?", Gesture::Wave),
            ("Show me a bow", Gesture::Bow),
            ("Let's dance!", Gesture::Dance),
            ("Do a dance", Gesture::Dance),
            ("Tanz mal", Gesture::Dance),
        ] {
            assert_eq!(moves(text, Language::En), Some(gesture), "{text}");
        }
        for text in [
            "Don't dance!",
            "The dance was nice",
            "Did you wave at me?",
            "A heat wave is coming",
        ] {
            assert_eq!(moves(text, Language::En), None, "{text}");
        }
        assert_eq!(moves("Can you stretch?", Language::De), None);
        let (_, note) = asked_move("Dance!", Language::Fr).expect("a move");
        assert!(note.starts_with("[You are already dancing"), "{note}");
        assert!(asks_to_remember("Please don't forget my birthday"));
    }

    #[test]
    fn history_is_cut_in_blocks() {
        let turn = |text: &str| vec![ChatMessage::text(Role::User, text)];
        let mut history = Vec::new();
        let mut cuts = 0;
        for i in 0..HISTORY_TURNS * 3 {
            history.push(turn(&format!("{i}")));
            cuts += usize::from(trim_history(&mut history));
            assert!((1..=HISTORY_TURNS).contains(&history.len()));
        }
        assert!(cuts <= 4, "{cuts} cuts");
        // The newest stay.
        let last = format!("{}", HISTORY_TURNS * 3 - 1);
        assert_eq!(history.last(), Some(&turn(&last)));

        // Few but long ones are cut too, even a single one.
        let mut history = vec![turn("alt"), turn(&"x".repeat(HISTORY_CHARS + 1))];
        assert!(trim_history(&mut history));
        assert!(history.is_empty());
    }

    #[test]
    fn filters_whisper_hallucinations() {
        assert!(Conversation::accept_transcript("Untertitel im Auftrag des ZDF, 2021").is_none());
        assert!(Conversation::accept_transcript(" . ").is_none());
        assert_eq!(
            Conversation::accept_transcript(" Schieb das Fenster nach rechts. ").as_deref(),
            Some("Schieb das Fenster nach rechts.")
        );
    }
}

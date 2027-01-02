//! Wiring of all subsystems (`nudgeling-daemon run`) and the end-to-end demo
//! (`nudgeling-daemon demo-push`).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use jiff::tz::TimeZone;
use jiff::{ToSpan as _, ZonedDateTime};
use nudgeling_brain::companion::alarms::{AlarmWish, ClockTime};
use nudgeling_brain::companion::appointments::AppointmentWish;
use nudgeling_brain::companion::lines;
use nudgeling_brain::companion::needs::Temperament;
use nudgeling_brain::companion::profile::About;
use nudgeling_brain::companion::recurrence::{Repeat, Weekdays};
use nudgeling_brain::companion::{CompanionState, Now, Reaction, book};
use nudgeling_brain::dates;
use nudgeling_brain::llm::LlmProvider;
use nudgeling_brain::memory::{MemoryStore, SqliteMemoryStore};
use nudgeling_brain::mood::{DefaultMoodEngine, MoodEngine, Personality, Stimulus};
use nudgeling_desktop::{
    Autostart, DesktopAdapter, HotKey, KeyChord, SystemCamera, Tray, TrayEvent, WindowInfo,
    can_watch_keys, platform_adapter,
};
use nudgeling_protocol::{
    Accessory, ActionOutcome, AudioUse, DaemonToStage, Descent, DropUse, Ears, FoleySound,
    HorizontalDirection, KeyUse, LookTarget, MemoryItem, QuietHours, ScreenPoint, SearchProblem,
    Secret, SheetPart, SheetWish, StageToDaemon, Together, UiLanguage, VoiceProblem, VoiceState,
    WindowId,
};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::{Notify, watch};
use tokio_util::sync::CancellationToken;

use crate::actions::{ActionConfig, ActionRunner, InteractionKind, WindowAction};
use crate::api_key;
use crate::apps::{AppList, ProcessLauncher};
use crate::audio_devices::AudioSettings;
use crate::backup::{self, Backups};
use crate::closet::{Closet, Order, Piece};
use crate::confirm::{Confirmer, Decision};
use crate::console::{self, ConsoleCommand, ExploreWish};
use crate::conversation::Conversation;
use crate::devices::Devices;
use crate::discretion::{self, Discretion};
use crate::drops::{self, Kind};
use crate::ear_packs::EarPacks;
use crate::everyday::{Everyday, Mode};
use crate::eyes::{Eyes, View as EyesView};
use crate::figure_voices::FigureVoices;
use crate::files::Files;
use crate::foley;
use crate::identity::{self, Identity};
use crate::ipc::{IpcServer, StageHub};
use crate::life::{self, Knock, Life};
use crate::more_figures::{self, Offer};
use crate::narrowed;
use crate::noises::Noise;
use crate::notepad::{Notepad, Work, aloud};
use crate::packs::Shelf;
use crate::perch::Percher;
use crate::photos::Photos;
use crate::playtime::{self, Playtime, Room};
use crate::plugins::Plugins;
use crate::recollection;
use crate::reflexes::Reflexes;
use crate::settings::{Noticing, Settings, SharedSettings};
use crate::shortcuts::{Choosing, Chosen, Follower, OneShot, Wanted};
use crate::stage_process::{self, End, Patience, StageCommand};
use crate::talks;
use crate::tools::{ToolRegistry, VoiceTools};
use crate::tray::{View, Wish};
use crate::updates;
use crate::updates::itself::Way;
use crate::visit::Visits;
use crate::visit::door::{Bell, Door};
use crate::voice::{self, Listening, VoiceDeps, VoiceStack};
use crate::voice_config::{PersonaConfig, VoiceConfig};
use crate::voice_tools::{DesktopTools, NotepadOrder, RestrictedDesktop};
use crate::wardrobe::{self, Parts};
use crate::weather::{Weather, WeatherError};

mod household;

use crate::web_search::Search;
use household::{Far, Household};

/// Pointer updates for a stage that cannot see the mouse itself.
const CURSOR_TICK: Duration = Duration::from_millis(66);
/// Interval of the mood decay/swing tick.
const MOOD_TICK: Duration = Duration::from_secs(15);
/// So long it asks what to do with something the user dropped.
const OFFERS_FOR: Duration = Duration::from_secs(60);
/// How long it sits on a window when told to.
const SIT_ON_COMMAND: Duration = Duration::from_secs(300);

/// Configuration for [`run`].
#[derive(Debug, Clone)]
pub struct DaemonConfig {
    /// IPC listen address (loopback).
    pub ipc_addr: SocketAddr,
    /// Directory for `memory.sqlite3`.
    pub data_dir: PathBuf,
    /// Directory for the copies of the memory if they are to outlive
    /// `data_dir`; `None`: in there.
    pub kept_dir: Option<PathBuf>,
    /// Read developer commands from stdin.
    pub console: bool,
    /// Character traits.
    pub personality: Personality,
    /// Nature of its idle life.
    pub temperament: Temperament,
    /// Start the voice loop (servers, speaker, microphone) from `voice.toml`.
    pub voice: bool,
    /// Start the stage and look after it. If the user closes it, everything ends.
    pub stage: Option<StageCommand>,
    /// Without a figure there is no way to talk to the program or to end it:
    /// stop if the stage cannot be kept running.
    pub needs_stage: bool,
    /// Entry that starts it with the user's session; `None`: not to be changed.
    pub autostart: Option<Autostart>,
    /// Show an icon beside the clock, where the system has such a place.
    pub tray: bool,
    /// The keys the user chose work everywhere.
    pub watches_keys: bool,
    /// What happens if there is a newer version; `None`: nobody looks for one.
    pub updates_itself: Option<Way>,
    /// Where the user's own devices come in; closed as long as there are none.
    /// `None`: never.
    pub devices: Option<SocketAddr>,
}

/// Why [`run`] ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// The user wanted it to.
    Quit,
    /// It has to start again to go back to an older memory.
    Restart,
    /// This installer of a newer version is to replace it, see
    /// [`updates::itself::hand_over`].
    Update(PathBuf),
}

/// Something dropped that waits for an answer, and the number of the question.
type Offered = (u64, Option<(Kind, PathBuf)>);

/// Shared handles used by command execution and event handling.
#[derive(Debug, Clone)]
struct Ctx {
    desktop: Arc<dyn DesktopAdapter>,
    hub: StageHub,
    runner: Arc<ActionRunner>,
    mood: Arc<Mutex<DefaultMoodEngine>>,
    memory: Option<Arc<dyn MemoryStore>>,
    life: Life,
    /// One for all questions: their numbers must differ.
    confirmer: Confirmer,
    /// Folder of the figures the user added or loaded.
    figures: PathBuf,
    /// What can be loaded, once the user looked.
    offered_figures: Arc<Mutex<Vec<Offer>>>,
    /// One is being asked about or on its way.
    loading_figures: Arc<AtomicBool>,
    /// Folder of the content folders.
    packs: PathBuf,
    /// It looks at what the user dropped onto it.
    has_drop: Arc<AtomicUsize>,
    /// The user has to say what to do with it.
    offered_drop: Arc<Mutex<Offered>>,
    /// Texts they write together.
    notepad: Notepad,
    /// Sees once the models are up.
    eyes: Eyes,
    /// The content folders.
    shelf: Shelf,
    /// `name` of the thing it wears.
    worn: Arc<Mutex<Option<String>>>,
    /// What it knows about its clothes.
    closet: Closet,
    /// What it is called and looks like.
    identity: Identity,
    /// The user's appointments, and what holds it back.
    everyday: Everyday,
    /// The user invites a friend.
    invitation: Arc<Notify>,
    /// The user asks for newer versions of the programs.
    wants_updates: Arc<Notify>,
    /// The same for Nudgeling itself, which comes first.
    wants_version: Arc<Notify>,
    updates_itself: Option<Way>,
    /// Somebody looks after the programs of the models.
    has_models: Arc<AtomicBool>,
    settings: SharedSettings,
    /// Voice and pace of each figure.
    figure_voices: FigureVoices,
    /// Speakers and microphone the user chose.
    audio: AudioSettings,
    /// At the place the user named.
    weather: Weather,
    /// The web search with the user's key.
    search: Search,
    autostart: Option<Autostart>,
    /// How the microphone is used.
    listening: Arc<watch::Sender<Listening>>,
    /// The user holds the key to talk.
    talks: Arc<AtomicBool>,
    /// What the user is choosing a key for.
    wanted_key: Arc<watch::Sender<Wanted>>,
    voice: Arc<Mutex<VoiceNow>>,
    /// A game needs the graphics card and the models make room.
    playing: Arc<watch::Sender<bool>>,
    /// Its ears are away together with the models.
    is_deaf: Arc<AtomicBool>,
    /// Another speech recognition may have to listen, see [`VoiceStack::settle_ears`].
    ears_changed: Arc<Notify>,
    /// A pack for it may have to be loaded.
    ears_wanted: Arc<Notify>,
    /// What it does and answers without a language model.
    reflexes: Reflexes,
    /// Whether the stage uses the leaner renderer.
    lean_graphics: Arc<watch::Sender<bool>>,
    shutdown: CancellationToken,
    /// Copies of the memory.
    backups: Backups,
    /// The program is to start again after the shutdown.
    restart: Arc<AtomicBool>,
    /// It takes over after the shutdown.
    installer: Arc<OnceLock<PathBuf>>,
    /// It only writes. Not stored: after a start it can be heard.
    muted: Arc<AtomicBool>,
    /// What it has to tell about its memory once somebody can see it.
    news: Arc<Mutex<Option<String>>>,
    /// Folder of the logs.
    logs: PathBuf,
    /// Set once the voice stack is up.
    conversation: Arc<OnceLock<Arc<Conversation>>>,
    /// The user's phone and the like, once the door for them is there.
    devices: Arc<OnceLock<Devices>>,
    /// Voice and ears of the device that has the figure.
    far: Arc<Far>,
}

/// How the voice is doing.
#[derive(Debug, Clone, Copy)]
struct VoiceNow {
    state: VoiceState,
    /// It has speech recognition.
    can_listen: bool,
    /// A language model answers.
    thinks: bool,
    /// Not all models fit into the graphics memory.
    is_cramped: bool,
}

impl VoiceNow {
    /// Neither voice nor ears nor model.
    const fn without(state: VoiceState) -> Self {
        Self {
            state,
            can_listen: false,
            thinks: false,
            is_cramped: false,
        }
    }

    /// The same without the devices that are not there.
    fn with_devices(self, has_speakers: bool, has_microphone: bool) -> Self {
        let speaks = self.state == VoiceState::Ready;
        Self {
            state: if speaks && !has_speakers {
                VoiceState::Failed
            } else {
                self.state
            },
            can_listen: self.can_listen && has_microphone,
            ..self
        }
    }
}

impl Ctx {
    /// Answers `text`, with a fixed line as long as the voice stack is not
    /// running.
    fn talk(&self, text: String) {
        match self.conversation.get() {
            Some(conversation) => {
                let conversation = Arc::clone(conversation);
                tokio::spawn(async move {
                    conversation.respond(&text).await;
                });
            }
            None => {
                let this = self.clone();
                tokio::spawn(async move {
                    let line = this.answers_alone(&text).await;
                    this.says(line);
                });
            }
        }
    }

    fn says(&self, line: String) {
        self.life.react(Reaction {
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// What it answers while the voice stack is not running.
    async fn answers_alone(&self, text: &str) -> String {
        let now = Now::at(&ZonedDateTime::now());
        life::lock(self.life.companion()).talked(now);
        life::lock(self.life.companion()).hears_about(now, text);
        self.apply_mood(Stimulus::ConversationTurn);
        let tone = self.reflexes.hear_tone(text);
        if let Some(stimulus) = tone.and_then(|t| t.stimulus) {
            self.apply_mood(stimulus);
        }
        let is_loading = self.voice().state == VoiceState::Loading;
        let excuse = is_loading.then(|| waking_up(self.settings().ui_language));
        let reply = self.reflexes.reply(text).await;
        self.reflexes.until_shown().await;
        match excuse {
            Some(excuse) if !reply.understood => excuse.to_owned(),
            _ => reply.line,
        }
    }

    /// How it is with the devices that are there right now.
    fn voice(&self) -> VoiceNow {
        let devices = self.audio.choices();
        self.voice_apart().with_devices(
            devices.of(AudioUse::Output).is_there(),
            devices.of(AudioUse::Input).is_there(),
        )
    }

    /// How it would be with all devices.
    fn voice_apart(&self) -> VoiceNow {
        *self.voice.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send_voice(&self) {
        let VoiceNow {
            state,
            can_listen,
            thinks,
            is_cramped,
        } = self.voice();
        let problem = if state != self.voice_apart().state {
            Some(VoiceProblem::NoSpeakers)
        } else {
            is_cramped.then_some(VoiceProblem::LittleMemory)
        };
        self.hub.send(DaemonToStage::VoiceStatus {
            state,
            can_listen,
            thinks,
            problem,
        });
    }

    fn set_voice(&self, now: VoiceNow) {
        *self.voice.lock().unwrap_or_else(PoisonError::into_inner) = now;
        self.send_voice();
    }
}

/// What it shows while the language model loads, if it does not know better.
const fn waking_up(language: UiLanguage) -> &'static str {
    language.pick(
        "Einen Moment noch, ich werde gerade erst wach.",
        "One moment, I am just waking up.",
        "等一下，我才刚刚醒来。",
    )
}

/// The time of a minute of the day.
const fn clock_at(minute: u16) -> ClockTime {
    ClockTime {
        hour: minute as u32 / 60,
        minute: minute as u32 % 60,
    }
}

/// How `settings` want the microphone used. Put away or without speech
/// recognition it does not listen.
const fn listening(settings: &Settings, is_away: bool, is_held: bool) -> Listening {
    Listening {
        on: settings.microphone && !is_away,
        barge_in: settings.barge_in,
        needs_name: settings.needs_name,
        held: is_held && !is_away,
    }
}

/// Does what meetings and modes ask for, whoever switched them, and stores the
/// settings that were changed by voice.
async fn follow_day(ctx: Ctx) {
    const TICK: Duration = Duration::from_millis(500);
    let mut before = None;
    let mut stored = ctx.settings();
    let modes = |s: &Settings| (s.stays_on_monitor, s.home, s.in_public, s.still_in_public);
    loop {
        let held = ctx.everyday.discretion();
        if before != Some(held) {
            if let Err(err) = ctx.hold_back(before, held).await {
                tracing::warn!("settings not stored: {err:#}");
            }
            before = Some(held);
        }
        let settings = ctx.settings();
        if modes(&settings) != modes(&stored) {
            if let Err(err) = ctx.change_settings(|_| {}).await {
                tracing::warn!("settings not stored: {err:#}");
            }
            stored = settings;
        }
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            () = tokio::time::sleep(TICK) => {}
        }
    }
}

/// The long-term memory in the data directory.
pub const MEMORY_FILE: &str = "memory.sqlite3";

/// Fact with the file name of the chosen model.
pub const AVATAR_KEY: &str = "avatar";

/// Fact with the name of the thing from a content folder it wears.
const THING_KEY: &str = "thing";
/// The names of the content folders the user switched off, one a line.
const PACKS_OFF_KEY: &str = "packs_off";

/// A plain file name, nothing that leads to another folder.
fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 255 && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// The latest tool calls, for the console.
async fn audit_text(ctx: &Ctx) -> String {
    const ROWS: usize = 15;
    let Some(memory) = ctx.memory.clone() else {
        return "error: no memory database".into();
    };
    match tokio::task::spawn_blocking(move || memory.tool_calls(ROWS)).await {
        Ok(Ok(rows)) if rows.is_empty() => "no tool calls yet".into(),
        Ok(Ok(rows)) => rows
            .iter()
            .rev()
            .map(|r| {
                let time = dates::local(r.ts_ms, &TimeZone::system())
                    .map(|t| t.strftime("%d.%m. %H:%M:%S").to_string())
                    .unwrap_or_default();
                format!(
                    "{time}  {} {} [{}: {}] {}",
                    r.tool, r.args, r.tier, r.decision, r.result
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Ok(Err(err)) => format!("error: {err}"),
        Err(err) => format!("error: {err}"),
    }
}

/// What the menu shows of the memory, newest first.
async fn memory_items(ctx: &Ctx) -> anyhow::Result<Vec<MemoryItem>> {
    const SHOWN: usize = 50;
    let language = ctx.settings().ui_language;
    let mut items = about_user(life::lock(ctx.life.companion()).state(), language);
    let Some(memory) = ctx.memory.clone() else {
        return Ok(items);
    };
    let newest = tokio::task::spawn_blocking(move || memory.newest(SHOWN)).await??;
    items.extend(newest.into_iter().map(|m| MemoryItem {
        id: m.id,
        text: m.content,
    }));
    Ok(items)
}

/// What it knows about the user and wants to ask, for the menu.
fn about_user(state: &CompanionState, language: UiLanguage) -> Vec<MemoryItem> {
    let known = state.profile.iter().map(|(about, text)| MemoryItem {
        id: number_of(about),
        text: format!("{}: {text}", about.name(language)),
    });
    let open = state.open_topics.iter().map(|topic| MemoryItem {
        id: number_of_topic(topic.id),
        text: topic.describe(language),
    });
    known.chain(open).collect()
}

/// What it knows about the user has numbers below zero in the menu.
fn number_of(about: About) -> i64 {
    -1 - about as i64
}

/// Open topics are below those.
const TOPICS_FROM: i64 = -1000;

fn number_of_topic(id: u32) -> i64 {
    TOPICS_FROM - i64::from(id)
}

/// The newest memories with their numbers.
async fn memories_text(ctx: &Ctx) -> String {
    let Some(memory) = ctx.memory.clone() else {
        return "error: no memory".to_owned();
    };
    match tokio::task::spawn_blocking(move || memory.newest(30)).await {
        Ok(Ok(memories)) if memories.is_empty() => "remembers nothing yet".to_owned(),
        Ok(Ok(memories)) => memories
            .iter()
            .map(|m| format!("{:>6}  {:<10} {}", m.id, m.kind.as_str(), m.content))
            .collect::<Vec<_>>()
            .join("\n"),
        Ok(Err(err)) => format!("error: {err}"),
        Err(err) => format!("error: {err}"),
    }
}

async fn forget(ctx: &Ctx, id: i64) -> String {
    if let Some(about) = About::ALL.into_iter().find(|a| number_of(*a) == id) {
        life::lock(ctx.life.companion()).forget_user(Some(about));
        ctx.backups.forget();
        return format!("{id} forgotten");
    }
    if id <= TOPICS_FROM {
        let topic = u32::try_from(TOPICS_FROM - id).ok();
        if !topic.is_some_and(|topic| life::lock(ctx.life.companion()).forget_topic(topic)) {
            return format!("error: there is no open topic {id}");
        }
        ctx.backups.forget();
        return format!("{id} forgotten");
    }
    let Some(memory) = ctx.memory.clone() else {
        return "error: no memory".to_owned();
    };
    match tokio::task::spawn_blocking(move || memory.forget(id)).await {
        Ok(Ok(true)) => {
            ctx.backups.forget();
            format!("{id} forgotten")
        }
        Ok(Ok(false)) => format!("error: there is no memory {id}"),
        Ok(Err(err)) => format!("error: {err}"),
        Err(err) => format!("error: {err}"),
    }
}

/// Day of the last look for newer programs, in the memory's fact table.
const UPDATES_LOOKED: &str = "updates_looked";
/// Versions that did not work here, one per line.
const UPDATES_FAILED: &str = "updates_failed";
/// Day of the last look for a newer Nudgeling.
const VERSION_LOOKED: &str = "version_looked";
/// The version an installer was started for; empty once the user heard of it.
const VERSION_TRIED: &str = "version_tried";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether this system reads the text in pictures.
async fn reads_pictures() -> bool {
    let known = tokio::task::spawn_blocking(nudgeling_desktop::reads_pictures).await;
    known.unwrap_or(false)
}

/// What it can do for the user, with a language model or without. `reader` gets
/// the files it reads.
fn makes_tools(ctx: &Ctx, data_dir: &Path, reader: &Eyes, can_see: bool) -> Arc<dyn VoiceTools> {
    let eyes = &ctx.eyes;
    let apps = AppList::load_or_create(&data_dir.join("apps.toml")).unwrap_or_else(|err| {
        tracing::warn!("no programs can be started: {err:#}");
        AppList::default()
    });
    let (orders, wishes) = tokio::sync::mpsc::unbounded_channel();
    // Ends with the tools.
    tokio::spawn(notepad_loop(ctx.clone(), wishes));
    let toolbox = DesktopTools::new(
        Arc::clone(&ctx.desktop),
        Arc::clone(&ctx.runner),
        ctx.memory.clone(),
    )
    .with_backups(ctx.backups.clone())
    .with_settings(ctx.settings.clone())
    .with_weather(ctx.weather.clone())
    .with_search(ctx.search.clone())
    .with_everyday(ctx.everyday.clone())
    .with_kitchen(ctx.reflexes.kitchen().clone())
    .with_notepad(orders)
    .with_sheets(ctx.notepad.clone())
    .with_companion(Arc::clone(ctx.life.companion()))
    .with_body(ctx.life.body())
    .with_closet(ctx.closet.clone())
    .with_identity(ctx.identity.clone(), can_see.then(|| eyes.clone()))
    .with_percher(ctx.life.percher().clone())
    .with_eyes(can_see.then(|| (eyes.clone(), ctx.hub.clone())))
    .with_camera(
        Arc::new(SystemCamera),
        can_see.then(|| (eyes.clone(), ctx.hub.clone())),
    )
    .with_files(
        Files::new(nudgeling_desktop::user_folders()).without(data_dir),
        reader.clone(),
        eyes.clone(),
        ctx.hub.clone(),
    )
    .with_apps(apps, Arc::new(ProcessLauncher))
    .with_plugins(Plugins::load(&data_dir.join("plugins")));
    let tools: Arc<dyn VoiceTools> = Arc::new(
        ToolRegistry::new(Arc::new(toolbox), ctx.confirmer.clone(), ctx.memory.clone())
            .with_settings(ctx.settings.clone()),
    );
    // Small errands also go without a voice and a model.
    ctx.reflexes.gets_tools(Arc::clone(&tools));
    tools
}

/// Gets the key of the web search and tells the menu how the searches go.
async fn search_access(ctx: Ctx) {
    let mut access = ctx.search.access();
    // The store may ask the user to unlock it.
    if let Ok(Some(key)) = tokio::task::spawn_blocking(api_key::for_search).await {
        ctx.search.set_key(Some(Secret(key)));
    }
    while let Some(Ok(())) = ctx.shutdown.run_until_cancelled(access.changed()).await {
        let message = access.borrow_and_update().for_stage();
        ctx.hub.send(message);
    }
}

/// Starts the voice stack in the background and keeps it alive until shutdown.
async fn voice_task(ctx: Ctx, data_dir: PathBuf, config: VoiceConfig) {
    let (eyes, reader) = (ctx.eyes.clone(), Eyes::default());
    let can_see = !config.llm.mmproj.is_empty();
    let tools = makes_tools(&ctx, &data_dir, &reader, can_see);
    if !config.enabled {
        tracing::info!("voice disabled in voice.toml");
        ctx.set_voice(VoiceNow::without(VoiceState::Off));
        return;
    }
    if *ctx.playing.borrow() {
        tracing::info!("a game runs, the models wait");
        ctx.set_voice(VoiceNow::without(VoiceState::Resting));
        ctx.life.voice_settled();
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            () = until_playing(&ctx, false) => {}
        }
    }
    ctx.set_voice(VoiceNow {
        state: VoiceState::Loading,
        can_listen: config.microphone,
        thinks: config.llm.enabled,
        is_cramped: false,
    });
    if can_see && ctx.desktop.capabilities().capture {
        ctx.life.gets_eyes(eyes.clone());
    }
    let deps = VoiceDeps {
        hub: ctx.hub.clone(),
        mood: Arc::clone(&ctx.mood),
        memory: ctx.memory.clone(),
        tools: Some(tools),
        companion: Some(Arc::clone(ctx.life.companion())),
        reflexes: ctx.reflexes.clone(),
        settings: ctx.settings.clone(),
        audio: ctx.audio.choices().clone(),
        eyes: eyes.clone(),
        reader: reader.clone(),
    };
    let stack = tokio::select! {
        () = ctx.shutdown.cancelled() => return,
        stack = voice::start(&config, &data_dir, deps, config.microphone) => stack,
    };
    let mut stack = match stack {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(
                "voice disabled: {e:#} (config: {})",
                data_dir.join("voice.toml").display()
            );
            ctx.set_voice(VoiceNow::without(VoiceState::Failed));
            return;
        }
    };
    stack.conversation.set_volume(ctx.settings().volume);
    stack.conversation.set_pace(ctx.settings().pace);
    if let Some(voice) = ctx.settings().figure_voice {
        stack.conversation.set_figure_voice(voice);
    }
    let has_voice = stack.conversation.owns_voice();
    let (reader, answers) = tokio::sync::mpsc::unbounded_channel();
    stack.conversation.is_read_by(reader);
    let _ = ctx.conversation.set(Arc::clone(&stack.conversation));
    // The figure may be on a device already.
    let output = ctx.far.output.borrow().clone();
    stack.conversation.is_heard_from(output);
    ctx.mute(ctx.muted.load(Ordering::Relaxed));
    ctx.life.voice_settled();
    // Before the microphone opens.
    ctx.set_deaf(stack.is_deaf());
    let mic = match (&stack.stt, config.microphone) {
        (Some(stt), true) => match voice::spawn_microphone(
            Arc::clone(&stack.conversation),
            stt.clone(),
            ctx.identity.calls(),
            ctx.listening.subscribe(),
            ctx.audio.choices().of(AudioUse::Input).clone(),
            ctx.shutdown.clone(),
        ) {
            Ok(task) => Some(task),
            Err(e) => {
                tracing::warn!("microphone unavailable, text input only: {e:#}");
                None
            }
        },
        _ => None,
    };
    let words = hears_from_afar(&ctx, &stack);
    let now = VoiceNow {
        state: if has_voice {
            VoiceState::Ready
        } else {
            VoiceState::Failed
        },
        can_listen: mic.is_some() && !stack.is_deaf(),
        thinks: stack.conversation.thinks(),
        is_cramped: stack.is_cramped(),
    };
    ctx.set_voice(now);
    tracing::info!(?now, "voice loop ready");
    let ready = VoiceNow {
        can_listen: mic.is_some(),
        ..now
    };
    ctx.tell_if_cramped(stack.is_cramped());
    let (swaps, wanted) = tokio::sync::mpsc::channel(1);
    let (packs, has_microphone) = (EarPacks::new(&data_dir), config.microphone);
    tokio::select! {
        () = ctx.shutdown.cancelled() => {}
        () = make_room_for_games(&ctx, &mut stack, ready, wanted) => {}
        () = brings_ears(&ctx, packs, has_microphone) => {}
        () = watch_for_updates(&ctx, config, data_dir, swaps) => {}
        () = know_itself(&ctx, &eyes) => {}
        () = follow_devices(&ctx) => {}
        () = tell_devices(&ctx, answers, words) => {}
    }
    drop(stack);
}

/// Listens to the microphone of the device that has the figure. Gives what the
/// user says there.
fn hears_from_afar(ctx: &Ctx, stack: &VoiceStack) -> UnboundedReceiver<String> {
    let (heard, words) = tokio::sync::mpsc::unbounded_channel();
    if let Some(stt) = &stack.stt {
        let started = voice::spawn_far_microphone(
            Arc::clone(&stack.conversation),
            stt.clone(),
            ctx.identity.calls(),
            heard,
            ctx.far.listening.subscribe(),
            ctx.far.microphone.clone(),
            ctx.shutdown.clone(),
        );
        match started {
            Ok(_) => {
                ctx.far.has_ears.store(true, Ordering::Relaxed);
                ctx.set_listening();
            }
            Err(err) => tracing::warn!("no ears for devices: {err:#}"),
        }
    }
    words
}

/// The talk can be read on the user's devices. Never ends.
async fn tell_devices(
    ctx: &Ctx,
    mut answers: UnboundedReceiver<String>,
    mut words: UnboundedReceiver<String>,
) {
    loop {
        tokio::select! {
            Some(text) = answers.recv() => {
                if let Some(devices) = ctx.devices.get() {
                    devices.is_answered(text);
                }
            }
            Some(text) = words.recv() => {
                if let Some(devices) = ctx.devices.get() {
                    devices.is_spoken_to(text);
                }
            }
            else => std::future::pending::<()>().await,
        }
    }
}

/// Keeps in mind what it is called and what it looks like: after a change it
/// looks into the mirror and lets the language model read both. Never ends.
async fn know_itself(ctx: &Ctx, eyes: &Eyes) {
    const EVERY: Duration = Duration::from_secs(3);
    /// The stage was busy, or the model said nothing.
    const RETRY: Duration = Duration::from_secs(120);
    let mut read: Option<String> = None;
    let mut before = None;
    let mut not_before = Instant::now();
    loop {
        tokio::time::sleep(EVERY).await;
        let Some(conversation) = ctx.conversation.get() else {
            continue;
        };
        if conversation.is_busy() || conversation.rests() {
            continue;
        }
        let language = ctx.settings().figure_language;
        let key = ctx.identity.look_key(&ctx.closet.outfit(), language);
        // Clothes are often changed one after the other.
        let is_settled = before == key;
        before.clone_from(&key);
        if let Some(key) = key.filter(|_| is_settled)
            && !ctx.identity.recall_look(&key)
            && eyes.are_open()
            && !ctx.is_hidden()
            && Instant::now() >= not_before
        {
            let look = async {
                let picture = ctx.identity.look_in_mirror().await?;
                let question = identity::question(language.of_prompts());
                eyes.look(EyesView::Mirror, picture, question, language)
                    .await
            };
            match look.await {
                // It may have changed meanwhile: then this belongs to nothing.
                Ok(words) if ctx.is_still(&key) => {
                    tracing::info!(letters = words.chars().count(), "knows what it looks like");
                    ctx.identity.saw_itself(key.clone(), words);
                    let _ = ctx.identity.recall_look(&key);
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::debug!("did not see itself: {err:#}");
                    not_before = Instant::now() + RETRY;
                }
            }
        }
        let prompt = ctx
            .identity
            .prompt(&PersonaConfig::default(), ctx.settings().figure_language);
        if read.as_ref() != Some(&prompt) && !conversation.is_busy() {
            read = Some(prompt);
            conversation.prompt_changed().await;
        }
    }
}

/// Other programs for the models.
struct Swap {
    config: VoiceConfig,
    /// Hears whether they work. If not, the old ones are back.
    done: tokio::sync::oneshot::Sender<bool>,
}

/// Looks for newer versions of the programs once a week, and whenever the user
/// wants it. Never ends.
async fn watch_for_updates(
    ctx: &Ctx,
    mut config: VoiceConfig,
    data_dir: PathBuf,
    swaps: tokio::sync::mpsc::Sender<Swap>,
) {
    const LOOK_EVERY: Duration = Duration::from_secs(10 * 60);
    const DAYS: i64 = 7;
    /// After a question nobody answered, or without a connection.
    const RETRY: Duration = Duration::from_secs(12 * 60 * 60);
    let has_programs = updates::has_programs(&config, &data_dir);
    if has_programs {
        // What an update replaced: the new programs run by now.
        let (config, data_dir) = (config.clone(), data_dir.clone());
        tokio::task::spawn_blocking(move || updates::clean_up(&config, &data_dir));
    }
    ctx.has_models.store(has_programs, Ordering::Relaxed);
    if nudgeling_desktop::store_package().is_some() {
        // The Store updates this edition, and only programs that were named
        // when it was checked are loaded: new ones come with a new version.
        std::future::pending::<()>().await;
    }
    let mut not_before = None;
    loop {
        let is_wanted = tokio::select! {
            () = ctx.wants_updates.notified() => true,
            () = tokio::time::sleep(LOOK_EVERY) => false,
        };
        let language = ctx.settings().ui_language;
        if !has_programs {
            if is_wanted {
                ctx.say_briefly(language.pick(
                    "Die Programme für meine Modelle hast du selbst eingerichtet. Um die kümmerst du dich.",
                    "You set up the programs for my models yourself. They are in your hands.", "我的模型所用的程序是你自己设置的，就由你来管理吧。"));
            }
            continue;
        }
        if !is_wanted {
            let is_bad_moment = !ctx.may_offer_updates()
                || not_before.is_some_and(|at| std::time::Instant::now() < at);
            let today = ZonedDateTime::now().date();
            let looked = ctx.fact(UPDATES_LOOKED).await;
            let looked = looked.and_then(|day| day.parse::<jiff::civil::Date>().ok());
            // A clock that was wrong does not stop it for years.
            let is_recent =
                looked.is_some_and(|day| (0..DAYS).contains(&dates::days_since(today, day)));
            if is_bad_moment || is_recent {
                continue;
            }
        }
        let is_settled = ctx
            .update_programs(&mut config, &data_dir, &swaps, is_wanted)
            .await
            .unwrap_or_else(|err| {
                tracing::warn!("no update: {err:#}");
                if is_wanted {
                    ctx.say_briefly(language.pick(
                        "Das hat nicht geklappt. Ich bleibe bei dem, was ich habe.",
                        "That did not work. I stay with what I have.",
                        "没有成功，我先继续用现在的。",
                    ));
                }
                false
            });
        if is_settled {
            let today = ZonedDateTime::now().date().to_string();
            ctx.store_fact(UPDATES_LOOKED, today).await;
        } else {
            not_before = Some(std::time::Instant::now() + RETRY);
        }
    }
}

/// Looks once a day for a newer Nudgeling, and whenever the user wants it. The
/// figure asks from a corner of the screen, once a day as long as there is
/// one. Never ends.
async fn watch_for_itself(ctx: Ctx, way: Way, data_dir: PathBuf) {
    /// The user has just arrived.
    const FIRST: Duration = Duration::from_secs(2 * 60);
    const LOOK_EVERY: Duration = Duration::from_secs(10 * 60);
    /// Without a connection.
    const RETRY: Duration = Duration::from_secs(60 * 60);
    tokio::select! {
        () = ctx.shutdown.cancelled() => return,
        () = ctx.tell_of_update() => {}
    }
    tokio::task::spawn_blocking({
        let data_dir = data_dir.clone();
        move || updates::itself::clean_up(&data_dir, VERSION)
    });
    let mut wait = FIRST;
    let mut not_before = None;
    loop {
        let is_wanted = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            () = ctx.wants_version.notified() => true,
            () = tokio::time::sleep(wait) => false,
        };
        wait = LOOK_EVERY;
        let today = ZonedDateTime::now().date().to_string();
        if !is_wanted
            && (!ctx.may_offer_updates()
                || not_before.is_some_and(|at| std::time::Instant::now() < at)
                || ctx.fact(VERSION_LOOKED).await.as_ref() == Some(&today))
        {
            continue;
        }
        let done = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            done = ctx.update_itself(way, &data_dir, is_wanted) => done,
        };
        match done {
            Ok(true) => ctx.store_fact(VERSION_LOOKED, today).await,
            Ok(false) => not_before = Some(std::time::Instant::now() + RETRY),
            Err(err) => {
                tracing::warn!("no new version: {err:#}");
                not_before = Some(std::time::Instant::now() + RETRY);
                if is_wanted {
                    ctx.note((
                        "Das hat nicht geklappt. Ich bleibe, wie ich bin.",
                        "That did not work. I stay as I am.",
                        "没有成功，我就保持现在这样。",
                    ));
                }
            }
        }
    }
}

/// Waits until a game begins or is over.
async fn until_playing(ctx: &Ctx, playing: bool) {
    let mut now = ctx.playing.subscribe();
    if now.wait_for(|p| *p == playing).await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Stops the models while a game runs and starts them again afterwards.
/// `ready`: how the voice is with all of them.
async fn make_room_for_games(
    ctx: &Ctx,
    stack: &mut VoiceStack,
    ready: VoiceNow,
    mut swaps: tokio::sync::mpsc::Receiver<Swap>,
) {
    /// A game that just ended may still hold its memory.
    const TRIES: u32 = 4;
    const AGAIN_AFTER: Duration = Duration::from_secs(20);
    loop {
        tokio::select! {
            () = until_playing(ctx, true) => {}
            Some(swap) = swaps.recv() => {
                ctx.set_deaf(true);
                ctx.set_voice(VoiceNow {
                    state: VoiceState::Loading,
                    ..ready
                });
                let works = stack.change_programs(swap.config).await;
                show_what_is_back(ctx, stack, ready);
                let _ = swap.done.send(works);
                continue;
            }
            () = ctx.ears_changed.notified() => {
                tokio::select! {
                    () = stack.settle_ears() => {}
                    () = until_playing(ctx, true) => ctx.ears_changed.notify_one(),
                }
                show_what_is_back(ctx, stack, ready);
                continue;
            }
        }
        ctx.set_deaf(true);
        if !stack.make_room().await {
            tracing::info!("a game runs, but the models are not ours to stop");
            ctx.set_deaf(stack.is_deaf());
            until_playing(ctx, false).await;
            continue;
        }
        let mut tries = 0;
        while tries < TRIES {
            rest_until_the_game_is_over(ctx, stack, ready).await;
            ctx.set_voice(VoiceNow {
                state: VoiceState::Loading,
                ..ready
            });
            let is_back = tokio::select! {
                back = stack.come_back() => back,
                // The next game does not wait until everything is there.
                () = until_playing(ctx, true) => {
                    ctx.set_voice(VoiceNow::without(VoiceState::Resting));
                    stack.make_room().await;
                    tries = 0;
                    continue;
                }
            };
            if is_back {
                break;
            }
            tries += 1;
            tokio::time::sleep(AGAIN_AFTER).await;
            if *ctx.playing.borrow() {
                stack.make_room().await;
                ctx.set_voice(VoiceNow::without(VoiceState::Resting));
                tries = 0;
            }
        }
        show_what_is_back(ctx, stack, ready);
    }
}

/// Without models; the light speech recognition may still listen, but only to
/// its name: the user talks to others while they play.
async fn rest_until_the_game_is_over(ctx: &Ctx, stack: &mut VoiceStack, ready: VoiceNow) {
    while *ctx.playing.borrow() {
        let is_deaf = stack.is_deaf();
        ctx.set_voice(VoiceNow {
            thinks: stack.conversation.thinks(),
            can_listen: ready.can_listen && !is_deaf,
            ..VoiceNow::without(VoiceState::Resting)
        });
        ctx.set_deaf(is_deaf);
        tokio::select! {
            () = until_playing(ctx, false) => {}
            () = ctx.ears_changed.notified() => stack.settle_ears().await,
        }
    }
}

/// Loads the pack of the light speech recognition once the user wants it, also
/// for another language. Never ends.
async fn brings_ears(ctx: &Ctx, packs: EarPacks, has_microphone: bool) {
    const RETRY: Duration = Duration::from_secs(30 * 60);
    let wanted = || {
        let settings = ctx.settings();
        (settings.ears, settings.figure_language)
    };
    let mut told = None;
    loop {
        let (choice, language) = wanted();
        let mut has_failed = false;
        if has_microphone && choice != Ears::Whisper && !packs.has(language) {
            let is_news = told.replace(language) != Some(language);
            if is_news {
                let size = packs.megabytes(language);
                ctx.note((
                    &format!("Ich lade die leichte Spracherkennung für meine Sprache ({size} MB)."),
                    &format!(
                        "I am loading the light speech recognition for my language ({size} MB)."
                    ),
                    &format!("我正在下载我的语言的轻量语音识别（{size} MB）。"),
                ));
            }
            match packs.fetch(language, &ctx.shutdown).await {
                Ok(()) => {
                    tracing::info!(
                        ?language,
                        "the pack of the light speech recognition is there"
                    );
                    ctx.ears_changed.notify_one();
                }
                Err(err) => {
                    tracing::warn!("no light speech recognition: {err:#}");
                    has_failed = true;
                    if is_news {
                        ctx.note((
                            "Die leichte Spracherkennung ließ sich nicht laden. Ich versuche es später noch einmal.",
                            "I could not load the light speech recognition. I will try again later.",
                            "轻量语音识别没能下载，我稍后再试。",
                        ));
                    }
                }
            }
        }
        if wanted() != (choice, language) {
            continue;
        }
        tokio::select! {
            () = ctx.ears_wanted.notified() => {}
            () = tokio::time::sleep(RETRY), if has_failed => {}
        }
    }
}

/// After the models were away. `ready`: how the voice is with all of them.
fn show_what_is_back(ctx: &Ctx, stack: &VoiceStack, ready: VoiceNow) {
    ctx.tell_if_cramped(stack.is_cramped() && !ready.is_cramped);
    let is_deaf = stack.is_deaf();
    ctx.set_deaf(is_deaf);
    ctx.set_voice(VoiceNow {
        state: if stack.lacks(voice::TTS) {
            VoiceState::Failed
        } else {
            ready.state
        },
        can_listen: ready.can_listen && !is_deaf,
        thinks: stack.conversation.thinks(),
        is_cramped: stack.is_cramped(),
    });
}

/// Tells the stage when speakers or a microphone come or go. Never ends.
async fn follow_devices(ctx: &Ctx) {
    let devices = ctx.audio.choices();
    let mut speakers = devices.of(AudioUse::Output).presence();
    let mut microphone = devices.of(AudioUse::Input).presence();
    // What happened before counts, too.
    ctx.send_voice();
    loop {
        let changed = tokio::select! {
            changed = speakers.changed() => changed,
            changed = microphone.changed() => changed,
        };
        if changed.is_err() {
            return std::future::pending().await;
        }
        let (speakers, microphone) = (*speakers.borrow(), *microphone.borrow());
        tracing::info!(speakers, microphone, "audio devices changed");
        ctx.send_voice();
    }
}

/// Looks for games: the models make room for them, and the figure watches.
async fn watch_for_games(ctx: Ctx, mut playtime: Playtime, mut room: Room) {
    let mut interval = tokio::time::interval(playtime::LOOK_EVERY);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            _ = interval.tick() => {}
        }
        let wish = ctx.settings().makes_room;
        let is_playing = playtime.look(ctx.desktop.as_ref());
        ctx.life.sees_game(playtime.shown());
        let memory = if room.asks_for_memory(wish, is_playing) {
            let reading = tokio::task::spawn_blocking(nudgeling_desktop::graphics_memory);
            reading.await.ok().flatten()
        } else {
            None
        };
        let makes_room = room.decide(wish, is_playing, memory);
        ctx.playing
            .send_if_modified(|p| std::mem::replace(p, makes_room) != makes_room);
    }
}

impl Ctx {
    fn apply_mood(&self, stimulus: Stimulus) {
        self.life.apply_mood(stimulus);
    }

    fn settings(&self) -> Settings {
        self.settings.get()
    }

    /// Changes a setting, tells the stage and stores it.
    async fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> anyhow::Result<()> {
        let (before, settings) = self.settings.change(change);
        self.hub
            .send(settings.for_stage(self.life.gifts(), self.starts_with_system()));
        let microphone = self.audio.choices().of(AudioUse::Input);
        microphone.set_raw(settings.raw_microphone);
        let shown = |s: &Settings| {
            let keys = (s.talk_key, s.layer_key, s.hides_with());
            (keys, s.is_behind, s.ui_language)
        };
        if shown(&settings) != shown(&before) {
            self.send_shortcuts();
        }
        if settings.ui_language != before.ui_language {
            self.hub.send(self.life.bond());
        }
        if settings.figure_language != before.figure_language {
            self.life.set_language(settings.figure_language);
            let (life, conversation) = (self.life.clone(), self.conversation.get().cloned());
            tokio::spawn(async move {
                if let Some(conversation) = conversation {
                    conversation.interrupt();
                    life.confirm_language();
                    conversation.prompt_changed().await;
                } else {
                    life.confirm_language();
                }
            });
        }
        if (settings.ears, settings.figure_language) != (before.ears, before.figure_language) {
            self.ears_wanted.notify_one();
            self.ears_changed.notify_one();
        }
        if settings.figure_voice != before.figure_voice
            && let (Some(conversation), Some(voice)) =
                (self.conversation.get(), settings.figure_voice)
        {
            conversation.set_figure_voice(voice);
        }
        self.life
            .set_character(settings.temperament, settings.strict_needs);
        self.set_listening();
        if settings.volume != before.volume {
            self.mute(false);
        }
        if let Some(conversation) = self.conversation.get() {
            conversation.set_volume(settings.volume);
            conversation.set_pace(settings.pace);
            let stops_keeping = before.kept_talk_days > 0 && settings.kept_talk_days == 0;
            let forgets = (before.keeps_titles() && !settings.keeps_titles())
                || (before.keeps_songs() && !settings.keeps_songs());
            if stops_keeping || forgets {
                conversation.forget_history();
            }
        }
        self.lean_graphics.send_if_modified(|lean| {
            std::mem::replace(lean, settings.lean_graphics) != settings.lean_graphics
        });
        if let Some(memory) = self.memory.clone() {
            tokio::task::spawn_blocking(move || {
                settings.save(memory.as_ref())?;
                if settings.kept_talk_days < before.kept_talk_days {
                    talks::tidy(memory.as_ref(), settings.kept_talk_days)?;
                }
                anyhow::Ok(())
            })
            .await??;
        }
        Ok(())
    }

    fn is_hidden(&self) -> bool {
        *self.life.hidden().borrow()
    }

    fn set_listening(&self) {
        let is_away = self.is_hidden() || self.is_deaf.load(Ordering::Relaxed);
        let now = listening(
            &self.settings(),
            is_away,
            self.talks.load(Ordering::Relaxed),
        );
        self.listening.send_replace(Listening {
            // What is said in a meeting is not meant for it.
            needs_name: now.needs_name || self.everyday.discretion().meeting || self.rests(),
            ..now
        });
        let is_deaf = self.is_deaf.load(Ordering::Relaxed);
        self.far.settles(self.settings().barge_in, is_deaf);
    }

    /// A game has the graphics memory.
    fn rests(&self) -> bool {
        let voice = self.voice.lock().unwrap_or_else(PoisonError::into_inner);
        voice.state == VoiceState::Resting
    }

    /// Closes the microphone because nobody understands what it hears.
    fn set_deaf(&self, is_deaf: bool) {
        self.is_deaf.store(is_deaf, Ordering::Relaxed);
        self.set_listening();
    }

    /// Puts the figure away until the user wants it back or an alarm rings, or
    /// lets it come back.
    fn hide(&self, hide: bool) {
        if hide && !self.is_hidden() {
            self.life.drops_everything();
        }
        self.life.hidden().send_replace(hide);
    }

    /// Waits for a new device and shows the code for it; the second time not any
    /// more.
    fn pairs(&self) -> anyhow::Result<()> {
        const SHOWN_MS: u32 = 120_000;
        let devices = self.devices.get().context("no door for devices")?;
        if devices.pairing().is_some() {
            devices.closes_pairing();
            return Ok(());
        }
        let code = devices.opens_pairing()?;
        // Written, never spoken, and it also stands in the menu.
        let text = match self.settings().ui_language {
            UiLanguage::De => format!("Gib das auf deinem Handy ein:\n{code}"),
            UiLanguage::En => format!("Type this on your phone:\n{code}"),
            UiLanguage::Zh => format!("请在手机上输入：\n{code}"),
        };
        self.hub.send(DaemonToStage::ShowBubble {
            text,
            duration_ms: SHOWN_MS,
        });
        Ok(())
    }

    /// The stage shows the figure of `file`: it speaks as the user chose for it.
    async fn speak_as(&self, file: &str) -> anyhow::Result<()> {
        let before = self.settings();
        let mut settings = before;
        let is_new = self.figure_voices.shown(file, &mut settings);
        if settings != before {
            self.change_settings(|s| {
                s.figure_voice = settings.figure_voice;
                s.pace = settings.pace;
            })
            .await?;
        }
        if is_new {
            self.store_figure_voices().await?;
        }
        Ok(())
    }

    async fn store_figure_voices(&self) -> anyhow::Result<()> {
        let voices = self.figure_voices.clone();
        tokio::task::spawn_blocking(move || voices.store()).await?
    }

    /// The user chose another voice or pace: the figure keeps it, and is heard
    /// at once.
    async fn has_new_voice(&self) -> anyhow::Result<()> {
        if let Some(conversation) = self.conversation.get() {
            conversation.interrupt();
            self.life.confirm_language();
        }
        if self.figure_voices.chosen(&self.settings()) {
            self.store_figure_voices().await?;
        }
        Ok(())
    }

    /// Something the figure did makes a small sound, unless it would disturb.
    fn play_foley(&self, sound: FoleySound) {
        let settings = self.settings();
        let moment = foley::Moment {
            minute: Now::at(&ZonedDateTime::now()).minute,
            is_hidden: self.is_hidden(),
            is_muted: self.muted.load(Ordering::Relaxed) || !self.everyday.discretion().may_speak(),
            is_talking: !sound.is_of_board() && self.life.is_talking(),
            user_talks: self.talks.load(Ordering::Relaxed),
            is_screen_full: settings.foley && self.desktop.is_fullscreen_active().unwrap_or(false),
        };
        if foley::may_sound(&settings, moment) {
            let device = self.audio.choices().of(AudioUse::Output);
            self.life.foley().play(sound, settings.foley_volume, device);
        }
    }

    /// Only writes from now on, or speaks again.
    fn mute(&self, mute: bool) {
        self.muted.store(mute, Ordering::Relaxed);
        self.set_silent();
    }

    /// It can be heard, or not: the user muted it or is in a meeting.
    fn set_silent(&self) {
        let is_muted = self.muted.load(Ordering::Relaxed);
        if let Some(conversation) = self.conversation.get() {
            conversation.set_silent(is_muted || !self.everyday.discretion().may_speak());
        }
    }

    /// A meeting or an audience came or went.
    async fn hold_back(&self, before: Option<Discretion>, held: Discretion) -> anyhow::Result<()> {
        tracing::info!(held.meeting, held.public, "holds back as the user wants");
        self.set_silent();
        self.set_listening();
        life::lock(self.life.companion()).set_discreet(!held.may_tell_private());
        if held.public
            && before.is_some_and(|b| !b.public)
            && let Some(conversation) = self.conversation.get()
        {
            // The model must not know any more what they talked about.
            conversation.forget_history();
        }
        if before.map(|b| b.meeting) != Some(held.meeting)
            && can_watch_keys()
            && let Some(behind) = discretion::layer_for(&self.settings(), held.meeting)
        {
            self.change_settings(|s| (s.is_behind, s.behind_for_meeting) = (behind, behind))
                .await?;
        }
        Ok(())
    }

    /// Ends the program, which starts again with the copy `name`.
    async fn put_back(&self, name: &str) -> anyhow::Result<()> {
        self.backups.put_back(name).await?;
        tracing::info!(name, "starts again with an older memory");
        self.restart.store(true, Ordering::Relaxed);
        self.shutdown.cancel();
        Ok(())
    }

    /// Shows `text` in the bubble, if the figure is there.
    fn note(&self, (de, en, zh): (&str, &str, &str)) {
        self.hub.send(DaemonToStage::ShowBubble {
            text: self.settings().ui_language.pick(de, en, zh).to_owned(),
            duration_ms: 6000,
        });
    }

    /// Says why it is slower than usual.
    fn tell_if_cramped(&self, is_cramped: bool) {
        if is_cramped {
            self.note((
                "Auf der Grafikkarte ist gerade wenig Platz. Ich brauche deshalb länger zum Antworten.",
                "There is little room on the graphics card right now, so my answers take longer.",
                "显卡现在空间不多，所以我回答得会慢一些。",
            ));
        }
    }

    /// The keys that work everywhere, for the menu.
    fn send_shortcuts(&self) {
        if !can_watch_keys() {
            return;
        }
        let settings = self.settings();
        let name = |key: Option<KeyChord>| key.map(|key| key.name(settings.ui_language));
        let wanted = *self.wanted_key.borrow();
        self.hub.send(DaemonToStage::Shortcuts {
            talk: name(settings.talk_key),
            layer: name(settings.layer_key),
            hide: name(settings.hides_with()),
            choosing: wanted.what,
            needs_modifier: wanted.needs_modifier,
            is_behind: settings.is_behind,
        });
    }

    /// The next key pressed is taken for `what`, or none any more.
    fn choose_key(&self, what: Option<KeyUse>) {
        self.wanted_key.send_replace(Wanted {
            what,
            needs_modifier: false,
        });
        self.send_shortcuts();
    }

    /// Takes `key` for `what`, and for nothing else any more.
    async fn assign_key(&self, what: KeyUse, key: Option<KeyChord>) {
        let changed = self.change_settings(|s| s.assign_key(what, key));
        if let Err(err) = changed.await {
            tracing::warn!("key not stored: {err:#}");
        }
    }

    /// Puts the figure behind the windows of the user, or in front of them.
    async fn put_behind(&self, behind: bool) -> anyhow::Result<()> {
        let settings = self.settings();
        if settings.is_behind == behind && !settings.behind_for_meeting {
            return Ok(());
        }
        // From now on it is where the user wants it, also after a meeting.
        self.change_settings(|s| (s.is_behind, s.behind_for_meeting) = (behind, false))
            .await
    }

    /// The user is done with the meeting earlier.
    fn ends_meeting(&self) {
        let line = self
            .everyday
            .ends_meeting(ZonedDateTime::now().timestamp().as_millisecond());
        self.set_silent();
        self.life.confirms(line);
    }

    /// Notes an appointment from the menu, `in_days` from today.
    fn add_appointment(&self, in_days: u16, wish: AppointmentWish) {
        let now = ZonedDateTime::now();
        let day = wish.day + i64::from(in_days).days();
        let wish = AppointmentWish { day, ..wish };
        self.life.confirms(self.everyday.notes(&wish, &now));
    }

    /// The user changed switches of their day in the menu.
    async fn change_day(
        &self,
        change: impl FnOnce(&mut Settings),
        modes: [(Mode, Option<bool>); 2],
    ) -> anyhow::Result<()> {
        self.change_settings(|s| {
            change(s);
            *s = s.in_range();
        })
        .await?;
        for (mode, on) in modes {
            if let Some(on) = on {
                self.life.confirms(self.everyday.switch(mode, on));
            }
        }
        Ok(())
    }

    /// The key to talk went down or up.
    fn hold_to_talk(&self, is_held: bool) {
        self.talks.store(is_held, Ordering::Relaxed);
        self.set_listening();
        if self.is_hidden() {
            return;
        }
        let VoiceNow {
            state, can_listen, ..
        } = self.voice();
        if can_listen {
            // Empty takes the bubble away.
            let (words, duration_ms) = if is_held {
                (
                    ("Ich höre dir zu …", "I am listening …", "我在听……"),
                    30_000,
                )
            } else {
                (("", "", ""), 0)
            };
            self.hub.send(DaemonToStage::ShowBubble {
                text: self
                    .settings()
                    .ui_language
                    .pick(words.0, words.1, words.2)
                    .to_owned(),
                duration_ms,
            });
        } else if is_held && state != VoiceState::Resting {
            self.note((
                "Ich kann dich gerade nicht hören.",
                "I cannot hear you right now.",
                "我现在听不见你说话。",
            ));
        }
    }

    /// Whether this program starts with the user's session.
    fn starts_with_system(&self) -> Option<bool> {
        let entry = self.autostart.as_ref()?;
        let this = std::env::current_exe().ok()?;
        Some(entry.program().is_some_and(|program| program == this))
    }

    fn start_with_system(&self, on: bool) {
        let Some(entry) = &self.autostart else { return };
        let done = std::env::current_exe()
            .map_err(anyhow::Error::from)
            .and_then(|this| Ok(entry.set(on.then_some(this.as_path()))?));
        if let Err(err) = done {
            tracing::warn!(on, "start with the system not changed: {err:#}");
            if entry.is_task() {
                self.note((
                    "Das lässt Windows mich nicht ändern. Du findest es in den Windows-Einstellungen unter Apps, Autostart.",
                    "Windows does not let me change that. You find it in the settings of Windows under Apps, Startup.",
                    "Windows 不允许我更改这一项。你可以在 Windows 设置的“应用”>“启动”中找到它。",
                ));
            }
        }
    }

    async fn send_memories(&self) -> anyhow::Result<()> {
        let items = memory_items(self).await?;
        self.hub.send(DaemonToStage::Memories { items });
        Ok(())
    }

    async fn send_talks(&self) -> anyhow::Result<()> {
        let Some(memory) = self.memory.clone() else {
            return Ok(());
        };
        let language = self.settings().ui_language;
        let items = tokio::task::spawn_blocking(move || talks::items(memory.as_ref(), language));
        self.hub.send(DaemonToStage::Talks {
            items: items.await??,
        });
        Ok(())
    }

    /// Deletes one conversation that was kept, or all. No backup has them.
    async fn forget_talks(&self, id: Option<i64>) -> anyhow::Result<()> {
        let Some(memory) = self.memory.clone() else {
            return Ok(());
        };
        tokio::task::spawn_blocking(move || match id {
            Some(id) => memory.forget_talk(id).map(|_| ()),
            None => memory.drop_talks(None).map(|_| ()),
        })
        .await??;
        // It may have looked one up just now.
        if let Some(conversation) = self.conversation.get() {
            conversation.forget_history();
        }
        Ok(())
    }

    /// File name of the model the user chose, if any.
    async fn avatar(&self) -> anyhow::Result<Option<String>> {
        let Some(memory) = self.memory.clone() else {
            return Ok(None);
        };
        Ok(tokio::task::spawn_blocking(move || memory.get_fact(AVATAR_KEY)).await??)
    }

    async fn send_avatar(&self) -> anyhow::Result<()> {
        if let Some(file) = self.avatar().await? {
            self.hub.send(DaemonToStage::Avatar { file });
        }
        Ok(())
    }

    /// What the user changed about the clothes of their figures.
    async fn send_wardrobes(&self) -> anyhow::Result<()> {
        let Some(memory) = self.memory.clone() else {
            return Ok(());
        };
        let load = move || {
            let memory = memory.as_ref();
            anyhow::Ok((wardrobe::load(memory)?, wardrobe::load_shoes(memory)?))
        };
        let (figures, shoes) = tokio::task::spawn_blocking(load).await??;
        // First, or it would put them down somewhere else.
        if !shoes.is_empty() {
            self.hub.send(DaemonToStage::ShoePlaces { figures: shoes });
        }
        if !figures.is_empty() {
            self.hub.send(DaemonToStage::Wardrobes { figures });
        }
        Ok(())
    }

    async fn store_wardrobe(&self, figure: String, parts: Parts) -> anyhow::Result<()> {
        anyhow::ensure!(is_file_name(&figure), "not a file name");
        let Some(memory) = self.memory.clone() else {
            return Ok(());
        };
        tokio::task::spawn_blocking(move || wardrobe::store(memory.as_ref(), figure, parts)).await?
    }

    async fn store_shoes(&self, figure: String, at: Option<ScreenPoint>) -> anyhow::Result<()> {
        anyhow::ensure!(is_file_name(&figure), "not a file name");
        let Some(memory) = self.memory.clone() else {
            return Ok(());
        };
        let store = move || wardrobe::store_shoes(memory.as_ref(), figure, at);
        tokio::task::spawn_blocking(store).await?
    }

    async fn choose_avatar(&self, file: String) -> anyhow::Result<()> {
        anyhow::ensure!(is_file_name(&file), "not a file name: {file:?}");
        self.hub.send(DaemonToStage::Avatar { file: file.clone() });
        if let Some(memory) = self.memory.clone() {
            tokio::task::spawn_blocking(move || memory.set_fact(AVATAR_KEY, &file)).await??;
        }
        Ok(())
    }

    /// Speakers and microphones for the menu.
    async fn send_audio_devices(self) {
        let audio = self.audio.clone();
        if let Ok(message) = tokio::task::spawn_blocking(move || audio.for_stage()).await {
            self.hub.send(message);
        }
    }

    async fn choose_audio_device(self, what: AudioUse, id: Option<String>) {
        let audio = self.audio.clone();
        let chosen = tokio::task::spawn_blocking(move || audio.choose(what, id.as_deref())).await;
        match chosen {
            Ok(Ok(())) => {
                // The user hears at once whether it is the right one.
                if what == AudioUse::Output && self.conversation.get().is_some() {
                    self.life.confirm_language();
                }
            }
            Ok(Err(err)) => tracing::warn!(?what, "audio device not chosen: {err:#}"),
            Err(err) => tracing::warn!(?what, "audio device not chosen: {err}"),
        }
        self.send_audio_devices().await;
    }

    /// Takes the user's key for the web search into the password store, or
    /// removes it there.
    async fn set_search_key(&self, key: Secret) {
        if !self.search.set_key(Some(key)) {
            return;
        }
        let key = self.search.key();
        let stored = tokio::task::spawn_blocking(move || {
            api_key::save_for_search(key.as_ref().map(|key| key.0.as_str()))
        });
        let problem = match stored.await {
            Ok(Ok(())) => return,
            Ok(Err(err)) => format!("{err:#}"),
            Err(err) => err.to_string(),
        };
        tracing::warn!("key of the web search not stored: {problem}");
        // It works until the program ends.
        self.search.has_problem(Some(SearchProblem::KeyNotStored));
    }

    /// Takes the place the user typed for the weather, or forgets it.
    async fn set_weather_place(&self, name: &str) {
        let done = if name.trim().is_empty() {
            let done = self.weather.forget_place().await;
            self.backups.forget();
            done
        } else {
            let language = self.settings().ui_language;
            self.weather.move_to(name, language).await
        };
        self.show_weather_place(done);
    }

    /// Tells the menu how it went.
    fn show_weather_place(&self, done: Result<(), WeatherError>) {
        let problem = match done {
            Ok(()) => None,
            // The newer wish has its own answer.
            Err(WeatherError::Outdated) => return,
            Err(err) => {
                tracing::warn!("place of the weather: {err}");
                Some(err.problem())
            }
        };
        self.hub.send(self.weather.for_stage(problem));
    }

    fn send_dances(&self) {
        let files = self.shelf.dances().to_vec();
        self.hub.send(DaemonToStage::Dances { files });
    }

    fn worn(&self) -> Option<String> {
        let worn = self.worn.lock().unwrap_or_else(PoisonError::into_inner);
        // Its folder may be gone by now.
        worn.clone().filter(|name| self.shelf.has_thing(name))
    }

    fn send_things(&self) {
        self.hub.send(DaemonToStage::Things {
            items: self.shelf.things().to_vec(),
            worn: self.worn(),
        });
    }

    /// The content folders changed: everybody hears of it.
    fn send_packs(&self) {
        self.hub.send(self.shelf.for_stage());
        self.send_things();
        self.send_dances();
    }

    /// Reads the content folders again, also those the user put there.
    async fn reads_packs(&self) -> anyhow::Result<()> {
        let shelf = self.shelf.clone();
        tokio::task::spawn_blocking(move || shelf.reads()).await?;
        self.send_packs();
        Ok(())
    }

    async fn switches_pack(&self, name: String, on: bool) -> anyhow::Result<()> {
        let (shelf, memory) = (self.shelf.clone(), self.memory.clone());
        tokio::task::spawn_blocking(move || {
            let off = shelf.switch(&name, on);
            memory.map_or(Ok(()), |memory| memory.set_fact(PACKS_OFF_KEY, &off))
        })
        .await??;
        self.send_packs();
        Ok(())
    }

    /// Does what the figure was asked to put on or take off.
    async fn change_clothes(&self, piece: Piece, on: bool) -> anyhow::Result<()> {
        match piece {
            Piece::Blossom => self.change_settings(|s| s.blossom = on).await,
            Piece::Accessory(accessory) => {
                let accessory = if on { accessory } else { Accessory::None };
                self.change_settings(|s| s.accessory = accessory).await?;
                self.put_on(None).await.map(drop)
            }
            Piece::Thing(name) => {
                if !on {
                    // Or it would have something else on in its place.
                    self.change_settings(|s| s.accessory = Accessory::None)
                        .await?;
                }
                self.put_on(on.then_some(name)).await.map(drop)
            }
            Piece::Garment(id) => {
                self.hub.send(DaemonToStage::SwitchGarment { id, on });
                Ok(())
            }
        }
    }

    /// The user puts on something from a content folder, or takes it off.
    async fn wear(&self, name: Option<String>) -> anyhow::Result<()> {
        if self.put_on(name).await? {
            self.life.dressed();
        }
        Ok(())
    }

    /// `true`: it wears something new.
    async fn put_on(&self, name: Option<String>) -> anyhow::Result<bool> {
        if let Some(name) = &name {
            let is_known = self.shelf.has_thing(name);
            anyhow::ensure!(is_known, "there is no {name:?}");
        }
        if name == self.worn() {
            return Ok(false);
        }
        let is_new = name.is_some();
        let stored = name.clone().unwrap_or_default();
        *self.worn.lock().unwrap_or_else(PoisonError::into_inner) = name;
        self.send_things();
        if let Some(memory) = self.memory.clone() {
            tokio::task::spawn_blocking(move || memory.set_fact(THING_KEY, &stored)).await??;
        }
        Ok(is_new)
    }

    async fn fact(&self, key: &'static str) -> Option<String> {
        let memory = self.memory.clone()?;
        let read = tokio::task::spawn_blocking(move || memory.get_fact(key)).await;
        read.ok()?.ok().flatten()
    }

    async fn store_fact(&self, key: &'static str, value: String) {
        let Some(memory) = self.memory.clone() else {
            return;
        };
        let stored = tokio::task::spawn_blocking(move || memory.set_fact(key, &value)).await;
        if !matches!(stored, Ok(Ok(()))) {
            tracing::warn!(key, "not stored");
        }
    }

    /// The figure still looks like that.
    fn is_still(&self, look: &str) -> bool {
        let language = self.settings().figure_language;
        let now = self.identity.look_key(&self.closet.outfit(), language);
        now.as_deref() == Some(look)
    }

    /// Nobody is disturbed by a question about something new.
    fn may_offer_updates(&self) -> bool {
        self.settings().looks_for_updates
            && !*self.playing.borrow()
            && !self.is_hidden()
            && !self.life.must_be_alone(false)
            && self.life.may_chat()
    }

    /// After an update: tells whether it worked, once somebody can see it.
    async fn tell_of_update(&self) {
        let tried = self.fact(VERSION_TRIED).await.unwrap_or_default();
        if tried.is_empty() {
            return;
        }
        while self.hub.connected_stages() == 0 || self.is_hidden() {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        // It has to arrive first.
        tokio::time::sleep(Duration::from_secs(5)).await;
        self.store_fact(VERSION_TRIED, String::new()).await;
        let is_new = updates::itself::is_reached(&tried, VERSION);
        tracing::info!(tried, is_new, "back after an update");
        let ui = self.settings().ui_language;
        let line = match (is_new, ui) {
            (true, UiLanguage::De) => {
                format!("Da bin ich wieder! Ich bin jetzt Version {VERSION}.")
            }
            (true, UiLanguage::En) => format!("Here I am again! I am version {VERSION} now."),
            (true, UiLanguage::Zh) => format!("我回来啦！我现在是 {VERSION} 版。"),
            (false, _) => ui
                .pick(
                    "Das Aktualisieren hat nicht geklappt. Ich bin noch die alte Version.",
                    "The update did not work. I am still the old version.",
                    "更新没有成功，我还是旧版本。",
                )
                .to_owned(),
        };
        self.life.react(Reaction {
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// Looks for a newer Nudgeling, asks the user from a corner of the screen
    /// and gets it. `true` if that settles it for today.
    async fn update_itself(
        &self,
        way: Way,
        data_dir: &Path,
        is_wanted: bool,
    ) -> anyhow::Result<bool> {
        /// As long as it is still talking.
        const PATIENCE: Duration = Duration::from_secs(30);
        let language = self.settings().ui_language;
        let source = updates::Source::github()?;
        let Some(new) = source.newer_than(VERSION).await? else {
            if is_wanted && self.has_models.load(Ordering::Relaxed) {
                // Then the programs of the models, which tells the user.
                self.wants_updates.notify_one();
            } else if is_wanted {
                self.note((
                    "Alles auf dem neuesten Stand!",
                    "Everything is up to date!",
                    "全都是最新的！",
                ));
            }
            return Ok(true);
        };
        tracing::info!(version = new.number, "there is a newer version");
        if self.life.percher().is_sitting() {
            self.life.percher().leave();
            // Until it is down: only from there it gets to the corner.
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        self.tell_the_news(updates::itself::NewVersion::news(language));
        let confirmer = self
            .confirmer
            .clone()
            .with_patience(Duration::from_secs(120))
            .from_corner();
        let decision = confirmer.ask(&new.question(way, language)).await;
        tracing::info!(decision = decision.as_str(), "a newer version");
        match decision {
            Decision::Accepted | Decision::AcceptedForSession => {}
            // It asks again tomorrow.
            Decision::Declined | Decision::TimedOut => return Ok(true),
            Decision::NoStage => return Ok(false),
        }
        if new.way(way) == Way::ShowsPage {
            nudgeling_desktop::open_page(&new.page())?;
            return Ok(true);
        }
        self.note((
            "Ich lade die neue Version nebenher. Danach bin ich kurz weg und gleich wieder da!",
            "I load the new version meanwhile. Then I am gone for a moment and right back!",
            "我在后台下载新版本。之后我会离开一下，马上就回来！",
        ));
        // Blocks while it writes.
        let load = new.load(&source, data_dir, &self.shutdown);
        let loaded =
            tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(load));
        let installer = match loaded {
            Ok(installer) => installer,
            Err(err) => {
                self.note((
                    "Das Laden hat nicht geklappt. Ich versuche es ein andermal.",
                    "Loading did not work. I will try another time.",
                    "下载没有成功，我下次再试。",
                ));
                tracing::warn!("the new version did not arrive: {err:#}");
                return Ok(false);
            }
        };
        let quiet = async {
            while self.life.is_talking() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        };
        let _ = tokio::time::timeout(PATIENCE, quiet).await;
        self.store_fact(VERSION_TRIED, new.number.clone()).await;
        self.note(("Bis gleich!", "See you in a moment!", "一会儿见！"));
        tokio::time::sleep(Duration::from_secs(2)).await;
        let _ = self.installer.set(installer);
        self.shutdown.cancel();
        Ok(true)
    }

    /// Says `line` aloud if it may and can. The question stands in the bubble.
    fn tell_the_news(&self, line: &'static str) {
        /// By then its head is in the corner.
        const LOOKS_IN: Duration = Duration::from_millis(1500);
        let may_speak = self.everyday.discretion().may_speak();
        let conversation = self.conversation.get().filter(|c| c.has_voice());
        let Some(conversation) = conversation.filter(|_| may_speak).cloned() else {
            return;
        };
        tokio::spawn(async move {
            tokio::time::sleep(LOOKS_IN).await;
            if let Err(err) = conversation.say(line).await {
                tracing::warn!("cannot speak a fixed line: {err:#}");
            }
        });
    }

    /// Looks for newer versions of the programs in `config`, asks the user and
    /// puts them into use. `true` if that settles it for some days.
    async fn update_programs(
        &self,
        config: &mut VoiceConfig,
        data_dir: &Path,
        swaps: &tokio::sync::mpsc::Sender<Swap>,
        is_wanted: bool,
    ) -> anyhow::Result<bool> {
        let language = self.settings().ui_language;
        let source = updates::Source::github()?;
        let mut found = source.look(config, data_dir).await?;
        let failed = self.fact(UPDATES_FAILED).await.unwrap_or_default();
        if !is_wanted {
            found.retain(|update| !failed.lines().any(|line| line == update.title()));
        }
        if found.is_empty() {
            if is_wanted {
                self.say_briefly(language.pick(
                    "Alles auf dem neuesten Stand!",
                    "Everything is up to date!",
                    "全都是最新的！",
                ));
            }
            return Ok(true);
        }
        let titles: Vec<String> = found.iter().map(updates::Update::title).collect();
        let confirmer = self
            .confirmer
            .clone()
            .with_patience(Duration::from_secs(120));
        let decision = confirmer.ask(&updates::question(&found, language)).await;
        tracing::info!(decision = decision.as_str(), ?titles, "newer programs");
        match decision {
            Decision::Accepted | Decision::AcceptedForSession => {}
            Decision::Declined => return Ok(true),
            Decision::TimedOut | Decision::NoStage => return Ok(false),
        }
        self.say_briefly(language.pick(
            "Ich lade es nebenher. Danach bin ich kurz still, weil ich meine Modelle neu starte.",
            "I load it meanwhile. After that I am silent for a moment while my models start again.",
            "我在后台下载。之后我会安静一小会儿，因为要重启我的模型。",
        ));
        let after = updates::with_updates(config, &found, data_dir);
        let loading = {
            let (found, folder) = (found.clone(), data_dir.to_owned());
            // Goes with this future.
            let cancel = self.shutdown.child_token();
            let runtime = tokio::runtime::Handle::current();
            tokio::task::spawn_blocking(move || {
                found
                    .iter()
                    .try_for_each(|update| update.load(&source, &folder, &cancel, &runtime))
            })
        };
        let trouble = |err| {
            self.say_briefly(language.pick(
                "Das Laden hat nicht geklappt. Ich bleibe bei dem, was ich habe.",
                "Loading did not work. I stay with what I have.",
                "下载没有成功，我先继续用现在的。",
            ));
            err
        };
        loading.await?.map_err(trouble)?;
        let (done, works) = tokio::sync::oneshot::channel();
        let swap = Swap {
            config: after.clone(),
            done,
        };
        swaps.send(swap).await?;
        if !works.await? {
            let failed = titles.iter().fold(failed, |all, title| all + title + "\n");
            self.store_fact(UPDATES_FAILED, failed).await;
            let folder = data_dir.to_owned();
            tokio::task::spawn_blocking(move || {
                for update in found {
                    update.discard(&folder);
                }
            })
            .await?;
            self.say_briefly(language.pick(
                "Die neue Version läuft hier nicht. Ich bin wieder bei der alten.",
                "The new version does not work here. I am back with the old one.",
                "新版本在这里运行不了，我又换回旧的了。",
            ));
            return Ok(true);
        }
        let (before, now, folder) = (config.clone(), after.clone(), data_dir.to_owned());
        tokio::task::spawn_blocking(move || updates::keep(&before, &now, &folder)).await??;
        *config = after;
        tracing::info!(?titles, "programs updated");
        self.say_briefly(language.pick(
            "Fertig, meine Programme sind jetzt neu.",
            "Done, my programs are new now.",
            "好了，我的程序现在都更新了。",
        ));
        Ok(true)
    }

    /// Writes about a day if it is time for that. Gives way as soon as the user
    /// talks: then it tries again later.
    async fn write_diary(&self) {
        let settings = self.settings();
        let now = Now::at(&ZonedDateTime::now());
        let (notes, facts, plain) = {
            let mut companion = life::lock(self.life.companion());
            let Some(notes) = companion.journal_due(now, settings.quiet_hours.from) else {
                return;
            };
            let companion = &*companion;
            let album = &companion.state().album;
            let prompts = settings.figure_language.of_prompts();
            let mut facts = notes.facts(album, prompts.shown());
            let mut plain = notes.plainly(album, settings.ui_language);
            if let Some(told) = companion.told_about(notes.day) {
                let label = prompts.pick("Der Nutzer erzählte dir", "The user told you");
                facts.push_str(&format!("\n- {label}: „{told}“"));
                let label = settings.ui_language.pick(
                    "Und du hast mir erzählt",
                    "And you told me",
                    "你还告诉我",
                );
                plain.push_str(&format!(" {label}: „{told}“"));
            }
            if let Some((question, answer)) = companion.answered_on(notes.day) {
                let label = prompts.pick("Du fragtest", "You asked");
                let said = prompts.pick("Der Nutzer antwortete", "The user answered");
                facts.push_str(&format!("\n- {label}: „{question}“ {said}: „{answer}“"));
                let label = settings.ui_language.pick(
                    "Auf meine Frage hast du gesagt",
                    "You answered my question with",
                    "你回答了我的问题",
                );
                plain.push_str(&format!(" {label}: „{answer}“"));
            }
            (notes, facts, plain)
        };
        let conversation = self.conversation.get();
        let model = conversation.and_then(|c| Some((c, c.llm()?)));
        let page = match model {
            None => None,
            Some((conversation, llm)) => {
                while conversation.is_busy() {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                let memory = self.memory.clone().filter(|_| settings.remembers_talks);
                let language = settings.figure_language;
                let work = async {
                    let page =
                        recollection::page(llm.as_ref(), memory, notes.day, &facts, language).await;
                    // It pushed the usual prompt out of the server's cache.
                    let _ = conversation.warm_up().await;
                    page
                };
                let talks_again = async {
                    while !conversation.is_busy() {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                };
                tokio::select! {
                    biased;
                    () = talks_again => return,
                    page = work => page.unwrap_or_else(|err| {
                        tracing::warn!("diary without the language model: {err:#}");
                        None
                    }),
                }
            }
        };
        life::lock(self.life.companion()).write_page(notes.day, &page.unwrap_or(plain));
        tracing::info!(day = %notes.day, "wrote into the diary");
        self.life.tidies_photos(now.day);
        if notes.day == now.day {
            self.life.react(Reaction {
                face: Some((nudgeling_protocol::Expression::Relaxed, 3000)),
                line: Some(lines::of(settings.figure_language).wrote_diary.clone()),
                ..Reaction::default()
            });
        }
    }

    /// Fetches the list of figures on the internet, once.
    async fn list_figures(&self) {
        let known = {
            let offers = self.offered_figures.lock();
            offers.unwrap_or_else(PoisonError::into_inner).clone()
        };
        let offers = if known.is_empty() {
            tokio::select! {
                () = self.shutdown.cancelled() => return,
                offers = more_figures::list(more_figures::SOURCE) => offers,
            }
        } else {
            Ok(known)
        };
        let mut offers = offers.unwrap_or_else(|err| {
            tracing::warn!("no list of figures: {err}");
            Vec::new()
        });
        if nudgeling_desktop::store_package().is_some() {
            // The Store wants the consent of those who hold the rights.
            offers.retain(|offer| !offer.is_fan_made());
        }
        self.hub.send(DaemonToStage::OnlineFigures {
            items: offers.iter().map(Offer::shown).collect(),
            failed: offers.is_empty(),
        });
        let mut offered = self
            .offered_figures
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *offered = offers;
    }

    /// Loads one of them if the user agrees, and changes into it.
    async fn load_figure(&self, id: &str) {
        let offer = {
            let offers = self.offered_figures.lock();
            let offers = offers.unwrap_or_else(PoisonError::into_inner);
            offers.iter().find(|o| o.id == id).cloned()
        };
        let Some(offer) = offer else {
            tracing::warn!("there is no figure {id:?} to load");
            return;
        };
        let language = self.settings().ui_language;
        if !self.figures.join(&offer.file).is_file() {
            let time_to_read = Duration::from_secs(120);
            let confirmer = self.confirmer.clone().with_patience(time_to_read);
            let question = offer.question(language);
            let decision = tokio::select! {
                () = self.shutdown.cancelled() => return,
                decision = confirmer.ask(&question) => decision,
            };
            tracing::info!(decision = decision.as_str(), id, "figure from the internet");
            if decision != Decision::Accepted {
                return;
            }
            self.say_briefly(language.pick(
                "Ich hole sie, einen Moment …",
                "I am fetching it, one moment …",
                "我去把它取来，稍等……",
            ));
        }
        let loaded = tokio::select! {
            () = self.shutdown.cancelled() => return,
            loaded = more_figures::download(&offer, &self.figures) => loaded,
        };
        if let Err(err) = loaded {
            tracing::warn!("figure not loaded: {err}");
            self.say_briefly(language.pick(
                "Das hat nicht geklappt, ich konnte die Figur nicht laden.",
                "That did not work, I could not load the figure.",
                "没有成功，我没能下载这个角色。",
            ));
            return;
        }
        if let Err(err) = self.choose_avatar(offer.file).await {
            tracing::warn!("choice of the avatar not stored: {err:#}");
        }
    }

    /// The user dropped this onto the figure.
    async fn gets_file(&self, path: PathBuf) {
        let looked = path.clone();
        let Ok(kind) = tokio::task::spawn_blocking(move || Kind::of(&looked)).await else {
            return;
        };
        tracing::info!(?kind, "got a file");
        let has_choice = match kind {
            Kind::Text => true,
            Kind::Picture => self.eyes.are_open() || reads_pictures().await,
            _ => false,
        };
        if has_choice {
            self.offers_drop(kind, path).await;
        } else {
            self.uses_file(kind, path, DropUse::Look).await;
        }
    }

    /// Asks what to do with it.
    async fn offers_drop(&self, kind: Kind, path: PathBuf) {
        let is_picture = kind == Kind::Picture;
        let has_voice = self.conversation.get().is_some_and(|c| c.has_voice());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let offer = DaemonToStage::DropOffered {
            name: name.into_owned(),
            can_look: if is_picture {
                self.eyes.are_open()
            } else {
                self.local_llm().is_some()
            },
            can_read: has_voice && (!is_picture || reads_pictures().await),
        };
        let number = {
            // Told while it is locked: the end of an older one comes before it.
            let mut offered = self.lock_offered();
            self.hub.send(offer);
            offered.0 += 1;
            offered.1 = Some((kind, path));
            offered.0
        };
        let ctx = self.clone();
        tokio::spawn(async move {
            tokio::select! {
                () = ctx.shutdown.cancelled() => return,
                () = tokio::time::sleep(OFFERS_FOR) => {}
            }
            // The same file may have been dropped again since.
            let mut offered = ctx.lock_offered();
            if offered.0 == number && offered.1.take().is_some() {
                ctx.hub.send(DaemonToStage::DropSettled);
            }
        });
    }

    fn lock_offered(&self) -> std::sync::MutexGuard<'_, Offered> {
        self.offered_drop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Nothing is asked any more; what it was about.
    fn settle_drop(&self) -> Option<(Kind, PathBuf)> {
        let mut offered = self.lock_offered();
        self.hub.send(DaemonToStage::DropSettled);
        offered.1.take()
    }

    fn local_llm(&self) -> Option<Arc<dyn LlmProvider>> {
        self.conversation.get().and_then(|c| c.local_llm())
    }

    /// Does what the user chose for something they dropped.
    async fn uses_file(&self, kind: Kind, path: PathBuf, how: DropUse) {
        let language = self.settings().ui_language;
        let work = async {
            match how {
                DropUse::Look => self.takes(kind, path).await,
                DropUse::Read => self.reads_file(kind, path).await,
                DropUse::Note => self.notes_file(kind, path).await,
                DropUse::Task => self.finds_tasks(kind, path).await,
                DropUse::Nothing => Ok(()),
            }
        };
        let done = tokio::select! {
            () = self.shutdown.cancelled() => return,
            done = work => done,
        };

        if let Err(err) = done {
            tracing::warn!(?kind, "nothing came of the file: {err:#}");
            self.say_briefly(if err.is::<crate::files::NoText>() {
                language.pick(
                    "Darin finde ich keinen Text, den ich lesen kann. Vielleicht sind es nur Bilder.",
                    "I find no text in it that I can read. Maybe there are only pictures.", "我在里面找不到能读的文字，可能只有图片。")
            } else {
                language.pick(
                    "Damit komme ich gerade nicht zurecht.",
                    "I cannot manage that right now.", "这个我现在处理不了。")
            });
        }
    }

    fn thinks_about_it(&self) {
        self.hub.send(DaemonToStage::PlayGesture {
            gesture: nudgeling_protocol::Gesture::Think,
        });
    }

    fn has_too_many_sheets(&self) {
        self.say_briefly(self.settings().ui_language.pick(
            "Der Notizblock ist voll. Wirf erst ein Blatt weg, das du nicht mehr brauchst.",
            "The notepad is full. Throw away a sheet you no longer need first.",
            "记事本满了。请先扔掉一张不再需要的纸。",
        ));
    }

    /// Reads a text or the words in a picture aloud.
    async fn reads_file(&self, kind: Kind, path: PathBuf) -> anyhow::Result<()> {
        let Some(conversation) = self.reader() else {
            return Ok(());
        };
        self.thinks_about_it();
        let (text, is_all) = drops::in_time(move || {
            if kind == Kind::Picture {
                Ok((drops::read_words_of_picture(&path)?, true))
            } else {
                drops::read_note(&path)
            }
        })
        .await?;
        let mut pieces = aloud::pieces(&text);
        if pieces.is_empty() {
            return Err(crate::files::NoText.into());
        }
        if !is_all {
            let ui = self.settings().ui_language;
            pieces.push(
                ui.pick(
                    "So weit der Anfang, der Rest ist mir zu lang.",
                    "That was the beginning, the rest is too long for me.",
                    "开头就是这样，后面太长了。",
                )
                .to_owned(),
            );
        }
        self.reads_out(&conversation, &pieces, &CancellationToken::new())
            .await;
        Ok(())
    }

    /// Puts a text, or what is in a picture, onto a new sheet.
    async fn notes_file(&self, kind: Kind, path: PathBuf) -> anyhow::Result<()> {
        let ui = self.settings().ui_language;
        let (text, is_all) = if kind == Kind::Picture && !self.eyes.are_open() {
            let words = drops::in_time(move || drops::read_words_of_picture(&path));
            (words.await?, true)
        } else if kind == Kind::Picture {
            self.thinks_about_it();
            let picture = tokio::task::spawn_blocking(move || drops::read_picture(&path)).await??;
            let language = life::lock(self.life.companion()).language();
            (
                drops::note_of_picture(&self.eyes, picture, language).await?,
                true,
            )
        } else {
            drops::in_time(move || drops::read_note(&path)).await?
        };
        if !self.notepad.add(&text) {
            self.has_too_many_sheets();
        } else if !is_all {
            self.say_briefly(ui.pick(
                "Das ist zu lang für ein Blatt, ich habe nur den Anfang notiert.",
                "That is too long for one sheet, I only noted the beginning.",
                "一张纸写不下，我只记了开头。",
            ));
        }
        Ok(())
    }

    /// Puts what is to be done according to a text or a picture onto the list.
    async fn finds_tasks(&self, kind: Kind, path: PathBuf) -> anyhow::Result<()> {
        let language = life::lock(self.life.companion()).language();
        let tasks = if kind == Kind::Picture && self.eyes.are_open() {
            self.thinks_about_it();
            let picture = tokio::task::spawn_blocking(move || drops::read_picture(&path)).await??;
            drops::tasks_in_picture(&self.eyes, picture, language).await?
        } else {
            let text = drops::in_time(move || {
                if kind == Kind::Picture {
                    drops::read_words_of_picture(&path)
                } else {
                    drops::read_text(&path)
                }
            })
            .await?;
            let listed = drops::listed_tasks(&text);
            match self.local_llm() {
                _ if !listed.is_empty() => listed,
                Some(llm) => {
                    self.thinks_about_it();
                    drops::find_tasks(llm.as_ref(), &text, language).await?
                }
                None => drops::first_line(&text),
            }
        };
        let done = match (self.settings().ui_language, tasks.len()) {
            (UiLanguage::De, 1) => "Ich habe eine Aufgabe auf die Liste gesetzt.".to_owned(),
            (UiLanguage::En, 1) => "I put one task on the list.".to_owned(),
            (UiLanguage::De, many) => format!("Ich habe {many} Aufgaben auf die Liste gesetzt."),
            (UiLanguage::En, many) => format!("I put {many} tasks on the list."),
            (UiLanguage::Zh, many) => format!("我把{many}项任务放进了清单。"),
        };
        self.life.add_tasks(&tasks, done);
        Ok(())
    }

    /// Writes on a sheet of the notepad what the user wants.
    async fn works_on_sheet(&self, id: u32, wish: SheetWish, part: Option<SheetPart>) {
        let ui = self.settings().ui_language;
        let Some(llm) = self.local_llm() else {
            self.say_briefly(ui.pick(
                "Zum Mitschreiben brauche ich ein Sprachmodell auf diesem Computer, und das ist gerade nicht da.",
                "To write along I need a language model on this computer, and there is none right now.", "要和你一起写，我需要这台电脑上的语言模型，可它现在不在。"));
            return;
        };
        if !self.notepad.is_busy() {
            self.thinks_about_it();
        }
        let language = life::lock(self.life.companion()).language();
        let work = tokio::select! {
            () = self.shutdown.cancelled() => return,
            work = self.notepad.work(llm.as_ref(), id, wish, part, language) => work,
        };
        match work {
            Ok(Work::Written) => self.life.react_with(
                Reaction {
                    face: Some((nudgeling_protocol::Expression::Happy, 1500)),
                    ..Reaction::default()
                },
                false,
            ),
            Ok(Work::Said(line)) => self.life.react_with(
                Reaction {
                    line: Some(line),
                    ..Reaction::default()
                },
                false,
            ),
            Ok(Work::Stopped) => {}
            Ok(Work::Busy) => self.say_briefly(ui.pick(
                "Moment, ich schreibe noch.",
                "One moment, I am still writing.",
                "等一下，我还在写。",
            )),
            Ok(Work::TooLong) => self.say_briefly(ui.pick(
                "Das ist mir zu lang auf einmal. Markier den Teil, um den es geht.",
                "That is too long for me at once. Mark the part it is about.",
                "一次这么长我处理不了。请选中你要改的那一段。",
            )),
            Err(err) => {
                tracing::warn!("nothing written on the notepad: {err:#}");
                self.say_briefly(ui.pick(
                    "Das hat nicht geklappt, der Text ist unverändert.",
                    "That did not work, the text is unchanged.",
                    "没有成功，文字没有改动。",
                ));
            }
        }
    }

    /// Reads a sheet of the notepad aloud, or a part of it. The user asked for
    /// it, so the quiet hours do not count; a meeting does.
    async fn reads_sheet(&self, id: u32, part: Option<SheetPart>) {
        let Some(conversation) = self.reader() else {
            return;
        };
        if let Some(reading) = self.notepad.read(id, part) {
            self.reads_out(&conversation, &reading.pieces, &reading.stop)
                .await;
        }
    }

    /// Reads a page of the diary aloud, as the user asked for it.
    async fn reads_diary_aloud(&self, id: &str) {
        let (today, language) = (
            Now::at(&ZonedDateTime::now()).day,
            self.settings().ui_language,
        );
        let entries = book::entries(life::lock(self.life.companion()).state(), today, language);
        let Some(entry) = entries.into_iter().find(|entry| entry.id == id) else {
            return;
        };
        let Some(conversation) = self.reader() else {
            return;
        };
        let text = format!("{}.\n{}", entry.title, entry.text);
        if let Some(reading) = self.notepad.read_text(&text) {
            self.reads_out(&conversation, &reading.pieces, &reading.stop)
                .await;
        }
    }

    /// Who reads aloud; `None`: that is not possible now, and it said so.
    fn reader(&self) -> Option<Arc<Conversation>> {
        let ui = self.settings().ui_language;
        let may_speak = self.everyday.discretion().may_speak();
        let conversation = self.conversation.get().filter(|c| c.has_voice());
        let conversation = conversation.filter(|_| may_speak);
        if conversation.is_none() {
            self.say_briefly(if may_speak {
                ui.pick(
                    "Meine Stimme ist gerade aus, da kann ich nicht vorlesen.",
                    "My voice is off right now, so I cannot read aloud.",
                    "我的声音现在关着，没法朗读。",
                )
            } else {
                ui.pick(
                    "In einer Besprechung lese ich nicht laut vor.",
                    "I do not read aloud during a meeting.",
                    "开会的时候我不朗读。",
                )
            });
        }
        conversation.cloned()
    }

    async fn reads_out(
        &self,
        conversation: &Arc<Conversation>,
        pieces: &[String],
        stop: &CancellationToken,
    ) {
        let ui = self.settings().ui_language;
        self.life.reads_from_book(true);
        let read = tokio::select! {
            () = self.shutdown.cancelled() => return,
            read = conversation.read_aloud(pieces, stop) => read,
        };
        self.life.reads_from_book(false);
        match read {
            Ok(true) => {}
            Ok(false) => self.say_briefly(ui.pick(
                "Gleich, ich rede gerade noch.",
                "In a moment, I am still talking.",
                "马上，我还在说话呢。",
            )),
            Err(err) => {
                tracing::warn!("it is not read aloud: {err:#}");
                self.say_briefly(ui.pick(
                    "Meine Stimme macht gerade nicht mit.",
                    "My voice does not work right now.",
                    "我的声音现在不听使唤。",
                ));
            }
        }
    }

    async fn takes(&self, kind: Kind, path: PathBuf) -> anyhow::Result<()> {
        let ui = self.settings().ui_language;
        let language = life::lock(self.life.companion()).language();
        let thinks = || {
            self.hub.send(DaemonToStage::PlayGesture {
                gesture: nudgeling_protocol::Gesture::Think,
            });
        };
        let line = match kind {
            Kind::Figure => {
                let figures = self.figures.clone();
                let kept = tokio::task::spawn_blocking(move || drops::keep_figure(&path, &figures));
                return self.choose_avatar(kept.await??).await;
            }
            Kind::Pack => {
                let packs = self.packs.clone();
                tokio::task::spawn_blocking(move || drops::keep_pack(&path, &packs)).await??;
                self.reads_packs().await?;
                self.say_briefly(ui.pick(
                    "Danke! Das kenne ich ab jetzt.",
                    "Thanks! I know it from now on.",
                    "谢谢！我现在就认识里面的内容了。",
                ));
                return Ok(());
            }
            Kind::Unknown => {
                self.say_briefly(ui.pick(
                    "Damit kann ich nichts anfangen. Figuren, Bilder und Texte mag ich, auch als PDF oder Word-Datei!",
                    "I cannot do anything with that. I like figures, pictures and texts, also as PDF or Word files!", "这个我用不上。我喜欢角色、图片和文字，PDF 或 Word 文件也行！"));
                return Ok(());
            }
            Kind::Picture if !self.eyes.are_open() => {
                self.say_briefly(ui.pick(
                    "Bilder kann ich mir gerade nicht ansehen.",
                    "I cannot look at pictures right now.",
                    "我现在看不了图片。",
                ));
                return Ok(());
            }
            Kind::Picture => {
                thinks();
                let picture =
                    tokio::task::spawn_blocking(move || drops::read_picture(&path)).await??;
                let question = language.of_prompts().pick(
                    "Was ist auf dem Bild, und was fällt dir dazu ein?",
                    "What is in the picture, and what comes to your mind?",
                );
                self.eyes
                    .look(EyesView::File, picture, question, language)
                    .await?
            }
            Kind::Text => {
                let llm = self.conversation.get().and_then(|c| c.local_llm());
                let Some(llm) = llm else {
                    self.say_briefly(ui.pick(
                        "Texte kann ich gerade nicht lesen.",
                        "I cannot read texts right now.",
                        "我现在读不了文字。",
                    ));
                    return Ok(());
                };
                thinks();
                let text = drops::in_time(move || drops::read_text(&path)).await?;
                drops::remark(llm.as_ref(), &text, language).await?
            }
        };
        let reaction = Reaction {
            line: Some(line),
            ..Reaction::default()
        };
        self.life.react_with(reaction, false);
        Ok(())
    }

    fn say_briefly(&self, text: &str) {
        self.hub.send(DaemonToStage::ShowBubble {
            text: text.to_owned(),
            duration_ms: 6000,
        });
    }

    fn mood_snapshot(&self) -> nudgeling_protocol::MoodSnapshot {
        self.mood
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .snapshot()
    }
}

/// Runs the daemon until Ctrl+C, the `quit` console command, "Beenden" in the
/// menu or the end of the stage it started.
///
/// # Errors
/// Startup failures (port in use, unreadable data directory), or no stage
/// although it is needed.
pub async fn run(config: DaemonConfig) -> anyhow::Result<Ending> {
    let desktop = platform_adapter();
    tracing::info!(
        backend = %desktop.backend(),
        capabilities = ?desktop.capabilities(),
        "desktop adapter ready"
    );

    // First of all: who has the port has the memory for itself.
    let hub = StageHub::new();
    let (console, commands) = tokio::sync::mpsc::channel(4);
    let server = IpcServer::bind_for_user(config.ipc_addr, hub.clone())
        .await?
        .with_console(console);
    let guests = server.guests();
    let copies = config
        .kept_dir
        .as_deref()
        .map_or_else(|| backup::folder_in(&config.data_dir), backup::folder_in);
    let repair = backup::look_after(&copies, &config.data_dir.join(MEMORY_FILE));
    let memory = open_memory(&config.data_dir);
    let backups = Backups::new(copies, memory.clone());
    let packs_off = memory
        .as_ref()
        .and_then(|m| m.get_fact(PACKS_OFF_KEY).ok().flatten())
        .unwrap_or_default();
    let shelf = Shelf::open(&config.data_dir.join("packs"), &packs_off);
    let worn = memory
        .as_ref()
        .and_then(|m| m.get_fact(THING_KEY).ok().flatten())
        .filter(|name| !name.is_empty());
    let shutdown = CancellationToken::new();

    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_secs());
    let mood = Arc::new(Mutex::new(DefaultMoodEngine::new(config.personality, seed)));
    let conversation = Arc::new(OnceLock::new());
    let life = Life::new(
        Arc::clone(&desktop),
        hub.clone(),
        Arc::clone(&mood),
        memory.clone(),
        Arc::clone(&conversation),
        life::load_companion(memory.as_deref(), config.temperament, seed),
    );
    life.keeps_photos(Photos::in_data(&config.data_dir));
    let note = config.data_dir.join(narrowed::FILE);
    {
        // A window that is still narrow since a crash.
        let (note, desktop) = (note.clone(), Arc::clone(&desktop));
        let done = tokio::task::spawn_blocking(move || narrowed::recover(&note, desktop.as_ref()));
        if let Err(err) = done.await {
            tracing::warn!(%err, "no look at the window of the last run");
        }
    }
    let runner = ActionRunner::new(Arc::clone(&desktop), hub.clone(), ActionConfig::default());
    let runner = Arc::new(runner.with_notes(note));
    let voice_config = config
        .voice
        .then(|| VoiceConfig::load_or_create(&config.data_dir.join("voice.toml")));
    let defaults = match &voice_config {
        Some(Ok(voice)) => Settings::from_config(voice),
        _ => Settings::default(),
    };
    let defaults = Settings {
        temperament: config.temperament,
        ..defaults
    };
    let mut stored = Settings::load(memory.as_deref(), defaults);
    if matches!(voice_config, Some(Ok(_))) && stored.full_access && !stored.thinks_here {
        // Another model can answer now. Should it go again, the user is asked anew.
        stored.full_access = false;
        if let Some(memory) = &memory
            && let Err(err) = stored.save(memory.as_ref())
        {
            tracing::warn!("full access stays stored: {err:#}");
        }
    }
    let settings = SharedSettings::new(stored);
    let weather = Weather::new(memory.clone());
    let audio = AudioSettings::load(memory.clone());
    let microphone = audio.choices().of(AudioUse::Input);
    microphone.set_raw(settings.get().raw_microphone);
    let figure_voices = FigureVoices::load(memory.clone());
    let mut playtime = Playtime::default();
    let mut room = Room::default();
    let is_playing = playtime.first_look(desktop.as_ref());
    let need = match &voice_config {
        Some(Ok(voice)) if is_playing => voice.graphics_need(),
        _ => 0,
    };
    let is_playing = room.at_start(
        stored.makes_room,
        is_playing,
        nudgeling_desktop::graphics_memory,
        need,
    );
    let everyday = Everyday::load(
        settings.clone(),
        Arc::clone(life.companion()),
        memory.clone(),
    )
    .with_backups(backups.clone());
    let life = life
        .with_nudges(Arc::clone(&runner), settings.clone())
        .with_weather(weather.clone())
        .with_everyday(everyday.clone());
    life.set_language(stored.figure_language);
    life.set_character(stored.temperament, stored.strict_needs);
    let worn = Arc::new(Mutex::new(worn));
    let (closet, wishes) = Closet::new(
        settings.clone(),
        Arc::clone(life.companion()),
        shelf.clone(),
        Arc::clone(&worn),
    );
    let identity = Identity::load(memory.clone(), hub.clone());
    if let Some(Ok(voice)) = &voice_config {
        identity.configure(voice);
    }
    let (door, muted) = (Door::default(), Arc::new(AtomicBool::new(false)));
    let notepad = Notepad::load(hub.clone(), memory.clone()).with_backups(backups.clone());
    let ctx = Ctx {
        reflexes: Reflexes::new(
            hub.clone(),
            Arc::clone(life.companion()),
            Some(life.body()),
            settings.clone(),
            Arc::clone(&mood),
        )
        .with_backups(backups.clone())
        .with_closet(closet.clone())
        .with_identity(identity.clone())
        .with_desktop(Arc::clone(&desktop))
        .with_everyday(everyday.clone())
        .with_weather(weather.clone())
        .with_door(door.clone())
        .with_notes(notepad.clone(), memory.clone()),
        backups: backups.clone(),
        restart: Arc::default(),
        installer: Arc::default(),
        muted,
        news: Arc::new(Mutex::new(repair.map(|r| r.words(stored.ui_language)))),
        logs: config.data_dir.join("logs"),
        confirmer: Confirmer::new(hub.clone()),
        figures: config.data_dir.join("avatars"),
        packs: config.data_dir.join("packs"),
        has_drop: Arc::default(),
        offered_drop: Arc::default(),
        notepad,
        eyes: Eyes::default(),
        offered_figures: Arc::default(),
        loading_figures: Arc::default(),
        shelf,
        worn,
        closet,
        identity,
        everyday,
        invitation: Arc::default(),
        wants_updates: Arc::default(),
        wants_version: Arc::default(),
        updates_itself: config.updates_itself,
        has_models: Arc::default(),
        runner,
        desktop,
        hub,
        mood,
        settings,
        figure_voices,
        audio,
        weather,
        search: Search::default(),
        autostart: config.autostart.filter(Autostart::is_supported),
        listening: Arc::new(watch::Sender::new(listening(&stored, false, false))),
        talks: Arc::default(),
        wanted_key: Arc::default(),
        voice: Arc::new(Mutex::new(VoiceNow::without(VoiceState::Off))),
        playing: Arc::new(watch::Sender::new(is_playing)),
        is_deaf: Arc::default(),
        ears_changed: Arc::default(),
        ears_wanted: Arc::default(),
        lean_graphics: Arc::new(watch::Sender::new(stored.lean_graphics)),
        memory,
        life,
        shutdown: shutdown.clone(),
        conversation,
        devices: Arc::default(),
        far: Arc::default(),
    };

    let gave_up = Arc::new(AtomicBool::new(false));
    let mut tasks = tokio::task::JoinSet::new();
    tasks.spawn(server.run(shutdown.clone()));
    if let Some(address) = config.devices {
        let at_door = (config.stage.as_ref()).map(|stage| Arc::clone(&stage.at_door));
        let house = Household {
            ctx: ctx.clone(),
            at_door: at_door.unwrap_or_default(),
        };
        // Before the stage starts: the figure may be somewhere else.
        let devices = Devices::new(&config.data_dir, address, Arc::new(house));
        let _ = ctx.devices.set(devices.clone());
        tasks.spawn(devices.run(shutdown.clone()));
    }
    if let Some(command) = config.stage {
        // From the first moment as the figure the user chose.
        let figure = ctx.avatar().await.unwrap_or_else(|err| {
            tracing::warn!("choice of the avatar not read: {err:#}");
            None
        });
        let avatars = ctx.figures.clone();
        let visits = Visits {
            life: ctx.life.clone(),
            guests,
            desktop: Arc::clone(&ctx.desktop),
            settings: ctx.settings.clone(),
            identity: ctx.identity.clone(),
            voices: ctx.figure_voices.clone(),
            door,
            bell: Bell {
                audio: Some(ctx.audio.clone()),
                muted: Arc::clone(&ctx.muted),
            },
            confirmer: ctx.confirmer.clone(),
            weather: ctx.weather.clone(),
            search: ctx.search.clone(),
            invitation: Arc::clone(&ctx.invitation),
        };
        tasks.spawn(visitors(
            visits,
            ctx.clone(),
            command.clone().as_guest(),
            avatars.clone(),
        ));
        let command = command.with_avatars(&avatars, figure.as_deref());
        let (hub, shutdown) = (ctx.hub.clone(), shutdown.clone());
        let desktop = Arc::clone(&ctx.desktop);
        let lean = ctx.lean_graphics.subscribe();
        let hidden = ctx.life.hidden().subscribe();
        let (gave_up, needs_stage) = (Arc::clone(&gave_up), config.needs_stage);
        tasks.spawn(async move {
            let mut patience = Patience::default();
            if needs_stage {
                // The shipped figure only starts through this program.
                patience.existing = Duration::ZERO;
            }
            let end = stage_process::look_after(
                command,
                desktop,
                hub,
                patience,
                lean,
                hidden,
                shutdown.clone(),
            )
            .await;
            match end {
                End::Closed | End::SessionOver => shutdown.cancel(),
                End::GaveUp if needs_stage => {
                    gave_up.store(true, Ordering::Relaxed);
                    shutdown.cancel();
                }
                End::GaveUp | End::Shutdown => {}
            }
        });
    }
    tasks.spawn(stage_event_loop(ctx.clone()));
    tasks.spawn(mood_ticker(ctx.clone()));
    tasks.spawn(search_access(ctx.clone()));
    tasks.spawn(ctx.reflexes.clone().charades_clock(shutdown.clone()));
    tasks.spawn(backups.run(shutdown.clone()));
    tasks.spawn(talks::run(
        ctx.memory.clone(),
        ctx.settings.clone(),
        shutdown.clone(),
    ));
    tasks.spawn(quiet_while_hidden(ctx.clone()));
    tasks.spawn(follow_day(ctx.clone()));
    tasks.spawn(watch_for_games(ctx.clone(), playtime, room));
    if config.watches_keys && can_watch_keys() {
        tasks.spawn(watch_keys(ctx.clone()));
    }
    if config.tray {
        tasks.spawn(tray_loop(ctx.clone()));
    }
    tasks.spawn(watch_pointer(
        Arc::clone(&ctx.desktop),
        ctx.hub.clone(),
        ctx.life.clone(),
        shutdown.clone(),
    ));
    tasks.spawn(ctx.life.clone().run(shutdown.clone()));
    match voice_config {
        Some(Ok(voice)) => {
            ctx.life.voice_loading();
            let ctx = ctx.clone();
            let data_dir = config.data_dir.clone();
            tasks.spawn(async move {
                let life = ctx.life.clone();
                voice_task(ctx, data_dir, voice).await;
                life.voice_settled();
            });
        }
        Some(Err(err)) => {
            tracing::error!("voice disabled: {err:#}");
            ctx.set_voice(VoiceNow::without(VoiceState::Failed));
        }
        None => {}
    }
    tasks.spawn(recollect_loop(ctx.clone()));
    tasks.spawn(diary_loop(ctx.clone()));
    if let Some(way) = ctx.updates_itself {
        tasks.spawn(watch_for_itself(ctx.clone(), way, config.data_dir.clone()));
    }
    tasks.spawn(closet_loop(ctx.clone(), wishes));
    tasks.spawn(remote_console(ctx.clone(), commands));
    if config.console {
        tasks.spawn(console_loop(ctx.clone()));
        println!("Nudgeling daemon ready. Type 'help' for commands.");
    }

    tokio::select! {
        () = shutdown.cancelled() => {}
        signal = tokio::signal::ctrl_c() => {
            signal.context("failed to listen for Ctrl+C")?;
            tracing::info!("Ctrl+C received, shutting down");
            shutdown.cancel();
        }
    }
    // Give connections a moment to send their close frames.
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        while tasks.join_next().await.is_some() {}
    })
    .await;
    ctx.everyday.stored().await;
    ctx.notepad.stored().await;
    anyhow::ensure!(!gave_up.load(Ordering::Relaxed), "the stage does not run");
    Ok(if let Some(installer) = ctx.installer.get() {
        Ending::Update(installer.clone())
    } else if ctx.restart.load(Ordering::Relaxed) {
        Ending::Restart
    } else {
        Ending::Quit
    })
}

/// Closes the microphone and falls silent while the figure is hidden.
async fn quiet_while_hidden(ctx: Ctx) {
    let mut hidden = ctx.life.hidden().subscribe();
    loop {
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            changed = hidden.changed() => if changed.is_err() { return },
        }
        let is_hidden = *hidden.borrow_and_update();
        ctx.set_listening();
        if is_hidden && let Some(conversation) = ctx.conversation.get() {
            conversation.interrupt();
        }
    }
}

/// Follows the keys the user chose, until the shutdown.
async fn watch_keys(ctx: Ctx) {
    const TICK: Duration = Duration::from_millis(15);
    /// While there is no key to look at.
    const IDLE: Duration = Duration::from_millis(200);
    let mut choosing: Option<Choosing> = None;
    let mut wishes = ctx.wanted_key.subscribe();
    let mut talk = Follower::default();
    let (mut layer, mut hide) = (OneShot::default(), OneShot::default());
    let layer_pressed = Arc::new(tokio::sync::Notify::new());
    let hide_pressed = Arc::new(tokio::sync::Notify::new());
    let register = |key: KeyChord, pressed: &Arc<tokio::sync::Notify>| {
        let pressed = Arc::clone(pressed);
        HotKey::start(key, Box::new(move || pressed.notify_one()))
            .inspect_err(|err| tracing::info!(%err, "a key is only watched"))
            .ok()
    };
    loop {
        let settings = ctx.settings();
        let is_idle = ctx.wanted_key.borrow().what.is_none()
            && settings.talk_key.is_none()
            && !layer.is_watched(settings.layer_key)
            && !hide.is_watched(settings.hides_with());
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            () = ctx.life.wants_front().notified() => {
                if let Err(err) = ctx.put_behind(false).await {
                    tracing::warn!("place of the figure not stored: {err:#}");
                }
                continue;
            }
            () = layer_pressed.notified() => {
                // While one is being chosen it does nothing.
                if ctx.wanted_key.borrow().what.is_none()
                    && let Err(err) = ctx.put_behind(!ctx.settings().is_behind).await
                {
                    tracing::warn!("place of the figure not stored: {err:#}");
                }
                continue;
            }
            () = hide_pressed.notified() => {
                if ctx.wanted_key.borrow().what.is_none() {
                    ctx.hide(!ctx.is_hidden());
                }
                continue;
            }
            // From now on the next key is meant for that.
            Ok(()) = wishes.changed() => {}
            () = tokio::time::sleep(if is_idle { IDLE } else { TICK }) => {}
        }
        let wanted = ctx.wanted_key.borrow().what;
        if choosing.as_ref().map(|c| c.what) != wanted {
            choosing = wanted.map(|what| Choosing::new(what, Instant::now()));
        }
        if let Some(now) = &mut choosing {
            let end = if ctx.is_hidden() {
                Some(Chosen::Nothing)
            } else {
                now.look(nudgeling_desktop::pressed(), Instant::now())
            };
            let (what, needs_modifier) = (now.what, now.needs_modifier);
            if let Some(end) = end {
                choosing = None;
                ctx.wanted_key.send_replace(Wanted::default());
                if let Chosen::Key(key) = end {
                    ctx.assign_key(what, Some(key)).await;
                } else {
                    ctx.send_shortcuts();
                }
            } else if ctx.wanted_key.send_if_modified(|wanted| {
                std::mem::replace(&mut wanted.needs_modifier, needs_modifier) != needs_modifier
            }) {
                ctx.send_shortcuts();
            }
        }
        let settings = ctx.settings();
        // The key that is just being chosen does nothing yet.
        let is_choosing = choosing.is_some();
        let is_held = nudgeling_desktop::is_held;
        if let Some(is_held) = talk.look(settings.talk_key.filter(|_| !is_choosing), is_held) {
            ctx.hold_to_talk(is_held);
        }
        if hide.look(settings.hides_with(), is_choosing, is_held, |key| {
            register(key, &hide_pressed)
        }) {
            ctx.hide(!ctx.is_hidden());
        }
        if layer.look(settings.layer_key, is_choosing, is_held, |key| {
            register(key, &layer_pressed)
        }) && let Err(err) = ctx.put_behind(!settings.is_behind).await
        {
            tracing::warn!("place of the figure not stored: {err:#}");
        }
    }
}

/// The icon beside the clock, until the shutdown.
async fn tray_loop(ctx: Ctx) {
    /// The menu is at most this old.
    const REFRESH: Duration = Duration::from_millis(500);
    let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
    let started = tokio::task::spawn_blocking(move || {
        let on_event = move |event| {
            let _ = tx.send(event);
        };
        Tray::start("Nudgeling", Box::new(on_event))
    });
    let tray = match started.await {
        Ok(Ok(tray)) => tray,
        Ok(Err(err)) => {
            tracing::info!(%err, "no icon beside the clock");
            return;
        }
        Err(err) => {
            tracing::warn!(%err, "no icon beside the clock");
            return;
        }
    };
    let all = ctx.backups.all();
    let mut shown: Option<View> = None;
    loop {
        let settings = ctx.settings();
        let view = View {
            language: settings.ui_language,
            hidden: ctx.is_hidden(),
            muted: ctx.muted.load(Ordering::Relaxed),
            microphone: settings.microphone,
            can_listen: ctx.voice().can_listen,
            shortcut: settings.shortcut,
            hide_key: settings.hide_key,
            behind: can_watch_keys().then_some(settings.is_behind),
            layer_key: settings.layer_key,
            public: settings.in_public,
            meeting: ctx.everyday.discretion().meeting,
            backups: all.borrow().clone(),
            devices: (ctx.devices.get()).map(Devices::shown).unwrap_or_default(),
            pairing: (ctx.devices.get())
                .and_then(Devices::pairing)
                .map(|code| code.to_string()),
        };
        if shown.as_ref() != Some(&view) {
            tray.set_menu(view.entries());
        }
        let event = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            event = events.recv() => match event {
                Some(event) => event,
                None => return,
            },
            () = tokio::time::sleep(REFRESH) => {
                shown = Some(view);
                continue;
            }
        };
        let wish = match event {
            TrayEvent::Clicked => Some(Wish::Hide),
            // Of the menu that the user saw.
            TrayEvent::Chosen(id) => shown.as_ref().unwrap_or(&view).wish(id),
            TrayEvent::SessionEnds => {
                tracing::info!("the user logs off or shuts down");
                ctx.shutdown.cancel();
                return;
            }
        };
        shown = Some(view);
        if let Some(wish) = wish {
            fulfil(&ctx, wish).await;
        }
    }
}

/// Does what the user chose at the icon.
async fn fulfil(ctx: &Ctx, wish: Wish) {
    let changed = match wish {
        Wish::Hide => {
            ctx.hide(!ctx.is_hidden());
            Ok(())
        }
        Wish::Mute => {
            ctx.mute(!ctx.muted.load(Ordering::Relaxed));
            Ok(())
        }
        Wish::Microphone => ctx.change_settings(|s| s.microphone = !s.microphone).await,
        Wish::Behind => ctx.put_behind(!ctx.settings().is_behind).await,
        Wish::Public => {
            // It says so in its bubble, if it is there.
            let line = ctx.everyday.switch(Mode::Public, !ctx.settings().in_public);
            ctx.life.confirms(line);
            Ok(())
        }
        Wish::EndMeeting => {
            ctx.ends_meeting();
            Ok(())
        }
        Wish::Shortcut => ctx.change_settings(|s| s.shortcut = !s.shortcut).await,
        Wish::Logs => nudgeling_desktop::open_folder(&ctx.logs).map_err(Into::into),
        Wish::Quit => {
            tracing::info!("the user ends the program at the icon");
            ctx.shutdown.cancel();
            Ok(())
        }
        Wish::BackUp => {
            let ctx = ctx.clone();
            tokio::spawn(async move {
                ctx.note(match ctx.backups.make().await {
                    Ok(()) => (
                        "Meine Erinnerungen sind gesichert.",
                        "My memories are backed up.",
                        "我的记忆已经备份好了。",
                    ),
                    Err(err) => {
                        tracing::warn!("no backup of the memory: {err:#}");
                        (
                            "Ich konnte meine Erinnerungen nicht sichern.",
                            "I could not back up my memories.",
                            "我没能备份我的记忆。",
                        )
                    }
                });
            });
            Ok(())
        }
        Wish::Pair => ctx.pairs(),
        Wish::MoveTo(key) => {
            if let Some(devices) = ctx.devices.get().cloned() {
                tokio::spawn(async move { devices.move_to(key).await });
            }
            Ok(())
        }
        Wish::Separate(key) => {
            if let Some(devices) = ctx.devices.get().cloned() {
                tokio::spawn(async move { devices.forgets(key).await });
            }
            Ok(())
        }
        Wish::PutBack(backup) => {
            tokio::spawn(ask_to_put_back(ctx.clone(), backup));
            Ok(())
        }
    };
    if let Err(err) = changed {
        tracing::warn!("wish at the icon not fulfilled: {err:#}");
    }
}

/// Puts `backup` back if the user really wants that.
async fn ask_to_put_back(ctx: Ctx, backup: backup::Backup) {
    let language = ctx.settings().ui_language;
    let when = backup.label(language);
    let question = match language {
        UiLanguage::De => format!(
            "Soll ich zu den Erinnerungen vom {when} zurückkehren?\n\nWas danach kam, vergesse \
             ich. Vorher sichere ich den jetzigen Stand. Nudgeling startet dafür neu."
        ),
        UiLanguage::En => format!(
            "Shall I go back to the memories of {when}?\n\nI forget what came after that. \
             Before, I back up what is there now. Nudgeling starts again for this."
        ),
        UiLanguage::Zh => format!(
            "要我回到 {when} 的记忆吗？\n\n之后发生的事我会忘掉。在那之前，我会先备份现在的\
             状态。为此 Nudgeling 会重新启动。"
        ),
    };
    let (tx, answer) = tokio::sync::oneshot::channel();
    // Not a thread of the runtime: the program can end while the question is open.
    let asks = std::thread::Builder::new()
        .name("nudgeling-question".into())
        .spawn(move || {
            let _ = tx.send(nudgeling_desktop::ask("Nudgeling", &question));
        });
    if let Err(err) = asks {
        tracing::warn!(%err, "cannot ask");
        return;
    }
    if answer.await != Ok(true) {
        return;
    }
    if let Err(err) = ctx.put_back(&backup.name).await {
        tracing::warn!("the backup is not put back: {err:#}");
        ctx.note((
            "Diese Sicherung kann ich nicht zurückholen.",
            "I cannot restore this backup.",
            "这个备份我恢复不了。",
        ));
    }
}

/// Has visitors, each another figure than the one the user chose.
async fn visitors(visits: Visits, ctx: Ctx, command: StageCommand, avatars: PathBuf) {
    let shutdown = ctx.shutdown.clone();
    let stage = || {
        let (ctx, command, avatars) = (ctx.clone(), command.clone(), avatars.clone());
        async move {
            let figure = ctx.avatar().await.ok().flatten();
            command
                .with_avatars(&avatars, figure.as_deref())
                .away_from_games(ctx.desktop.as_ref())
        }
    };
    visits.run(stage, shutdown).await;
}

fn open_memory(data_dir: &std::path::Path) -> Option<Arc<dyn MemoryStore>> {
    let result = std::fs::create_dir_all(data_dir)
        .map_err(anyhow::Error::from)
        .and_then(|()| {
            SqliteMemoryStore::open(data_dir.join(MEMORY_FILE)).map_err(anyhow::Error::from)
        });
    match result {
        Ok(store) => {
            tracing::info!(dir = %data_dir.display(), "long-term memory opened");
            Some(Arc::new(store))
        }
        Err(err) => {
            tracing::error!("memory disabled: {err:#}");
            None
        }
    }
}

/// Handles messages that are not owned by a running action.
async fn stage_event_loop(ctx: Ctx) {
    let mut events = ctx.hub.subscribe_events();
    let mut stage_process = None;
    loop {
        let event = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            event = events.recv() => event,
        };
        let event = match event {
            Ok(event) => event,
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        };
        match event.message {
            StageToDaemon::Hello {
                process_id,
                overlay_rect,
                screens,
                ..
            } => {
                stage_process = Some(process_id);
                ctx.desktop.exclude_process(process_id);
                if let Err(err) = ctx.desktop.hide_overlay_from_taskbar(process_id) {
                    tracing::debug!(%err, "overlay stays on the taskbar");
                }
                match ctx.desktop.set_overlay_takes_clicks(process_id, true) {
                    Ok(()) => ctx.hub.send(DaemonToStage::ClickSwitchReady),
                    Err(err) => tracing::debug!(%err, "the stage uses an input region"),
                }
                ctx.runner.set_screens(overlay_rect, screens.clone());
                ctx.life.percher().stage_connected(overlay_rect, screens);
                ctx.life.stage_connected(overlay_rect);
                let is_on = ctx.starts_with_system();
                ctx.hub
                    .send(ctx.settings().for_stage(ctx.life.gifts(), is_on));
                ctx.hub.send(ctx.life.bond());
                ctx.notepad.stage_connected();
                ctx.send_voice();
                ctx.send_packs();
                ctx.hub.send(ctx.weather.for_stage(None));
                ctx.hub.send(ctx.search.access().borrow().for_stage());
                ctx.send_shortcuts();
                if let Err(err) = ctx.send_wardrobes().await {
                    tracing::warn!("wardrobe not read: {err:#}");
                }
                if let Err(err) = ctx.send_avatar().await {
                    tracing::warn!("choice of the avatar not read: {err:#}");
                }
                let news = ctx
                    .news
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                if let Some(news) = news {
                    let life = ctx.life.clone();
                    tokio::spawn(async move {
                        // It still has to load its figure.
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        life.tells(news).await;
                    });
                }
                ctx.hub.send(DaemonToStage::SetMood(ctx.mood_snapshot()));
                ctx.hub.send(DaemonToStage::LookAt {
                    target: LookTarget::Cursor,
                });
            }
            StageToDaemon::ChangeSettings {
                ragdoll_falls,
                nudges_windows,
                follows_windows,
                shoved_in_front,
                lively,
                microphone,
                remembers_talks,
                lean_graphics,
                quiet_hours,
                volume,
                pace,
                foley,
                foley_volume,
                noises,
                noises_volume,
                figure_size,
                barge_in,
                needs_name,
                blossom,
                blossom_color,
                ui_language,
                figure_language,
                strict_needs,
                reads_titles,
                notices_typing,
                remembers_titles,
                remembers_songs,
                kept_talk_days,
                dances_along,
                comic_effects,
                keepsakes,
                finds,
                daily,
                watches_games,
                comments_games,
                full_access,
                notices_computer,
                notices_flashing,
                starts_with_system,
                accessory,
                has_visitors,
                mischief,
                makes_room,
                ears,
                looks_up,
                raw_microphone,
                looks_for_updates,
                figure_voice,
            } => {
                if let Some(on) = starts_with_system {
                    ctx.start_with_system(on);
                }
                let wore = ctx.settings().accessory;
                let spoke = (ctx.settings().figure_voice, ctx.settings().pace);
                let changed = ctx.change_settings(|s| {
                    s.ragdoll_falls = ragdoll_falls.unwrap_or(s.ragdoll_falls);
                    s.nudges_windows = nudges_windows.unwrap_or(s.nudges_windows);
                    s.follows_windows = follows_windows.unwrap_or(s.follows_windows);
                    s.shoved_in_front = shoved_in_front.unwrap_or(s.shoved_in_front);
                    s.lively = lively.unwrap_or(s.lively);
                    s.microphone = microphone.unwrap_or(s.microphone);
                    s.remembers_talks = remembers_talks.unwrap_or(s.remembers_talks);
                    s.lean_graphics = lean_graphics.unwrap_or(s.lean_graphics);
                    s.quiet_hours = quiet_hours
                        .filter(QuietHours::is_valid)
                        .unwrap_or(s.quiet_hours);
                    s.volume = volume.unwrap_or(s.volume);
                    s.pace = pace.unwrap_or(s.pace);
                    s.foley = foley.unwrap_or(s.foley);
                    s.foley_volume = foley_volume.unwrap_or(s.foley_volume);
                    s.noises = noises.unwrap_or(s.noises);
                    s.noises_volume = noises_volume.unwrap_or(s.noises_volume);
                    s.figure_size = figure_size.unwrap_or(s.figure_size);
                    s.barge_in = barge_in.unwrap_or(s.barge_in);
                    s.needs_name = needs_name.unwrap_or(s.needs_name);
                    s.blossom = blossom.unwrap_or(s.blossom);
                    s.blossom_color = blossom_color.unwrap_or(s.blossom_color);
                    s.ui_language = ui_language.unwrap_or(s.ui_language);
                    s.figure_language = figure_language.unwrap_or(s.figure_language);
                    s.strict_needs = strict_needs.unwrap_or(s.strict_needs);
                    s.notice(Noticing {
                        titles: reads_titles,
                        typing: notices_typing,
                        kept_titles: remembers_titles,
                        kept_songs: remembers_songs,
                    });
                    s.kept_talk_days = kept_talk_days.unwrap_or(s.kept_talk_days);
                    s.dances_along = dances_along.unwrap_or(s.dances_along);
                    s.comic_effects = comic_effects.unwrap_or(s.comic_effects);
                    s.keepsakes = keepsakes.unwrap_or(s.keepsakes);
                    s.finds = finds.unwrap_or(s.finds);
                    s.daily = daily.unwrap_or(s.daily);
                    s.watches_games = watches_games.unwrap_or(s.watches_games);
                    s.comments_games = comments_games.unwrap_or(s.comments_games);
                    s.give_full_access(full_access.unwrap_or(s.full_access));
                    s.notices_computer = notices_computer.unwrap_or(s.notices_computer);
                    s.notices_flashing = notices_flashing.unwrap_or(s.notices_flashing);
                    s.accessory = accessory.unwrap_or(s.accessory);
                    s.has_visitors = has_visitors.unwrap_or(s.has_visitors);
                    s.mischief = mischief.unwrap_or(s.mischief);
                    s.makes_room = makes_room.unwrap_or(s.makes_room);
                    s.ears = ears.unwrap_or(s.ears);
                    s.looks_up = looks_up.unwrap_or(s.looks_up);
                    s.raw_microphone = raw_microphone.unwrap_or(s.raw_microphone);
                    s.looks_for_updates = looks_for_updates.unwrap_or(s.looks_for_updates);
                    s.figure_voice = s.figure_voice.map(|now| figure_voice.unwrap_or(now));
                    *s = s.in_range();
                });
                if let Err(err) = changed.await {
                    tracing::warn!("settings not stored: {err:#}");
                }
                if (ctx.settings().figure_voice, ctx.settings().pace) != spoke
                    && let Err(err) = ctx.has_new_voice().await
                {
                    tracing::warn!("voice of the figure not stored: {err:#}");
                }
                if foley.is_some() || foley_volume.is_some() {
                    // So that the user hears how loud it is.
                    ctx.play_foley(FoleySound::Cup);
                }
                if noises.is_some() || noises_volume.is_some() {
                    ctx.life.makes(Noise::Giggle);
                }
                if accessory.is_some()
                    && let Err(err) = ctx.wear(None).await
                {
                    tracing::warn!("what it wears is not stored: {err:#}");
                }
                if accessory.is_some_and(|new| new != wore && new != Accessory::None) {
                    ctx.life.dressed();
                }
            }
            StageToDaemon::Foley { sound } => ctx.play_foley(sound),
            StageToDaemon::AvatarChosen { file } => {
                if let Err(err) = ctx.choose_avatar(file).await {
                    tracing::warn!("choice of the avatar not stored: {err:#}");
                }
            }
            StageToDaemon::WardrobeChanged { figure, parts } => {
                if let Err(err) = ctx.store_wardrobe(figure, parts).await {
                    tracing::warn!("wardrobe not stored: {err:#}");
                }
                // It talks about that anyway.
                if ctx.closet.was_own_change() {
                    ctx.life.looks_into_mirror();
                } else {
                    ctx.life.dressed();
                }
            }
            StageToDaemon::ShoesPlaced { figure, at } => {
                if let Err(err) = ctx.store_shoes(figure, at).await {
                    tracing::warn!("place of the shoes not stored: {err:#}");
                }
            }
            StageToDaemon::Garments { items } => ctx.closet.has_garments(items),
            StageToDaemon::FigureShown {
                file,
                name,
                stamp,
                height_cm,
            } => {
                let first_file = ctx.life.figure_moves_in(&file, name.as_deref());
                ctx.identity
                    .shown(&file, &first_file, name.as_deref(), stamp);
                ctx.identity.is_tall(height_cm);
                if let Err(err) = ctx.speak_as(&file).await {
                    tracing::warn!("voice of the figure not stored: {err:#}");
                }
            }
            StageToDaemon::NameFigure { name } => ctx.identity.give(&name),
            StageToDaemon::Portrait { png } => ctx.identity.has_portrait(&png),
            StageToDaemon::RequestOnlineFigures => {
                let ctx = ctx.clone();
                tokio::spawn(async move { ctx.list_figures().await });
            }
            StageToDaemon::LoadFigure { id } => {
                if !ctx.loading_figures.swap(true, Ordering::Relaxed) {
                    let ctx = ctx.clone();
                    tokio::spawn(async move {
                        ctx.load_figure(&id).await;
                        ctx.loading_figures.store(false, Ordering::Relaxed);
                    });
                }
            }
            StageToDaemon::Photo { id, png } => {
                let life = ctx.life.clone();
                tokio::task::spawn_blocking(move || {
                    let kept = life.photos().map(|photos| photos.keep(&id, &png));
                    if let Some(Err(err)) = kept {
                        tracing::warn!(%id, "photo not kept: {err:#}");
                    }
                });
            }
            StageToDaemon::SwitchPack { name, on } => {
                let ctx = ctx.clone();
                tokio::spawn(async move {
                    if let Err(err) = ctx.switches_pack(name, on).await {
                        tracing::warn!("content folder not switched: {err:#}");
                    }
                });
            }
            StageToDaemon::ReadPacks => {
                let ctx = ctx.clone();
                tokio::spawn(async move {
                    if let Err(err) = ctx.reads_packs().await {
                        tracing::warn!("content folders not read: {err:#}");
                    }
                });
            }
            StageToDaemon::RemovePhoto { id } => {
                let life = ctx.life.clone();
                tokio::task::spawn_blocking(move || {
                    let removed = life.photos().map(|photos| photos.remove(&id));
                    if let Some(Err(err)) = removed {
                        tracing::warn!(%id, "photo not removed: {err:#}");
                    }
                });
            }
            StageToDaemon::RemoveDiaryPage { id } => {
                let day = id.parse::<jiff::civil::Date>().ok();
                if let Some(day) = day
                    && life::lock(ctx.life.companion()).tear_out(day)
                {
                    ctx.backups.forget();
                    let life = ctx.life.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Some(photos) = life.photos() {
                            photos.forget_day(day);
                        }
                    });
                }
            }
            StageToDaemon::ReadDiary { id } => {
                if !ctx.notepad.is_reading() {
                    ctx.life.diary_is_read(id.as_deref());
                }
            }
            StageToDaemon::ReadDiaryAloud { id } => {
                let ctx = ctx.clone();
                tokio::spawn(async move { ctx.reads_diary_aloud(&id).await });
            }
            StageToDaemon::ArrangeNook { spot, piece } => {
                ctx.life.nook_changes(|companion, now, _| {
                    companion.arranges(now, usize::from(spot), piece)
                });
            }
            StageToDaemon::SettleNook { here } => {
                ctx.life.nook_changes(|companion, now, share| {
                    companion.settles(now, share.filter(|_| here))
                });
            }
            StageToDaemon::VisitNook => ctx.life.visits_nook(),
            StageToDaemon::ResetCharacter => {
                life::lock(ctx.life.companion()).forgets_character();
                ctx.backups.forget();
            }
            StageToDaemon::ShapeCharacter { traits, story } => {
                let mut companion = life::lock(ctx.life.companion());
                if let Some(traits) = traits {
                    companion.sets_traits(traits);
                }
                if let Some(story) = story {
                    companion.is_told_who_it_is(&story);
                    drop(companion);
                    // What was there before is gone.
                    ctx.backups.forget();
                }
            }
            StageToDaemon::LookForUpdates if ctx.updates_itself.is_some() => {
                ctx.wants_version.notify_one()
            }
            StageToDaemon::LookForUpdates => ctx.wants_updates.notify_one(),
            StageToDaemon::QuitRequested => {
                tracing::info!("the user ends the program");
                ctx.shutdown.cancel();
            }
            StageToDaemon::RequestMemories => {
                if let Err(err) = ctx.send_memories().await {
                    tracing::warn!("memories not read: {err:#}");
                }
            }
            StageToDaemon::ForgetMemory { id } => {
                let output = forget(&ctx, id).await;
                tracing::info!(%output, "the user deletes a memory");
                if let Err(err) = ctx.send_memories().await {
                    tracing::warn!("memories not read: {err:#}");
                }
            }
            StageToDaemon::RequestTalks => {
                if let Err(err) = ctx.send_talks().await {
                    tracing::warn!("conversations not read: {err:#}");
                }
            }
            StageToDaemon::ForgetTalks { id } => {
                match ctx.forget_talks(id).await {
                    Ok(()) => tracing::info!(all = id.is_none(), "the user deletes conversations"),
                    Err(err) => tracing::warn!("conversations not deleted: {err:#}"),
                }
                if let Err(err) = ctx.send_talks().await {
                    tracing::warn!("conversations not read: {err:#}");
                }
            }
            // Answered by the server itself.
            StageToDaemon::Console { .. } => {}
            StageToDaemon::OnOneLeg { state } => ctx.life.on_one_leg(state),
            StageToDaemon::OnHandstand { state, held_s } => {
                ctx.life.on_its_hands(state, held_s);
            }
            StageToDaemon::OnOutOfBreath => ctx.life.out_of_breath(),
            // The `Confirmer` listens itself.
            StageToDaemon::ConfirmationAnswered { .. } => {}
            StageToDaemon::TakesClicks { on } => {
                if let Some(process_id) = stage_process
                    && let Err(err) = ctx.desktop.set_overlay_takes_clicks(process_id, on)
                {
                    tracing::warn!(%err, on, "clicks of the overlay not switched");
                }
            }
            StageToDaemon::AvatarTouched {
                touch,
                zone,
                is_left,
            } => ctx.life.touched(touch, zone, is_left),
            StageToDaemon::FoodHeld { food } => ctx.life.sees_food(food),
            StageToDaemon::FoodOffered { food } => ctx.life.offered(food),
            StageToDaemon::AvatarFed { food } => ctx.life.fed(food),
            StageToDaemon::SeatShaken { how } => ctx.life.shaken(how),
            StageToDaemon::Dropped { path } => {
                let (free, begun) = (0, 1);
                let order = Ordering::Relaxed;
                if (ctx.has_drop.compare_exchange(free, begun, order, order)).is_ok() {
                    let ctx = ctx.clone();
                    tokio::spawn(async move {
                        ctx.gets_file(PathBuf::from(path)).await;
                        ctx.has_drop.fetch_sub(1, order);
                    });
                }
            }
            StageToDaemon::UseDrop { how } => {
                if let Some((kind, path)) = ctx.settle_drop() {
                    // Before the next message is looked at.
                    ctx.has_drop.fetch_add(1, Ordering::Relaxed);
                    let ctx = ctx.clone();
                    tokio::spawn(async move {
                        ctx.uses_file(kind, path, how).await;
                        ctx.has_drop.fetch_sub(1, Ordering::Relaxed);
                    });
                }
            }
            StageToDaemon::EditSheet {
                id,
                revision,
                edit,
                text,
            } => ctx.notepad.edit(id, revision, edit, &text),
            StageToDaemon::OpenSheet { id } => {
                if !ctx.notepad.open(id) {
                    ctx.has_too_many_sheets();
                }
            }
            StageToDaemon::DropSheet { id } => {
                let notepad = ctx.notepad.clone();
                tokio::spawn(async move { notepad.drop_sheet(id).await });
            }
            StageToDaemon::WorkOnSheet { id, wish, part } => {
                let ctx = ctx.clone();
                tokio::spawn(async move { ctx.works_on_sheet(id, wish, part).await });
            }
            StageToDaemon::StopSheetWork => ctx.notepad.stop(),
            StageToDaemon::ReadSheet { id, part } => {
                let ctx = ctx.clone();
                tokio::spawn(async move { ctx.reads_sheet(id, part).await });
            }
            StageToDaemon::StopReading => ctx.notepad.stop_reading(),
            StageToDaemon::UndoSheetWork { id } => ctx.notepad.undo(id),
            StageToDaemon::Rhythm { hits, beats } => ctx.life.rhythm_over(hits, beats),
            StageToDaemon::SupportLost { how } => ctx.life.support_lost(how),
            StageToDaemon::PointerWaved => ctx.life.waved_at(),
            StageToDaemon::Chase { state } => ctx.life.chased(state),
            StageToDaemon::HideAndSeek { state } => ctx.life.hid(state),
            StageToDaemon::Ball { state } => ctx.life.played_ball(state),
            StageToDaemon::Shown { what } => ctx.life.shown(&ctx.reflexes, what),
            StageToDaemon::AddTask { text } => ctx.life.add_task(&text),
            StageToDaemon::ChangeEveryday {
                morning_summary,
                evening_chat,
                closes_at,
                drink_minutes,
                eyes_minutes,
                moves_minutes,
                stays_on_monitor,
                in_public,
                still_in_public,
            } => {
                let modes = [(Mode::Stay, stays_on_monitor), (Mode::Public, in_public)];
                let change = |s: &mut Settings| {
                    s.morning_summary = morning_summary.unwrap_or(s.morning_summary);
                    s.evening_chat = evening_chat.unwrap_or(s.evening_chat);
                    s.closes_at = closes_at.unwrap_or(s.closes_at);
                    s.drink_minutes = drink_minutes.unwrap_or(s.drink_minutes);
                    s.eyes_minutes = eyes_minutes.unwrap_or(s.eyes_minutes);
                    s.moves_minutes = moves_minutes.unwrap_or(s.moves_minutes);
                    s.still_in_public = still_in_public.unwrap_or(s.still_in_public);
                };
                if let Err(err) = ctx.change_day(change, modes).await {
                    tracing::warn!("settings not stored: {err:#}");
                }
            }
            StageToDaemon::AddReminder {
                text,
                at_minute,
                days,
                every_minutes,
            } => {
                let wish = match (every_minutes, at_minute) {
                    (Some(minutes), _) => AlarmWish::Every { minutes },
                    (None, at) => AlarmWish::At {
                        clock: clock_at(at.unwrap_or_default()),
                        repeat: Repeat::on(Weekdays::from_bits(days)),
                    },
                };
                ctx.life.react(ctx.reflexes.reminds(wish, &text));
            }
            StageToDaemon::AddAppointment {
                title,
                in_days,
                at_minute,
                minutes,
                is_meeting,
            } => {
                let wish = AppointmentWish {
                    day: ZonedDateTime::now().date(),
                    clock: clock_at(at_minute),
                    minutes: Some(minutes),
                    title,
                    is_meeting: Some(is_meeting),
                };
                ctx.add_appointment(in_days, wish);
            }
            StageToDaemon::CancelAppointment { id } => {
                ctx.everyday.cancel(id);
            }
            StageToDaemon::EndMeeting => ctx.ends_meeting(),
            StageToDaemon::StartPomodoro { goal } => {
                ctx.life.confirms(ctx.reflexes.pomodoro_for(&goal));
            }
            StageToDaemon::ChooseKey { what } => ctx.choose_key(Some(what)),
            StageToDaemon::KeepKeys => ctx.choose_key(None),
            StageToDaemon::DropKey { what } => {
                ctx.choose_key(None);
                ctx.assign_key(what, None).await;
            }
            StageToDaemon::RequestAudioDevices => {
                tokio::spawn(ctx.clone().send_audio_devices());
            }
            StageToDaemon::ChooseAudioDevice { what, id } => {
                tokio::spawn(ctx.clone().choose_audio_device(what, id));
            }
            StageToDaemon::LocateWeather => {
                let ctx = ctx.clone();
                tokio::spawn(async move {
                    let done = ctx.weather.stay_here().await;
                    ctx.show_weather_place(done);
                });
            }
            StageToDaemon::SetSearchKey { key } => {
                let ctx = ctx.clone();
                tokio::spawn(async move { ctx.set_search_key(key).await });
            }
            StageToDaemon::SetWeatherPlace { name } => {
                let ctx = ctx.clone();
                tokio::spawn(async move { ctx.set_weather_place(&name).await });
            }
            StageToDaemon::FinishTask { id } => ctx.life.finish_task(id),
            StageToDaemon::DropTask { id } => {
                if life::lock(ctx.life.companion()).drop_task(id) {
                    ctx.backups.forget();
                }
            }
            StageToDaemon::BoardMove { moment, by_user } => {
                ctx.life.moved_on_board(moment, by_user)
            }
            // Whoever deals the cards listens to that.
            StageToDaemon::CardMove { .. } => {}
            StageToDaemon::BoardGame { result } => ctx.life.finished_board(result),
            StageToDaemon::AvatarCarried { state, drop_px } => ctx.life.carried(state, drop_px),
            StageToDaemon::SeatDragged { by } => ctx.life.body().pastimes.slide_seat(by),
            // Whoever sent it away waits for that.
            StageToDaemon::Left => {}
            StageToDaemon::AvatarLetGo { seat } => {
                match ctx.life.percher().catch(seat, SIT_ON_COMMAND) {
                    Ok(window) => tracing::info!(window = %window.id, "lands on a window"),
                    Err(err) => tracing::debug!(%err, "falls to the floor"),
                }
            }
            StageToDaemon::WearThing { name } => {
                if let Err(err) = ctx.wear(Some(name)).await {
                    tracing::warn!("cannot wear this: {err:#}");
                }
            }
            StageToDaemon::DoTogether {
                what: Together::Invite,
            } => ctx.invitation.notify_one(),
            StageToDaemon::DoTogether { what } => ctx.life.do_together(&ctx.reflexes, what),
            StageToDaemon::Charades { pick } => ctx.reflexes.picks_charades(pick),
            StageToDaemon::PutBehind { behind } => {
                if let Err(err) = ctx.put_behind(behind).await {
                    tracing::warn!("place of the figure not stored: {err:#}");
                }
            }
            StageToDaemon::HideAway => ctx.hide(true),
            StageToDaemon::UserText { text } => {
                // "/cmd" runs console commands.
                if let Some(command) = text.strip_prefix('/') {
                    match console::parse(command) {
                        Ok(Some(cmd)) => {
                            let output = execute(&ctx, cmd).await;
                            tracing::info!(%output, "stage command");
                        }
                        Ok(None) => {}
                        Err(err) => tracing::info!(%err, "invalid stage command"),
                    }
                } else {
                    ctx.talk(text);
                }
            }
            StageToDaemon::AvatarState {
                anchor,
                bounds,
                busy,
                in_menu,
                close,
                at_ease,
                seated_on,
            } => {
                if let Some(window) = ctx.life.percher().stage_seated(seated_on) {
                    ctx.life.lands_on(window);
                }
                ctx.life.avatar_state(anchor, bounds.height, busy);
                ctx.life.in_menu(in_menu);
                ctx.life.is_close(close, at_ease);
            }
            StageToDaemon::AvatarClicked { .. }
            | StageToDaemon::WindowContactReached { .. }
            | StageToDaemon::ActionInterrupted { .. } => {
                // Clicks: the stage interrupts its action itself and reports
                // the reaction-worthy part as AvatarTouched. The others are
                // owned by the ActionRunner.
            }
        }
    }
}

/// Writes down what conversations were about once they are over.
async fn recollect_loop(ctx: Ctx) {
    let Some(memory) = ctx.memory.clone() else {
        return;
    };
    let mut interval = tokio::time::interval(Duration::from_secs(20));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            _ = interval.tick() => {}
        }
        let Some(conversation) = ctx.conversation.get() else {
            continue;
        };
        let allowed = ctx.settings().remembers_talks;
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            () = recollection::look_after(conversation, &memory, ctx.life.companion(), allowed) => {}
        }
    }
}

/// Writes on the notepad what the user asked for in the conversation.
async fn notepad_loop(ctx: Ctx, mut orders: UnboundedReceiver<NotepadOrder>) {
    loop {
        let order = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            order = orders.recv() => order,
        };
        let (words, is_new) = match order {
            None => return,
            Some(NotepadOrder::Write { words, is_new }) => (words, is_new),
            Some(NotepadOrder::Read) => {
                ctx.notepad.show();
                let cuts = || ctx.conversation.get().map(|c| c.cuts());
                let before = cuts();
                // It says first that it is about to.
                let quiet = async {
                    while ctx.life.is_talking() {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                };
                let _ = tokio::time::timeout(Duration::from_secs(30), quiet).await;
                // Whoever interrupts that wants to hear no more.
                if let Some(id) = ctx.notepad.top().filter(|_| cuts() == before) {
                    ctx.reads_sheet(id, None).await;
                }
                continue;
            }
        };
        // Without a new sheet that would stay empty.
        if is_new && !ctx.notepad.is_busy() && !ctx.notepad.open(None) {
            ctx.has_too_many_sheets();
            continue;
        }
        ctx.notepad.show();
        if let Some(id) = ctx.notepad.top() {
            let wish = SheetWish::Tell { words };
            ctx.works_on_sheet(id, wish, None).await;
        }
    }
}

/// Puts on and takes off what the figure was asked to.
async fn closet_loop(ctx: Ctx, mut wishes: UnboundedReceiver<Order>) {
    loop {
        let wish = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            wish = wishes.recv() => wish,
        };
        let Some(Order { piece, on, done }) = wish else {
            return;
        };
        match ctx.change_clothes(piece, on).await {
            // It talks about it anyway.
            Ok(()) => ctx.life.looks_different(),
            Err(err) => tracing::warn!("clothes not changed: {err:#}"),
        }
        // Whoever asked may be gone.
        let _ = done.send(());
    }
}

/// Lets it write into its diary in the evening.
async fn diary_loop(ctx: Ctx) {
    let mut interval = tokio::time::interval(Duration::from_secs(60));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            _ = interval.tick() => {}
        }
        // With its language model it writes better.
        let waits = matches!(ctx.voice().state, VoiceState::Loading | VoiceState::Resting);
        if waits || !ctx.life.may_chat() {
            continue;
        }
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            () = ctx.write_diary() => {}
        }
    }
}

/// Hears knocking, and tells a stage that cannot see the mouse beside itself
/// where it is while it moves.
async fn watch_pointer(
    desktop: Arc<dyn DesktopAdapter>,
    hub: StageHub,
    life: Life,
    shutdown: CancellationToken,
) {
    if !desktop.capabilities().cursor_position {
        return;
    }
    let streams = desktop.backend().hides_cursor_from_clients();
    let mut interval = tokio::time::interval(CURSOR_TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last = None;
    let mut knock = Knock::default();
    let mut was_down = false;
    // Ctrl was held when the button went down.
    let mut calls = false;
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return,
            _ = interval.tick() => {}
        }
        if hub.connected_stages() == 0 {
            // A new stage has to hear it even if the mouse rests.
            last = None;
            continue;
        }
        let look = |desktop: &dyn DesktopAdapter| {
            let is_down = desktop.primary_button().unwrap_or(false);
            desktop.get_cursor_position().map(|at| (at, is_down))
        };
        // Everywhere but on Windows somebody has to be asked over a socket.
        let seen = if streams || cfg!(not(windows)) {
            let desktop = Arc::clone(&desktop);
            match tokio::task::spawn_blocking(move || look(desktop.as_ref())).await {
                Ok(seen) => seen,
                Err(_) => continue,
            }
        } else {
            look(desktop.as_ref())
        };
        let Ok((position, is_down)) = seen else {
            continue;
        };
        let is_new = is_down && !was_down;
        if is_new {
            calls = desktop.control_key().unwrap_or(false);
            let life = life.clone();
            tokio::spawn(async move { life.grabbed(position).await });
        }
        was_down = is_down;
        // Only where a short click was, and only for this moment.
        if let Some(at) = knock.hears(tokio::time::Instant::now(), is_down, position) {
            let life = life.clone();
            tokio::spawn(async move { life.knocked(at, calls).await });
        }
        if streams && last != Some(position) {
            last = Some(position);
            hub.send(DaemonToStage::Cursor { position });
        }
    }
}

async fn mood_ticker(ctx: Ctx) {
    let mut gifts = ctx.life.gifts();
    let mut bond = ctx.life.bond();
    let mut interval = tokio::time::interval(MOOD_TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    interval.tick().await;
    loop {
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            _ = interval.tick() => {}
        }
        let now = ctx.life.bond();
        if now != bond {
            ctx.hub.send(now.clone());
            bond = now;
        }
        if gifts != ctx.life.gifts() {
            gifts = ctx.life.gifts();
            ctx.hub
                .send(ctx.settings().for_stage(gifts, ctx.starts_with_system()));
        }
        ctx.life.needs_draw_the_mood(MOOD_TICK);
        let changed = ctx
            .mood
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .tick(MOOD_TICK);
        if let Some(snapshot) = changed {
            tracing::info!(label = ?snapshot.label, "mood drifted");
            ctx.hub.send(DaemonToStage::SetMood(snapshot));
            if let Some(memory) = ctx.memory.clone() {
                let result = tokio::task::spawn_blocking(move || memory.log_mood(&snapshot)).await;
                if let Ok(Err(err)) = result {
                    tracing::warn!(%err, "failed to log mood");
                }
            }
        }
    }
}

/// Reads stdin on a detached OS thread. `tokio::io::stdin()` would block the
/// runtime shutdown until the user presses Enter, because a pending blocking
/// read cannot be cancelled.
fn spawn_stdin_reader() -> UnboundedReceiver<String> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let spawned = std::thread::Builder::new()
        .name("nudgeling-console".into())
        .spawn(move || {
            for line in std::io::stdin().lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    if let Err(err) = spawned {
        tracing::warn!(%err, "console disabled: cannot spawn stdin thread");
    }
    rx
}

/// Commands of `nudgeling-daemon send`, for debugging the running program.
async fn remote_console(
    ctx: Ctx,
    mut commands: tokio::sync::mpsc::Receiver<crate::ipc::RemoteCommand>,
) {
    loop {
        let (line, answer) = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            command = commands.recv() => match command {
                Some(command) => command,
                None => return,
            },
        };
        let text = match console::parse(&line) {
            Ok(None) => String::new(),
            Ok(Some(cmd)) => execute(&ctx, cmd).await,
            Err(err) => format!("error: {err}"),
        };
        let _ = answer.send(text);
    }
}

async fn console_loop(ctx: Ctx) {
    let mut lines = spawn_stdin_reader();
    loop {
        let line = tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            line = lines.recv() => line,
        };
        // EOF (no terminal attached) just disables the console.
        let Some(line) = line else { return };
        match console::parse(&line) {
            Ok(None) => {}
            Ok(Some(cmd)) => println!("{}", execute(&ctx, cmd).await),
            Err(err) => println!("error: {err}"),
        }
    }
}

/// Finds the front-most visible window whose title contains `needle`.
fn find_window(desktop: &dyn DesktopAdapter, needle: &str) -> anyhow::Result<WindowInfo> {
    let needle = needle.to_lowercase();
    desktop
        .get_visible_windows()?
        .into_iter()
        .find(|w| w.title.to_lowercase().contains(&needle))
        .with_context(|| format!("no visible window title contains '{needle}'"))
}

fn describe_alarms(life: &Life) -> String {
    let now = ZonedDateTime::now();
    let companion = life::lock(life.companion());
    let list: Vec<String> = companion
        .state()
        .alarms
        .iter()
        .map(|a| a.describe(&now, companion.language().of_prompts().shown()))
        .collect();
    if list.is_empty() {
        "no alarms".to_owned()
    } else {
        list.join("\n")
    }
}

/// Executes a console command and returns printable output.
async fn execute(ctx: &Ctx, cmd: ConsoleCommand) -> String {
    match cmd {
        ConsoleCommand::Help => console::HELP.to_owned(),
        ConsoleCommand::Quit => {
            ctx.shutdown.cancel();
            "bye".to_owned()
        }
        ConsoleCommand::Hide(hide) => {
            ctx.hide(hide);
            if hide { "hidden" } else { "comes back" }.to_owned()
        }
        ConsoleCommand::Mute(mute) => {
            ctx.mute(mute);
            if mute { "only writes" } else { "speaks" }.to_owned()
        }
        ConsoleCommand::BackUp => match ctx.backups.make().await {
            Ok(()) => "memory backed up".to_owned(),
            Err(err) => format!("error: {err:#}"),
        },
        ConsoleCommand::Backups => {
            let all = ctx.backups.all();
            let names: Vec<String> = all.borrow().iter().map(|b| b.name.clone()).collect();
            if names.is_empty() {
                "no backups".to_owned()
            } else {
                names.join("\n")
            }
        }
        ConsoleCommand::Pair => match ctx.pairs() {
            Ok(()) => (ctx.devices.get().and_then(Devices::pairing))
                .map_or_else(|| "waits for nobody".to_owned(), |code| code.to_string()),
            Err(err) => format!("error: {err:#}"),
        },
        ConsoleCommand::Devices => {
            let shown = ctx.devices.get().map(Devices::shown).unwrap_or_default();
            let line = |(at, d): (usize, crate::devices::Shown)| {
                let there = if d.is_connected { ", connected" } else { "" };
                let figure = if d.has_figure { ", has the figure" } else { "" };
                format!("{}: {}{there}{figure}", at + 1, d.name)
            };
            let lines: Vec<String> = shown.into_iter().enumerate().map(line).collect();
            if lines.is_empty() {
                "no devices".to_owned()
            } else {
                lines.join("\n")
            }
        }
        ConsoleCommand::Unpair(number) => {
            let shown = ctx.devices.get().map(Devices::shown).unwrap_or_default();
            let device = number.checked_sub(1).and_then(|at| shown.get(at));
            match (ctx.devices.get(), device) {
                (Some(devices), Some(device)) => {
                    devices.forgets(device.key).await;
                    format!("separated: {}", device.name)
                }
                _ => "no such device".to_owned(),
            }
        }
        ConsoleCommand::Restore(name) => match ctx.put_back(&name).await {
            Ok(()) => "ends; at the next start the memory is as it was then".to_owned(),
            Err(err) => format!("error: {err:#}"),
        },
        ConsoleCommand::Say(text) => {
            ctx.talk(text.clone());
            format!("> {text}")
        }
        ConsoleCommand::Gesture(gesture) => {
            ctx.hub.send(DaemonToStage::PlayGesture { gesture });
            format!("gesture {gesture:?}")
        }
        ConsoleCommand::Alarm { wish, text } => {
            let now = ZonedDateTime::now();
            let mut companion = life::lock(ctx.life.companion());
            match companion.add_alarm(wish, &text, &now) {
                Ok(alarm) => alarm.describe(&now, companion.language().of_prompts().shown()),
                Err(err) => format!("error: {err}"),
            }
        }
        ConsoleCommand::Alarms => describe_alarms(&ctx.life),
        ConsoleCommand::CancelAlarm(id) => {
            let mut companion = life::lock(ctx.life.companion());
            if companion.alarm_has_words(Some(id)) {
                ctx.backups.forget();
            }
            if companion.cancel_alarm(id) {
                format!("alarm {id} removed")
            } else {
                format!("error: no alarm {id}")
            }
        }
        ConsoleCommand::Pomodoro(start) => {
            let mut companion = life::lock(ctx.life.companion());
            if start {
                companion.start_pomodoro(Now::at(&ZonedDateTime::now()));
                "pomodoro started".to_owned()
            } else if companion.stop_pomodoro() {
                "pomodoro stopped".to_owned()
            } else {
                "no pomodoro running".to_owned()
            }
        }
        ConsoleCommand::Bond => {
            let companion = life::lock(ctx.life.companion());
            let state = companion.state();
            let next = state
                .bond
                .next_level_at()
                .map_or_else(|| "top".to_owned(), |p| p.to_string());
            format!(
                "level {} ({}), {} points (next level: {next}), {} days\n\
                 usual arrival: {}\nfavourite: spot {:?}, thing {:?}\nneeds: {:?}",
                state.bond.level(),
                state.bond.title(ctx.settings().ui_language),
                state.bond.points,
                state.bond.days,
                state.habits.usual_arrival().map_or_else(
                    || "unknown".to_owned(),
                    |m| format!("{:02}:{:02}", m / 60, m % 60)
                ),
                state.favorite_spot(),
                state.habits.favorite_thing(),
                state.needs.levels,
            )
        }
        ConsoleCommand::Sit(title) => {
            let wanted = match title.map(|t| find_window(ctx.desktop.as_ref(), &t)) {
                Some(Ok(window)) => Some(window.id),
                Some(Err(err)) => return format!("error: {err:#}"),
                None => None,
            };
            match ctx.life.percher().sit(wanted, 0.5, SIT_ON_COMMAND) {
                Ok(window) => format!("sits down on '{}'", window.title),
                Err(err) => format!("error: {err}"),
            }
        }
        ConsoleCommand::Lounge(how) => match ctx.life.lounge(how, SIT_ON_COMMAND) {
            Ok(place) => format!("makes itself comfortable at '{place}'"),
            Err(err) => format!("error: {err}"),
        },
        ConsoleCommand::Ladder => match ctx.life.climb_ladder(SIT_ON_COMMAND) {
            Ok(title) => format!("climbs onto '{title}'"),
            Err(err) => format!("error: {err}"),
        },
        ConsoleCommand::Icon => match ctx.life.play_with_icon().await {
            Ok(()) => "plays with an icon".to_owned(),
            Err(why) => format!("error: {why}"),
        },
        ConsoleCommand::Corner => {
            ctx.life.percher().leave();
            ctx.hub.send(DaemonToStage::PeekFromCorner);
            "looks in from a corner".to_owned()
        }
        ConsoleCommand::Peek => match ctx.life.percher().peek(0.5, SIT_ON_COMMAND) {
            Ok(window) => format!("hides behind '{}'", window.title),
            Err(err) => format!("error: {err}"),
        },
        ConsoleCommand::Audit => audit_text(ctx).await,
        ConsoleCommand::Memories => memories_text(ctx).await,
        ConsoleCommand::Forget(id) => forget(ctx, id).await,
        ConsoleCommand::Ragdoll(on) => match ctx.change_settings(|s| s.ragdoll_falls = on).await {
            Ok(()) => format!("ragdoll {}", if on { "on" } else { "off" }),
            Err(err) => format!("error: not stored: {err:#}"),
        },
        ConsoleCommand::Nudges(Some(on)) => {
            match ctx.change_settings(|s| s.nudges_windows = on).await {
                Ok(()) => format!("nudges {}", if on { "on" } else { "off" }),
                Err(err) => format!("error: not stored: {err:#}"),
            }
        }
        ConsoleCommand::Nudge(how) => {
            if ctx.life.seek_attention_now(how) {
                "there it goes".to_owned()
            } else {
                "nothing to do it with: there has to be a window on its screen that is neither \
                 in front nor maximized nor covered by another one (for squeeze at least 700 px \
                 wide)"
                    .to_owned()
            }
        }
        ConsoleCommand::Nudges(None) => match ctx.life.may_nudge() {
            Ok(()) => "may push a window now".to_owned(),
            Err(gate) => format!("holds back: {gate}"),
        },
        ConsoleCommand::Microphone(on) => match ctx.change_settings(|s| s.microphone = on).await {
            Ok(()) => format!("microphone {}", if on { "on" } else { "off" }),
            Err(err) => format!("error: not stored: {err:#}"),
        },
        ConsoleCommand::LeanGraphics(on) => {
            match ctx.change_settings(|s| s.lean_graphics = on).await {
                Ok(()) => format!("lean graphics {}", if on { "on" } else { "off" }),
                Err(err) => format!("error: not stored: {err:#}"),
            }
        }
        ConsoleCommand::Quiet(from, to) => {
            let hours = QuietHours { from, to };
            match ctx.change_settings(|s| s.quiet_hours = hours).await {
                Ok(()) => "quiet hours set".to_owned(),
                Err(err) => format!("error: not stored: {err:#}"),
            }
        }
        ConsoleCommand::Explore(wish) => {
            let (must, wanted) = match wish {
                ExploreWish::Any => (false, None),
                ExploreWish::Down(wanted) => (true, wanted),
            };
            match ctx.life.explore(must, wanted) {
                Ok(descent) => format!("walks around: {descent:?}"),
                Err(err) => format!("error: {err}"),
            }
        }
        ConsoleCommand::Stand => {
            if ctx.life.percher().leave() {
                "gets up".to_owned()
            } else {
                "error: it is not sitting on a window".to_owned()
            }
        }
        ConsoleCommand::Mood => {
            let engine = ctx.mood.lock().unwrap_or_else(PoisonError::into_inner);
            format!(
                "{:?}\ninitiative drive: {:.2}\nprompt hint: {}",
                engine.snapshot(),
                engine.initiative_drive(),
                engine.prompt_hint()
            )
        }
        ConsoleCommand::Windows => match ctx.desktop.get_visible_windows() {
            Ok(list) => list
                .iter()
                .map(|w| {
                    format!(
                        "{:>18}  {:>5},{:>5} {:>5}x{:<5} {}{}",
                        w.id.to_string(),
                        w.rect.x,
                        w.rect.y,
                        w.rect.width,
                        w.rect.height,
                        if w.is_foreground { "* " } else { "  " },
                        w.title
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Err(err) => format!("error: {err}"),
        },
        ConsoleCommand::Expression { expression, weight } => {
            ctx.hub.send(DaemonToStage::SetExpression {
                expression,
                weight,
                fade_ms: 200,
            });
            format!("expression {expression:?} @ {weight:.2}")
        }
        ConsoleCommand::Look(target) => {
            ctx.hub.send(DaemonToStage::LookAt { target });
            format!("look at {target:?}")
        }
        ConsoleCommand::Interact {
            kind,
            direction,
            distance_px,
            duration,
            title,
        } => {
            let window = match find_window(ctx.desktop.as_ref(), &title) {
                Ok(window) => window,
                Err(err) => return format!("error: {err:#}"),
            };
            let action = WindowAction {
                kind,
                window: window.id,
                direction,
                distance_px,
                duration,
                effort: 0.6,
            };
            let ctx = ctx.clone();
            tokio::spawn(async move {
                match ctx.runner.execute(action).await {
                    Ok(report) => {
                        ctx.apply_mood(Stimulus::PhysicalEffort {
                            effort: action.effort,
                        });
                        if report.outcome == ActionOutcome::Completed {
                            ctx.apply_mood(Stimulus::TaskSucceeded);
                        }
                        println!("{kind:?} finished: {report:?}");
                    }
                    Err(err) => {
                        ctx.apply_mood(Stimulus::TaskFailed);
                        println!("{kind:?} failed: {err}");
                    }
                }
            });
            format!(
                "{kind:?} '{}' {direction:?} by {distance_px}px ...",
                window.title
            )
        }
    }
}

/// Options for [`demo_push`].
#[derive(Debug, Clone)]
pub struct DemoOptions {
    /// IPC listen address (a running stage connects to it).
    pub ipc_addr: SocketAddr,
    /// Title substring of an existing window; `None` spawns a test window
    /// (Windows only).
    pub title: Option<String>,
    /// Push or pull.
    pub kind: InteractionKind,
    /// Direction.
    pub direction: HorizontalDirection,
    /// Distance in pixels.
    pub distance_px: i32,
    /// Move duration.
    pub duration: Duration,
    /// Effort `0..=1`.
    pub effort: f32,
    /// How long to wait for a stage to connect (0 = headless).
    pub wait_for_stage: Duration,
}

/// End-to-end test: moves a window smoothly and verifies the result.
///
/// # Errors
/// If the window cannot be found/moved or ends up at the wrong position.
pub async fn demo_push(opts: DemoOptions) -> anyhow::Result<()> {
    let desktop = platform_adapter();
    if !desktop.capabilities().move_windows {
        bail!(
            "the {} backend cannot move windows on this system",
            desktop.backend()
        );
    }
    let hub = StageHub::new();
    let shutdown = CancellationToken::new();
    let server = IpcServer::bind_for_user(opts.ipc_addr, hub.clone()).await?;
    tokio::spawn(server.run(shutdown.clone()));
    let runner = Arc::new(ActionRunner::new(
        Arc::clone(&desktop),
        hub.clone(),
        ActionConfig::default(),
    ));

    // Minimal stage handling: exclude the overlay and learn screen bounds.
    {
        let mut events = hub.subscribe_events();
        let desktop = Arc::clone(&desktop);
        let runner = Arc::clone(&runner);
        tokio::spawn(async move {
            while let Ok(event) = events.recv().await {
                if let StageToDaemon::Hello {
                    process_id,
                    overlay_rect,
                    screens,
                    ..
                } = event.message
                {
                    desktop.exclude_process(process_id);
                    runner.set_screens(overlay_rect, screens);
                }
            }
        });
    }

    if !opts.wait_for_stage.is_zero() {
        println!(
            "waiting up to {:?} for a stage to connect ...",
            opts.wait_for_stage
        );
        let deadline = tokio::time::Instant::now() + opts.wait_for_stage;
        while hub.connected_stages() == 0 && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        println!("stages connected: {}", hub.connected_stages());
    }

    let (window_id, _test_window) = resolve_demo_window(desktop.as_ref(), opts.title.as_deref())?;
    let before = desktop.window_info(window_id)?;
    println!(
        "moving '{}' ({}) from {:?}",
        before.title, window_id, before.rect
    );

    let report = runner
        .execute(WindowAction {
            kind: opts.kind,
            window: window_id,
            direction: opts.direction,
            distance_px: opts.distance_px,
            duration: opts.duration,
            effort: opts.effort,
        })
        .await?;

    // Async window positioning may land a frame later.
    let mut actual = desktop.window_info(window_id)?.rect.origin();
    for _ in 0..20 {
        if actual == report.final_position {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        actual = desktop.window_info(window_id)?.rect.origin();
    }
    println!(
        "outcome: {:?}, expected {:?}, actual {:?}",
        report.outcome, report.final_position, actual
    );
    println!(
        "interpolator: {} ticks in {:?} = {:.1} Hz",
        report.ticks,
        report.move_duration,
        report.measured_tick_rate_hz()
    );
    shutdown.cancel();

    if report.outcome != ActionOutcome::Completed {
        bail!("interaction ended with {:?}", report.outcome);
    }
    let error =
        (actual.x - report.final_position.x).abs() + (actual.y - report.final_position.y).abs();
    if error > 2 {
        bail!("window ended {error}px away from the commanded position");
    }
    println!("demo-push OK");
    tokio::time::sleep(Duration::from_millis(800)).await;
    Ok(())
}

/// End-to-end test of sitting on a window: a stage sits down on a daemon-owned
/// test window, rides along while it moves and hops down when it is closed.
///
/// # Errors
/// If no stage connects in time or a step does not happen.
pub async fn demo_sit(
    ipc_addr: SocketAddr,
    wait_for_stage: Duration,
    dropped: bool,
    down: Option<Descent>,
) -> anyhow::Result<()> {
    let platform = platform_adapter();
    let (window, guard) = resolve_demo_window(platform.as_ref(), None)?;
    // Sees only the test window, whatever else is open.
    let desktop: Arc<dyn DesktopAdapter> = Arc::new(RestrictedDesktop::new(platform, vec![window]));
    desktop.set_window_position(window, nudgeling_protocol::ScreenPoint::new(500, 500))?;

    let hub = StageHub::new();
    let shutdown = CancellationToken::new();
    let mut events = hub.subscribe_events();
    let server = IpcServer::bind_for_user(ipc_addr, hub.clone()).await?;
    tokio::spawn(server.run(shutdown.clone()));
    let percher = Percher::new(Arc::clone(&desktop), hub);
    let mut anchor = tokio::time::timeout(wait_for_stage, async {
        loop {
            match events.recv().await?.message {
                StageToDaemon::Hello {
                    overlay_rect,
                    screens,
                    ..
                } => percher.stage_connected(overlay_rect, screens),
                StageToDaemon::AvatarState { anchor, .. } => return anyhow::Ok(anchor),
                _ => {}
            }
        }
    })
    .await
    .context("no stage connected")??;
    println!("stage connected, avatar at {anchor:?}");

    if dropped {
        let below = nudgeling_protocol::ScreenPoint::new(anchor.x - 320, anchor.y - 420);
        desktop.set_window_position(window, below)?;
        let seat = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                if let StageToDaemon::AvatarLetGo { seat } = events.recv().await?.message {
                    return anyhow::Ok(seat);
                }
            }
        })
        .await
        .context("nobody let go of the avatar")??;
        println!("let go with its seat at {seat:?}");
        percher.catch(seat, Duration::from_secs(60))?;
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                if let StageToDaemon::AvatarState { seated_on, .. } = events.recv().await?.message
                    && seated_on == Some(window)
                {
                    return anyhow::Ok(());
                }
            }
        })
        .await
        .context("fell through the window")??;
        println!("demo-sit OK: landed on the window");
        shutdown.cancel();
        return Ok(());
    }

    percher.sit(Some(window), 0.5, Duration::from_secs(60))?;
    let mut wait_until = async |what: &str, seated: bool, y: std::ops::Range<i32>| {
        let found = tokio::time::timeout(Duration::from_secs(45), async {
            loop {
                if let StageToDaemon::AvatarState {
                    anchor: at,
                    seated_on,
                    ..
                } = events.recv().await?.message
                {
                    percher.stage_seated(seated_on);
                    anchor = at;
                    if seated_on.is_some() == seated && y.contains(&at.y) {
                        return anyhow::Ok(());
                    }
                }
            }
        });
        found
            .await
            .with_context(|| format!("did not happen: {what} (avatar at {anchor:?})"))??;
        println!("{what}: avatar at {anchor:?}");
        anyhow::Ok(())
    };
    wait_until("sits on the window", true, 500..700).await?;
    if down.is_some() {
        percher.explore((0.9, 0.5), |_| (down, "Hm …".to_owned()))?;
        wait_until("stands on the window", true, 480..520).await?;
        // The window it is on moves meanwhile.
        for step in 1..=60 {
            let to = nudgeling_protocol::ScreenPoint::new(500 + step, 500);
            desktop.set_window_position(window, to)?;
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
        wait_until("got down by itself", false, 700..i32::MAX).await?;
        shutdown.cancel();
        println!("demo-sit OK");
        return Ok(());
    }
    for step in 1..=60 {
        let to = nudgeling_protocol::ScreenPoint::new(500 + step * 5, 500 - step * 2);
        desktop.set_window_position(window, to)?;
        tokio::time::sleep(Duration::from_millis(16)).await;
    }
    wait_until("rides along", true, 380..580).await?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    {
        // Closes the window; there is none on other systems.
        let _closed = guard;
    }
    wait_until("got up and hops down", false, 700..i32::MAX).await?;
    tokio::time::sleep(Duration::from_secs(1)).await;
    shutdown.cancel();
    println!("demo-sit OK");
    Ok(())
}

#[cfg(windows)]
type DemoWindowGuard = Option<nudgeling_desktop::windows::TestWindow>;
#[cfg(not(windows))]
type DemoWindowGuard = Option<()>;

fn resolve_demo_window(
    desktop: &dyn DesktopAdapter,
    title: Option<&str>,
) -> anyhow::Result<(WindowId, DemoWindowGuard)> {
    if let Some(title) = title {
        return Ok((find_window(desktop, title)?.id, None));
    }
    #[cfg(windows)]
    {
        let window = nudgeling_desktop::windows::TestWindow::spawn(
            "Nudgeling Testfenster",
            nudgeling_protocol::ScreenRect::new(240, 240, 640, 400),
        )?;
        // Let the window finish its first layout.
        std::thread::sleep(Duration::from_millis(300));
        Ok((window.id(), Some(window)))
    }
    #[cfg(not(windows))]
    {
        let _ = desktop;
        bail!("--title is required on this platform (no built-in test window)")
    }
}

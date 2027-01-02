//! `nudgeling-daemon` command-line entry point.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand, ValueEnum};
use nudgeling_brain::companion::needs::Temperament;
use nudgeling_brain::memory::{MemoryQuery, MemoryStore, SqliteMemoryStore, TalkQuery};
use nudgeling_brain::mood::{DefaultMoodEngine, Personality};
use nudgeling_daemon::actions::InteractionKind;
use nudgeling_daemon::app::{self, DaemonConfig, DemoOptions, Ending};
use nudgeling_daemon::body::Body;
#[cfg_attr(not(windows), allow(unused_imports))]
use nudgeling_daemon::closet::{Closet, Piece};
use nudgeling_daemon::crash;
use nudgeling_daemon::eyes::Eyes;
use nudgeling_daemon::identity::Identity;
use nudgeling_daemon::ipc::{IpcServer, StageHub};
use nudgeling_daemon::life::{self, SharedCompanion};
use nudgeling_daemon::packs::Shelf;
use nudgeling_daemon::reflexes::Reflexes;
use nudgeling_daemon::settings::{Settings, SharedSettings};
use nudgeling_daemon::stage_process::StageCommand;
use nudgeling_daemon::tools::VoiceTools;
use nudgeling_daemon::voice::{self, SelfTest, VoiceDeps};
use nudgeling_daemon::voice_config::VoiceConfig;
use nudgeling_desktop::platform_adapter;
use nudgeling_protocol::WindowId;
use nudgeling_protocol::{DEFAULT_IPC_PORT, Descent, Ears, HorizontalDirection};
use tracing_subscriber::EnvFilter;

/// Nudgeling companion daemon.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Loopback port of the stage IPC WebSocket.
    #[arg(long, global = true, default_value_t = DEFAULT_IPC_PORT)]
    port: u16,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the daemon (default).
    Run {
        /// Data directory (memory database).
        #[arg(long)]
        data_dir: Option<PathBuf>,
        /// Disable the stdin developer console.
        #[arg(long)]
        no_console: bool,
        /// Do not start the voice loop (LLM/TTS/STT servers, microphone).
        #[arg(long)]
        no_voice: bool,
        /// Nature of its idle life.
        #[arg(long, value_enum, default_value_t = TemperamentArg::Curious)]
        temperament: TemperamentArg,
        /// Folder of the stage to start (default: the one beside this program
        /// or in its checkout). It is brought back after a crash.
        #[arg(long, value_name = "STAGE_PROGRAM")]
        stage: Option<PathBuf>,
        /// Do not start a stage; one may still connect.
        #[arg(long, conflicts_with = "stage")]
        no_stage: bool,
        /// The stage has no window, for tests.
        #[arg(long)]
        headless: bool,
        /// Where phones may connect, such as 127.0.0.1:47801 for tests or
        /// 0.0.0.0:47801; without it, none may.
        #[arg(long)]
        devices: Option<SocketAddr>,
    },
    /// Store the key of the remote language model in the system's password store.
    SetKey {
        /// Server of a model under `[[remote.more]]`, e.g. api.anthropic.com
        /// (without: the model under `[remote]`).
        #[arg(long)]
        host: Option<String>,
    },
    /// For debugging: run a command of the developer console in the Nudgeling
    /// that is running, e.g. `send nudge squeeze` or `send help`.
    Send {
        /// The command, as typed in the console.
        #[arg(required = true, trailing_var_arg = true)]
        command: Vec<String>,
    },
    /// Print all visible windows seen by the desktop adapter.
    ListWindows,
    /// Start the voice loop from voice.toml, run scripted turns, print timings.
    VoiceTest {
        /// Data directory (voice.toml, logs).
        #[arg(long)]
        data_dir: Option<PathBuf>,
        /// User turns to send (repeatable); `@en` changes the figure's language.
        #[arg(long = "say")]
        turns: Vec<String>,
        /// Check TTS → STT on a fixed sentence.
        #[arg(long)]
        roundtrip: bool,
        /// Listen to the microphone afterwards for N seconds.
        #[arg(long, default_value_t = 0)]
        listen: u64,
        /// Give the buddy its tools, restricted to a daemon-owned test window
        /// (Windows), plus an in-memory long-term memory.
        #[arg(long)]
        test_window: bool,
        /// The same without any window: nothing opens on the desktop.
        #[arg(long, conflicts_with = "test_window")]
        tools: bool,
        /// No sound, everything else as usual.
        #[arg(long)]
        mute: bool,
        /// Let the model read each turn ahead, as with the microphone.
        #[arg(long)]
        read_ahead: bool,
        /// Then stop the models as for a game, start them again and talk once more.
        #[arg(long)]
        make_room: bool,
        /// Start the models in other programs, as after an update, also in some
        /// that do not work.
        #[arg(long)]
        change_programs: bool,
        /// Talk to it and make noises while it speaks, without the microphone.
        #[arg(long)]
        talk_over: bool,
        /// Say something with the key to talk, without the microphone.
        #[arg(long)]
        hold_key: bool,
        /// Write a memory about the turns (in memory only) and print it.
        #[arg(long)]
        diary: bool,
        /// Keep conversations (in memory only), with two earlier ones to ask
        /// about: a sister's birthday and a cake. Needs its tools.
        #[arg(long)]
        keep_talks: bool,
        /// Who listens: whisper, auto or light; loads the pack of the light
        /// speech recognition if it is not there.
        #[arg(long, value_parser = parse_ears)]
        ears: Option<Ears>,
        /// Language of the figure instead of the one in voice.toml, e.g. en.
        #[arg(long)]
        language: Option<String>,
    },
    /// End-to-end test with a running stage: sit down on a daemon-owned test
    /// window, ride along and hop down when it closes (Windows only).
    DemoSit {
        /// Seconds to wait for the stage to connect.
        #[arg(long, default_value_t = 20)]
        wait_stage: u64,
        /// Instead of walking there it is dropped onto the window; the stage
        /// needs `--gesture=grab_head`.
        #[arg(long)]
        dropped: bool,
        /// It gets up from the window and gets down this way.
        #[arg(long, value_enum)]
        down: Option<DownWay>,
    },
    /// End-to-end test: smoothly push a window and verify its position.
    DemoPush {
        /// Title substring of a window to move. Without it a daemon-owned
        /// test window is created (Windows only) — your windows stay untouched.
        #[arg(long)]
        title: Option<String>,
        /// Push or pull.
        #[arg(long, value_enum, default_value_t = KindArg::Push)]
        kind: KindArg,
        /// Direction.
        #[arg(long, value_enum, default_value_t = DirectionArg::Right)]
        direction: DirectionArg,
        /// Distance in pixels.
        #[arg(long, default_value_t = 400)]
        distance: i32,
        /// Duration of the move in milliseconds.
        #[arg(long, default_value_t = 1500)]
        duration_ms: u64,
        /// Perceived weight 0..1.
        #[arg(long, default_value_t = 0.6)]
        effort: f32,
        /// Seconds to wait for the stage to connect (0 = headless).
        #[arg(long, default_value_t = 0)]
        wait_stage: u64,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum TemperamentArg {
    /// Wanders about a lot.
    Curious,
    /// Rests a lot.
    Lazy,
    /// Always up for something.
    Playful,
    /// Wants to be near you.
    Cuddly,
    /// Quiet and patient.
    Shy,
}

impl From<TemperamentArg> for Temperament {
    fn from(arg: TemperamentArg) -> Self {
        match arg {
            TemperamentArg::Curious => Self::Curious,
            TemperamentArg::Lazy => Self::Lazy,
            TemperamentArg::Playful => Self::Playful,
            TemperamentArg::Cuddly => Self::Cuddly,
            TemperamentArg::Shy => Self::Shy,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DownWay {
    Jump,
    Climb,
    Rope,
}

impl From<DownWay> for Descent {
    fn from(way: DownWay) -> Self {
        match way {
            DownWay::Jump => Self::Jump,
            DownWay::Climb => Self::Climb,
            DownWay::Rope => Self::Rope,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum KindArg {
    Push,
    Pull,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DirectionArg {
    Left,
    Right,
}

type TestTools = (
    Option<Arc<dyn VoiceTools>>,
    Option<Arc<dyn MemoryStore>>,
    Option<Box<dyn std::any::Any + Send>>,
    Option<WindowId>,
    Option<Body>,
    Option<Closet>,
);

/// Some clothes for the test, without a stage.
#[cfg(windows)]
fn test_closet(settings: &SharedSettings, companion: &SharedCompanion) -> Closet {
    let garment = |title: &str, is_needed| nudgeling_protocol::Garment {
        id: title.to_owned(),
        title: title.to_owned(),
        is_on: true,
        is_needed,
        is_look: false,
    };
    let mut garments = vec![
        garment("Wings", false),
        garment("Earrings", false),
        garment("Pauldron", false),
        garment("Dress", true),
    ];
    let (closet, mut wishes) = Closet::new(
        settings.clone(),
        Arc::clone(companion),
        Shelf::default(),
        Arc::default(),
    );
    closet.has_garments(garments.clone());
    let stage = closet.clone();
    tokio::spawn(async move {
        while let Some(wish) = wishes.recv().await {
            if let Piece::Garment(id) = wish.piece {
                println!("  clothes: {id} {}", if wish.on { "on" } else { "off" });
                for garment in garments.iter_mut().filter(|g| g.id == id) {
                    garment.is_on = wish.on;
                }
                stage.has_garments(garments.clone());
            }
            let _ = wish.done.send(());
        }
    });
    closet
}

/// Tools for `voice-test --test-window`: a daemon-owned window is the only
/// one the buddy can see or move; memory lives in RAM. Without `has_window`
/// there is none.
fn test_tools(
    hub: &StageHub,
    companion: &SharedCompanion,
    settings: &SharedSettings,
    mood: &Arc<Mutex<DefaultMoodEngine>>,
    eyes: Eyes,
    identity: &Identity,
    has_window: bool,
) -> anyhow::Result<TestTools> {
    let memory: Arc<dyn MemoryStore> = Arc::new(SqliteMemoryStore::open_in_memory()?);
    #[cfg(windows)]
    {
        use nudgeling_daemon::actions::{ActionConfig, ActionRunner};
        use nudgeling_daemon::confirm::Confirmer;
        use nudgeling_daemon::tools::ToolRegistry;
        use nudgeling_daemon::voice_tools::{DesktopTools, RestrictedDesktop};

        let window = has_window
            .then(|| {
                nudgeling_desktop::windows::TestWindow::spawn(
                    "Nudgeling Testfenster",
                    nudgeling_protocol::ScreenRect::new(240, 240, 640, 400),
                )
            })
            .transpose()?;
        std::thread::sleep(Duration::from_millis(300));
        let id = window
            .as_ref()
            .map(nudgeling_desktop::windows::TestWindow::id);
        let desktop: Arc<dyn nudgeling_desktop::DesktopAdapter> = Arc::new(RestrictedDesktop::new(
            platform_adapter(),
            id.into_iter().collect(),
        ));
        let runner = Arc::new(ActionRunner::new(
            Arc::clone(&desktop),
            hub.clone(),
            ActionConfig::default(),
        ));
        let body = life::Life::new(
            Arc::clone(&desktop),
            hub.clone(),
            Arc::clone(mood),
            None,
            Arc::default(),
            Arc::clone(companion),
        )
        .body();
        let closet = test_closet(settings, companion);
        let toolbox = DesktopTools::new(desktop, runner, Some(Arc::clone(&memory)))
            .with_settings(settings.clone())
            .with_companion(Arc::clone(companion))
            .with_body(body.clone())
            .with_closet(closet.clone())
            .with_identity(identity.clone(), Some(eyes.clone()))
            .with_eyes(Some((eyes, hub.clone())));
        let tools: Arc<dyn VoiceTools> = Arc::new(ToolRegistry::new(
            Arc::new(toolbox),
            Confirmer::new(hub.clone()),
            Some(Arc::clone(&memory)),
        ));
        Ok((
            Some(tools),
            Some(memory),
            Some(Box::new(window)),
            id,
            Some(body),
            Some(closet),
        ))
    }
    #[cfg(not(windows))]
    {
        let _ = (hub, companion, settings, mood, eyes, identity, has_window);
        Ok((None, Some(memory), None, None, None, None))
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let cli = Cli::parse();
    let ipc_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, cli.port));

    match cli.command.unwrap_or(Command::Run {
        data_dir: None,
        no_console: false,
        no_voice: false,
        temperament: TemperamentArg::Curious,
        stage: None,
        no_stage: false,
        headless: false,
        devices: None,
    }) {
        Command::Run {
            data_dir,
            no_console,
            no_voice,
            temperament,
            stage,
            no_stage,
            headless,
            devices,
        } => {
            let data_dir = data_dir.unwrap_or_else(nudgeling_daemon::paths::default_data_dir);
            let logs = data_dir.join("logs");
            let stage = match stage {
                Some(dir) => Some(StageCommand::new(dir, cli.port, &logs)),
                None if no_stage => None,
                None => StageCommand::find(&std::env::current_exe()?, cli.port, &logs),
            };
            let stage = if headless {
                stage.map(StageCommand::headless)
            } else {
                stage
            };
            crash::watch_panics(logs, "nudgeling-daemon");
            let ending = app::run(DaemonConfig {
                ipc_addr,
                data_dir,
                stage,
                needs_stage: false,
                autostart: None,
                console: !no_console,
                personality: Personality::default(),
                temperament: temperament.into(),
                voice: !no_voice,
                tray: false,
                watches_keys: false,
                updates_itself: None,
                kept_dir: None,
                devices,
            })
            .await?;
            if ending == Ending::Restart {
                println!("Start the daemon again: it then has the older memory.");
            }
            Ok(())
        }
        Command::Send { command } => {
            let answer = nudgeling_daemon::ipc::send_command(cli.port, &command.join(" ")).await?;
            println!("{answer}");
            Ok(())
        }
        Command::VoiceTest {
            data_dir,
            turns,
            roundtrip,
            listen,
            test_window,
            tools: has_tools,
            mute,
            read_ahead,
            diary,
            make_room,
            change_programs,
            talk_over,
            hold_key,
            keep_talks,
            ears,
            language,
        } => {
            let data_dir = data_dir.unwrap_or_else(nudgeling_daemon::paths::default_data_dir);
            let mut config = VoiceConfig::load_or_create(&data_dir.join("voice.toml"))?;
            if let Some(language) = language {
                config.language = language;
            }
            let settings = SharedSettings::new(Settings::from_config(&config));
            if keep_talks {
                settings.change(|s| s.kept_talk_days = 7);
            }
            if let Some(ears) = ears {
                let (_, now) = settings.change(|s| s.ears = ears);
                if ears != Ears::Whisper {
                    let packs = nudgeling_daemon::ear_packs::EarPacks::new(&data_dir);
                    let cancel = tokio_util::sync::CancellationToken::new();
                    packs.fetch(now.figure_language, &cancel).await?;
                }
            }
            // Serve the stage too, so a running overlay shows the lip-sync.
            let hub = StageHub::new();
            match IpcServer::bind_for_user(ipc_addr, hub.clone()).await {
                Ok(server) => {
                    tokio::spawn(server.run(tokio_util::sync::CancellationToken::new()));
                }
                Err(e) => tracing::warn!("stage IPC not available: {e:#}"),
            }
            let companion = life::load_companion(None, Temperament::default(), 1);
            life::lock(&companion).set_language(settings.get().figure_language);
            let eyes = Eyes::default();
            let mood = Arc::new(Mutex::new(DefaultMoodEngine::new(
                Personality::default(),
                1,
            )));
            let identity = Identity::load(None, hub.clone());
            identity.configure(&config);
            let (tools, memory, _window, window_id, body, closet) = if test_window || has_tools {
                test_tools(
                    &hub,
                    &companion,
                    &settings,
                    &mood,
                    eyes.clone(),
                    &identity,
                    test_window,
                )?
            } else {
                (None, None, None, None, None, None)
            };
            if let Some(memory) = memory.as_ref().filter(|_| keep_talks) {
                memory.note_talk(
                    "Meine Schwester Anna wird am Samstag dreißig, ich schenke ihr eine Kamera.",
                    "Oh, da freut sie sich bestimmt!",
                )?;
                memory.note_talk("Ich habe einen Mohnkuchen gebacken.", "Lecker!")?;
            }
            let diary = if diary {
                Some(match &memory {
                    Some(memory) => Arc::clone(memory),
                    None => Arc::new(SqliteMemoryStore::open_in_memory()?),
                })
            } else {
                None
            };
            let mut reflexes = Reflexes::new(
                hub.clone(),
                Arc::clone(&companion),
                body,
                settings.clone(),
                Arc::clone(&mood),
            )
            .with_identity(identity);
            if let Some(closet) = closet {
                reflexes = reflexes.with_closet(closet);
            }
            let deps = VoiceDeps {
                hub,
                mood,
                memory: memory.clone(),
                tools,
                companion: Some(companion),
                reflexes,
                settings,
                audio: nudgeling_voice::devices::AudioChoices::default(),
                eyes,
                reader: Eyes::default(),
            };
            let before = window_id.and_then(|id| platform_adapter().window_info(id).ok());
            let result = Box::pin(voice::self_test(
                &config,
                &data_dir,
                deps,
                SelfTest {
                    turns,
                    roundtrip,
                    read_ahead,
                    muted: mute,
                    diary,
                    make_room,
                    change_programs,
                    talk_over,
                    hold_key,
                    listen_secs: listen,
                },
            ))
            .await;
            // Give background window actions time to finish, then report.
            if let Some(id) = window_id {
                tokio::time::sleep(Duration::from_secs(12)).await;
                let after = platform_adapter().window_info(id).ok();
                println!(
                    "\ntest window: before {:?}, after {:?}",
                    before.map(|w| w.rect),
                    after.map(|w| w.rect)
                );
            }
            if let Some(memory) = memory {
                let stored = memory.recall(&MemoryQuery::default()).unwrap_or_default();
                if keep_talks {
                    println!(
                        "talks kept: {:#?}",
                        memory.find_talks(&TalkQuery {
                            limit: 9,
                            ..TalkQuery::default()
                        })?
                    );
                }
                println!("memories stored: {}", stored.len());
                for m in stored {
                    println!("  [{:?}] {}", m.kind, m.content);
                }
            }
            result
        }
        Command::SetKey { host } => {
            let ask = move || nudgeling_daemon::api_key::ask_and_store(host.as_deref());
            let kept = tokio::task::spawn_blocking(ask).await??;
            println!("{}", if kept { "key stored" } else { "key removed" });
            Ok(())
        }
        Command::ListWindows => {
            let desktop = platform_adapter();
            println!(
                "backend: {} {:?}",
                desktop.backend(),
                desktop.capabilities()
            );
            for w in desktop
                .get_visible_windows()
                .context("window enumeration failed")?
            {
                println!(
                    "{:>18}  pid {:>6}  {:?}  {}",
                    w.id.to_string(),
                    w.process_id,
                    w.rect,
                    w.title
                );
            }
            Ok(())
        }
        Command::DemoSit {
            wait_stage,
            dropped,
            down,
        } => {
            let down = down.map(Into::into);
            app::demo_sit(ipc_addr, Duration::from_secs(wait_stage), dropped, down).await
        }
        Command::DemoPush {
            title,
            kind,
            direction,
            distance,
            duration_ms,
            effort,
            wait_stage,
        } => {
            app::demo_push(DemoOptions {
                ipc_addr,
                title,
                kind: match kind {
                    KindArg::Push => InteractionKind::Push,
                    KindArg::Pull => InteractionKind::Pull,
                },
                direction: match direction {
                    DirectionArg::Left => HorizontalDirection::Left,
                    DirectionArg::Right => HorizontalDirection::Right,
                },
                distance_px: distance.clamp(1, 10_000),
                duration: Duration::from_millis(duration_ms.clamp(100, 30_000)),
                effort: effort.clamp(0.0, 1.0),
                wait_for_stage: Duration::from_secs(wait_stage.min(120)),
            })
            .await
        }
    }
}

/// Which speech recognition, by its name in the settings.
fn parse_ears(name: &str) -> Result<Ears, String> {
    match name {
        "whisper" => Ok(Ears::Whisper),
        "auto" => Ok(Ears::Auto),
        "light" => Ok(Ears::Light),
        _ => Err("whisper, auto or light".to_owned()),
    }
}

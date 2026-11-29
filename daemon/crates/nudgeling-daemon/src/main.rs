//! `nudgeling-daemon` command-line entry point.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand, ValueEnum};
use nudgeling_brain::mood::{DefaultMoodEngine, Personality};
use nudgeling_daemon::actions::InteractionKind;
use nudgeling_daemon::app::{self, DaemonConfig, DemoOptions};
use nudgeling_daemon::ipc::{IpcServer, StageHub};
use nudgeling_daemon::voice::{self, SelfTest, VoiceDeps};
use nudgeling_daemon::voice_config::VoiceConfig;
use nudgeling_desktop::platform_adapter;
use nudgeling_protocol::{DEFAULT_IPC_PORT, HorizontalDirection};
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
    },
    /// Print all visible windows seen by the desktop adapter.
    ListWindows,
    /// Start the voice loop from voice.toml, run scripted turns, print timings.
    VoiceTest {
        /// Data directory (voice.toml, logs).
        #[arg(long)]
        data_dir: Option<PathBuf>,
        /// User turns to send (repeatable).
        #[arg(long = "say")]
        turns: Vec<String>,
        /// Check TTS → STT on a fixed sentence.
        #[arg(long)]
        roundtrip: bool,
        /// Listen to the microphone afterwards for N seconds.
        #[arg(long, default_value_t = 0)]
        listen: u64,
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
        /// Seconds to wait for the Godot stage to connect (0 = headless).
        #[arg(long, default_value_t = 0)]
        wait_stage: u64,
    },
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
    }) {
        Command::Run {
            data_dir,
            no_console,
            no_voice,
        } => {
            app::run(DaemonConfig {
                ipc_addr,
                data_dir: data_dir.unwrap_or_else(nudgeling_daemon::paths::default_data_dir),
                console: !no_console,
                personality: Personality::default(),
                voice: !no_voice,
            })
            .await
        }
        Command::VoiceTest {
            data_dir,
            turns,
            roundtrip,
            listen,
        } => {
            let data_dir = data_dir.unwrap_or_else(nudgeling_daemon::paths::default_data_dir);
            let config = VoiceConfig::load_or_create(&data_dir.join("voice.toml"))?;
            // Serve the stage too, so a running overlay shows the lip-sync.
            let hub = StageHub::new();
            match IpcServer::bind(ipc_addr, hub.clone()).await {
                Ok(server) => {
                    tokio::spawn(server.run(tokio_util::sync::CancellationToken::new()));
                }
                Err(e) => tracing::warn!("stage IPC not available: {e:#}"),
            }
            let deps = VoiceDeps {
                hub,
                mood: Arc::new(Mutex::new(DefaultMoodEngine::new(
                    Personality::default(),
                    1,
                ))),
                memory: None,
            };
            voice::self_test(
                &config,
                &data_dir,
                deps,
                SelfTest {
                    turns,
                    roundtrip,
                    listen_secs: listen,
                },
            )
            .await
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

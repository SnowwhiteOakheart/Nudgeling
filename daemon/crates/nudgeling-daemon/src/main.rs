//! `nudgeling-daemon` command-line entry point.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand, ValueEnum};
use nudgeling_brain::mood::Personality;
use nudgeling_daemon::actions::InteractionKind;
use nudgeling_daemon::app::{self, DaemonConfig, DemoOptions};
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
    },
    /// Print all visible windows seen by the desktop adapter.
    ListWindows,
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
    }) {
        Command::Run {
            data_dir,
            no_console,
        } => {
            app::run(DaemonConfig {
                ipc_addr,
                data_dir: data_dir.unwrap_or_else(nudgeling_daemon::paths::default_data_dir),
                console: !no_console,
                personality: Personality::default(),
            })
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

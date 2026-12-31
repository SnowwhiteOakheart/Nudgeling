//! `nudgeling`: the program for users. Starts figure and daemon together,
//! without a terminal; "Nudgeling beenden" in the menu ends both.
//!
//! `nudgeling-daemon` does the same with a console and developer commands and
//! is not in the package for users.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::fs::{File, OpenOptions};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Context;
use clap::Parser;
use nudgeling_brain::companion::needs::Temperament;
use nudgeling_brain::mood::Personality;
use nudgeling_daemon::app::{self, DaemonConfig, Ending};
use nudgeling_daemon::crash;
use nudgeling_daemon::paths::default_data_dir;
use nudgeling_daemon::stage_process::StageCommand;
use nudgeling_daemon::updates::itself::{self, Way};
use nudgeling_desktop::{Autostart, store_package};
use nudgeling_protocol::DEFAULT_IPC_PORT;
use tracing_subscriber::EnvFilter;

const SETUP: &str = if cfg!(windows) {
    "nudgeling-setup.exe"
} else {
    "nudgeling-setup"
};
/// Its id in `packaging/windows/AppxManifest.xml`.
const STARTUP_TASK: &str = "NudgelingStartup";
/// A log larger than this starts afresh.
const LOG_LIMIT: u64 = 5 * 1024 * 1024;

/// Nudgeling, the companion on your desktop.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Loopback port between figure and daemon.
    #[arg(long, default_value_t = DEFAULT_IPC_PORT)]
    port: u16,
    /// Data directory (memory, settings, logs).
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Do not start the voice loop (model servers, microphone).
    #[arg(long)]
    no_voice: bool,
    /// For tests: no figure on the desktop and no message box, errors only in
    /// the log and the exit code.
    #[arg(long)]
    unattended: bool,
}

fn main() {
    let cli = Cli::parse();
    let data_dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    let logs = data_dir.join("logs");
    let is_new = !data_dir.join("voice.toml").exists();
    if is_new && !cli.no_voice && !cli.unattended && open_assistant(&data_dir) {
        return;
    }
    crash::watch_panics(logs.clone(), "nudgeling");
    let ended = run(&cli, data_dir.clone(), &logs).and_then(|ending| match ending {
        Ending::Quit => Ok(()),
        Ending::Restart => start_again(),
        Ending::Update(installer) => hand_over(&installer, &data_dir, &logs),
    });
    if let Err(err) = ended {
        tracing::error!("{err:#}");
        if !cli.unattended {
            nudgeling_desktop::show_error("Nudgeling", &explain(&err, &logs));
        }
        std::process::exit(1);
    }
}

/// The same program with the same arguments; this one ends right away.
fn start_again() -> anyhow::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .args(std::env::args_os().skip(1))
        .spawn()
        .context("cannot start again")?;
    Ok(())
}

/// The installer of the new version goes on from here. If it does not start,
/// this version comes back and says so.
fn hand_over(installer: &Path, data_dir: &Path, logs: &Path) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let folder = exe.parent().context("no folder")?;
    let log = logs.join("update.log");
    itself::hand_over(installer, folder, data_dir, &log).or_else(|err| {
        tracing::error!(%err, "the installer does not start");
        start_again()
    })
}

/// Whether the installer put this program where it is.
#[cfg(windows)]
fn is_installed() -> bool {
    let listed = nudgeling_desktop::windows::installed::listed_folder("Nudgeling");
    let exe = std::env::current_exe().and_then(std::fs::canonicalize).ok();
    let listed = listed.and_then(|folder| folder.canonicalize().ok());
    // Without its list nothing could be replaced later.
    let listed = listed.filter(|folder| folder.join("installed.txt").is_file());
    listed.is_some_and(|folder| exe.is_some_and(|exe| exe.parent() == Some(&folder)))
}

#[cfg(not(windows))]
const fn is_installed() -> bool {
    false
}

/// On the first start the setup assistant comes first; it starts this program
/// when it is done. `false` if there is none beside the program.
fn open_assistant(data_dir: &Path) -> bool {
    let beside = std::env::current_exe().map(|exe| exe.with_file_name(SETUP));
    beside.is_ok_and(|setup| {
        setup.is_file()
            && std::process::Command::new(setup)
                .arg("--data-dir")
                .arg(data_dir)
                .spawn()
                .is_ok()
    })
}

#[tokio::main]
async fn run(cli: &Cli, data_dir: PathBuf, logs: &Path) -> anyhow::Result<Ending> {
    let log = open_log(logs)?;
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .with_ansi(false)
        .with_writer(Mutex::new(log))
        .init();
    // Somebody who tries it out elsewhere does not want it every morning.
    let is_usual = data_dir == default_data_dir();
    let exe = std::env::current_exe()?;
    let stage = StageCommand::find(&exe, cli.port, logs)
        .context("`nudgeling-stage` is missing beside the program")?;
    let package = store_package();
    // From the Store only the Store replaces it.
    let updates_itself = if cli.unattended || package.is_some() {
        None
    } else if is_usual && cli.port == DEFAULT_IPC_PORT && is_installed() {
        Some(Way::Installs)
    } else {
        Some(Way::ShowsPage)
    };
    let stage = if cli.unattended {
        stage.headless()
    } else {
        stage
    };
    app::run(DaemonConfig {
        ipc_addr: SocketAddr::from((Ipv4Addr::LOCALHOST, cli.port)),
        data_dir,
        kept_dir: package
            .filter(|_| is_usual)
            .map(|package| package.kept_dir.clone()),
        console: false,
        personality: Personality::default(),
        temperament: Temperament::Curious,
        voice: !cli.no_voice,
        stage: Some(stage),
        needs_stage: true,
        autostart: is_usual.then(|| match package {
            Some(_) => Autostart::of_package(STARTUP_TASK),
            None => Autostart::new("Nudgeling"),
        }),
        tray: !cli.unattended,
        watches_keys: !cli.unattended,
        updates_itself,
        devices: (!cli.unattended)
            .then(|| SocketAddr::from((Ipv4Addr::UNSPECIFIED, nudgeling_link::PORT))),
    })
    .await
}

fn open_log(logs: &Path) -> anyhow::Result<File> {
    std::fs::create_dir_all(logs).with_context(|| format!("cannot create {}", logs.display()))?;
    let path = logs.join("nudgeling.log");
    let too_large = std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_LIMIT);
    let mut options = OpenOptions::new();
    if too_large {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    options
        .create(true)
        .open(&path)
        .with_context(|| format!("cannot write {}", path.display()))
}

/// What the user reads if it does not start. In every language: the choice is
/// in the memory, which may be what does not open.
fn explain(err: &anyhow::Error, logs: &Path) -> String {
    let runs_already = err
        .chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|io| io.kind() == std::io::ErrorKind::AddrInUse);
    if runs_already {
        "Nudgeling läuft schon. Du findest es am Symbol neben der Uhr, und Strg+Alt+N holt \
         deine Figur zurück, wenn sie ausgeblendet ist.\n\n\
         Nudgeling is already running. Look for its icon beside the clock; Ctrl+Alt+N brings \
         your companion back if it is hidden.\n\n\
         Nudgeling 已经在运行。请看时钟旁边的图标；如果角色被隐藏了，按 Ctrl+Alt+N 可以让它回来。"
            .to_owned()
    } else {
        format!(
            "Nudgeling kann nicht laufen / Nudgeling cannot run / Nudgeling 无法运行:\n{err:#}\n\nMehr dazu / More / 详情: {}",
            logs.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_is_no_mystery() {
        let taken = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::AddrInUse))
            .context("failed to bind");
        assert!(explain(&taken, Path::new("logs")).starts_with("Nudgeling läuft schon."));
        let other = explain(&anyhow::anyhow!("no engine"), Path::new("logs"));
        assert!(other.contains("no engine") && other.contains("logs"));
    }
}

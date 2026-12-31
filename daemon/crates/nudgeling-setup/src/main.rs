//! `nudgeling-setup`: the assistant beside the program, and with an archive at
//! its end `Nudgeling-Setup.exe`, the installer.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail, ensure};
use clap::Parser;
use eframe::egui;
use nudgeling_daemon::paths::default_data_dir;
use nudgeling_protocol::{DEFAULT_IPC_PORT, UiLanguage};
use nudgeling_setup::catalog::{Backend, Brain, Plan, Voice};
use nudgeling_setup::config::{Before, Wishes};
use nudgeling_setup::hardware::Hardware;
use nudgeling_setup::install::{self, Places};
use nudgeling_setup::job::{Installation, Job, Order, Step};
use nudgeling_setup::view::{Assistant, Start};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use tracing_subscriber::EnvFilter;

/// Sets up Nudgeling: chooses, downloads and checks the models.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Data directory (models, memory, settings).
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Folder of the program (installer and --uninstall).
    #[arg(long)]
    folder: Option<PathBuf>,
    /// Removes the program again.
    #[arg(long)]
    uninstall: bool,
    /// Installer only: replaces the installed program as soon as it has ended
    /// and starts it again. The program calls this by itself.
    #[arg(long, conflicts_with = "uninstall")]
    update: bool,

    /// Without any window: does what the options below say. Result in the exit
    /// code.
    #[arg(long)]
    unattended: bool,
    /// Language model; the best for this card by default.
    #[arg(long)]
    brain: Option<Brain>,
    #[arg(long)]
    voice: Option<Voice>,
    #[arg(long)]
    no_ears: bool,
    #[arg(long)]
    backend: Option<Backend>,
    /// With --uninstall: downloaded models go too.
    #[arg(long)]
    with_models: bool,
    /// Puts the shortcuts into this folder instead of start menu and desktop.
    #[arg(long, requires = "key")]
    links: Option<PathBuf>,
    /// Name of the entry in the list of installed programs, with --links.
    #[arg(long, requires = "links")]
    key: Option<String>,

    /// For building: makes an installer from the program in this folder.
    #[arg(long, requires = "out")]
    pack: Option<PathBuf>,
    /// The installer --pack writes.
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() {
    let cli = Cli::parse();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .try_init();
    if let Err(err) = run(&cli) {
        tracing::error!("{err:#}");
        // After an update the figure tells it.
        if !cli.unattended && cli.pack.is_none() && !cli.update {
            nudgeling_desktop::show_error("Nudgeling", &format!("{err:#}"));
        }
        std::process::exit(1);
    }
}

fn run(cli: &Cli) -> anyhow::Result<()> {
    let me = std::env::current_exe()?;
    if let (Some(folder), Some(out)) = (&cli.pack, &cli.out) {
        return install::pack(&me, folder, out);
    }
    if cli.uninstall {
        return uninstall(cli, &me);
    }
    if cli.update {
        return update(cli, &me);
    }
    install::clean_up(&std::env::temp_dir());
    let data_dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    let installation = installation(cli, &me)?;
    let hardware = Hardware::look();
    let before = Before::read(&data_dir);
    if cli.unattended {
        return without_window(cli, data_dir, installation, &hardware, &before);
    }
    window(Start {
        hardware,
        data_dir,
        before,
        language: nudgeling_desktop::menu_language(),
        installation,
        is_running,
        has_libraries: nudgeling_desktop::has_cpp_runtime,
        is_from_store: nudgeling_desktop::store_package().is_some(),
    })
}

fn places(cli: &Cli) -> anyhow::Result<Places> {
    match (&cli.links, &cli.key) {
        (Some(links), Some(key)) => Ok(Places::inside(links, key)),
        _ => Places::of_user(),
    }
}

/// What this file brings along, if it is the installer.
fn installation(cli: &Cli, me: &Path) -> anyhow::Result<Option<Installation>> {
    let Some(payload) = install::payload(me)? else {
        return Ok(None);
    };
    let places = places(cli)?;
    let folder = cli
        .folder
        .clone()
        .or_else(|| install::installed_folder(&places))
        .unwrap_or_else(install::default_folder);
    Ok(Some(Installation {
        payload: Arc::new(payload),
        folder,
        on_desktop: install::is_on_desktop(&places),
        places,
    }))
}

/// Puts this version in the place of the installed one and starts what is there
/// then, the old one if it did not work.
fn update(cli: &Cli, me: &Path) -> anyhow::Result<()> {
    let it = installation(cli, me)?.context("only the installer can do that")?;
    let data_dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    let done = install::update(
        &it.payload,
        &it.folder,
        &it.places,
        menu_language(&data_dir),
        install::ENDS_WITHIN,
    );
    let program = it.folder.join(install::PROGRAM);
    // It never ended: a second one would only complain.
    let is_there = done.is_err() && install::is_running(&it.folder);
    if !cli.unattended
        && !is_there
        && let Err(err) = std::process::Command::new(&program).spawn()
    {
        nudgeling_desktop::show_error("Nudgeling", &format!("{}: {err}", program.display()));
    }
    done
}

/// What the user chose, otherwise what the system speaks.
fn menu_language(data_dir: &Path) -> UiLanguage {
    Before::read(data_dir)
        .settings
        .map_or_else(nudgeling_desktop::menu_language, |settings| {
            settings.ui_language
        })
}

/// Nudgeling holds its port as long as it runs.
fn is_running() -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, DEFAULT_IPC_PORT)).is_err()
}

fn window(start: Start) -> anyhow::Result<()> {
    let icon =
        image::load_from_memory(include_bytes!("../../../assets/nudgeling.png"))?.into_rgba8();
    let icon = egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Nudgeling")
            .with_icon(icon)
            .with_inner_size([720.0, 700.0])
            .with_min_inner_size([600.0, 480.0]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "nudgeling-setup",
        options,
        Box::new(|cc| {
            nudgeling_stage_ui::style::apply(&cc.egui_ctx);
            Ok(Box::new(App(Assistant::new(start))))
        }),
    )
    .map_err(|err| anyhow::anyhow!("no window: {err}"))
}

struct App(Assistant);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.0.show(ui);
    }

    fn on_exit(&mut self) {
        // Before the start, so that it finds everything closed.
        if let Some(program) = self.0.program_to_start()
            && let Err(err) = std::process::Command::new(&program).spawn()
        {
            tracing::error!("cannot start {}: {err}", program.display());
        }
    }
}

fn without_window(
    cli: &Cli,
    data_dir: PathBuf,
    installation: Option<Installation>,
    hardware: &Hardware,
    before: &Before,
) -> anyhow::Result<()> {
    ensure!(
        cli.brain != Some(Brain::Provider),
        "a provider needs the window, for its key"
    );
    ensure!(
        !(cli.brain.is_some_and(Brain::is_uncensored)
            && nudgeling_desktop::store_package().is_some()),
        "the edition of the Microsoft Store has no uncensored models"
    );
    let backend = cli.backend.unwrap_or(hardware.backend);
    let best = Plan::recommended(hardware.memory(), backend);
    let mut plan = before.plan(best);
    if plan.brain == Brain::Provider {
        // Its key is only asked for in the window.
        plan.brain = best.brain;
    }
    plan.brain = cli.brain.unwrap_or(plan.brain);
    plan.voice = cli.voice.unwrap_or(plan.voice);
    plan.ears &= !cli.no_ears;
    let mut wishes = Wishes::from_settings(&before.settings.unwrap_or_default());
    wishes.microphone &= plan.ears;
    let mut job = Job::start(
        Order {
            plan,
            provider: None,
            wishes,
            figure: None,
            data_dir,
            card: hardware.card.as_ref().map(|card| card.name.clone()),
            installation,
        },
        || {},
    );
    job.join();
    match job.progress().step {
        Step::Done => Ok(()),
        Step::Failed(why) => bail!(why),
        _ => bail!("cancelled"),
    }
}

/// A program cannot delete its own file while it runs. So a copy of it in the
/// folder for temporary files does the work.
fn uninstall(cli: &Cli, me: &Path) -> anyhow::Result<()> {
    let folder = match &cli.folder {
        Some(folder) => folder.clone(),
        None => me.parent().map(Path::to_owned).unwrap_or_default(),
    };
    let data_dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    let is_inside = me.canonicalize()?.starts_with(folder.canonicalize()?);
    let ui = menu_language(&data_dir);
    let mut with_models = cli.with_models;
    if is_inside {
        if !cli.unattended {
            match ask(ui, &data_dir) {
                Some(answer) => with_models = answer,
                None => return Ok(()),
            }
        }
        let copy =
            std::env::temp_dir().join(format!("{}{}.exe", install::REMOVER, std::process::id()));
        std::fs::copy(me, &copy).with_context(|| format!("cannot write {}", copy.display()))?;
        let mut command = std::process::Command::new(copy);
        command.arg("--uninstall").arg("--folder").arg(&folder);
        command.arg("--data-dir").arg(&data_dir);
        if with_models {
            command.arg("--with-models");
        }
        if cli.unattended {
            command.arg("--unattended");
        }
        if let (Some(links), Some(key)) = (&cli.links, &cli.key) {
            command.arg("--links").arg(links).arg("--key").arg(key);
        }
        // Not in the folder that is to go.
        command.current_dir(std::env::temp_dir()).spawn()?;
        return Ok(());
    }
    install::uninstall(&folder, &places(cli)?)?;
    if with_models {
        install::remove_downloaded(&data_dir)?;
    }
    if !cli.unattended {
        MessageDialog::new()
            .set_title("Nudgeling")
            .set_description(format!(
                "{} {}",
                ui.pick(
                    "Nudgeling wurde entfernt. Erinnerungen, Einstellungen und eigene Figuren liegen noch in",
                    "Nudgeling was removed. Memories, settings and figures of your own are still in", "Nudgeling 已移除。记忆、设置和你自己的角色仍保存在"),
                data_dir.display()
            ))
            .show();
    }
    Ok(())
}

/// Whether the models go too, `None` if everything stays.
fn ask(ui: UiLanguage, data_dir: &Path) -> Option<bool> {
    let question = |words: String, buttons| {
        MessageDialog::new()
            .set_level(MessageLevel::Info)
            .set_title("Nudgeling")
            .set_description(words)
            .set_buttons(buttons)
            .show()
    };
    while is_running() {
        let words = ui.pick(
            "Nudgeling läuft noch. Bitte beende es zuerst (Rechtsklick auf die Figur, „Platz machen“, „Beenden“).",
            "Nudgeling is still running. Please quit it first (right-click the figure, “Make room”, “Quit”).", "Nudgeling 仍在运行。请先退出（右键点击角色，“让开”，“退出”）。");
        if question(words.into(), MessageButtons::OkCancel) != MessageDialogResult::Ok {
            return None;
        }
    }
    let words = ui.pick(
        "Nudgeling entfernen?",
        "Remove Nudgeling?",
        "要移除 Nudgeling 吗？",
    );
    if question(words.into(), MessageButtons::YesNo) != MessageDialogResult::Yes {
        return None;
    }
    let (found, bytes) = install::downloaded(data_dir);
    if found.is_empty() {
        return Some(false);
    }
    let gigabytes = bytes.div_ceil(1_000_000_000);
    let words = ui.pick(
        "Auch die heruntergeladenen Modelle löschen? Größe in GB:",
        "Delete the downloaded models too? Size in GB:",
        "也删除已下载的模型吗？大小（GB）：",
    );
    match question(format!("{words} {gigabytes}"), MessageButtons::YesNoCancel) {
        MessageDialogResult::Yes => Some(true),
        MessageDialogResult::No => Some(false),
        _ => None,
    }
}

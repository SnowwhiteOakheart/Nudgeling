//! Starts the stage and brings it back after a crash.
//!
//! Closed on purpose (exit code 0) it stays closed. After too many crashes in
//! a short time it is given up; everything else goes on without a body.

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nudgeling_desktop::DesktopAdapter;
use tokio::process::Command;
use tokio::sync::watch;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::crash;
use crate::ipc::StageHub;

/// A larger log starts anew with the stage.
const LOG_LIMIT: u64 = 5 * 1024 * 1024;
/// How often to check whether a foreign stage is still there.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// Exit code of a program that Windows ends because the user logs off or shuts
/// down (`DBG_TERMINATE_PROCESS`). No other system has codes this large.
const SESSION_OVER: i32 = 0x4001_0004;

/// When to try again and when to give up.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// A stage that runs already gets this long to connect before one is
    /// started. Zero where nobody else starts one.
    pub existing: Duration,
    /// Wait after the first crash; doubled for each further one.
    pub first_wait: Duration,
    /// This many crashes ...
    pub crashes: usize,
    /// ... within this time are too many.
    pub within: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            existing: Duration::from_secs(3),
            first_wait: Duration::from_secs(1),
            crashes: 5,
            within: Duration::from_secs(600),
        }
    }
}

/// How to start the stage.
#[derive(Debug, Clone)]
pub struct StageCommand {
    /// Program.
    pub program: PathBuf,
    /// Arguments.
    pub args: Vec<String>,
    /// Gets the output; appended.
    pub log: PathBuf,
    /// The next time the figure comes in through its door. Used up by that.
    pub at_door: Arc<AtomicBool>,
}

/// Why nobody looks after the stage any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The daemon ends.
    Shutdown,
    /// The user closed the stage.
    Closed,
    /// The user logs off or shuts the computer down.
    SessionOver,
    /// It crashed too often or cannot be started.
    GaveUp,
}

/// Tells the stage that it belongs to the edition of the Microsoft Store, and
/// where the data is then (`paths.rs` of the stage).
const STORE_DATA: &str = "NUDGELING_STORE_DATA";

impl StageCommand {
    /// The stage program `program`, told to connect to `port`.
    #[must_use]
    pub fn new(program: PathBuf, port: u16, log_dir: &Path) -> Self {
        Self {
            program,
            args: vec![format!("--port={port}")],
            log: log_dir.join("stage.log"),
            at_door: Arc::default(),
        }
    }

    /// The stage that belongs to the program `exe`: beside it, as cargo builds
    /// and `package.ps1` copies it.
    #[must_use]
    pub fn find(exe: &Path, port: u16, log_dir: &Path) -> Option<Self> {
        let folder = exe.parent()?;
        let name = format!("nudgeling-stage{}", std::env::consts::EXE_SUFFIX);
        // Tests and examples lie one folder deeper.
        [folder.join(&name), folder.parent()?.join(&name)]
            .into_iter()
            .find(|p| p.is_file())
            .map(|p| Self::new(p, port, log_dir))
    }

    /// Looks for own models in `dir` and starts as `figure` (a file name).
    #[must_use]
    pub fn with_avatars(mut self, dir: &Path, figure: Option<&str>) -> Self {
        self.args.push(format!("--avatars={}", dir.display()));
        if let Some(figure) = figure {
            self.args.push(format!("--figure={figure}"));
        }
        self
    }

    /// Without a window, for tests: nothing shows up on the desktop.
    #[must_use]
    pub fn headless(mut self) -> Self {
        self.args.push("--headless".to_owned());
        self
    }

    /// Chooses leaner graphics.
    #[must_use]
    fn with_lean_graphics(&self, lean: bool) -> Self {
        let mut command = self.clone();
        if lean {
            command.args.push("--lean".to_owned());
        }
        command
    }

    /// Starts on a monitor that no fullscreen window covers, if there is one.
    /// To be asked anew for every start.
    #[must_use]
    pub fn away_from_games(mut self, desktop: &dyn DesktopAdapter) -> Self {
        match desktop.fullscreen_windows() {
            Ok(windows) => self.args.extend(
                windows
                    .iter()
                    .map(|w| format!("--avoid={},{},{},{}", w.x, w.y, w.width, w.height)),
            ),
            Err(err) => tracing::debug!(%err, "it may start in front of a game"),
        }
        self
    }

    /// For a visitor. `avatars` and `figure` as in [`Self::with_avatars`]: the
    /// figure that lives here, the visitor is another one.
    #[must_use]
    pub fn as_guest(mut self) -> Self {
        self.args.push("--guest".to_owned());
        // The figure's own way home is not that of its visitor.
        self.at_door = Arc::default();
        self.log.set_file_name("visitor.log");
        self
    }

    /// Empties a log that got too long.
    fn trim_log(&self) {
        let is_large = std::fs::metadata(&self.log).is_ok_and(|m| m.len() > LOG_LIMIT);
        if is_large && let Err(err) = std::fs::write(&self.log, "") {
            tracing::warn!(%err, log = %self.log.display(), "the log stays long");
        }
    }

    pub(crate) fn spawn(&self) -> std::io::Result<tokio::process::Child> {
        self.trim_log();
        if let Some(dir) = self.log.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)?;
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            // Says in its log where it crashed.
            .env("RUST_BACKTRACE", "1")
            .envs(
                nudgeling_desktop::store_package()
                    .map(|package| (STORE_DATA, package.data_dir.as_os_str())),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log));
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        crate::child::spawn(&mut command)
    }
}

/// Keeps a stage running until `shutdown`. When `lean` changes it starts again
/// with the other renderer. While `hidden` there is none. Never starts in front
/// of a game if `desktop` shows another monitor.
pub async fn look_after(
    command: StageCommand,
    desktop: Arc<dyn DesktopAdapter>,
    hub: StageHub,
    patience: Patience,
    mut lean: watch::Receiver<bool>,
    mut hidden: watch::Receiver<bool>,
    shutdown: CancellationToken,
) -> End {
    let work = async {
        tokio::time::sleep(patience.existing).await;
        let mut crashes: VecDeque<Instant> = VecDeque::new();
        loop {
            if hidden.wait_for(|hidden| !hidden).await.is_err() {
                // Nobody can show it any more.
                return End::Shutdown;
            }
            // E.g. started by hand.
            while hub.connected_stages() > 0 {
                tokio::time::sleep(LOOK_EVERY).await;
            }
            let is_lean = *lean.borrow_and_update();
            command.trim_log();
            let logged = crash::length(&command.log);
            let mut start = command
                .with_lean_graphics(is_lean)
                .away_from_games(desktop.as_ref());
            if command.at_door.swap(false, Ordering::Relaxed) {
                start.args.push("--at-door".to_owned());
            }
            let outcome = match start.spawn() {
                Ok(mut child) => {
                    tracing::info!(pid = child.id(), is_lean, "stage started");
                    tokio::select! {
                        outcome = child.wait() => outcome,
                        Ok(()) = lean.changed() => {
                            tracing::info!("stage starts again with the other renderer");
                            if let Err(err) = child.kill().await {
                                tracing::warn!(%err, "cannot end the stage");
                            }
                            // Until its connection is gone it counts as a foreign stage.
                            continue;
                        }
                        true = async { hidden.wait_for(|hidden| *hidden).await.is_ok() } => {
                            tracing::info!("the figure hides");
                            if let Err(err) = child.kill().await {
                                tracing::warn!(%err, "cannot end the stage");
                            }
                            continue;
                        }
                    }
                }
                Err(err) => Err(err),
            };
            match outcome {
                Ok(status) if status.success() => {
                    tracing::info!("stage closed");
                    return End::Closed;
                }
                Ok(status) if status.code() == Some(SESSION_OVER) => {
                    tracing::info!("the system ended the stage: logging off or shutting down");
                    return End::SessionOver;
                }
                Ok(status) => {
                    tracing::warn!(%status, log = %command.log.display(), "stage crashed");
                    let last = crash::tail_since(&command.log, logged);
                    let logs = command.log.parent().unwrap_or(Path::new("."));
                    if let Err(err) = crash::record(logs, "stage", &format!("{status}\n{last}")) {
                        tracing::warn!(%err, "the crash is not written down");
                    }
                }
                Err(err) => {
                    tracing::error!(%err, program = %command.program.display(), "cannot start the stage");
                    return End::GaveUp;
                }
            }
            crashes.push_back(Instant::now());
            while crashes
                .front()
                .is_some_and(|at| at.elapsed() > patience.within)
            {
                crashes.pop_front();
            }
            if crashes.len() >= patience.crashes {
                tracing::error!("stage crashes again and again, going on without it");
                return End::GaveUp;
            }
            let doublings = u32::try_from(crashes.len() - 1).unwrap_or(0).min(10);
            tokio::time::sleep(patience.first_wait * 2_u32.pow(doublings)).await;
        }
    };
    tokio::select! {
        () = shutdown.cancelled() => End::Shutdown,
        end = work => end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_desktop::MockDesktop;
    use nudgeling_protocol::ScreenRect;

    /// Writes a line into the log and exits with `code`.
    fn shell(name: &str, line: &str) -> StageCommand {
        let (program, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        let logs = std::env::temp_dir().join(format!("nudgeling-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&logs);
        let log = logs.join("stage.log");
        StageCommand {
            program: program.into(),
            args: vec![flag.into(), line.into()],
            log,
            at_door: Arc::default(),
        }
    }

    fn desktop() -> Arc<dyn DesktopAdapter> {
        Arc::new(MockDesktop::new())
    }

    fn quick() -> Patience {
        Patience {
            existing: Duration::ZERO,
            first_wait: Duration::from_millis(1),
            crashes: 3,
            within: Duration::from_secs(60),
        }
    }

    /// How it ended, how often it started and how many crashes were written down.
    async fn run(command: &StageCommand) -> (End, usize, usize) {
        let shutdown = CancellationToken::new();
        let lean = watch::Sender::new(false);
        let end = look_after(
            command.clone(),
            desktop(),
            StageHub::new(),
            quick(),
            lean.subscribe(),
            watch::Sender::new(false).subscribe(),
            shutdown,
        )
        .await;
        let count = |file: &Path| {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            text.lines().filter(|l| l.trim() == "start").count()
        };
        let starts = count(&command.log);
        let crashes = count(&command.log.with_file_name(crash::FILE));
        if let Some(logs) = command.log.parent() {
            let _ = std::fs::remove_dir_all(logs);
        }
        (end, starts, crashes)
    }

    #[tokio::test]
    async fn hides_and_comes_back() {
        let line = if cfg!(windows) {
            "echo start&& ping -n 60 127.0.0.1 >NUL"
        } else {
            "echo start; exec sleep 60"
        };
        let command = shell("hidden", line);
        let shutdown = CancellationToken::new();
        let hidden = watch::Sender::new(false);
        let lean = watch::Sender::new(false);
        let task = tokio::spawn(look_after(
            command.clone(),
            desktop(),
            StageHub::new(),
            quick(),
            lean.subscribe(),
            hidden.subscribe(),
            shutdown.clone(),
        ));
        let starts = || {
            let text = std::fs::read_to_string(&command.log).unwrap_or_default();
            text.matches("start").count()
        };
        let wait_for = async |wanted: usize| {
            for _ in 0..200 {
                if starts() == wanted {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("{} instead of {wanted} starts", starts());
        };
        wait_for(1).await;
        hidden.send_replace(true);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(starts(), 1, "stays away");
        hidden.send_replace(false);
        wait_for(2).await;
        shutdown.cancel();
        assert_eq!(task.await.expect("ends"), End::Shutdown);
        if let Some(logs) = command.log.parent() {
            let _ = std::fs::remove_dir_all(logs);
        }
    }

    #[tokio::test]
    async fn comes_back_after_a_crash_but_not_forever() {
        let (crashing, closed) = (
            shell("crash", "echo start&& exit 3"),
            shell("closed", "echo start&& exit 0"),
        );
        let missing = StageCommand {
            program: "no-such-program-nudgeling".into(),
            ..shell("missing", "")
        };
        let (a, b, c) = tokio::join!(run(&crashing), run(&closed), run(&missing));
        assert_eq!(a, (End::GaveUp, 3, 3));
        assert_eq!(b, (End::Closed, 1, 0));
        assert_eq!(c, (End::GaveUp, 0, 0));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn logging_off_is_no_crash() {
        let command = shell("log-off", &format!("echo start&& exit {SESSION_OVER}"));
        assert_eq!(run(&command).await, (End::SessionOver, 1, 0));
    }

    #[tokio::test]
    async fn ends_with_the_daemon() {
        let shutdown = CancellationToken::new();
        shutdown.cancel();
        let command = shell("never", "echo start");
        let lean = watch::Sender::new(false).subscribe();
        let hidden = watch::Sender::new(false).subscribe();
        let hub = StageHub::new();
        let end = look_after(
            command.clone(),
            desktop(),
            hub,
            quick(),
            lean,
            hidden,
            shutdown,
        )
        .await;
        assert_eq!(end, End::Shutdown);
        assert!(!command.log.exists());
    }

    #[test]
    fn finds_the_stage_that_belongs_to_the_program() {
        let root = std::env::temp_dir().join(format!("nudgeling-find-{}", std::process::id()));
        std::fs::create_dir_all(root.join("deps")).expect("folder");
        let find = |exe: &str| StageCommand::find(&root.join(exe), 4711, Path::new("logs"));
        assert!(find("nudgeling").is_none());
        let program = root.join(format!("nudgeling-stage{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&program, "").expect("program");
        for exe in ["nudgeling", "deps/test"] {
            let found = find(exe).expect("stage");
            assert_eq!(found.program, program);
            assert_eq!(found.args, ["--port=4711"]);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stage_gets_its_options() {
        let c = StageCommand::new("stage".into(), 4711, Path::new("logs"));
        assert_eq!(c.log, Path::new("logs").join("stage.log"));
        assert_eq!(c.with_lean_graphics(false).args, c.args);
        assert_eq!(c.with_lean_graphics(true).args, ["--port=4711", "--lean"]);
        assert_eq!(c.clone().headless().args[1], "--headless");
        let desktop = MockDesktop::new();
        assert_eq!(c.clone().away_from_games(&desktop).args, c.args);
        desktop.set_fullscreen_windows(vec![ScreenRect::new(-1920, 0, 1920, 1080)]);
        let away = c.clone().away_from_games(&desktop);
        assert_eq!(away.args[1..], ["--avoid=-1920,0,1920,1080"]);
        let c = c.with_avatars(Path::new("own"), Some("mira.glb"));
        assert_eq!(c.args[1..], ["--avatars=own", "--figure=mira.glb"]);
    }
}

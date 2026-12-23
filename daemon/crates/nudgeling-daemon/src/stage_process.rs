//! Starts the stage and brings it back after a crash.
//!
//! Closed on purpose (exit code 0) it stays closed. After too many crashes in
//! a short time it is given up; everything else goes on without a body.

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::sync::watch;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::ipc::StageHub;

/// A stage that runs already gets this long to connect before one is started.
const EXISTING: Duration = Duration::from_secs(3);
/// How often to check whether a foreign stage is still there.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// When to try again and when to give up.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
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
            first_wait: Duration::from_secs(1),
            crashes: 5,
            within: Duration::from_secs(600),
        }
    }
}

/// How to start the stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageCommand {
    /// Program.
    pub program: PathBuf,
    /// Arguments.
    pub args: Vec<String>,
    /// Gets the output; appended.
    pub log: PathBuf,
}

/// Godot for a stage that is not packaged: `GODOT`, otherwise from the `PATH`.
#[must_use]
pub fn default_godot() -> PathBuf {
    std::env::var_os("GODOT").map_or_else(|| "godot".into(), PathBuf::from)
}

/// Why nobody looks after the stage any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The daemon ends.
    Shutdown,
    /// The user closed the stage.
    Closed,
    /// It crashed too often or cannot be started.
    GaveUp,
}

impl StageCommand {
    /// Godot with the project in `dir`, connecting to `port`.
    #[must_use]
    pub fn godot(program: PathBuf, dir: &Path, port: u16, log_dir: &Path) -> Self {
        let mut args = vec!["--path".to_owned(), dir.to_string_lossy().into_owned()];
        if cfg!(target_os = "linux") {
            // Only as an X11 program it can place itself.
            args.extend(["--display-driver".to_owned(), "x11".to_owned()]);
        }
        args.extend(["--".to_owned(), format!("--port={port}")]);
        if cfg!(windows) {
            // See `stage/run.cmd`.
            args.push("--real-pixels".to_owned());
        }
        Self {
            program,
            args,
            log: log_dir.join("stage.log"),
        }
    }

    /// The stage that belongs to the program `exe`: packaged beside it
    /// (`stage/nudgeling-stage`), otherwise the project of the checkout it was
    /// built in, run by `godot`.
    #[must_use]
    pub fn find(exe: &Path, godot: PathBuf, port: u16, log_dir: &Path) -> Option<Self> {
        let folder = exe.parent()?.join("stage");
        let engine = folder.join(format!("nudgeling-stage{}", std::env::consts::EXE_SUFFIX));
        if engine.is_file() {
            return Some(Self::packaged(engine, port, log_dir));
        }
        let project = exe
            .ancestors()
            .map(|dir| dir.join("stage"))
            .find(|dir| dir.join("project.godot").is_file())?;
        Some(Self::godot(godot, &project, port, log_dir))
    }

    /// An engine that finds the project itself: the `.pck` with its name.
    fn packaged(engine: PathBuf, port: u16, log_dir: &Path) -> Self {
        let mut command = Self::godot(engine, Path::new(""), port, log_dir);
        command.args.drain(..2);
        command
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
        self.args.insert(0, "--headless".to_owned());
        self
    }

    /// Chooses Godot's leaner renderer. An engine option: before the `--`.
    #[must_use]
    fn with_lean_graphics(&self, lean: bool) -> Self {
        let mut command = self.clone();
        if let (true, Some(user)) = (lean, command.args.iter().position(|a| a == "--")) {
            let option = ["--rendering-method", "gl_compatibility"].map(str::to_owned);
            command.args.splice(user..user, option);
        }
        command
    }

    fn spawn(&self) -> std::io::Result<tokio::process::Child> {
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
            .stdin(Stdio::null())
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log));
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command
                .env("__COMPAT_LAYER", "HIGHDPIAWARE")
                .creation_flags(CREATE_NO_WINDOW);
        }
        crate::child::spawn(&mut command)
    }
}

/// Keeps a stage running until `shutdown`. When `lean` changes it starts again
/// with the other renderer.
pub async fn look_after(
    command: StageCommand,
    hub: StageHub,
    patience: Patience,
    mut lean: watch::Receiver<bool>,
    shutdown: CancellationToken,
) -> End {
    let work = async {
        tokio::time::sleep(EXISTING).await;
        let mut crashes: VecDeque<Instant> = VecDeque::new();
        loop {
            // E.g. started by hand.
            while hub.connected_stages() > 0 {
                tokio::time::sleep(LOOK_EVERY).await;
            }
            let is_lean = *lean.borrow_and_update();
            let outcome = match command.with_lean_graphics(is_lean).spawn() {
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
                    }
                }
                Err(err) => Err(err),
            };
            match outcome {
                Ok(status) if status.success() => {
                    tracing::info!("stage closed");
                    return End::Closed;
                }
                Ok(status) => {
                    tracing::warn!(%status, log = %command.log.display(), "stage crashed");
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

    /// Writes a line into the log and exits with `code`.
    fn shell(name: &str, line: &str) -> StageCommand {
        let (program, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        let log = std::env::temp_dir().join(format!("nudgeling-{name}-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&log);
        StageCommand {
            program: program.into(),
            args: vec![flag.into(), line.into()],
            log,
        }
    }

    fn quick() -> Patience {
        Patience {
            first_wait: Duration::from_millis(1),
            crashes: 3,
            within: Duration::from_secs(60),
        }
    }

    async fn run(command: &StageCommand) -> (End, usize) {
        let shutdown = CancellationToken::new();
        let lean = watch::Sender::new(false);
        let end = look_after(
            command.clone(),
            StageHub::new(),
            quick(),
            lean.subscribe(),
            shutdown,
        )
        .await;
        let starts = std::fs::read_to_string(&command.log)
            .unwrap_or_default()
            .matches("start")
            .count();
        let _ = std::fs::remove_file(&command.log);
        (end, starts)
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
        assert_eq!(a, (End::GaveUp, 3));
        assert_eq!(b, (End::Closed, 1));
        assert_eq!(c, (End::GaveUp, 0));
    }

    #[tokio::test]
    async fn ends_with_the_daemon() {
        let shutdown = CancellationToken::new();
        shutdown.cancel();
        let command = shell("never", "echo start");
        let lean = watch::Sender::new(false).subscribe();
        let end = look_after(command.clone(), StageHub::new(), quick(), lean, shutdown).await;
        assert_eq!(end, End::Shutdown);
        assert!(!command.log.exists());
    }

    #[test]
    fn finds_the_stage_that_belongs_to_the_program() {
        let root = std::env::temp_dir().join(format!("nudgeling-find-{}", std::process::id()));
        let find = |exe: &str| {
            StageCommand::find(&root.join(exe), "godot".into(), 4711, Path::new("logs"))
        };
        std::fs::create_dir_all(root.join("app/stage")).expect("folder");
        std::fs::create_dir_all(root.join("repo/stage")).expect("folder");
        assert_eq!(find("app/nudgeling"), None);

        let engine = format!("app/stage/nudgeling-stage{}", std::env::consts::EXE_SUFFIX);
        std::fs::write(root.join(&engine), "").expect("engine");
        let packaged = find("app/nudgeling").expect("packaged");
        assert_eq!(packaged.program, root.join(engine));
        assert!(!packaged.args.contains(&"--path".to_owned()));
        assert!(packaged.args.contains(&"--port=4711".to_owned()));

        std::fs::write(root.join("repo/stage/project.godot"), "").expect("project");
        let checkout = find("repo/daemon/target/debug/nudgeling").expect("checkout");
        assert_eq!(checkout.program, Path::new("godot"));
        assert_eq!(Path::new(&checkout.args[1]), root.join("repo/stage"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn godot_gets_project_and_port() {
        let c = StageCommand::godot("godot".into(), Path::new("stage"), 4711, Path::new("logs"));
        assert_eq!(c.args[..2], ["--path", "stage"]);
        let user = c.args.iter().position(|a| a == "--").expect("separator");
        assert_eq!(c.args[user + 1], "--port=4711");
        assert_eq!(c.log, Path::new("logs").join("stage.log"));
        assert_eq!(c.with_lean_graphics(false), c);
        let lean = c.with_lean_graphics(true).args;
        let user = lean.iter().position(|a| a == "--").expect("separator");
        assert_eq!(
            lean[user - 2..user],
            ["--rendering-method", "gl_compatibility"]
        );
        assert_eq!(c.clone().headless().args[0], "--headless");
        let plain = c.args.len();
        let c = c.with_avatars(Path::new("own"), Some("mira.vrm"));
        assert_eq!(c.args[plain..], ["--avatars=own", "--figure=mira.vrm"]);
    }
}

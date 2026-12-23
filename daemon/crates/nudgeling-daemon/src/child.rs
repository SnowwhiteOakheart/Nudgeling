//! Helper programs that end with the daemon, also if it crashes or is killed.
//!
//! Otherwise model servers would keep gigabytes of VRAM and a stage would
//! stand there without a mind, next to the one the next daemon starts.

use tokio::process::{Child, Command};

/// Starts `command`; the child ends with this process or when it is dropped.
/// Call it from the runtime's own threads: on Linux the child is tied to the
/// thread that starts it.
///
/// # Errors
/// The program cannot be started.
pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    command.kill_on_drop(true);
    #[cfg(target_os = "linux")]
    nudgeling_desktop::linux::end_with_this_process(command.as_std_mut());
    let child = command.spawn()?;
    #[cfg(windows)]
    if let Some(id) = child.id() {
        if let Err(err) = nudgeling_desktop::windows::end_with_this_process(id) {
            tracing::warn!(id, %err, "this program would outlive a killed daemon");
        }
    }
    Ok(child)
}

/// Kills a process that has a child of its own and looks whether that one is
/// gone too. The process is this test binary again.
#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use std::io::BufRead as _;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    const ROLE: &str = "NUDGELING_TEST_CHILD";

    fn sleeper() -> Command {
        let mut command = if cfg!(windows) {
            let mut c = Command::new("ping");
            c.args(["-n", "60", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("60");
            c
        };
        command.stdout(Stdio::null()).stdin(Stdio::null());
        command
    }

    fn is_alive(id: u32) -> bool {
        if cfg!(windows) {
            let out = std::process::Command::new("tasklist")
                .args(["/NH", "/FI", &format!("PID eq {id}")])
                .output()
                .expect("tasklist");
            String::from_utf8_lossy(&out.stdout).contains(&format!(" {id} "))
        } else {
            // A zombie waits for its new parent and holds nothing any more.
            std::fs::read_to_string(format!("/proc/{id}/stat"))
                .is_ok_and(|stat| !stat.contains(") Z "))
        }
    }

    #[test]
    fn helpers_end_with_a_killed_daemon() {
        if std::env::var_os(ROLE).is_some() {
            let runtime = tokio::runtime::Runtime::new().expect("runtime");
            runtime.block_on(async {
                let child = spawn(&mut sleeper()).expect("sleeper");
                println!("\nchild={}", child.id().expect("id"));
                tokio::time::sleep(Duration::from_secs(60)).await;
            });
            return;
        }
        let mut daemon = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args(["--exact", "child::tests::helpers_end_with_a_killed_daemon"])
            .arg("--nocapture")
            .env(ROLE, "1")
            .stdout(Stdio::piped())
            .spawn()
            .expect("daemon");
        let output = std::io::BufReader::new(daemon.stdout.take().expect("stdout"));
        let id: u32 = output
            .lines()
            .find_map(|line| line.ok()?.strip_prefix("child=")?.parse().ok())
            .expect("id of the child");
        assert!(is_alive(id));
        daemon.kill().expect("kill");
        daemon.wait().expect("wait");
        let started = Instant::now();
        while is_alive(id) {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "{id} is still there"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

//! `crash.log`: what a program could still say when it crashed.
//!
//! The daemon writes its own panics, and for a stage that ended with an error
//! the exit code and the last lines of its log. The file stays on this
//! computer. A panic message can have a piece of the text in it that was worked
//! on, so whoever passes it on should read it first; it says so itself.

use std::backtrace::Backtrace;
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use jiff::ZonedDateTime;

/// File name in the folder of the logs.
pub const FILE: &str = "crash.log";
/// A larger file starts afresh; the old one is kept beside it.
const LIMIT: u64 = 1024 * 1024;
/// This much of the end of a log goes into an entry.
const TAIL: u64 = 8 * 1024;
const HEAD: &str = "Nudgeling: crashes. This file stays on your computer. Before you pass it on, \
                    read it: it can contain bits of text.\nNudgeling: Abstürze. Diese Datei bleibt \
                    auf deinem Computer. Lies sie, bevor du sie weitergibst: Sie kann \
                    Textstücke enthalten.\n";

/// Adds an entry to the file in `logs`.
///
/// # Errors
/// The file cannot be written.
pub fn record(logs: &Path, who: &str, what: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(logs)?;
    let path = logs.join(FILE);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
        std::fs::rename(&path, path.with_extension("old.log"))?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    let head = if file.metadata()?.len() == 0 {
        HEAD
    } else {
        ""
    };
    let time = ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S");
    // In one go, so that entries of two threads do not mix.
    let entry = format!(
        "{head}\n=== {time}  {who} {}  {} {}\n{}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        what.trim_end()
    );
    file.write_all(entry.as_bytes())
}

/// From now on every panic of this process is written down, also of a task or
/// thread that ends without anybody noticing.
pub fn watch_panics(logs: PathBuf, who: &'static str) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let trace = Backtrace::force_capture().to_string();
        // Without the symbols, which are not shipped, there are no names in it.
        let trace = if trace.contains("nudgeling") {
            trace
        } else {
            String::new()
        };
        let name = thread.name().unwrap_or("without a name");
        // Not to the log: whoever panicked may hold its lock.
        let _ = record(&logs, who, &format!("thread '{name}': {info}\n{trace}"));
        before(info);
    }));
}

/// Length of a log, to be given to [`tail_since`] later.
#[must_use]
pub fn length(log: &Path) -> u64 {
    std::fs::metadata(log).map_or(0, |m| m.len())
}

/// The end of what was added to `log` since it had the length `from`.
#[must_use]
pub fn tail_since(log: &Path, from: u64) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(log)?;
        let end = file.metadata()?.len();
        file.seek(SeekFrom::Start(from.max(end.saturating_sub(TAIL)).min(end)))?;
        let mut bytes = Vec::new();
        file.take(TAIL).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    String::from_utf8_lossy(&read().unwrap_or_default()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nudgeling-crashlog-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn entries_add_up_until_the_file_is_too_large() {
        let logs = folder("crash");
        record(&logs, "stage", "one").expect("written");
        record(&logs, "stage", "two").expect("written");
        let read = || std::fs::read_to_string(logs.join(FILE)).expect("file");
        let text = read();
        assert!(text.starts_with(HEAD) && text.matches("===").count() == 2);
        assert!(text.contains("one") && text.contains("two"));
        std::fs::write(logs.join(FILE), vec![b'x'; 2 * 1024 * 1024]).expect("write");
        record(&logs, "stage", "three").expect("written");
        assert!(read().contains("three") && read().len() < 1000);
        assert!(logs.join("crash.old.log").is_file());
        std::fs::remove_dir_all(&logs).expect("tidy");
    }

    #[test]
    fn takes_only_the_new_end_of_a_log() {
        let logs = folder("tail");
        std::fs::create_dir_all(&logs).expect("folder");
        let log = logs.join("stage.log");
        assert_eq!(tail_since(&log, length(&log)), "", "no log at all");
        std::fs::write(&log, "of yesterday\n").expect("write");
        let from = length(&log);
        assert_eq!(tail_since(&log, from), "");
        std::fs::write(&log, "of yesterday\nof today\n").expect("write");
        assert_eq!(tail_since(&log, from), "of today\n");
        std::fs::write(&log, "ä".repeat(10_000)).expect("write");
        assert!(tail_since(&log, 0).len() <= 8200);
        std::fs::remove_dir_all(&logs).expect("tidy");
    }

    /// In a process of its own: the hook is there for all threads.
    #[test]
    fn a_panic_in_a_thread_is_written_down() {
        const ROLE: &str = "NUDGELING_TEST_PANIC";
        if let Some(logs) = std::env::var_os(ROLE) {
            watch_panics(logs.into(), "daemon");
            let thread = std::thread::Builder::new().name("audio".into());
            let _ = thread.spawn(|| panic!("no more air")).map(|t| t.join());
            return;
        }
        let logs = folder("panic");
        let done = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                "crash::tests::a_panic_in_a_thread_is_written_down",
            ])
            .env(ROLE, &logs)
            .output()
            .expect("runs");
        assert!(done.status.success());
        let text = std::fs::read_to_string(logs.join(FILE)).expect("file");
        assert!(text.contains("thread 'audio'") && text.contains("no more air"));
        assert!(text.contains("crash.rs"), "where it happened: {text}");
        std::fs::remove_dir_all(&logs).expect("tidy");
    }
}

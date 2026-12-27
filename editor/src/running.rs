//! Ob Nudgeling läuft: es hält seinen Anschluss, und die Datei seines
//! Programms steht in der Liste der Prozesse.

use std::net::{Ipv4Addr, TcpListener};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nudgeling_protocol::DEFAULT_IPC_PORT;

const PROGRAMS: [&str; 2] = ["\"nudgeling.exe\"", "\"nudgeling-daemon.exe\""];

fn is_listed() -> bool {
    let mut list = Command::new("tasklist");
    list.args(["/FO", "CSV", "/NH"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const NO_WINDOW: u32 = 0x0800_0000;
        list.creation_flags(NO_WINDOW);
    }
    // Ohne Liste lieber einmal zu viel warten als etwas überschreiben.
    list.output().map_or(true, |out| {
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        PROGRAMS.iter().any(|name| text.contains(name))
    })
}

pub fn is_running() -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, DEFAULT_IPC_PORT)).is_err() || is_listed()
}

/// Sieht im Hintergrund jede Sekunde nach.
pub fn watch(changed: impl Fn() + Send + 'static) -> Arc<AtomicBool> {
    let running = Arc::new(AtomicBool::new(is_running()));
    let shared = Arc::clone(&running);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let now = is_running();
            if shared.swap(now, Ordering::Relaxed) != now {
                changed();
            }
        }
    });
    running
}

//! The KWin adapter against a private D-Bus daemon on which the test plays
//! KWin. The script itself needs a real KWin and is not run here. Skipped
//! where `dbus-daemon` is not installed.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use nudgeling_desktop::linux::KWinDesktop;
use nudgeling_desktop::{BackendKind, DesktopAdapter, DesktopError};
use nudgeling_protocol::{ScreenPoint, ScreenRect};
use serde_json::{Value, json};
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;

struct Bus(Child, String);

impl Bus {
    fn start() -> Option<Self> {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut address = String::new();
        BufReader::new(child.stdout.take()?)
            .read_line(&mut address)
            .ok()?;
        Some(Self(child, address.trim().to_owned()))
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

type Log = Arc<Mutex<Vec<String>>>;

struct Scripting(Log);

#[zbus::interface(name = "org.kde.kwin.Scripting")]
impl Scripting {
    #[zbus(name = "loadScript")]
    fn load_script(&self, file: String, plugin: String) -> i32 {
        let script = std::fs::read_to_string(file).unwrap_or_default();
        self.0.lock().expect("lock").extend([script, plugin]);
        3
    }

    #[zbus(name = "unloadScript")]
    fn unload_script(&self, plugin: String) -> bool {
        self.0
            .lock()
            .expect("lock")
            .push(format!("unload {plugin}"));
        true
    }
}

struct Script(Log);

#[zbus::interface(name = "org.kde.kwin.Script")]
impl Script {
    #[zbus(name = "run")]
    fn run(&self) {
        self.0.lock().expect("lock").push("run".into());
    }
}

/// Calls the adapter's object as the script would.
fn tell(from: &Connection, method: &str, data: &Value) {
    from.call_method(
        Some(service().as_str()),
        "/Bridge",
        Some("org.nudgeling.Bridge"),
        method,
        &data.to_string(),
    )
    .expect("tell");
}

fn orders(from: &Connection) -> String {
    from.call_method(
        Some(service().as_str()),
        "/Bridge",
        Some("org.nudgeling.Bridge"),
        "Orders",
        &(),
    )
    .expect("orders")
    .body()
    .deserialize()
    .expect("text")
}

fn service() -> String {
    format!("org.nudgeling.Bridge.p{}", std::process::id())
}

fn window(id: &str, pid: u32, x: f64, fixed: bool, active: bool) -> Value {
    json!({
        "id": id, "title": format!("Window {id}"), "app": "kate", "pid": pid,
        "x": x, "y": 40, "width": 300, "height": 200.5,
        "fixed": fixed, "fullscreen": fixed, "active": active
    })
}

#[test]
fn talks_to_kwin() {
    let Some(bus) = Bus::start() else {
        eprintln!("skipped: dbus-daemon is not installed");
        return;
    };
    let dir = std::env::temp_dir().join(format!("nudgeling-kwin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    assert!(
        KWinDesktop::connect_to(&bus.1, &dir).is_err(),
        "no KWin there"
    );

    let log = Log::default();
    let kwin = Builder::address(bus.1.as_str())
        .and_then(|b| b.name("org.kde.KWin"))
        .and_then(|b| b.serve_at("/Scripting", Scripting(log.clone())))
        .and_then(|b| b.serve_at("/Scripting/Script3", Script(log.clone())))
        .and_then(Builder::build)
        .expect("fake KWin");
    let desk = KWinDesktop::connect_to(&bus.1, &dir).expect("connect");
    assert_eq!(desk.backend(), BackendKind::KWin);
    {
        let log = log.lock().expect("lock");
        assert!(log[0].contains(&service()) && !log[0].contains("%SERVICE%"));
        assert_eq!(log[2], "run");
    }
    assert_eq!(
        std::fs::read_dir(&dir).expect("dir").count(),
        0,
        "script file is gone"
    );
    assert!(desk.get_visible_windows().is_err(), "nothing reported yet");

    let report = json!({"scale": 1.5, "windows": [
        window("{a}", 99, 0.0, false, false),
        window("{b}", 10, 100.0, false, true),
        window("{c}", 11, 0.0, true, false),
    ]});
    // Somebody else on the bus cannot make up windows or fetch orders.
    let stranger = Builder::address(bus.1.as_str())
        .and_then(Builder::build)
        .expect("stranger");
    tell(&stranger, "Windows", &report);
    assert!(desk.get_visible_windows().is_err());
    assert_eq!(orders(&stranger), "");

    tell(&kwin, "Windows", &report);
    tell(&kwin, "Cursor", &json!([10, 20.5]));
    desk.exclude_process(99);
    let windows = desk.get_visible_windows().expect("windows");
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].title, "Window {b}");
    assert_eq!(windows[0].rect, ScreenRect::new(150, 60, 450, 301));
    assert!(windows[0].is_foreground);
    assert_eq!(
        desk.get_cursor_position().expect("cursor"),
        ScreenPoint::new(15, 31)
    );
    assert!(!desk.is_fullscreen_active().expect("fullscreen"));
    assert_eq!(
        desk.fullscreen_windows().expect("fullscreen"),
        [windows[1].rect],
        "without the keyboard too"
    );

    // Only the latest wish counts, in KWin's logical pixels.
    desk.set_window_position(windows[0].id, ScreenPoint::new(200, 60))
        .expect("move");
    desk.set_window_position(windows[0].id, ScreenPoint::new(300, 60))
        .expect("move");
    assert_eq!(desk.window_info(windows[0].id).expect("info").rect.x, 300);
    assert!(matches!(
        desk.set_window_position(windows[1].id, ScreenPoint::new(0, 0)),
        Err(DesktopError::WindowStateRefused { .. })
    ));
    desk.hide_overlay_from_taskbar(99).expect("hide");
    let todo: Value = serde_json::from_str(&orders(&kwin)).expect("json");
    assert_eq!(
        todo,
        json!({"moves": [{"id": "{b}", "x": 200.0, "y": 40.0}], "lively": true, "hidden": [99]})
    );
    let todo: Value = serde_json::from_str(&orders(&kwin)).expect("json");
    assert_eq!(todo["moves"], json!([]), "fetched once");

    drop(desk);
    assert!(
        log.lock()
            .expect("lock")
            .last()
            .expect("entry")
            .starts_with("unload nudgeling_")
    );
    std::fs::remove_dir_all(&dir).expect("clean up");
}

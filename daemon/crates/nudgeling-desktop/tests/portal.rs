//! The screenshot portal client against a private D-Bus daemon on which the
//! test plays the portal. The real portals and their windows are not run here.
//! Skipped where `dbus-daemon` is not installed.
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nudgeling_desktop::DesktopError;
use nudgeling_desktop::linux::Portal;
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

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

/// How the played user answers.
#[derive(Clone)]
enum Answer {
    Picture(String),
    No,
    Silence,
}

struct Desktop {
    answer: Answer,
    asked: Arc<Mutex<Vec<bool>>>,
}

#[zbus::interface(name = "org.freedesktop.portal.Screenshot")]
impl Desktop {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }

    async fn screenshot(
        &self,
        _parent: &str,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let text = |key: &str| {
            options
                .get(key)
                .and_then(|v| <&str>::try_from(v).ok())
                .map(str::to_owned)
        };
        let interactive = options
            .get("interactive")
            .and_then(|v| bool::try_from(v).ok());
        self.asked
            .lock()
            .expect("lock")
            .push(interactive == Some(true));
        let sender = header.sender().expect("sender").as_str().to_owned();
        let name = sender.trim_start_matches(':').replace('.', "_");
        let token = text("handle_token").expect("token");
        let path = format!("/org/freedesktop/portal/desktop/request/{name}/{token}");
        let (code, results) = match &self.answer {
            Answer::Picture(uri) => (0u32, HashMap::from([("uri", Value::from(uri.clone()))])),
            Answer::No => (1, HashMap::new()),
            Answer::Silence => return Ok(path.try_into().expect("path")),
        };
        bus.emit_signal(
            Some(sender.as_str()),
            path.as_str(),
            "org.freedesktop.portal.Request",
            "Response",
            &(code, results),
        )
        .await?;
        Ok(path.try_into().expect("path"))
    }
}

fn portal(bus: &Bus, answer: Answer) -> (Connection, Arc<Mutex<Vec<bool>>>) {
    let asked = Arc::default();
    let desktop = Desktop {
        answer,
        asked: Arc::clone(&asked),
    };
    let served = Builder::address(bus.1.as_str())
        .and_then(|b| b.name("org.freedesktop.portal.Desktop"))
        .and_then(|b| b.serve_at("/org/freedesktop/portal/desktop", desktop))
        .and_then(Builder::build)
        .expect("the played portal");
    (served, asked)
}

fn client(bus: &Bus) -> Portal {
    Portal::at(&bus.1, Duration::from_secs(2))
}

fn picture_file(name: &str) -> PathBuf {
    let file =
        std::env::temp_dir().join(format!("nudgeling shot {} {name}.png", std::process::id()));
    image::RgbImage::from_pixel(3, 2, image::Rgb([10, 20, 30]))
        .save(&file)
        .expect("writes");
    file
}

#[test]
fn takes_the_allowed_picture_and_removes_the_file() {
    let Some(bus) = Bus::start() else { return };
    let file = picture_file("yes");
    let uri = format!("file://{}", file.display()).replace(' ', "%20");
    let (_served, asked) = portal(&bus, Answer::Picture(uri));
    assert!(client(&bus).is_there());
    assert!(
        asked.lock().expect("lock").is_empty(),
        "looking asks nothing"
    );
    let picture = client(&bus).screenshot().expect("picture");
    assert_eq!((picture.width, picture.height), (3, 2));
    assert_eq!(picture.rgb[..3], [10, 20, 30]);
    assert_eq!(*asked.lock().expect("lock"), [true]);
    assert!(!file.exists());
}

#[test]
fn a_no_and_silence_are_errors() {
    let Some(bus) = Bus::start() else { return };
    let (served, _) = portal(&bus, Answer::No);
    assert!(matches!(
        client(&bus).screenshot(),
        Err(DesktopError::Os { code: 1, .. })
    ));
    drop(served);
    let Some(bus) = Bus::start() else { return };
    let (_served, _) = portal(&bus, Answer::Silence);
    assert!(matches!(
        client(&bus).screenshot(),
        Err(DesktopError::Os { code: 0, .. })
    ));
}

#[test]
fn a_bus_without_portal_is_told() {
    let Some(bus) = Bus::start() else { return };
    assert!(!client(&bus).is_there());
    assert!(matches!(
        client(&bus).screenshot(),
        Err(DesktopError::Ipc(_))
    ));
    assert!(!Portal::at("unix:path=/nonexistent", Duration::from_secs(1)).is_there());
}

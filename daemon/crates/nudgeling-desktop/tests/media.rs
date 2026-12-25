//! What plays, asked on a private D-Bus daemon on which the test is the
//! players. Skipped where `dbus-daemon` is not installed.
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

use nudgeling_desktop::Playing;
use nudgeling_desktop::linux::playing_at;
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::zvariant::{OwnedValue, Value};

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

    fn player(&self, name: &str, status: &'static str, title: &'static str) -> Connection {
        Builder::address(self.1.as_str())
            .and_then(|b| b.name(format!("org.mpris.MediaPlayer2.{name}")))
            .and_then(|b| b.serve_at("/org/mpris/MediaPlayer2", Player { status, title }))
            .and_then(Builder::build)
            .expect("a player")
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Player {
    status: &'static str,
    title: &'static str,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.status.to_owned()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let own = |value: Value<'_>| value.try_to_owned().expect("no file in it");
        [
            ("xesam:title", own(Value::from(self.title))),
            ("xesam:artist", own(Value::from(vec!["Ada", "Bo"]))),
            ("mpris:length", own(Value::from(5_i64))),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
    }
}

#[test]
fn finds_the_player_that_plays() {
    let Some(bus) = Bus::start() else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    assert_eq!(playing_at(&bus.1).expect("bus"), None);
    let _paused = bus.player("vlc", "Paused", "Film");
    let _untitled = bus.player("mpv", "Playing", " ");
    assert_eq!(playing_at(&bus.1).expect("bus"), None);
    let _plays = bus.player("firefox.instance_1", "Playing", "Regen");
    assert_eq!(
        playing_at(&bus.1).expect("bus"),
        Some(Playing {
            title: "Regen".into(),
            artist: "Ada, Bo".into(),
            album: String::new(),
            app_id: "firefox.instance_1".into(),
            is_video: false,
        })
    );
}

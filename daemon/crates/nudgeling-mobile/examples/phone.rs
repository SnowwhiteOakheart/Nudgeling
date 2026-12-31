//! A phone without a phone, for the connection with the computer:
//! `cargo run --release -p nudgeling-mobile --example phone -- <figure.vrm> <folder> <address> [code]`
//!
//! The folder keeps what the app would keep. With a code it pairs first. Then
//! the figure comes over, is talked to, eats and goes home. Every step has to
//! work, otherwise the example fails.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use nudgeling_mobile::{Resident, Room};
use nudgeling_protocol::UiLanguage;
use serde_json::Value;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    let mut args = std::env::args().skip(1);
    let figure = PathBuf::from(args.next().context("which figure?")?);
    let folder = PathBuf::from(args.next().context("which folder?")?);
    let address = args.next().context("which address?")?;
    let bytes = std::fs::read(&figure)?;
    let file = figure.file_name().unwrap_or_default().to_string_lossy();
    let saved = std::fs::read_to_string(folder.join("companion.json")).ok();
    let resident = Resident {
        figure: &bytes,
        file: &file,
        saved: saved.as_deref(),
        language: UiLanguage::De,
    };
    let mut room = Room::with_home(resident, (1080, 2400), false, &folder, "Test phone")?;
    if let Some(code) = args.next() {
        room.home("pair", &format!("{code}\n{address}"));
    } else {
        room.connect();
    }
    let until = |room: &mut Room, what: &str, is_so: &dyn Fn(&Value) -> bool| {
        let end = Instant::now() + Duration::from_secs(40);
        loop {
            // Twice as fast as in reality.
            room.update(Duration::from_millis(16));
            std::thread::sleep(Duration::from_millis(8));
            let news: Value = serde_json::from_str(&room.news())?;
            if is_so(&news) {
                println!("{what}: {}", news["bond"]);
                return anyhow::Ok(());
            }
            anyhow::ensure!(Instant::now() < end, "not {what}: {news}");
        }
    };
    let picture = |room: &Room, name: &str| -> anyhow::Result<()> {
        Ok(room.picture()?.save(&folder.join(format!("{name}.png")))?)
    };

    until(&mut room, "connected", &|n| {
        n["home"]["is_connected"] == true
    })?;
    until(&mut room, "empty", &|n| {
        n["is_away"] == true && n["home"]["can_come"] == true
    })?;
    picture(&room, "empty")?;
    anyhow::ensure!(room.home("come", ""), "it cannot come");
    until(&mut room, "here", &|n| n["is_away"] == false)?;
    for _ in 0..60 {
        room.update(Duration::from_millis(16));
    }
    picture(&room, "door")?;
    for _ in 0..500 {
        room.update(Duration::from_millis(16));
    }
    anyhow::ensure!(room.home("say", "Wie geht es dir?"), "nobody listens");
    until(&mut room, "answered", &|n| {
        let lines = n["home"]["lines"].as_array();
        lines.is_some_and(|lines| lines.iter().any(|line| line["is_user"] == false))
    })?;
    picture(&room, "talk")?;
    room.act("cake");
    for _ in 0..900 {
        room.update(Duration::from_millis(16));
    }
    println!("{}", room.news());
    anyhow::ensure!(room.home("go", ""), "it cannot go");
    until(&mut room, "gone", &|n| {
        n["is_away"] == true && n["home"]["place"] == "home"
    })?;
    if let Some(saved) = room.take_saved() {
        std::fs::write(folder.join("companion.json"), saved)?;
    }
    // The word has to get out.
    std::thread::sleep(Duration::from_millis(500));
    Ok(())
}

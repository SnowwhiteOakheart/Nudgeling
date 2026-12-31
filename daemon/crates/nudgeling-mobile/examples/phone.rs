//! A phone without a phone, for the connection with the computer:
//! `cargo run --release -p nudgeling-mobile --example phone -- <figure.vrm> <folder> <address> [code] [question.wav]`
//!
//! The folder keeps what the app would keep. With a code it pairs first. Then
//! the figure comes over, is talked to, eats and goes home. Every step has to
//! work, otherwise the example fails.
//!
//! With a question (the code may be `-` then) it is also asked aloud, once the
//! computer has its voice, and what a loudspeaker would play is in `voice.wav`.
//! The figure stays then, so that the computer does not speak itself.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use nudgeling_mobile::{Resident, Room, Sound};
use nudgeling_protocol::UiLanguage;
use nudgeling_voice::wav;
use serde_json::Value;

const RATE: u32 = 24_000;

/// As a loudspeaker does it: 20 ms after 20 ms.
fn plays(sound: &Sound, stops: &Receiver<()>) -> Vec<f32> {
    let mut heard = Vec::new();
    let mut out = [0; RATE as usize / 50];
    let begun = Instant::now();
    for step in 1.. {
        if stops.try_recv().is_ok() {
            break;
        }
        if sound.fill(&mut out, RATE, Duration::from_millis(20)) {
            heard.extend(out.iter().map(|s| f32::from(*s) / 32_768.0));
        }
        let next = begun + Duration::from_millis(20) * step;
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    heard
}

/// As a microphone hears it, with silence before and after.
fn asks(sound: &Sound, question: &wav::Pcm) {
    let rate = 16_000;
    let samples = wav::resample(&question.samples, question.sample_rate, rate);
    let silence = vec![0.0; rate as usize];
    for chunk in [&silence, &samples, &silence, &silence]
        .into_iter()
        .flat_map(|part| part.chunks(320))
    {
        #[allow(clippy::cast_possible_truncation)] // in range
        let chunk = Vec::from_iter(chunk.iter().map(|s| (s * 32_000.0) as i16));
        sound.hears(&chunk);
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Lets time pass until it is so.
fn until(room: &mut Room, what: &str, is_so: &dyn Fn(&Value) -> bool) -> anyhow::Result<()> {
    let end = Instant::now() + Duration::from_secs(40);
    loop {
        // Twice as fast as in reality.
        room.update(Duration::from_millis(16));
        std::thread::sleep(Duration::from_millis(8));
        let news: Value = serde_json::from_str(&room.news())?;
        if is_so(&news) {
            println!("{what}: {}", news["bond"]);
            return Ok(());
        }
        anyhow::ensure!(Instant::now() < end, "not {what}: {news}");
    }
}

fn picture(room: &Room, folder: &Path, name: &str) -> anyhow::Result<()> {
    Ok(room.picture()?.save(&folder.join(format!("{name}.png")))?)
}

/// The figure comes over from the computer.
fn comes(room: &mut Room, folder: &Path) -> anyhow::Result<()> {
    until(room, "empty", &|n| {
        n["is_away"] == true && n["home"]["can_come"] == true
    })?;
    picture(room, folder, "empty")?;
    anyhow::ensure!(room.home("come", ""), "it cannot come");
    until(room, "here", &|n| n["is_away"] == false)?;
    for _ in 0..60 {
        room.update(Duration::from_millis(16));
    }
    picture(room, folder, "door")
}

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
    let code = args.next().filter(|code| code != "-");
    let question = args.next();
    if let Some(code) = code {
        room.home("pair", &format!("{code}\n{address}"));
    } else {
        room.connect();
    }
    until(&mut room, "connected", &|n| {
        n["home"]["is_connected"] == true
    })?;
    // The last time it may have stayed.
    let news: Value = serde_json::from_str(&room.news())?;
    let is_here = news["home"]["place"] == "here";
    if !is_here {
        comes(&mut room, &folder)?;
    }
    for _ in 0..500 {
        room.update(Duration::from_millis(16));
    }
    anyhow::ensure!(room.home("say", "Wie geht es dir?"), "nobody listens");
    until(&mut room, "answered", &|n| {
        let lines = n["home"]["lines"].as_array();
        lines.is_some_and(|lines| lines.iter().any(|line| line["is_user"] == false))
    })?;
    picture(&room, &folder, "talk")?;
    if let Some(question) = question {
        let sound = room.sound().context("no sound")?;
        until(&mut room, "able to listen", &|n| {
            n["home"]["can_listen"] == true
        })?;
        let (stop, stops) = std::sync::mpsc::channel();
        let its_sound = Arc::clone(&sound);
        let loudspeaker = std::thread::spawn(move || plays(&its_sound, &stops));
        anyhow::ensure!(room.home("microphone", "echo"), "no microphone");
        let its_sound = Arc::clone(&sound);
        let question = wav::decode(&std::fs::read(question)?)?;
        let lines = |n: &Value| n["home"]["lines"].as_array().map_or(0, Vec::len);
        let before = lines(&serde_json::from_str(&room.news())?);
        let microphone = std::thread::spawn(move || asks(&its_sound, &question));
        until(&mut room, "heard and answered", &|n| lines(n) >= before + 2)?;
        until(&mut room, "speaking", &|n| n["home"]["speaks"] == true)?;
        until(&mut room, "quiet", &|n| n["home"]["speaks"] == false)?;
        room.home("microphone", "off");
        let _ = stop.send(());
        let _ = microphone.join();
        let heard = loudspeaker.join().unwrap_or_default();
        std::fs::write(folder.join("voice.wav"), wav::encode_pcm16(&heard, RATE))?;
        println!("{}", room.news());
        return Ok(());
    }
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

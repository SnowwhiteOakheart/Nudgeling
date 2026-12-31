//! What the phone shows, as pictures and without a phone:
//! `cargo run --release -p nudgeling-mobile --example room -- <figure.vrm> <folder>`

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context as _;
use nudgeling_mobile::{Care, Resident, Room, View};
use nudgeling_protocol::{DaemonToStage, Food, UiLanguage};
use serde_json::json;

fn main() -> anyhow::Result<()> {
    // What the graphics card complains about.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .init();
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let figure = args.next().context("which figure?")?;
    let folder = args.next().context("which folder?")?;
    let bytes = std::fs::read(&figure)?;
    let file = figure.file_name().unwrap_or_default().to_string_lossy();
    let open = || {
        let resident = Resident {
            figure: &bytes,
            file: &file,
            saved: None,
            language: UiLanguage::De,
        };
        let mut room = Room::new(resident, (1080, 2400), false)?;
        go_on(&mut room, 1.0);
        anyhow::Ok(room)
    };
    let save = |room: &Room, name: &str| -> anyhow::Result<()> {
        Ok(room.picture()?.save(&folder.join(format!("{name}.png")))?)
    };
    let tell = |room: &mut Room, message: serde_json::Value| -> anyhow::Result<()> {
        room.tell(serde_json::from_value::<DaemonToStage>(message)?);
        Ok(())
    };

    let mut room = open()?;
    save(&room, "room")?;
    room.play("wave");
    let text = "Hallo! Schön, dass du da bist. Ich hab schon auf dich gewartet!";
    tell(
        &mut room,
        json!({"type": "show_bubble", "text": text, "duration_ms": 9000}),
    )?;
    go_on(&mut room, 1.0);
    save(&room, "wave")?;
    room.set_view(View::Pod {
        flips_x: false,
        flips_y: true,
    });
    save(&room, "pod")?;

    let mut room = open()?;
    room.give(Food::Onigiri);
    go_on(&mut room, 0.6);
    save(&room, "food")?;

    for activity in ["read", "tea", "television"] {
        let mut room = open()?;
        let show = (activity == "television").then(|| json!({"film": "space"}));
        let start = json!({"type": "start_activity", "activity": activity, "show": show});
        tell(&mut room, start)?;
        go_on(&mut room, 9.0);
        save(&room, activity)?;
    }

    let mut room = open()?;
    let at = json!({"x": 450, "y": 840});
    tell(
        &mut room,
        json!({"type": "lie_on_floor", "at": at, "pose": "belly"}),
    )?;
    go_on(&mut room, 7.0);
    save(&room, "floor")?;

    let mut room = open()?;
    room.care(Care::Bed);
    for part in 1..=4 {
        go_on(&mut room, 5.0);
        save(&room, &format!("bed{part}"))?;
    }
    Ok(())
}

fn go_on(room: &mut Room, seconds: f32) {
    let step = Duration::from_millis(16);
    let mut left = Duration::from_secs_f32(seconds);
    while !left.is_zero() {
        room.update(step);
        left = left.saturating_sub(step);
    }
}

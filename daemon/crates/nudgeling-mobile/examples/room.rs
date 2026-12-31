//! What the phone shows, as pictures and without a phone:
//! `cargo run --release -p nudgeling-mobile --example room -- <figure.vrm> <folder>`

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context as _;
use nudgeling_mobile::{Room, View};

fn main() -> anyhow::Result<()> {
    // What the graphics card complains about.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .init();
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let figure = args.next().context("which figure?")?;
    let folder = args.next().context("which folder?")?;
    let mut room = Room::new(&std::fs::read(figure)?, (1080, 2400), false)?;
    let go_on = |room: &mut Room, frames: u32| {
        for _ in 0..frames {
            room.update(Duration::from_millis(16));
        }
    };
    go_on(&mut room, 60);
    room.picture()?.save(&folder.join("room.png"))?;
    room.play("wave");
    go_on(&mut room, 60);
    room.picture()?.save(&folder.join("wave.png"))?;
    room.set_view(View::Pod {
        flips_x: false,
        flips_y: true,
    });
    room.picture()?.save(&folder.join("pod.png"))?;
    Ok(())
}

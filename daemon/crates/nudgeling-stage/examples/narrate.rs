//! Lets the figure speak a text for the film, as a video with a transparent
//! background. How the film is made is told in `film/README.md`:
//! `cargo run --release -p nudgeling-stage --example narrate -- <plan.json> <out.rgba> [options of the stage]`
//!
//! The picture is raw RGBA, premultiplied, 760x480 pixels, 30 per second.

use std::io::{BufWriter, Write as _};
use std::path::PathBuf;

use nudgeling_protocol::ScreenRect;
use nudgeling_render::offscreen::Picture;
use nudgeling_stage::{Monitor, Options};
use serde::Deserialize;
use serde_json::{Value, json};

mod scene;
use scene::Scene;

const FPS: f32 = 30.0;
/// The part of the monitor that is in the film.
const LEFT: i32 = 0;
const TOP: i32 = 1400;
const WIDTH: u32 = 760;
const HEIGHT: u32 = 480;
/// The mouth moves in steps of this.
const STEP_MS: u32 = 50;

#[derive(Deserialize)]
struct Plan {
    seconds: f32,
    /// What the stage is told, and when.
    messages: Vec<(f32, Value)>,
    lines: Vec<Line>,
}

/// One text and its sound: raw 16 bit samples of one channel.
#[derive(Deserialize)]
struct Line {
    at: f32,
    text: String,
    sound: PathBuf,
    rate: u32,
}

/// The mouth follows the loudness, its shapes follow the vowels of the text.
#[allow(clippy::cast_precision_loss)]
fn mouth(sound: &[u8], rate: u32, text: &str) -> Vec<Value> {
    let samples: Vec<f32> = sound
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
        .collect();
    let levels: Vec<f32> = samples
        .chunks((rate * STEP_MS / 1000).max(1) as usize)
        .map(|part| (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt())
        .collect();
    let loudest = levels.iter().copied().fold(0.001, f32::max);
    let mut vowels: Vec<&str> = text
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'a' => Some("aa"),
            'e' => Some("ee"),
            'i' | 'y' => Some("ih"),
            'o' => Some("oh"),
            'u' => Some("ou"),
            _ => None,
        })
        .collect();
    if vowels.is_empty() {
        vowels.push("aa");
    }
    let mut spoken = 0;
    let mut frames = Vec::new();
    for (start, level) in (0u32..).zip(levels) {
        let (viseme, weight) = if level <= loudest * 0.12 {
            ("sil", 0.0)
        } else {
            spoken += 1;
            let vowel = vowels[(spoken - 1) / 4 % vowels.len()];
            (vowel, (level / loudest).sqrt().clamp(0.25, 1.0))
        };
        frames.push(json!({"viseme": viseme, "weight": weight, "start_ms": start * STEP_MS, "duration_ms": STEP_MS}));
    }
    frames
}

/// The part of the film from the picture of the window.
fn cut(picture: &Picture, window: ScreenRect) -> Vec<u8> {
    let mut out = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for y in 0..HEIGHT.cast_signed() {
        for x in 0..WIDTH.cast_signed() {
            let at = (
                u32::try_from(LEFT + x - window.x),
                u32::try_from(TOP + y - window.y),
            );
            out.extend(match at {
                (Ok(x), Ok(y)) => picture.pixel(x, y),
                _ => [0; 4],
            });
        }
    }
    out
}

#[allow(clippy::cast_precision_loss)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (given, names): (Vec<String>, Vec<String>) =
        args.into_iter().partition(|a| a.starts_with("--"));
    let [plan, out] = names.as_slice() else {
        return Err("narrate <plan.json> <out.rgba>".into());
    };
    let plan: Plan = serde_json::from_slice(&std::fs::read(plan)?)?;
    let mut messages = plan.messages;
    for (id, line) in (1u32..).zip(&plan.lines) {
        let frames = mouth(&std::fs::read(&line.sound)?, line.rate, &line.text);
        messages.push((
            line.at,
            json!({"type": "speak_viseme", "utterance_id": id, "frames": frames}),
        ));
    }
    messages.sort_by(|a, b| a.0.total_cmp(&b.0));
    let monitor = Monitor {
        rect: ScreenRect::new(0, 0, 1920, 2400),
        floor: 2300.0,
        scale: 1.0,
        is_primary: true,
    };
    let options = Options::parse(given);
    let mut s = Scene::new(&options, monitor, wgpu::PowerPreference::HighPerformance)?;
    s.pointer = glam::Vec2::new(1900.0, 5.0);
    let mut out = BufWriter::new(std::fs::File::create(out)?);
    let mut messages = messages.into_iter().peekable();
    let mut frame = 0u16;
    while f32::from(frame) / FPS < plan.seconds {
        while let Some((_, message)) = messages.next_if(|(at, _)| *at <= f32::from(frame) / FPS) {
            s.tell(message)?;
        }
        s.play(1.0 / FPS);
        let picture = s.picture()?;
        out.write_all(&cut(&picture, s.stage.window()))?;
        frame += 1;
    }
    out.flush()?;
    Ok(())
}

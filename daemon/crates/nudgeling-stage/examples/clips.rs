//! Records short clips of what the figure does, without a window and without
//! touching the desktop. The figure is the real stage; the windows, the pointer
//! and the background are drawn. `film/clips.ps1` calls it and makes the files:
//! `cargo run --release -p nudgeling-stage --example clips -- <folder> <clip>... [options of the stage]`
//!
//! The folder holds `back.rgba`, `pointer.rgba` and the windows, and gets one
//! `<clip>.rgb` each: raw, 1280x720 pixels, 30 per second.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::path::Path;

use glam::{Vec2, vec2};
use nudgeling_protocol::ScreenRect;
use nudgeling_stage::{Monitor, Options};
use serde_json::{Value, json};

mod scene;
use scene::Scene;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const FPS: f32 = 30.0;
/// The part of the monitor that is in the clip: its upper edge and its size.
const TOP: i32 = 360;
const SIZE: (i32, i32) = (1280, 720);
const FLOOR: i32 = 1040;
/// Around a drawn window, for its shadow.
const MARGIN: i32 = 40;
const WINDOW: u32 = 7;
const OTHER: u32 = 8;

struct Sprite {
    width: i32,
    pixels: Vec<u8>,
}

/// A drawn window; `at` is its upper left corner on the monitor.
struct Window {
    sprite: Sprite,
    at: Vec2,
    opacity: f32,
}

struct Clip {
    host: Scene,
    guest: Option<Scene>,
    back: Sprite,
    pointer: Sprite,
    /// From back to front.
    windows: Vec<Window>,
    /// Where the pointer is, and whether it is shown.
    mouse: Vec2,
    has_mouse: bool,
    /// The left edge of the picture on the monitor.
    left: i32,
    out: BufWriter<File>,
}

fn sprite(folder: &Path, name: &str, width: i32) -> std::io::Result<Sprite> {
    let pixels = std::fs::read(folder.join(format!("{name}.rgba")))?;
    Ok(Sprite { width, pixels })
}

/// Lays an image over the picture; `straight`: its colors do not contain alpha yet.
fn lay(
    out: &mut [u8],
    pixels: &[u8],
    width: i32,
    at: (i32, i32),
    (opacity, straight): (f32, bool),
) {
    for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let index = index as i32;
        let (x, y) = (at.0 + index % width, at.1 + index / width);
        if pixel[3] == 0 || !(0..SIZE.0).contains(&x) || !(0..SIZE.1).contains(&y) {
            continue;
        }
        let alpha = f32::from(pixel[3]) / 255.0 * opacity;
        let strength = if straight { alpha } else { opacity };
        let offset = ((y * SIZE.0 + x) * 3) as usize;
        for (under, over) in out[offset..offset + 3].iter_mut().zip(pixel) {
            *under = (f32::from(*over) * strength + f32::from(*under) * (1.0 - alpha))
                .round()
                .min(255.0) as u8;
        }
    }
}

/// Jumps and falls are shown by figures in trousers.
fn figure(clip: &str) -> Option<&'static str> {
    match clip {
        "land" => Some("nia_quill.vrm"),
        "follow" => Some("finn_flinkfuss.vrm"),
        _ => None,
    }
}

/// Slow at both ends.
fn ease(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

impl Clip {
    fn new(
        folder: &Path,
        name: &str,
        options: &Options,
        has_guest: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let monitor = Monitor {
            rect: ScreenRect::new(0, 0, 1920, 1080),
            floor: FLOOR as f32,
            scale: 1.0,
            is_primary: true,
        };
        let power = wgpu::PowerPreference::HighPerformance;
        let mut options = options.clone();
        if let Some(figure) = figure(name) {
            options.figure = Some(figure.to_owned());
        }
        let mut host = Scene::new(&options, monitor, power)?;
        let guest = if has_guest {
            let mut options = options.clone();
            options.guest = true;
            Some(Scene::new(&options, monitor, power)?)
        } else {
            None
        };
        host.pointer = vec2(1500.0, 700.0);
        Ok(Self {
            host,
            guest,
            back: sprite(folder, "back", SIZE.0)?,
            pointer: sprite(folder, "pointer", 32)?,
            windows: Vec::new(),
            mouse: vec2(1500.0, 700.0),
            has_mouse: true,
            left: 320,
            out: BufWriter::new(File::create(folder.join(format!("{name}.rgb")))?),
        })
    }

    fn window(&mut self, folder: &Path, name: &str, width: i32, at: Vec2) -> std::io::Result<()> {
        self.windows.push(Window {
            sprite: sprite(folder, name, width + 2 * MARGIN)?,
            at,
            opacity: 1.0,
        });
        Ok(())
    }

    fn tell(&mut self, message: Value) -> Result<(), serde_json::Error> {
        self.host.tell(message)
    }

    fn stand(&mut self, x: i32) -> Outcome {
        self.tell(walk(x, "teleport", 0.0))?;
        self.wait(0.5);
        Ok(())
    }

    fn says(&mut self, text: &str, face: &str) -> Outcome {
        self.tell(json!({"type": "show_bubble", "text": text, "duration_ms": 2600}))?;
        self.tell(
            json!({"type": "set_expression", "expression": face, "weight": 1.0, "fade_ms": 120}),
        )?;
        Ok(())
    }

    /// Time that is not in the clip.
    fn wait(&mut self, seconds: f32) {
        self.host.pointer = self.mouse;
        self.host.play(seconds);
        if let Some(guest) = &mut self.guest {
            guest.pointer = self.mouse;
            guest.play(seconds);
        }
    }

    fn picture(&mut self) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut out = vec![0; (SIZE.0 * SIZE.1 * 3) as usize];
        lay(&mut out, &self.back.pixels, SIZE.0, (0, 0), (1.0, true));
        for window in &self.windows {
            let at = window.at.round().as_ivec2();
            let at = (at.x - MARGIN - self.left, at.y - MARGIN - TOP);
            let look = (window.opacity, true);
            lay(
                &mut out,
                &window.sprite.pixels,
                window.sprite.width,
                at,
                look,
            );
        }
        for actor in std::iter::once(&mut self.host).chain(&mut self.guest) {
            let rect = actor.stage.window();
            let picture = actor.picture()?;
            let at = (rect.x - self.left, rect.y - TOP);
            lay(
                &mut out,
                &picture.rgba,
                picture.width as i32,
                at,
                (1.0, false),
            );
        }
        if self.has_mouse {
            let at = self.mouse.round().as_ivec2();
            let at = (at.x - 4 - self.left, at.y - 2 - TOP);
            lay(&mut out, &self.pointer.pixels, 32, at, (1.0, true));
        }
        Ok(out)
    }

    /// Records `seconds`; `each` hears the share of them that is over.
    fn record(&mut self, seconds: f32, mut each: impl FnMut(&mut Self, f32) -> Outcome) -> Outcome {
        let frames = (seconds * FPS).round().max(1.0) as u16;
        for frame in 1..=frames {
            each(self, f32::from(frame) / f32::from(frames))?;
            self.wait(1.0 / FPS);
            let picture = self.picture()?;
            self.out.write_all(&picture)?;
        }
        Ok(())
    }

    fn rest(&mut self, seconds: f32) -> Outcome {
        self.record(seconds, |_, _| Ok(()))
    }

    fn point(&mut self, seconds: f32, to: Vec2) -> Outcome {
        let from = self.mouse;
        self.record(seconds, |clip, share| {
            clip.mouse = from.lerp(to, ease(share));
            Ok(())
        })
    }

    /// Drags a window with the pointer; `each` hears of every frame.
    fn drag(
        &mut self,
        seconds: f32,
        index: usize,
        to: Vec2,
        mut each: impl FnMut(&mut Self, f32) -> Outcome,
    ) -> Outcome {
        let (from, mouse) = (self.windows[index].at, self.mouse);
        self.record(seconds, |clip, share| {
            let at = from.lerp(to, ease(share)).round();
            clip.windows[index].at = at;
            clip.mouse = mouse + at - from;
            each(clip, share)
        })
    }
}

fn walk(x: i32, how: &str, speed: f32) -> Value {
    json!({"type": "move_avatar", "action_id": 0, "speed_px_per_s": speed,
        "target": {"x": x, "y": FLOOR}, "locomotion": how})
}

fn sit(window: u32, x: f32, y: f32) -> Value {
    json!({"type": "sit_on_window", "window": window, "seat": {"x": x as i32, "y": y as i32}})
}

/// The window it sits on is closed: it lands on the next one.
fn land(folder: &Path, options: &Options) -> Outcome {
    let mut c = Clip::new(folder, "land", options, false)?;
    c.window(folder, "photos", 620, vec2(560.0, 640.0))?;
    c.window(folder, "notes", 640, vec2(700.0, 850.0))?;
    c.mouse = vec2(1420.0, 780.0);
    c.stand(820)?;
    c.tell(sit(WINDOW, 860.0, 640.0))?;
    c.wait(9.0);
    c.rest(1.0)?;
    c.point(1.0, vec2(1158.0, 659.0))?;
    c.rest(0.3)?;
    c.tell(json!({"type": "leave_seat", "window": WINDOW, "window_gone": true}))?;
    c.tell(sit(OTHER, 860.0, 850.0))?;
    c.record(0.17, |c, share| {
        c.windows[0].opacity = 1.0 - share;
        Ok(())
    })?;
    c.says("Hey, somebody was sitting there!", "surprised")?;
    c.rest(3.6)
}

/// The window it leans on is pulled away.
fn stumble(folder: &Path, options: &Options) -> Outcome {
    let mut c = Clip::new(folder, "stumble", options, false)?;
    let from = vec2(960.0, 560.0);
    c.window(folder, "mail", 460, from)?;
    c.mouse = vec2(1130.0, 578.0);
    c.stand(760)?;
    c.tell(json!({"type": "lean_on_window", "window": WINDOW, "at": {"x": 960, "y": FLOOR}, "side": "right"}))?;
    c.wait(8.0);
    c.rest(1.4)?;
    let mut has_lost = false;
    c.drag(0.9, 0, from + vec2(190.0, 0.0), |c, _| {
        if !has_lost && c.windows[0].at.x > from.x + 24.0 {
            has_lost = true;
            c.tell(json!({"type": "leave_seat", "window": WINDOW, "window_gone": true, "stumbles": true}))?;
            c.tell(json!({"type": "set_expression", "expression": "surprised", "weight": 1.0, "fade_ms": 80}))?;
        }
        Ok(())
    })?;
    c.rest(0.7)?;
    c.says("Phew … that was close.", "relaxed")?;
    c.rest(2.8)
}

/// Two windows are pushed together with the figure in between.
fn squeeze(folder: &Path, options: &Options) -> Outcome {
    let mut c = Clip::new(folder, "squeeze", options, false)?;
    let left = 900.0;
    let start = vec2(1190.0, 600.0);
    c.window(folder, "notes_tall", 440, vec2(left - 440.0, 600.0))?;
    c.window(folder, "mail", 460, start)?;
    c.mouse = vec2(1380.0, 618.0);
    c.stand(1010)?;
    c.wait(2.0);
    c.rest(0.9)?;
    let mut is_caught = false;
    let mut presses = |c: &mut Clip, _: f32| {
        let right = c.windows[1].at.x;
        let gap = right - left;
        if gap < 200.0 {
            if !is_caught {
                is_caught = true;
                c.says("Hey! I'm pushing back!", "strain")?;
            }
            c.tell(json!({"type": "squeeze_between", "left": left as i32, "right": right as i32}))?;
        } else if is_caught && gap > 230.0 {
            is_caught = false;
            c.tell(json!({"type": "squeeze_ends"}))?;
            c.tell(json!({"type": "set_expression", "expression": "surprised", "weight": 1.0, "fade_ms": 80}))?;
        }
        Ok(())
    };
    let at = |gap: f32| vec2(left + gap, start.y);
    c.drag(1.5, 1, at(62.0), &mut presses)?;
    c.record(0.7, &mut presses)?;
    c.drag(0.35, 1, at(120.0), &mut presses)?;
    c.drag(0.35, 1, at(52.0), &mut presses)?;
    c.record(0.6, &mut presses)?;
    c.drag(0.55, 1, at(300.0), &mut presses)?;
    c.rest(2.0)
}

/// It runs after a dragged window, hops on and rides along.
fn follow(folder: &Path, options: &Options) -> Outcome {
    let mut c = Clip::new(folder, "follow", options, false)?;
    let (from, to) = (vec2(1020.0, 740.0), vec2(420.0, 740.0));
    c.window(folder, "photos_low", 480, from)?;
    c.mouse = vec2(1200.0, 758.0);
    c.stand(1440)?;
    c.wait(2.0);
    c.rest(0.7)?;
    let mut frame = 0;
    let mut has_called = false;
    c.drag(1.9, 0, to, |c, share| {
        frame += 1;
        if share > 0.25 && !has_called {
            has_called = true;
            c.says("Wait, I'm coming too!", "happy")?;
        }
        if share > 0.25 && frame % 8 == 0 {
            c.tell(walk(c.windows[0].at.x as i32 + 240, "walk", 384.0))?;
        }
        Ok(())
    })?;
    c.rest(0.6)?;
    c.tell(sit(WINDOW, to.x + 240.0, to.y))?;
    c.rest(4.2)?;
    c.drag(1.6, 0, to + vec2(330.0, -10.0), |c, _| {
        let at = c.windows[0].at + vec2(240.0, 0.0);
        c.tell(json!({"type": "seat_moved", "window": WINDOW, "seat": {"x": at.x as i32, "y": at.y as i32}}))?;
        Ok(())
    })?;
    c.rest(1.2)
}

/// Two on the sofa, with a film.
fn movie(folder: &Path, options: &Options) -> Outcome {
    let mut c = Clip::new(folder, "movie", options, true)?;
    c.has_mouse = false;
    let guest_height = c
        .guest
        .as_ref()
        .map_or(0.0, |guest| guest.stage.height_px());
    let half = ((c.host.stage.height_px() + guest_height) * 0.115).round() as i32;
    let middle = 760;
    c.tell(walk(middle - half, "walk", 720.0))?;
    if let Some(guest) = &mut c.guest {
        guest.tell(walk(middle + half, "walk", 720.0))?;
    }
    c.wait(5.0);
    let start = json!({"type": "start_activity", "activity": "television",
        "show": {"film": "ocean", "side": "right"}, "at": {"x": middle, "y": FLOOR}});
    c.tell(start.clone())?;
    if let Some(guest) = &mut c.guest {
        guest.tell(start)?;
    }
    c.rest(4.0)?;
    c.wait(14.0);
    c.rest(8.0)
}

/// Somebody rings, and the door opens.
fn door(folder: &Path, options: &Options) -> Outcome {
    let mut c = Clip::new(folder, "door", options, true)?;
    c.has_mouse = false;
    c.left = 640;
    c.stand(1230)?;
    if let Some(guest) = &mut c.guest {
        guest.tell(json!({"type": "stand_at_door"}))?;
    }
    c.rest(1.4)?;
    let look = |x: i32| json!({"type": "look_at", "target": {"kind": "friend", "point": {"x": x, "y": 780}}});
    c.tell(look(1800))?;
    c.says("Somebody rang the doorbell! Shall I open?", "surprised")?;
    c.rest(2.6)?;
    if let Some(guest) = &mut c.guest {
        guest.tell(look(1230))?;
        guest.tell(walk(1470, "walk", 0.0))?;
    }
    c.rest(5.0)?;
    c.tell(
        json!({"type": "set_expression", "expression": "happy", "weight": 1.0, "fade_ms": 200}),
    )?;
    c.tell(json!({"type": "play_gesture", "gesture": "wave"}))?;
    if let Some(guest) = &mut c.guest {
        guest.tell(json!({"type": "play_gesture", "gesture": "wave"}))?;
    }
    c.rest(3.0)
}

fn main() -> Outcome {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (given, names): (Vec<String>, Vec<String>) =
        args.into_iter().partition(|a| a.starts_with("--"));
    let options = Options::parse(given);
    let (folder, names) = names.split_first().ok_or("which folder?")?;
    let folder = Path::new(folder);
    for name in names {
        match name.as_str() {
            "land" => land(folder, &options)?,
            "stumble" => stumble(folder, &options)?,
            "squeeze" => squeeze(folder, &options)?,
            "follow" => follow(folder, &options)?,
            "movie" => movie(folder, &options)?,
            "door" => door(folder, &options)?,
            _ => return Err(format!("no clip called {name}").into()),
        }
    }
    Ok(())
}

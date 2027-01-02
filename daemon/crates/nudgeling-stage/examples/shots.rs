//! Plays a scene without a window and saves what the user would see:
//! `cargo run --release -p nudgeling-stage --example shots -- <folder> <scene>... [options of the stage]`

use std::path::Path;

use egui::Event;
use glam::Vec2;
use nudgeling_figure::Gesture;
use nudgeling_protocol::{Food, MouseButton, ScreenRect};
use nudgeling_stage::app::painter::Painter;
use nudgeling_stage::controller::Fate;
use nudgeling_stage::ui_model::UiEvent;
use nudgeling_stage::{Monitor, Options, PointerEvent};
use nudgeling_stage_ui::Page;
use serde_json::json;

mod scene;
use scene::Scene;

/// Over a plain color, into a file.
fn save(s: &mut Scene, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    s.picture()?.over([96, 122, 140]).save(path)?;
    println!("{} {:?}", path.display(), s.stage.window());
    Ok(())
}

/// Composite premultiplied stage pictures in desktop coordinates, including
/// any gap or overlap where the sofa halves meet.
fn cinema(path: &Path, scenes: &mut [&mut Scene]) -> Result<(), Box<dyn std::error::Error>> {
    use nudgeling_render::offscreen::Picture;
    let mut desktop = Picture {
        width: 1920,
        height: 1080,
        rgba: vec![0; 1920 * 1080 * 4],
    };
    let (mut left, mut top, mut right, mut bottom) = (1920, 1080, 0, 0);
    for scene in scenes {
        let rect = scene.stage.window();
        let picture = scene.picture()?;
        for y in 0..picture.height {
            for x in 0..picture.width {
                let pixel = picture.pixel(x, y);
                let (x, y) = (rect.x + x as i32, rect.y + y as i32);
                if pixel[3] == 0 || !(0..1920).contains(&x) || !(0..1080).contains(&y) {
                    continue;
                }
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
                let offset = (y as usize * 1920 + x as usize) * 4;
                for (dst, src) in desktop.rgba[offset..offset + 4].iter_mut().zip(pixel) {
                    *dst = src.saturating_add(
                        ((255 - u16::from(pixel[3])) * u16::from(*dst) / 255) as u8,
                    );
                }
            }
        }
    }
    if right < left {
        return Err("empty cinema scene".into());
    }
    let mut crop = Picture {
        width: (right - left + 41) as u32,
        height: (bottom - top + 41) as u32,
        rgba: Vec::new(),
    };
    for y in top - 20..=bottom + 20 {
        for x in left - 20..=right + 20 {
            crop.rgba.extend(desktop.pixel(x as u32, y as u32));
        }
    }
    crop.over([67, 83, 109]).save(path)?;
    Ok(())
}

/// After so long all cards are shuffled and dealt (s).
const CARDS_DEALT: f32 = 7.0;

/// "pull_<hand|foot|led>", or "pull_seated_<hand|foot>" on the edge of a window:
/// the mouse takes its left hand or foot after 0.1 s,
/// goes around with it, and lets go after 4 s.
fn pull(s: &mut Scene, limb: &str, time: f32) {
    use nudgeling_figure::Joint;
    let height = s.stage.height_px();
    let joint = if limb == "foot" {
        Joint::LFoot
    } else {
        Joint::LHand
    };
    if !(0.1..4.1).contains(&time) {
        if s.is_holding {
            s.stage
                .on_pointer(PointerEvent::Released(MouseButton::Left), s.pointer);
            s.is_holding = false;
        }
        return;
    }
    if !s.is_holding {
        s.is_holding = true;
        s.pointer = s.stage.joint_px(joint);
        s.held_from = s.pointer;
        s.stage
            .on_pointer(PointerEvent::Pressed(MouseButton::Left), s.pointer);
    }
    let share = (time - 0.1) / 4.0;
    let turn = share * std::f32::consts::TAU;
    let by = match limb {
        "foot" => Vec2::new(0.1 * turn.sin(), -0.13 * (1.0 - turn.cos())),
        "led" => Vec2::new(0.9 * share, -0.12 * (share * 8.0).min(1.0)),
        _ => Vec2::new(
            -0.22 * (1.0 - turn.cos()) + 0.3 * turn.sin().abs(),
            -0.27 * (1.0 - turn.cos()),
        ),
    };
    s.pointer = s.held_from + by * height;
    s.stage.on_pointer(PointerEvent::Moved, s.pointer);
}

/// "strip_<what>@<step>,<from>,<count>": pictures of a movement side by side, every
/// `step` seconds. `what`: a gesture, "walk", "idle", "music" (120 beats a minute),
/// a `.vrma` file to dance to, or "treat_<food>_<x>_<y>": the user has that in the
/// hand so far beside its feet and above them (body heights).
fn strip(s: &mut Scene, folder: &Path, what: &str) -> Result<(), Box<dyn std::error::Error>> {
    use nudgeling_render::offscreen::Picture;
    const COLUMNS: usize = 8;
    let (what, how) = what.split_once('@').unwrap_or((what, "0.25"));
    let mut how = how.split(',').filter_map(|n| n.parse::<f32>().ok());
    let step = how.next().unwrap_or(0.25);
    let from = how.next().unwrap_or(0.0);
    let count = how.next().unwrap_or(16.0) as usize;
    let name = Path::new(what)
        .file_stem()
        .map_or(what.to_owned(), |n| n.to_string_lossy().into_owned());
    if what.ends_with(".vrma") {
        s.tell(json!({"type": "dances", "files": [what]}))?;
    }
    match what {
        "idle" | "music" => {}
        pulled if pulled.starts_with("pull_") => {
            if pulled.starts_with("pull_seated_") {
                s.tell(
                    json!({"type": "sit_on_window", "window": 7, "seat": {"x": 1000, "y": 600}}),
                )?;
                s.play(8.0);
            }
        }
        treat if treat.starts_with("treat_") => {
            // Beside its feet and above them, in body heights.
            let mut parts = treat["treat_".len()..].split('_');
            let food = serde_json::from_value(json!(parts.next().unwrap_or("apple")))?;
            let mut at = || parts.next().and_then(|n| n.parse::<f32>().ok());
            let at = Vec2::new(at().unwrap_or(-1.0), -at().unwrap_or(0.7));
            s.pointer = s.stage.anchor() + at * s.stage.height_px();
            s.stage
                .on_ui(nudgeling_stage::ui_model::UiEvent::FoodChosen(food));
            s.stage
                .on_message(nudgeling_protocol::DaemonToStage::WantsFood { food });
        }
        "walk" => s.tell(
            json!({"type": "move_avatar", "action_id": 1, "speed_px_per_s": 0.0,
            "target": {"x": 200, "y": 1040}, "locomotion": "walk"}),
        )?,
        dance if dance.ends_with(".vrma") => {
            s.tell(json!({"type": "play_gesture", "gesture": "dance"}))?;
        }
        gesture => s.tell(json!({"type": "play_gesture", "gesture": gesture}))?,
    }
    let mut time = 0.0;
    let mut told = -10.0;
    let mut play = |s: &mut Scene, until: f32| -> Result<(), Box<dyn std::error::Error>> {
        while time < until - 0.001 {
            // Told on the beat, every few seconds as the daemon does.
            if what == "music" && time - told > 1.99 {
                s.tell(json!({"type": "music", "beat": {"period_ms": 500, "next_ms": 500}}))?;
                told = time;
            }
            if let Some(limb) = what.strip_prefix("pull_") {
                let limb = limb.trim_start_matches("seated_");
                pull(s, limb, time);
            }
            let next = (until - time).min(1.0 / 60.0);
            s.play(next);
            time += next;
        }
        Ok(())
    };
    play(s, from)?;
    let high = s.stage.height_px() * 1.35;
    let (wide, high) = ((high * 0.85) as usize, high as usize);
    let rows = count.div_ceil(COLUMNS);
    let mut all = Picture {
        width: (wide * COLUMNS) as u32,
        height: (high * rows) as u32,
        rgba: [96, 122, 140, 255].repeat(wide * COLUMNS * high * rows),
    };
    for i in 0..count {
        play(s, from + step * i as f32)?;
        let (picture, window) = (s.picture()?.over([96, 122, 140]), s.stage.window());
        // The figure stays where it is in its cell.
        let at = s.stage.anchor();
        let left = at.x as i32 - window.x - wide as i32 / 2;
        let top = at.y as i32 - window.y - high as i32 + 20;
        for y in 0..high {
            for x in 0..wide {
                let (px, py) = (left + x as i32, top + y as i32);
                let is_inside = (0..picture.width as i32).contains(&px)
                    && (0..picture.height as i32).contains(&py);
                if !is_inside {
                    continue;
                }
                let cell = ((i / COLUMNS) * high + y) * wide * COLUMNS + (i % COLUMNS) * wide + x;
                all.rgba[cell * 4..cell * 4 + 4]
                    .copy_from_slice(&picture.pixel(px as u32, py as u32));
            }
        }
    }
    all.save(&folder.join(format!("strip_{name}.png")))?;
    Ok(())
}

/// "over_<edge>_<height>@<step>,<from>,<count>,<leaves>": it pulls itself up behind a window that
/// is `height` high and has its upper edge `edge` above the floor (pixels), side by side.
/// After `leaves` pictures it goes away again.
fn over(s: &mut Scene, folder: &Path, what: &str) -> Result<(), Box<dyn std::error::Error>> {
    use nudgeling_render::offscreen::Picture;
    const COLUMNS: usize = 6;
    let (place, how) = what.split_once('@').unwrap_or((what, "0.3"));
    let mut place = place.split('_').filter_map(|n| n.parse::<i32>().ok());
    let (edge, tall) = (place.next().unwrap_or(440), place.next().unwrap_or(400));
    let mut how = how.split(',').filter_map(|n| n.parse::<f32>().ok());
    let step = how.next().unwrap_or(0.3);
    let from = how.next().unwrap_or(0.0);
    let count = how.next().unwrap_or(12.0) as usize;
    let leaves = how.next().map(|n| n as usize);
    let top = 1040 - edge;
    s.tell(
        json!({"type": "peek_over_window", "window": 7, "spot": {"x": 1000, "y": top},
        "rect": {"x": 700, "y": top, "width": 700, "height": tall}}),
    )?;
    while s.stage.reaches_over().is_none() {
        s.play(1.0 / 60.0);
    }
    s.play(from);
    let size = s.stage.height_px();
    let (wide, high) = ((size * 0.95) as usize, (size * 1.1) as usize);
    let rows = count.div_ceil(COLUMNS);
    let mut all = Picture {
        width: (wide * COLUMNS) as u32,
        height: (high * rows) as u32,
        rgba: vec![255; wide * COLUMNS * high * rows * 4],
    };
    for i in 0..count {
        if leaves == Some(i) {
            s.tell(json!({"type": "leave_seat", "window": 7}))?;
        }
        if i > 0 {
            s.play(step);
        }
        let (picture, window) = (s.picture()?, s.stage.window());
        let (left, up) = (1000 - wide as i32 / 2, top - (size * 0.62) as i32);
        for y in 0..high {
            for x in 0..wide {
                let (dx, dy) = (left + x as i32, up + y as i32);
                let (px, py) = (dx - window.x, dy - window.y);
                let is_window = (top..top + tall).contains(&dy);
                let below: [u8; 3] = if x + 2 > wide {
                    [255, 255, 255]
                } else if is_window && dy < top + 26 {
                    [52, 54, 60]
                } else if is_window {
                    [232, 234, 238]
                } else {
                    [96, 122, 140]
                };
                let is_inside = (0..picture.width as i32).contains(&px)
                    && (0..picture.height as i32).contains(&py);
                let figure = if is_inside {
                    picture.pixel(px as u32, py as u32)
                } else {
                    [0; 4]
                };
                let cell = ((i / COLUMNS) * high + y) * wide * COLUMNS + (i % COLUMNS) * wide + x;
                for c in 0..3 {
                    let rest = u16::from(below[c]) * (255 - u16::from(figure[3])) / 255;
                    all.rgba[cell * 4 + c] = figure[c].saturating_add(rest as u8);
                }
            }
        }
    }
    all.save(&folder.join(format!("over_{edge}_{tall}.png")))?;
    Ok(())
}

/// The message with a table, before or after somebody has done something.
fn cards(part: &dyn Fn(&str) -> bool, is_before: bool) -> serde_json::Value {
    let french = |suit: &str, rank: &str| json!({"kind": "suited", "suit": suit, "rank": rank});
    let by = if part("user") { "user" } else { "host" };
    let act = if part("draws") {
        json!({"kind": "draws", "count": 2})
    } else if part("stands") {
        json!({"kind": "stands"})
    } else if part("deals") {
        json!({"kind": "deals"})
    } else if part("reveals") {
        json!({"kind": "reveals"})
    } else {
        json!({"kind": "plays", "card": {"kind": "wild"}})
    };
    let (step, last) = if is_before {
        (1, json!({"by": by, "act": {"kind": "deals"}}))
    } else {
        (2, json!({"by": by, "act": act}))
    };
    let mut seats = vec![json!({"who": "host", "cards": 5})];
    if part("pair") {
        seats.push(json!({"who": "guest", "name": "Rin", "cards": 7}));
    }
    if !part("alone") {
        seats.push(json!({"who": "user", "cards": 4}));
    }
    let blue = |number: u8| json!({"kind": "number", "paint": "blue", "number": number});
    let mut table = json!({"game": "colors", "seats": seats, "turn": "user", "top": blue(4),
        "stock": 40, "step": step, "last": last, "round": 1, "rounds": 1, "is_over": false});
    let mut held = vec![
        blue(7),
        json!({"kind": "skip", "paint": "red"}),
        json!({"kind": "draw_two", "paint": "yellow"}),
        json!({"kind": "reverse", "paint": "green"}),
    ];
    if !is_before && !part("draws") && !part("stands") && !part("deals") {
        table["top"] = json!({"kind": "wild"});
        table["wish"] = json!({"kind": "paint", "paint": "green"});
    }
    if let Some(number) = (0..=9).find(|n| part(&format!("n{n}"))) {
        table["top"] = blue(number);
        table["wish"] = serde_json::Value::Null;
    }
    if part("four") {
        table["top"] = json!({"kind": "wild_four"});
    }
    if part("mau") {
        table["game"] = "mau_mau".into();
        table["top"] = french("spades", "jack");
        for rank in ["seven", "ten", "queen", "king"] {
            if part(rank) {
                table["top"] = french("hearts", rank);
            }
        }
        table["wish"] = json!({"kind": "suit", "suit": "hearts"});
        held = vec![
            french("hearts", "seven"),
            french("clubs", "ten"),
            french("diamonds", "ace"),
        ];
    }
    if part("black") {
        table["game"] = "blackjack".into();
        table["top"] = serde_json::Value::Null;
        table["wish"] = serde_json::Value::Null;
        held = vec![
            french("hearts", "king"),
            french("clubs", "four"),
            french("diamonds", "two"),
        ];
        if let Some(seats) = table["seats"].as_array_mut() {
            for seat in seats {
                let is_host = seat["who"] == "host";
                seat["cards"] = if is_host { 2 } else { 3 }.into();
                seat["cookies"] = 10.into();
                seat["open"] = if is_host && !is_before && part("reveals") {
                    json!([french("spades", "nine"), french("hearts", "queen")])
                } else if is_host {
                    json!([french("spades", "nine")])
                } else {
                    held.clone().into()
                };
            }
        }
    }
    if !part("alone") {
        let held: Vec<_> = (held.into_iter())
            .map(|card| json!({"card": card, "fits": true}))
            .collect();
        table["hand"] = json!({"cards": held, "may_draw": 1, "may_pass": false, "may_hit": true});
    }
    json!({"type": "card_table", "table": table})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (given, names): (Vec<String>, Vec<String>) =
        args.into_iter().partition(|a| a.starts_with("--"));
    let options = Options::parse(given);
    let mut names = names.into_iter();
    let folder = names.next().ok_or("which folder?")?;
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    for name in names {
        // "photo_<scene>": the picture of it for the album.
        let (is_photo, name) = match name.strip_prefix("photo_") {
            Some(scene) => (true, scene.to_owned()),
            None => (false, name),
        };
        // "in_<look>_<scene>": in this look of the figure.
        let (look, name) = match name.strip_prefix("in_").and_then(|n| n.split_once('_')) {
            Some((look, scene)) => (Some(look.to_owned()), scene.to_owned()),
            None => (None, name),
        };
        // "large_<scene>": twice as tall, to see the hands.
        let (is_large, name) = match name.strip_prefix("large_") {
            Some(scene) => (true, scene.to_owned()),
            None => (false, name),
        };
        println!("{name}");
        // "ring_low", "ring_small": the screen of a small notebook with large and with small texts.
        let monitor = if name.contains("_low") || name.contains("_small") {
            Monitor {
                rect: ScreenRect::new(0, 0, 1366, 768),
                floor: 720.0,
                scale: if name.contains("_low") { 1.5 } else { 1.0 },
                is_primary: true,
            }
        } else {
            Monitor {
                rect: ScreenRect::new(0, 0, 1920, 1080),
                floor: 1040.0,
                scale: 1.0,
                is_primary: true,
            }
        };
        let mut scene_options = options.clone();
        if name.contains("_guest") || name.starts_with("door") {
            scene_options.guest = true;
        }
        let mut s = Scene::new(&scene_options, monitor, wgpu::PowerPreference::LowPower)?;
        if is_large {
            s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 200,
                "barge_in": false, "needs_name": false}))?;
            s.play(1.0);
        }
        if let Some(look) = &look {
            s.tell(json!({"type": "switch_garment", "id": format!("look:{look}"), "on": true}))?;
            s.play(1.5);
        }
        let window = json!({"x": 700, "y": 600, "width": 700, "height": 300});
        // "menu_en", "album_en", "figure_en": in English, for the documents.
        let is_english = matches!(name.as_str(), "menu_en" | "album_en" | "figure_en");
        let scene = if is_english {
            name.trim_end_matches("_en")
        } else {
            &name
        };
        match scene {
            "idle" => {}
            // "eats_<apple|cake|onigiri|tea>@s": what the user gave it.
            what if what.starts_with("eats_") => {
                let (food, at) = what[5..].split_once('@').unwrap_or((&what[5..], "1"));
                let food = match food {
                    "apple" => Food::Apple,
                    "cake" => Food::Cake,
                    "tea" => Food::Tea,
                    _ => Food::Onigiri,
                };
                // Large, to see the hands.
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 200,
                    "barge_in": false, "needs_name": false}))?;
                s.play(1.0);
                s.stage.on_message(nudgeling_protocol::DaemonToStage::TakeFood { food });
                s.play(at.parse::<f32>()?);
            }
            // What it sees in the mirror; both formats that windows have.
            "portrait" => {
                s.tell(json!({"type": "request_portrait"}))?;
                s.play(0.7);
                for (name, format) in [
                    ("mirror", wgpu::TextureFormat::Rgba8Unorm),
                    ("mirror_bgra", wgpu::TextureFormat::Bgra8UnormSrgb),
                ] {
                    let path = folder.join(format!("{name}.png"));
                    let mut painter = Painter::new(&s.card, format, false);
                    painter.portrait(&s.card, &s.stage).picture()?.save(&path)?;
                }
            }
            // How it holds itself, and the finer faces.
            "sulky" | "confident" | "proud" | "tender" | "shy" => {
                s.tell(json!({"type": "set_posture", "posture": name}))?;
                s.play(3.6);
            }
            "doubt" | "smirk" | "squint" | "sparkle" | "love" | "dizzy" | "pout" | "weep" | "gloom"
            | "surprised" => {
                s.tell(json!({"type": "set_expression", "expression": name, "weight": 1.0, "fade_ms": 100}))?;
                s.play(0.5);
            }
            // With the sign at its head.
            "angry" | "sad" => {
                s.tell(json!({"type": "set_expression", "expression": name, "weight": 1.0, "fade_ms": 100}))?;
                s.play(1.1);
            }
            "walk" => {
                s.tell(json!({"type": "move_avatar", "action_id": 1, "speed_px_per_s": 220.0, "target": {"x": 300, "y": 1040}, "locomotion": "walk"}))?;
                s.play(0.9);
            }
            // Wings: beating, gliding down, folded; pushes a window high up.
            "float" => {
                s.tell(json!({"type": "move_avatar", "action_id": 1, "speed_px_per_s": 220.0, "target": {"x": 900, "y": 500}, "locomotion": "float"}))?;
                s.play(1.4);
            }
            "folded" => {
                s.play(48.0);
            }
            "push_high" => {
                let high = json!({"x": 700, "y": 150, "width": 700, "height": 300});
                s.tell(json!({"type": "push_window", "action_id": 2, "window": 7, "window_rect": high, "direction": "right", "distance_px": 200, "duration_ms": 1500, "effort": 0.7}))?;
                s.play(6.0);
            }
            "talk" => s.tell(json!({"type": "show_bubble", "text": "Hallo! Schön hier auf deinem Desktop, oder?", "duration_ms": 8000}))?,
            "ask" => s.tell(json!({"type": "ask_confirmation", "id": 1, "text": "Soll ich den Editor öffnen?", "timeout_ms": 20000, "offers_session": true}))?,
            "menu" | "text" | "timer" | "figure" | "behaviour" | "daily" | "privacy" | "weather" | "weather_place" | "about" | "voice" | "microphones" | "system" | "album" | "diary" | "wardrobe" | "tasks" | "board" | "four" | "more_figures" | "inspector" | "figures" => {
                s.tell(json!({"type": "bond", "title": "gute Freunde", "days": 12, "progress": 0.6}))?;
                s.tell(json!({"type": "voice_status", "state": "ready", "can_listen": true, "thinks": false}))?;
                s.tell(json!({"type": "inner_life", "needs": {"rest": 80, "food": 12, "closeness": 55, "play": 40, "curiosity": 95}, "feeling": "Hat Hunger und denkt an Kuchen.", "wish": "etwas zu essen"}))?;
                s.tell(json!({"type": "clocks", "alarms": [{"id": 1, "text": "18:30 Pizza aus dem Ofen holen"}], "pomodoro": "Arbeit, noch 12 min"}))?;
                s.tell(json!({"type": "stage_settings", "figure_voice": "vivian", "ragdoll_falls": false, "nudges_windows": false, "microphone": true,
                    "remembers_talks": true, "quiet_hours": {"from": 1320, "to": 480}, "volume": 100, "figure_size": 100,
                    "barge_in": false, "needs_name": false, "starts_with_system": false, "accessories": ["glasses", "headphones", "party_hat"]}))?;
                s.tell(json!({"type": "tasks", "items": [{"id": 1, "text": "Milch kaufen"}, {"id": 2, "text": "Den Antrag für die Bibliothek ausfüllen und abschicken"}]}))?;
                s.tell(json!({"type": "album",
                    "skills": [{"name": "Tanzen", "level": 3, "progress": 0.4}, {"name": "Angeln", "level": 1, "progress": 0.8}, {"name": "Ballspielen", "level": 0, "progress": 0.1}],
                    "catches": [{"name": "Alter Stiefel", "count": 3}, {"name": "", "count": 0}, {"name": "Goldfisch", "count": 1}, {"name": "", "count": 0}], "finds": [{"name": "ein roter Knopf", "count": 2}, {"name": "", "count": 0}, {"name": "eine blaue Feder", "count": 1}, {"name": "", "count": 0}, {"name": "", "count": 0}, {"name": "ein kleiner Stern", "count": 1}],
                    "firsts": [{"title": "Zusammen getanzt", "day": "24.12.2026"}, {"title": "Zusammen Ball gespielt"}],
                    "pages": [{"id": "2026-12-24", "day": "24.12.2026", "text": "Heute gab es Kuchen und du hast mich gestreichelt. Beim Ballspielen war ich viel zu langsam, aber gelacht haben wir trotzdem. Morgen übe ich!"}, {"id": "2026-12-23", "day": "23.12.2026", "text": "Ich hatte Besuch. Ein schöner Tag."}]}))?;
                #[allow(clippy::cast_precision_loss)]
                let at = {
                    let w = s.stage.window();
                    let f = s.stage.ui().figure;
                    Vec2::new(w.x as f32, w.y as f32) + f.center()
                };
                s.tell(json!({"type": "shortcuts", "layer": "Strg+Alt+U"}))?;
                s.click(MouseButton::Right, at);
                s.play(0.3);
                let devices = json!({"type": "audio_devices", "outputs": [], "inputs": [
                    {"id": "a", "name": "Mikrofon (Realtek Audio)"},
                    {"id": "b", "name": "Mikrofonarray am Bildschirm im Arbeitszimmer (USB Audio Device)"}],
                    "input": {"id": "c", "name": "Kopfhörer (Headset)"}});
                if is_english {
                    s.tell(json!({"type": "stage_settings", "figure_voice": "vivian", "ui_language": "en", "figure_language": "en", "ragdoll_falls": false,
                        "nudges_windows": false, "microphone": true, "remembers_talks": true, "quiet_hours": {"from": 1320, "to": 480}, "volume": 100,
                        "figure_size": 100, "barge_in": false, "needs_name": false}))?;
                    s.tell(json!({"type": "voice_status", "state": "ready", "can_listen": true, "thinks": true}))?;
                    s.tell(json!({"type": "bond", "title": "good friends", "days": 12, "progress": 0.6}))?;
                    s.tell(json!({"type": "inner_life", "needs": {"rest": 80, "food": 12, "closeness": 55, "play": 40, "curiosity": 95}, "feeling": "Is hungry and thinks of cake.", "wish": "something to eat"}))?;
                    s.tell(json!({"type": "album",
                        "skills": [{"name": "Dancing", "level": 3, "progress": 0.4}, {"name": "Fishing", "level": 1, "progress": 0.8}], "catches": [], "firsts": [],
                        "pages": [{"id": "2026-12-24", "day": "12/24/2026", "text": "There was cake today and you petted me. I was far too slow at playing ball, but we laughed anyway."}]}))?;
                }
                match scene {
                    "menu" => {}
                    "text" => {
                        let text = "Kannst du mir kurz helfen? Ich suche eine nette Idee für den zweiten Weihnachtstag, am liebsten draußen.\nUnd erinner mich um drei an den Kuchen.";
                        s.pending.push(Event::Text(text.to_owned()));
                    }
                    "timer" => s.stage.on_ui(UiEvent::MenuWanted(Page::Timer)),
                    "figure" => s.stage.on_ui(UiEvent::MenuWanted(Page::Figure)),
                    "behaviour" => s.stage.on_ui(UiEvent::MenuWanted(Page::Behaviour)),
                    "daily" => s.stage.on_ui(UiEvent::MenuWanted(Page::Daily)),
                    "privacy" => s.stage.on_ui(UiEvent::MenuWanted(Page::Privacy)),
                    "about" => s.stage.on_ui(UiEvent::MenuWanted(Page::About)),
                    "voice" => {
                        s.tell(json!({"type": "voice_status", "state": "ready", "can_listen": true, "thinks": true}))?;
                        s.tell(json!({"type": "shortcuts", "talk": "Maustaste 4", "layer": "Strg+Alt+U"}))?;
                        s.tell(devices.clone())?;
                        s.stage.on_ui(UiEvent::MenuWanted(Page::Voice));
                    }
                    "microphones" => {
                        s.tell(devices.clone())?;
                        s.stage.on_ui(UiEvent::MenuWanted(Page::Microphones));
                    }
                    "system" => s.stage.on_ui(UiEvent::MenuWanted(Page::System)),
                    "figures" => s.stage.on_ui(UiEvent::MenuWanted(Page::Figures)),
                    "inspector" => s.stage.on_ui(UiEvent::MenuWanted(Page::Inspector)),
                    "weather" => {
                        s.tell(json!({"type": "weather_place", "can_locate": true, "problem": "not_found"}))?;
                        s.stage.on_ui(UiEvent::MenuWanted(Page::Weather));
                    }
                    "weather_place" => {
                        s.tell(json!({"type": "weather_place", "name": "Neustadt an der Weinstraße, Rheinland-Pfalz, Deutschland"}))?;
                        s.stage.on_ui(UiEvent::MenuWanted(Page::Weather));
                    }
                    "album" => s.stage.on_ui(UiEvent::MenuWanted(Page::Album)),
                    "diary" => s.stage.on_ui(UiEvent::MenuWanted(Page::Diary)),
                    "wardrobe" => s.stage.on_ui(UiEvent::MenuWanted(Page::Wardrobe)),
                    "tasks" => s.stage.on_ui(UiEvent::MenuWanted(Page::Tasks)),
                    "board" => s.stage.on_ui(UiEvent::MenuWanted(Page::Board)),
                    "four" => s.stage.on_ui(UiEvent::MenuWanted(Page::Four)),
                    "more_figures" => {
                        let figure = |title: &str, fan: bool| json!({"id": title, "title": title, "megabytes": 15, "is_fan_made": fan});
                        s.tell(json!({"type": "online_figures", "items": [
                            figure("Ada Kern", false), figure("Leo Winter", false), figure("Dr. Idris Vale", false),
                            figure("Mira Dämmerfrost", true), figure("Rem", true)]}))?;
                        s.stage.on_ui(UiEvent::MenuWanted(Page::MoreFigures));
                    }
                    _ => {}
                }
            }
            // "charades", "charades_en": the answers beside the figure.
            charades if charades.starts_with("charades") => {
                let choices = if charades.ends_with("_en") {
                    s.tell(json!({"type": "stage_settings", "ui_language": "en", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                        "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 100,
                        "barge_in": false, "needs_name": false}))?;
                    ["Waving", "Hiding from rain", "Push-ups", "Getting a fright"]
                } else {
                    ["Winken", "Vor Regen schützen", "Liegestütze", "Erschrecken"]
                };
                s.tell(json!({"type": "play_gesture", "gesture": "wave"}))?;
                s.tell(json!({"type": "charades", "choices": choices, "wrong": [2], "round": 2, "rounds": 5, "score": 1}))?;
                s.play(1.0);
            }
            // A leg and an arm at once, "limbs", or both arms while it stands on one leg, "limbs_later".
            limbs if limbs.starts_with("limbs") => {
                s.tell(json!({"type": "play_gesture", "gesture": "raise_left_leg"}))?;
                if limbs == "limbs_later" {
                    s.play(2.0);
                    s.tell(json!({"type": "play_gesture", "gesture": "raise_arms"}))?;
                } else {
                    s.tell(json!({"type": "play_gesture", "gesture": "raise_right_arm"}))?;
                }
                s.play(2.0);
            }
            // The ring: "ring", "ring_food", "ring_games", "ring_more", "ring_busy", "ring_day", "ring_clothes",
            // "ring_away";
            // "_en" for English, "_edge" at the edge of the screen.
            ring if ring.starts_with("ring") => {
                let language = if ring.contains("_en") { "en" } else { "de" };
                let figure_size = if ring.contains("_small") { 60 } else { 100 };
                s.tell(json!({"type": "stage_settings", "ui_language": language, "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": figure_size,
                    "barge_in": false, "needs_name": false}))?;
                s.tell(json!({"type": "shortcuts", "layer": "Strg+Alt+U"}))?;
                // All that the panel can show, but for a meeting.
                let (title, wish) = if language == "en" { ("good friends", "something to eat") } else { ("gute Freunde", "etwas zu essen") };
                s.tell(json!({"type": "voice_status", "state": "ready", "can_listen": true, "thinks": true}))?;
                s.tell(json!({"type": "bond", "title": title, "days": 12, "progress": 0.6}))?;
                s.tell(json!({"type": "inner_life", "needs": {"rest": 80, "food": 12, "closeness": 55, "play": 40, "curiosity": 95}, "feeling": "", "wish": wish}))?;
                s.play(1.0);
                if ring.contains("_edge") {
                    s.tell(json!({"type": "move_avatar", "action_id": 1, "speed_px_per_s": 3000.0, "target": {"x": 1915, "y": 1040}, "locomotion": "float"}))?;
                    s.play(2.0);
                }
                let at = {
                    let w = s.stage.window();
                    let f = s.stage.ui().figure;
                    #[allow(clippy::cast_precision_loss)]
                    let corner = Vec2::new(w.x as f32, w.y as f32);
                    corner + f.center()
                };
                s.pointer = at;
                s.click(MouseButton::Middle, at);
                s.play(0.2);
                // So many steps to the slice; more games are behind the last game.
                let steps: &[usize] = match ring.split('_').nth(1) {
                    Some("food") => &[1],
                    Some("games") => &[2],
                    Some("more") => &[2, 7],
                    Some("busy") => &[4],
                    Some("day") => &[5],
                    Some("clothes") => &[6],
                    Some("away") => &[9],
                    _ => &[],
                };
                // Nor does the pointer choose.
                s.pointer = Vec2::ZERO;
                for &steps in steps {
                    for _ in 0..steps {
                        s.press(egui::Key::ArrowRight);
                        s.play(0.05);
                    }
                    s.press(egui::Key::Enter);
                    s.play(0.2);
                }
                // One is chosen, to see how that looks.
                s.press(egui::Key::ArrowRight);
            }
            // Leans in; looks; talks meanwhile.
            "corner_in" | "corner" | "corner_talk" => {
                s.tell(json!({"type": "peek_from_corner"}))?;
                s.play(if name == "corner_in" { 1.4 } else { 3.5 });
                if name == "corner_talk" {
                    s.tell(json!({"type": "show_bubble", "text": "Kuckuck! Was machst du da Spannendes?", "duration_ms": 8000}))?;
                }
            }
            // At its favourite place: from milestones, and with gifts.
            "keepsakes" | "gifts" | "nook_a" | "nook_b" => {
                let items = match name.as_str() {
                    "gifts" => json!(["cup", "lantern", "shell", "cushion", null]),
                    "nook_a" => json!(["oak", "dreamcatcher", "terrarium", "marbles", "rug"]),
                    "nook_b" => json!(["picture", "chest", "crystal", "starlight", "rug"]),
                    _ => json!([null, "cushion", "plant", "cup", null]),
                };
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": if name.starts_with("nook") { 200 } else { 100 },
                    "barge_in": false, "needs_name": false}))?;
                let at = s.stage.window().x as f32 + s.stage.ui().figure.center().x;
                s.tell(json!({"type": "keepsakes", "items": items, "spot": {"x": at as i32, "y": 0}}))?;
            }
            // "find_<what>", "find_<what>@<seconds>": on its hand.
            find if find.starts_with("find_") => {
                let (find, seconds) = find.split_once('@').unwrap_or((find, "3.2"));
                s.tell(json!({"type": "show_find", "find": &find["find_".len()..]}))?;
                s.play(seconds.parse()?);
            }
            // Something to read that is no bubble.
            "letter" | "plane" | "signpost" => {
                let look = if name == "signpost" { "sign" } else { "paper_plane" };
                s.tell(json!({"type": "show_note", "text": "Es ist 15:30 Uhr: Zeit für deinen Tee!", "duration_ms": 8000, "look": look}))?;
                if name == "plane" {
                    // On its way.
                    s.play(0.5);
                    save(&mut s, &folder.join("plane.png"))?;
                    continue;
                }
                s.play(1.5);
            }
            // In a talk, large: "listens@4", "listens_shy@4", "pauses@0.5",
            // "thoughtful@1.2", so long after it began; "says_me@0.3": so long
            // after it began to talk, with the word at 0.3 s. "says_text@2":
            // words of all kinds, one after the other.
            talk if ["listens", "pauses", "thoughtful", "says_"].iter().any(|p| talk.starts_with(p)) => {
                let (what, at) = talk.split_once('@').unwrap_or((talk, "1"));
                let (part, how) = what.split_once('_').unwrap_or((what, ""));
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 200,
                    "barge_in": false, "needs_name": false}))?;
                s.play(1.0);
                if part == "says" {
                    let beats: Vec<_> = if how == "text" {
                        let kinds = ["stress", "open", "stress", "me", "no", "you", "shrug", "yes", "ask"];
                        (0_u32..).zip(kinds).map(|(i, kind)| json!({"at_ms": 400 + i * 900, "kind": kind, "strength": 0.9})).collect()
                    } else {
                        vec![json!({"at_ms": 300, "kind": how, "strength": 1.0})]
                    };
                    let mouth = |i: usize| ["aa", "ih", "ou", "sil"][i % 4];
                    let frames: Vec<_> = (0..90).map(|i| json!({"start_ms": i * 100, "duration_ms": 100, "viseme": mouth(i), "weight": 0.6})).collect();
                    s.tell(json!({"type": "speech_beats", "utterance_id": 1, "beats": beats}))?;
                    s.tell(json!({"type": "speak_viseme", "utterance_id": 1, "frames": frames}))?;
                } else {
                    if !how.is_empty() {
                        s.tell(json!({"type": "set_posture", "posture": how}))?;
                        s.play(2.0);
                    }
                    let attention = if part == "thoughtful" { "thinks" } else { part };
                    s.tell(json!({"type": "set_attention", "attention": attention}))?;
                }
                s.play(at.parse::<f32>()?);
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            // Looks for an answer.
            "thinks" => {
                s.tell(json!({"type": "set_expression", "expression": "focused", "weight": 0.4, "fade_ms": 200}))?;
                s.play(0.9);
            }
            "quit" => {
                s.stage.on_ui(UiEvent::QuitWanted);
                s.play(2.5);
            }
            "sit" => {
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": {"x": 1000, "y": 600}}))?;
                s.play(8.0);
            }
            // Relaxed: "belly", "lean", "lean_left", "floor"; "_gone": the window is
            // taken away.
            "belly" | "belly_gone" => {
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": {"x": 1000, "y": 600}, "lies": true}))?;
                s.play(8.0);
            }
            // Up with a ladder: "ladder@5" (5 s later), "ladder_gone@7", "ladder_fell@7" (then the window is taken
            // away and she falls), "ladder_beside@14": right below the upper edge of the screen she sits down from
            // the ladder, "low": onto a low window.
            _ if name.starts_with("ladder") => {
                let (name, seconds) = name.split_once('@').unwrap_or((name.as_str(), "6"));
                let (seat, edge) = if name == "ladder_beside" { (825, 750) } else { (1000, 1250) };
                let y = if name == "ladder_beside" { 190 } else { 420 };
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": {"x": seat, "y": y},
                    "ladder": {"edge": {"x": edge, "y": y}, "height": 500}}))?;
                s.play(seconds.parse()?);
                if name == "ladder_gone" || name == "ladder_fell" {
                    s.tell(json!({"type": "leave_seat", "window": 7, "window_gone": true}))?;
                    s.play(if name == "ladder_gone" { 1.15 } else { 3.0 });
                }
            }
            // The window she sits on is pulled up fast and stops: "toss@0.3" (so long after that), "catch@1.2": she
            // misses her seat and catches the edge.
            _ if name.starts_with("toss@") || name.starts_with("catch@") => {
                s.stage.set_misses(if name.starts_with("catch") { 1.0 } else { 0.0 });
                let seconds = name.split_once('@').map_or("0.3", |(_, seconds)| seconds);
                let seat = |y: f32| json!({"x": 1000, "y": y as i32});
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": seat(700.0)}))?;
                s.play(8.0);
                for i in 1..=18 {
                    s.tell(json!({"type": "seat_moved", "window": 7, "seat": seat(700.0 - 20.0 * i as f32)}))?;
                    s.play(1.0 / 60.0);
                }
                s.play(seconds.parse()?);
            }
            "low" => {
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": {"x": 1000, "y": 975}}))?;
                s.play(7.0);
            }
            // On the floor: "ground_back", "ground_front", "ground_side@40" (curled up by then), "ground_side_away", "ground_meditation", "ground_yoga@12" (12 s later).
            _ if name.starts_with("ground_") => {
                let (pose, seconds) = name.trim_start_matches("ground_").split_once('@').unwrap_or((name.trim_start_matches("ground_"), "6"));
                s.tell(json!({"type": "lie_on_floor", "at": {"x": 1536, "y": 1040}, "pose": pose}))?;
                s.play(seconds.parse()?);
            }
            "belly_floor" => {
                s.tell(json!({"type": "lie_on_floor", "at": {"x": 1200, "y": 1040}}))?;
                s.play(6.0);
            }
            "lean" | "lean_other" | "lean_gone" | "floor" | "floor_other" | "floor_gone" => {
                let side = if name.ends_with("_other") { "left" } else { "right" };
                let sits = name.starts_with("floor");
                s.tell(json!({"type": "lean_on_window", "window": 7, "at": {"x": 1000, "y": 1040}, "side": side, "sits": sits}))?;
                s.play(7.0);
            }
            // Its window is pulled away and it finds its feet again: "stumble@0.4" is
            // 0.4 s later. Two windows with 100, 60 or 40 px between them:
            // "squeeze_60"; "squeeze_out" springs back.
            _ if name.starts_with("stumble@") => {
                let seconds: f32 = name.trim_start_matches("stumble@").parse()?;
                s.tell(json!({"type": "lean_on_window", "window": 7, "at": {"x": 1000, "y": 1040}, "side": "right"}))?;
                s.play(7.0);
                s.tell(json!({"type": "leave_seat", "window": 7, "window_gone": true, "stumbles": true}))?;
                s.play(seconds);
            }
            _ if name.starts_with("squeeze_") => {
                let x = (s.stage.window().x as f32 + s.stage.ui().figure.center().x) as i32;
                let gap = name.trim_start_matches("squeeze_").parse().unwrap_or(40);
                let (left, right) = (x - gap / 2, x + gap / 2);
                s.tell(json!({"type": "squeeze_between", "left": left, "right": right}))?;
                s.play(0.8);
                if name == "squeeze_out" {
                    s.tell(json!({"type": "squeeze_ends"}))?;
                    s.play(0.16);
                }
                println!("walls at {left} and {right}");
            }
            "firefly" => {
                s.tell(json!({"type": "chase_pointer", "seconds": 40, "firefly": true}))?;
                s.play(1.2);
            }
            // Too high above it, in the middle of its first hop.
            "firefly_high" => {
                let x = s.stage.window().x as f32 + s.stage.ui().figure.center().x;
                s.pointer = Vec2::new(x, 500.0);
                s.tell(json!({"type": "chase_pointer", "seconds": 40, "firefly": true}))?;
                s.play(0.93);
            }
            // Early and close to the beat.
            "rhythm" | "rhythm_near" => {
                s.tell(json!({"type": "music", "beat": {"period_ms": 1000, "next_ms": 500}}))?;
                s.tell(json!({"type": "play_rhythm"}))?;
                s.play(if name == "rhythm" { 2.7 } else { 2.4 });
            }
            "evening" => s.tell(json!({"type": "set_light", "evening": 1.0}))?,
            "read_dark" => {
                s.tell(json!({"type": "set_light", "evening": 1.0}))?;
                s.tell(json!({"type": "start_activity", "activity": "read"}))?;
                s.play(5.2);
            }
            "icon" => {
                let pixels: Vec<u32> = (0..64 * 64)
                    .map(|i| if (i / 64 / 8 + i % 64 / 8) % 2 == 0 { 0xFFFF_8000 } else { 0xFF20_60FF })
                    .collect();
                s.tell(json!({"type": "play_with_icon", "side": 64, "pixels": pixels, "at": {"x": 1500, "y": 300}}))?;
                s.play(1.5);
            }
            // The hand halfway, and at its end.
            "push_away" | "pushed_away" => {
                s.tell(json!({"type": "play_gesture", "gesture": "push_away"}))?;
                s.play(if name == "push_away" { 0.22 } else { 0.55 });
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            // Rock, paper, scissors: chooses, counts, shows.
            "hands" | "hands_count" | "hands_rock" | "hands_paper" | "hands_scissors" => {
                s.tell(json!({"type": "play_hands"}))?;
                s.play(1.6);
                let (user, buddy) = match name.as_str() {
                    "hands_rock" => ("scissors", "rock"),
                    "hands_paper" => ("rock", "paper"),
                    _ => ("paper", "scissors"),
                };
                if name != "hands" {
                    s.tell(json!({"type": "hand_round", "user": user, "buddy": buddy,
                        "count": ["Schnick", "Schnack", "Schnuck!"], "wins": [1, 0], "is_last": false}))?;
                    s.play(if name == "hands_count" { 0.75 } else { 2.2 });
                }
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            // In the air, caught, covered, uncovered.
            "coin_up" | "coin_fly" | "coin_caught" | "coin_covered" | "coin_heads" | "coin_tails" => {
                s.tell(json!({"type": "toss_coin", "heads": name != "coin_tails"}))?;
                s.play(0.75 + match name.as_str() {
                    "coin_up" => 0.6,
                    "coin_fly" => 1.2,
                    "coin_caught" => 1.95,
                    "coin_covered" => 2.6,
                    _ => 4.2,
                });
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            // One of two friends, "hug_left" and "hug_right": put the two
            // pictures on top of each other.
            _ if name.ends_with("_left") || name.ends_with("_right") => {
                let is_left = name.ends_with("_left");
                let (how, apart, up, time) = match name.rsplit_once('_').map_or("", |n| n.0) {
                    "hug" => ("hug", 63, 187, 2.2),
                    "fist_bump" => ("fist_bump", 123, 182, 1.15),
                    _ => ("high_five", 115, 240, 1.08),
                };
                let x = 1000 + if is_left { -apart / 2 } else { apart / 2 };
                s.tell(json!({"type": "move_avatar", "action_id": 1, "speed_px_per_s": 0.0, "target": {"x": x, "y": 1040}, "locomotion": "teleport"}))?;
                s.play(1.0);
                s.tell(json!({"type": "greet_friend", "how": how, "meet": {"x": 1000, "y": 1040 - up}}))?;
                s.play(time);
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            // The mouse strokes over it, or carries it.
            "stroke_hair" | "stroke_cheek" | "stroke_ear" | "stroke_arm" | "stroke_press" | "stroke_carry" => {
                let (x, y) = match name.as_str() {
                    "stroke_hair" => (0.0, 0.07),
                    "stroke_cheek" => (-0.055, 0.1),
                    "stroke_ear" => (0.055, 0.1),
                    _ => (0.03, 0.32),
                };
                #[allow(clippy::cast_precision_loss)]
                let at = {
                    let w = s.stage.window();
                    let f = s.stage.ui().figure;
                    let height = f.max.y - f.min.y;
                    Vec2::new(w.x as f32, w.y as f32)
                        + Vec2::new(f.center().x + x * height, f.min.y + y * height)
                };
                for step in [-20.0, -10.0, 0.0] {
                    s.pointer = at + Vec2::new(step, 0.0);
                    s.play(0.1);
                }
                if name == "stroke_press" || name == "stroke_carry" {
                    s.stage
                        .on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
                }
                if name == "stroke_carry" {
                    s.pointer = at + Vec2::new(-150.0, -200.0);
                }
                s.play(0.3);
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            "die_rolls" | "die" | "dice" => {
                let numbers = if name == "dice" { vec![1, 4, 6] } else { vec![5] };
                s.tell(json!({"type": "roll_dice", "numbers": numbers}))?;
                s.play(if name == "die_rolls" { 0.5 } else { 2.6 });
                s.tell(json!({"type": "show_bubble", "text": "Der Würfel zeigt eine 5!", "duration_ms": 8000}))?;
                s.play(0.4);
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            "fling_wind_up" | "fling_away" => {
                s.tell(json!({"type": "play_gesture", "gesture": "fling_away"}))?;
                s.play(if name == "fling_away" { 0.55 } else { 0.27 });
                save(&mut s, &folder.join(format!("{name}.png")))?;
                continue;
            }
            what if what.starts_with("over_") => {
                over(&mut s, folder, &what[5..])?;
                continue;
            }
            "peek" => {
                // The window it hides behind is not part of the picture.
                s.tell(json!({"type": "peek_over_window", "window": 7, "rect": window, "spot": {"x": 1000, "y": 600}}))?;
                s.play(9.0);
            }
            "push" => {
                s.tell(json!({"type": "push_window", "action_id": 2, "window": 7, "window_rect": window, "direction": "right", "distance_px": 200, "duration_ms": 1500, "effort": 0.7}))?;
                s.play(6.0);
            }
            "glasses" | "headphones" | "party_hat" | "top_hat" | "crown" => {
                let settings = json!({
                    "type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 160,
                    "barge_in": false, "needs_name": false, "accessory": name, "accessories": [name]
                });
                s.tell(settings)?;
                s.play(0.5);
            }
            // A GLB file to wear, as from a content folder.
            strips if strips.starts_with("strip_") => {
                strip(&mut s, folder, &strips["strip_".len()..])?;
                continue;
            }
            thing if thing.ends_with(".glb") => {
                let things = json!({"type": "things", "worn": "a", "items": [{"name": "a", "title": "a", "file": thing}]});
                s.tell(things)?;
                s.play(0.5);
                save(&mut s, &folder.join("thing.png"))?;
                continue;
            }
            "music" | "music2" | "music3" => {
                let wait = match name.as_str() {
                    "music" => 2.0,
                    "music2" => 10.0,
                    _ => 18.0,
                };
                for _ in 0..(wait / 2.0) as u8 {
                    s.tell(json!({"type": "music", "beat": {"period_ms": 500, "next_ms": 500}}))?;
                    s.play(2.0);
                }
            }
            // A ball from window to window: "across_throws@s", "across_catches@s".
            across if across.starts_with("across_") => {
                let (what, at) = across.split_once('@').unwrap_or((across, "0.5"));
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": {"x": 1000, "y": 600}}))?;
                s.play(8.0);
                let height = f64::from(s.stage.height_px());
                let (x, y) = (f64::from(s.stage.anchor().x), f64::from(s.stage.anchor().y));
                let hand = |x: f64, y: f64, side: f64| json!({"x": (x + side * height * 0.13) as i32,
                    "y": (y - height * 0.56) as i32});
                let (own, other) = (hand(x, y, -1.0), hand(x - height * 2.2, y + 60.0, 1.0));
                let is_thrower = what == "across_throws";
                let (role, from, to) = if is_thrower {
                    ("throws", own, other)
                } else {
                    ("catches", other, own)
                };
                s.tell(json!({"type":"friend_ball","throw":{"role":role,"from":from,"to":to,
                    "floor_y":1040,"radius_px":(height * 0.055) as i32,"is_caught":true}}))?;
                s.play(at.parse()?);
            }
            // Between two figures: "ttt_host@s", "four_guest@s", "toss_host@s",
            // so long after the last message.
            two if ["ttt_", "four_", "toss_"].iter().any(|p| two.starts_with(p)) => {
                let (what, at) = two.split_once('@').unwrap_or((two, "0.5"));
                let is_guest = what.ends_with("guest");
                let height = f64::from(s.stage.height_px());
                let host = f64::from(s.stage.anchor().x);
                let apart = height * if what.starts_with("ttt") { 1.1 } else { 1.25 };
                let guest = host - apart;
                if is_guest {
                    s.tell(json!({"type":"move_avatar","action_id":0,"speed_px_per_s":720.0,
                        "target":{"x":guest as i32,"y":1040},"locomotion":"walk"}))?;
                    s.play(3.0);
                }
                let friend = if is_guest { host } else { guest };
                s.tell(json!({"type":"look_at","target":{"kind":"friend",
                    "point":{"x":friend as i32,"y":(1040.0 - height * 0.9) as i32}}}))?;
                s.play(0.6);
                let at: f32 = at.parse()?;
                let middle = f64::midpoint(host, guest) as i32;
                if what.starts_with("toss") {
                    let hand = |x: f64, side: f64| json!({"x": (x + side * height * 0.13) as i32,
                        "y": (1040.0 - height * 0.56) as i32});
                    let role = if is_guest { "catches" } else { "throws" };
                    s.tell(json!({"type":"friend_ball","throw":{"role":role,"from":hand(host, -1.0),
                        "to":hand(guest, 1.0),"floor_y":1040,"radius_px":(height * 0.055) as i32,"is_caught":true}}))?;
                } else {
                    let is_four = what.starts_with("four");
                    let (cell, up) = if is_four { (0.085, 0.387) } else { (0.17, 0.375) };
                    let game = if is_four { "four_in_a_row" } else { "tic_tac_toe" };
                    let mut moves = if is_four { vec![3, 3, 4, 2, 5] } else { vec![4, 0, 2, 6] };
                    let mut board = |moves: &[u8], is_new: bool| {
                        s.tell(json!({"type":"friend_board","board":{"game":game,
                            "at":{"x":middle,"y":(1040.0 - height * up) as i32},"cell_px":(height * cell) as i32,
                            "moves":moves,"first":"host","is_new":is_new}}))
                    };
                    board(&moves, false)?;
                    s.play(1.0);
                    // The next one is made by whoever is in the picture.
                    let mine = if is_guest { 1 } else { 0 };
                    if moves.len() % 2 != mine {
                        moves.push(if is_four { 1 } else { 3 });
                    }
                    moves.push(if is_four { 6 } else { 8 });
                    s.tell(json!({"type":"friend_board","board":{"game":game,
                        "at":{"x":middle,"y":(1040.0 - height * up) as i32},"cell_px":(height * cell) as i32,
                        "moves":moves,"first":"host","is_new":true}}))?;
                }
                s.play(at);
            }
            "ball" | "throw" => {
                s.tell(json!({"type": "play_ball", "skill": 1.0}))?;
                s.play(if name == "ball" { 0.0 } else { 0.9 });
            }
            // "friends_tea@s", "friends_tea_left@s": both at one table, once with
            // each of them in front.
            tea if tea.starts_with("friends_tea") => {
                let at = tea.split_once('@').map_or("8", |(_, at)| at).parse()?;
                let mut guest_options = options.clone();
                guest_options.guest = true;
                let mut guest = Scene::new(&guest_options, monitor, wgpu::PowerPreference::LowPower)?;
                let height = f32::midpoint(s.stage.height_px(), guest.stage.height_px());
                let quarter = (height * 0.25).round() as i32;
                let side = if tea.contains("_left") { -1 } else { 1 };
                let table = json!({"x": 1000, "y": 1040 - (height * 0.45) as i32});
                for (actor, x) in [(&mut s, 1000 - side * quarter), (&mut guest, 1000 + side * quarter)] {
                    actor.tell(json!({"type": "move_avatar", "action_id": 0, "speed_px_per_s": 720.0,
                        "target": {"x": x, "y": 1040}, "locomotion": "walk"}))?;
                    actor.play(5.0);
                    actor.tell(json!({"type": "start_activity", "activity": "tea", "at": table}))?;
                    actor.play(at);
                }
                cinema(&folder.join(format!("{name}_guest_in_front.png")), &mut [&mut s, &mut guest])?;
                cinema(&folder.join(format!("{name}_host_in_front.png")), &mut [&mut guest, &mut s])?;
                continue;
            }
            "tea_host" | "tea_guest" | "tea_pour" | "tea_ready" => {
                let shared = matches!(scene, "tea_host" | "tea_guest");
                if scene == "tea_guest" {
                    s.tell(json!({"type":"move_avatar","action_id":0,"speed_px_per_s":720.0,
                        "target":{"x":1696,"y":1040},"locomotion":"walk"}))?;
                    s.play(4.0);
                }
                let mut start = json!({"type":"start_activity","activity":"tea"});
                if shared {
                    start["at"] = json!({"x":1616,"y":895});
                }
                s.tell(start)?;
                s.play(if scene == "tea_ready" { 2.95 } else { 0.93 });
            }
            // A visitor's door: closed, and so long after it was asked in or
            // sent home again.
            "door" => {
                s.tell(json!({"type": "stand_at_door"}))?;
                s.play(1.0);
            }
            door if door.starts_with("door_in@") || door.starts_with("door_out@") => {
                let (way, at) = door.split_once('@').unwrap_or((door, "1"));
                // Large, to see the hands.
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 150,
                    "barge_in": false, "needs_name": false}))?;
                s.play(0.5);
                s.tell(json!({"type": "stand_at_door"}))?;
                s.play(1.0);
                s.tell(json!({"type": "look_at", "target": {"kind": "friend", "point": {"x": 1000, "y": 800}}}))?;
                s.tell(json!({"type": "move_avatar", "action_id": 0, "speed_px_per_s": 0.0,
                    "target": {"x": 1300, "y": 1040}, "locomotion": "walk"}))?;
                if way == "door_out" {
                    s.play(9.0);
                    s.tell(json!({"type": "leave"}))?;
                }
                s.play(at.parse::<f32>()?);
            }
            // "lands_<catch>@s": winds it in, so long after the bite.
            lands if lands.starts_with("lands_") => {
                let (catch, at) = lands[6..].split_once('@').unwrap_or((&lands[6..], "6"));
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": {"x": 1000, "y": 600}}))?;
                s.play(8.0);
                s.tell(json!({"type": "start_activity", "activity": "fish"}))?;
                s.play(3.0);
                s.tell(json!({"type": "land_catch", "catch": catch}))?;
                s.play(at.parse::<f32>()?);
            }
            // "holds_<tea|watch|fish|read|work>@s", "acts_<gesture>@s": large, so
            // long after it began.
            holds if holds.starts_with("holds_") || holds.starts_with("acts_") => {
                let (what, at) = holds.split_once('@').unwrap_or((holds, "3"));
                let begins = match what.strip_prefix("acts_") {
                    Some(gesture) => json!({"type": "play_gesture", "gesture": gesture}),
                    None => json!({"type": "start_activity", "activity": &what[6..]}),
                };
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 200,
                    "barge_in": false, "needs_name": false}))?;
                s.play(1.0);
                s.tell(begins)?;
                s.play(at.parse::<f32>()?);
            }
            "cup" | "rod" => {
                let activity = if name == "cup" { "tea" } else { "fish" };
                s.tell(json!({"type":"start_activity","activity":activity}))?;
                s.play(if name == "cup" { 1.0 } else { 16.9 });
            }
            // "sofa@s", "sofa_left@s", "sofa_host@s", "sofa_guest@s", with "_<film>" before
            // the "@"; alone it sits or lies as chance has it.
            sofa if sofa.starts_with("sofa") => {
                let (what, at) = sofa.split_once('@').unwrap_or((sofa, "6"));
                let part = |name: &str| what.split('_').any(|part| part == name);
                let films = ["space", "ocean", "western", "castle", "race", "mystery", "anime", "nature", "cartoon"];
                let film = films.into_iter().find(|film| part(film)).unwrap_or("space");
                let side = if part("left") { "left" } else { "right" };
                let mut start = json!({"type":"start_activity","activity":"television",
                    "show":{"film":film,"side":side}});
                if part("big") {
                    s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                        "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 200,
                        "barge_in": false, "needs_name": false}))?;
                    s.play(1.0);
                }
                if part("evening") {
                    s.tell(json!({"type": "set_light", "evening": 1.0}))?;
                }
                if part("pair"){
                    let mut guest_options=options.clone();
                    guest_options.guest=true;
                    let mut guest=Scene::new(&guest_options,monitor,wgpu::PowerPreference::LowPower)?;
                    let half=((s.stage.height_px()+guest.stage.height_px())*0.115).round() as i32;
                    let mid=if part("left"){1150}else{770};
                    start["at"]=json!({"x":mid,"y":1040});
                    for (actor,x) in [(&mut s,mid-half),(&mut guest,mid+half)] {
                        actor.tell(json!({"type":"move_avatar","action_id":0,"speed_px_per_s":720.0,"target":{"x":x,"y":1040},"locomotion":"walk"}))?;
                        actor.play(5.);
                        actor.tell(start.clone())?;
                        actor.play(at.parse()?);
                    }
                    cinema(&folder.join(format!("{name}.png")),&mut [&mut s,&mut guest])?;
                    continue;
                }
                if part("host") || part("guest") {
                    let mut own = s.stage.anchor().x as i32;
                    if part("guest") {
                        own = 1000;
                        s.tell(json!({"type":"move_avatar","action_id":0,"speed_px_per_s":720.0,
                            "target":{"x":own,"y":1040},"locomotion":"walk"}))?;
                        s.play(5.0);
                    }
                    let half = (s.stage.height_px() * 0.23) as i32;
                    let half = if part("guest") { -half } else { half };
                    start["at"] = json!({"x": own + half, "y": 1040});
                }
                s.tell(start)?;
                s.play(at.parse::<f32>()?);
                if part("crop"){cinema(&folder.join(format!("{name}.png")),&mut [&mut s])?;continue;}
            }
            // "cards_mau@s", "cards_last@s", "cards_black@s": so long after "_plays",
            // "_draws", "_stands", "_reveals", "_deals" or "_user" (who plays then); "_pair" with a visitor,
            // "_alone" without the user, "_big" twice as large; "_n7", "_four", "_queen" lie on top.
            game if game.starts_with("cards") => {
                let (what, at) = game.split_once('@').unwrap_or((game, "3"));
                let part = |name: &str| what.split('_').any(|part| part == name);
                let at = at.parse::<f32>()?;
                if part("big") {
                    s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                        "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 200,
                        "barge_in": false, "needs_name": false}))?;
                    s.play(1.0);
                }
                let mut tables = [cards(&part, true), cards(&part, false)];
                if !part("pair") {
                    s.tell(json!({"type": "start_activity", "activity": "cards"}))?;
                    s.tell(tables[0].take())?;
                    s.play(CARDS_DEALT);
                    s.tell(tables[1].take())?;
                    s.play(at);
                    cinema(&folder.join(format!("{name}.png")), &mut [&mut s])?;
                    continue;
                }
                let mut guest_options = options.clone();
                guest_options.guest = true;
                let mut guest = Scene::new(&guest_options, monitor, wgpu::PowerPreference::LowPower)?;
                let half = ((s.stage.height_px() + guest.stage.height_px()) * 0.115).round() as i32;
                let side = if part("left") { -1 } else { 1 };
                for (actor, x, is_guest) in [
                    (&mut s, 1000 - side * half, false),
                    (&mut guest, 1000 + side * half, true),
                ] {
                    if is_guest {
                        // Only the avatar's stage gets the hand of the user.
                        for table in &mut tables {
                            table["table"]["hand"] = serde_json::Value::Null;
                        }
                    }
                    actor.tell(json!({"type": "move_avatar", "action_id": 0, "speed_px_per_s": 720.0,
                        "target": {"x": x, "y": 1040}, "locomotion": "walk"}))?;
                    actor.play(5.0);
                    actor.tell(json!({"type": "start_activity", "activity": "cards", "at": {"x": 1000, "y": 1040}}))?;
                    actor.tell(tables[0].clone())?;
                    actor.play(CARDS_DEALT);
                    actor.tell(tables[1].clone())?;
                    actor.play(at);
                }
                cinema(&folder.join(format!("{name}.png")), &mut [&mut s, &mut guest])?;
                continue;
            }
            // Large, to see how the hands hold it.
            // "read_close@7.4": so long after it began, to see it turn a page;
            // "watch_close@2.6": with popcorn at its mouth.
            close if close.contains("_close") => {
                let at = close.split_once('@').map_or("5.2", |(_, at)| at);
                let activity = close.split('_').next().unwrap_or_default();
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 250,
                    "barge_in": false, "needs_name": false}))?;
                s.play(1.0);
                s.tell(json!({"type": "start_activity", "activity": activity}))?;
                s.play(at.parse::<f32>()?);
            }
            "read" | "tea" | "work" => {
                s.tell(json!({"type": "start_activity", "activity": name}))?;
                s.play(5.2);
            }
            // Watches a game on the right: before a bite, at it, spellbound, and
            // with a gamepad.
            "watch" | "watch_bites" | "watch_thrilled" | "watch_plays" | "watch_plays_wildly" => {
                s.tell(json!({"type": "start_activity", "activity": "watch", "at": {"x": 2600, "y": 500}}))?;
                s.play(match name.as_str() {
                    "watch" => 5.2,
                    "watch_bites" => 7.1,
                    "watch_plays" => 140.0,
                    "watch_plays_wildly" => 168.5,
                    _ => 40.5,
                });
            }
            // The whole way into the bed and out of it, picture by picture.
            "bed_film" => {
                s.tell(json!({"type": "start_activity", "activity": "sleep"}))?;
                s.play(2.6);
                for i in 0..60 {
                    if i == 32 {
                        s.play(6.0);
                        s.tell(json!({"type": "stop_activity"}))?;
                    }
                    s.play(if i < 32 { 0.35 } else { 0.3 });
                    save(&mut s, &folder.join(format!("film_{i:02}.png")))?;
                }
            }
            // "bedtime@s": so long after it was sent to bed; "wakes@s": so long after it was woken there.
            _ if name.starts_with("bedtime@") || name.starts_with("wakes@") => {
                let (what, at) = name.split_once('@').unwrap_or((&name, "0"));
                s.tell(json!({"type": "start_activity", "activity": "sleep"}))?;
                if what == "wakes" {
                    s.play(20.0);
                    s.tell(json!({"type": "stop_activity"}))?;
                }
                s.play(at.parse::<f32>()?);
            }
            // Pushes the bed in, sits down, lies, pulls the blanket up, sleeps, fades.
            // "other_": at the left edge, which is nearer then.
            "bed" | "hop" | "lie" | "cover" | "sleep" | "asleep" | "other_bed" | "other_hop"
            | "other_cover" | "other_sleep" => {
                let what = name.strip_prefix("other_");
                if what.is_some() {
                    let x = 1920.0 - s.stage.window().x as f32 - s.stage.ui().figure.center().x;
                    s.tell(json!({"type": "move_avatar", "action_id": 1, "speed_px_per_s": 0.0, "target": {"x": x as i32, "y": 1040}, "locomotion": "teleport"}))?;
                }
                s.tell(json!({"type": "start_activity", "activity": "sleep"}))?;
                s.play(match what.unwrap_or(&name) {
                    "bed" => 3.8,
                    "hop" => 8.0,
                    "lie" => 9.4,
                    "cover" => 11.0,
                    "sleep" => 26.0,
                    _ => 75.0,
                });
            }
            // Face to face: "close", "close_hands", "close_ring", "close_says",
            // "close_<food>", "close_does_<gesture>", "close_feels_<face>", each so long "@s" after it began.
            close if close == "close" || close.starts_with("close_") => {
                let (what, at) = close.split_once('@').unwrap_or((close, "1.5"));
                s.tell(json!({"type": "come_close", "on": true}))?;
                s.play(2.0);
                match what.strip_prefix("close_").unwrap_or_default() {
                    "" => {}
                    "cards" | "cards_plays" => {
                        s.tell(cards(&|_| false, true))?;
                        s.play(9.0);
                        if what == "close_cards_plays" {
                            s.tell(cards(&|part| part == "plays", false))?;
                        }
                    }
                    thing @ ("tea" | "book" | "mirror") => s.tell(json!({"type": "hold_close", "thing": thing}))?,
                    "hands" => s.tell(json!({"type": "play_hands"}))?,
                    "round" => s.tell(json!({"type": "hand_round", "user": "paper", "buddy": "scissors",
                        "count": ["Schere", "Stein", "Papier"], "wins": [0, 1], "is_last": false}))?,
                    "coin" => s.tell(json!({"type": "toss_coin", "heads": true}))?,
                    "dice" => s.tell(json!({"type": "roll_dice", "numbers": [5, 2]}))?,
                    "ring" => {
                        let window = s.stage.window();
                        let head = s.stage.ui().figure.center();
                        let at = head + Vec2::new(window.x as f32, window.y as f32);
                        s.click(MouseButton::Right, at);
                    }
                    "says" => s.tell(json!({"type": "show_bubble", "duration_ms": 8000,
                        "text": "Hallo! Schön, dass du dir Zeit für mich nimmst. Wie war dein Tag?"}))?,
                    feels if feels.starts_with("feels_") => {
                        s.tell(json!({"type": "set_expression", "expression": &feels[6..],
                            "weight": 1.0, "fade_ms": 150}))?;
                    }
                    find if find.starts_with("find_") => {
                        s.tell(json!({"type": "show_find", "find": &find[5..]}))?;
                    }
                    "charades" => {
                        s.tell(json!({"type": "play_gesture", "gesture": "think"}))?;
                        s.tell(json!({"type": "charades", "choices": ["Nachdenken", "Gähnen", "Winken", "Schmollen"],
                            "wrong": [1], "round": 2, "rounds": 5, "score": 1}))?;
                    }
                    // The pointer waits beside its face.
                    side if side.starts_with("hand_") => {
                        let head = s.stage.ui().figure;
                        let window = s.stage.window();
                        let by = if side == "hand_left" { -1.1 } else { 1.1 };
                        let at = head.center() + Vec2::new(by, 0.35) * head.size().y;
                        s.pointer = at + Vec2::new(window.x as f32, window.y as f32);
                    }
                    does if does.starts_with("does_") => {
                        s.tell(json!({"type": "play_gesture", "gesture": &does[5..]}))?;
                    }
                    food => s.tell(json!({"type": "take_food", "food": food}))?,
                }
                s.play(at.parse::<f32>()?);
            }
            // "meal_<where>_<food>@s": fed where it sits or lies: "window", "belly",
            // "wall", "back", "front", "side", "meditation", or in an activity ("television", "read", ...).
            meal if meal.starts_with("meal_") => {
                let (what, at) = meal[5..].split_once('@').unwrap_or((&meal[5..], "1.6"));
                let (place, food) = what.split_once('_').unwrap_or((what, "apple"));
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 200,
                    "barge_in": false, "needs_name": false}))?;
                s.play(1.0);
                let seat = json!({"x": 1000, "y": 700});
                s.tell(match place {
                    "window" => json!({"type": "sit_on_window", "window": 7, "seat": seat}),
                    "belly" => json!({"type": "sit_on_window", "window": 7, "seat": seat, "lies": true}),
                    "wall" => json!({"type": "lean_on_window", "window": 7, "at": {"x": 1000, "y": 1040}, "side": "right", "sits": true}),
                    "meditation" | "back" | "front" | "side" => json!({"type": "lie_on_floor", "at": {"x": 1000, "y": 1040}, "pose": place}),
                    activity => json!({"type": "start_activity", "activity": activity}),
                })?;
                s.play(12.0);
                s.tell(json!({"type": "take_food", "food": food}))?;
                s.play(at.parse::<f32>()?);
                println!("{name}: eats {}", s.stage.ui().food.is_some());
                cinema(&folder.join(format!("{name}.png")), &mut [&mut s])?;
                continue;
            }
            // "pushed_<activity>@x": the user drags it so many pixels to the right.
            // Before, while the button is down, and after it.
            pushed if pushed.starts_with("pushed_") => {
                let (activity, by) = pushed[7..].split_once('@').unwrap_or((&pushed[7..], "-300"));
                s.tell(json!({"type": "start_activity", "activity": activity}))?;
                if activity == "cards" {
                    s.tell(cards(&|part| part == "user", true))?;
                }
                s.play(if activity == "sleep" { 26.0 } else { CARDS_DEALT });
                cinema(&folder.join(format!("{name}_0.png")), &mut [&mut s])?;
                let foot = s.stage.anchor();
                let at = s.stage.ui().figure.center();
                let window = s.stage.window();
                let at = Vec2::new(at.x + window.x as f32, at.y + window.y as f32);
                let left = nudgeling_protocol::MouseButton::Left;
                s.stage.on_pointer(PointerEvent::Pressed(left), at);
                let to = at + Vec2::new(by.parse()?, -120.0);
                for i in 1..=20 {
                    s.stage.on_pointer(PointerEvent::Moved, at.lerp(to, i as f32 / 20.0));
                    s.stage.update(1.0 / 60.0, Some(at.lerp(to, i as f32 / 20.0)));
                }
                cinema(&folder.join(format!("{name}_1.png")), &mut [&mut s])?;
                s.stage.on_pointer(PointerEvent::Released(left), to);
                s.play(2.0);
                println!("moved by {}", s.stage.anchor() - foot);
            }
            "fish" | "book" => {
                s.tell(json!({"type": "sit_on_window", "window": 7, "seat": {"x": 1000, "y": 600}}))?;
                s.play(8.0);
                let activity = match name.as_str() {
                    "book" => "read",
                    other => other,
                };
                s.tell(json!({"type": "start_activity", "activity": activity}))?;
                s.play(3.0);
            }
            "push_ups_low" | "push_ups_down" => {
                s.tell(json!({"type": "play_gesture", "gesture": "push_ups"}))?;
                s.play(if name == "push_ups_low" { 2.15 } else { 1.0 });
            }
            "leg_wobbles" | "leg_falls" => {
                s.tell(json!({"type": "play_gesture", "gesture": "raise_left_leg"}))?;
                s.play(if name == "leg_falls" { 21.2 } else { 17.0 });
            }
            // "backflip@0.9": at that time of the gesture.
            gesture => {
                let (gesture, at) = gesture.split_once('@').unwrap_or((gesture, "1.1"));
                if let Some(how) = gesture.strip_prefix("handstand_") {
                    // Otherwise it is different every time.
                    let view = if how.starts_with("front") {
                        Gesture::HandstandFront
                    } else {
                        Gesture::Handstand
                    };
                    let fate = Fate {
                        gets_up: !how.ends_with("fails"),
                        holds_s: 3.6,
                        falls: how.ends_with("falls"),
                    };
                    s.stage.stand_on_hands(view, fate);
                } else if gesture == "shoes" {
                    s.tell(json!({"type": "switch_garment", "id": "shoes", "on": false}))?;
                } else if gesture == "shoes_left" || gesture == "shoes_back" {
                    // Walks away from them, and back to put them on.
                    s.tell(json!({"type": "switch_garment", "id": "shoes", "on": false}))?;
                    s.play(4.0);
                    s.tell(json!({"type": "move_avatar", "action_id": 1, "speed_px_per_s": 220.0, "target": {"x": 450, "y": 1040}, "locomotion": "walk"}))?;
                    if gesture == "shoes_back" {
                        s.play(5.0);
                        s.tell(json!({"type": "switch_garment", "id": "shoes", "on": true}))?;
                    }
                } else {
                    s.tell(json!({"type": "play_gesture", "gesture": gesture}))?;
                }
                if name.contains('@') {
 s.play(at.parse::<f32>()?);
 }
            }
        }
        if name.ends_with("_gone") {
            s.tell(json!({"type": "leave_seat", "window": 7, "window_gone": true}))?;
            s.play(0.35);
            save(&mut s, &folder.join(format!("{name}_falls.png")))?;
            s.play(4.0);
        }
        if matches!(name.as_str(), "board" | "four") {
            s.play(0.7);
            s.click_ui(427., 395.);
        }
        if !name.contains('@') {
            s.play(1.1);
        }
        if is_photo {
            let mut painter = Painter::new(&s.card, wgpu::TextureFormat::Rgba8Unorm, false);
            let picture = painter.photo(&s.card, &s.stage).picture()?;
            picture.save(&folder.join(format!("photo_{name}.png")))?;
            s.ui.textures.clear();
            continue;
        }
        save(&mut s, &folder.join(format!("{name}.png")))?;
    }
    Ok(())
}

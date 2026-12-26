//! Plays a scene without a window and saves what the user would see:
//! `cargo run --release -p nudgeling-stage --example shots -- <folder> <scene>... [options of the stage]`

use std::path::Path;
use std::time::Duration;

use egui::{Event, PointerButton, RawInput, pos2, vec2};
use glam::Vec2;
use nudgeling_figure::Gesture;
use nudgeling_protocol::{DaemonToStage, MouseButton, ScreenRect};
use nudgeling_render::gpu::Card;
use nudgeling_render::offscreen::Offscreen;
use nudgeling_stage::app::{
    first_rig,
    front::Front,
    painter::{Painter, UiPicture},
};
use nudgeling_stage::controller::Fate;
use nudgeling_stage::ui_model::UiEvent;
use nudgeling_stage::{Monitor, Options, PointerEvent, Request, Stage};
use nudgeling_stage_ui::Page;
use serde_json::json;

const STEP: f32 = 1.0 / 60.0;

struct Scene {
    stage: Stage,
    front: Front,
    painter: Painter,
    card: Card,
    pending: Vec<Event>,
    /// Where the mouse is.
    pointer: Vec2,
    picture: UiPicture,
}

impl Scene {
    fn tell(&mut self, message: serde_json::Value) -> Result<(), serde_json::Error> {
        self.stage
            .on_message(serde_json::from_value::<DaemonToStage>(message)?);
        Ok(())
    }

    fn play(&mut self, seconds: f32) {
        let mut left = seconds;
        while left > 0.0 {
            left -= STEP;
            self.stage.update(STEP, Some(self.pointer));
            let window = self.stage.window();
            let points = self.stage.ui().scale.max(0.1);
            #[allow(clippy::cast_precision_loss)]
            let size = vec2(window.width as f32, window.height as f32) / points;
            let input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
                events: std::mem::take(&mut self.pending),
                predicted_dt: STEP,
                ..RawInput::default()
            };
            let output = self.front.frame(&mut self.stage, input);
            self.picture.shapes = self
                .front
                .ctx
                .tessellate(output.shapes, output.pixels_per_point);
            self.picture.textures.append(output.textures_delta);
            self.picture.pixels_per_point = output.pixels_per_point;
            for request in self.stage.take_requests() {
                match request {
                    Request::LoadModel(path) => {
                        let rig = nudgeling_stage::app::load(&path)
                            .ok()
                            .map(|a| Box::new(a) as _);
                        self.stage.model_loaded(&path, rig);
                    }
                    Request::Inspect(job) => {
                        self.stage.inspected(nudgeling_stage::inspecting::run(&job));
                    }
                    _ => {}
                }
            }
            for message in self.stage.take_outgoing() {
                println!(
                    "  -> {}",
                    serde_json::to_string(&message)
                        .unwrap_or_default()
                        .chars()
                        .take(150)
                        .collect::<String>()
                );
            }
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    fn click(&mut self, button: MouseButton, at: Vec2) {
        self.stage.on_pointer(PointerEvent::Pressed(button), at);
        self.play(0.05);
        self.stage.on_pointer(PointerEvent::Released(button), at);
    }

    /// Clicks into the UI, in points of the window.
    #[allow(dead_code)]
    fn click_ui(&mut self, x: f32, y: f32) {
        let pos = pos2(x, y);
        self.pending.push(Event::PointerMoved(pos));
        for pressed in [true, false] {
            self.pending.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            self.play(0.05);
        }
    }

    fn press(&mut self, key: egui::Key) {
        self.pending.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }

    fn save(&mut self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let window = self.stage.window();
        let size = (window.width.unsigned_abs(), window.height.unsigned_abs());
        let texture = self.card.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.painter
            .paint(&self.card, &view, size, &self.stage, &self.picture);
        self.picture.textures.clear();
        Offscreen::read(&self.card, &texture)?
            .over([96, 122, 140])
            .save(path)?;
        println!("{} {window:?}", path.display());
        Ok(())
    }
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
        println!("{name}");
        let monitor = Monitor {
            rect: ScreenRect::new(0, 0, 1920, 1080),
            floor: 1040.0,
            scale: 1.0,
            is_primary: true,
        };
        let rig = first_rig(options.start_model().as_deref())?;
        let card = Card::headless(wgpu::PowerPreference::LowPower)?;
        let painter = Painter::new(
            &card,
            wgpu::TextureFormat::Rgba8Unorm,
            options.lean_graphics,
        );
        let mut s = Scene {
            stage: Stage::new(options.clone(), vec![monitor], rig),
            front: Front::new(),
            painter,
            card,
            pending: Vec::new(),
            pointer: Vec2::new(1200.0, 500.0),
            picture: UiPicture::default(),
        };
        s.stage.on_connected();
        s.play(1.5);
        let window = json!({"x": 700, "y": 600, "width": 700, "height": 300});
        match name.as_str() {
            "idle" => {}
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
            "doubt" | "smirk" | "squint" => {
                s.tell(json!({"type": "set_expression", "expression": name, "weight": 1.0, "fade_ms": 100}))?;
                s.play(0.5);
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
            "menu" | "field" | "text" | "together" | "figure" | "behaviour" | "weather" | "weather_place" | "about" | "voice" | "microphones" | "system" | "album" | "diary" | "wardrobe" | "tasks" | "four" | "more_figures" | "inspector" | "figures" => {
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
                    "catches": [{"name": "Alter Stiefel", "count": 3}, {"name": "", "count": 0}, {"name": "Goldfisch", "count": 1}, {"name": "", "count": 0}],
                    "firsts": [{"title": "Zusammen getanzt", "day": "24.12.2026"}, {"title": "Zusammen Ball gespielt"}],
                    "pages": [{"id": "2026-12-24", "day": "24.12.2026", "text": "Heute gab es Kuchen und du hast mich gestreichelt. Beim Ballspielen war ich viel zu langsam, aber gelacht haben wir trotzdem. Morgen übe ich!"}, {"id": "2026-12-23", "day": "23.12.2026", "text": "Ich hatte Besuch. Ein schöner Tag."}]}))?;
                #[allow(clippy::cast_precision_loss)]
                let at = {
                    let w = s.stage.window();
                    let f = s.stage.ui().figure;
                    Vec2::new(w.x as f32, w.y as f32) + f.center()
                };
                s.click(MouseButton::Right, at);
                s.play(0.3);
                let devices = json!({"type": "audio_devices", "outputs": [], "inputs": [
                    {"id": "a", "name": "Mikrofon (Realtek Audio)"},
                    {"id": "b", "name": "Mikrofonarray am Bildschirm im Arbeitszimmer (USB Audio Device)"}],
                    "input": {"id": "c", "name": "Kopfhörer (Headset)"}});
                match name.as_str() {
                    "field" => {}
                    "text" => {
                        let text = "Kannst du mir kurz helfen? Ich suche eine nette Idee für den zweiten Weihnachtstag, am liebsten draußen.\nUnd erinner mich um drei an den Kuchen.";
                        s.pending.push(Event::Text(text.to_owned()));
                    }
                    "together" => s.front.show_page(Page::Together),
                    "figure" => s.front.show_page(Page::Figure),
                    "behaviour" => s.front.show_page(Page::Behaviour),
                    "about" => s.front.show_page(Page::About),
                    "voice" => {
                        s.tell(json!({"type": "voice_status", "state": "ready", "can_listen": true, "thinks": true}))?;
                        s.tell(json!({"type": "shortcuts", "talk": "Maustaste 4", "layer": "Strg+Alt+U"}))?;
                        s.tell(devices.clone())?;
                        s.front.show_page(Page::Voice);
                    }
                    "microphones" => {
                        s.tell(devices.clone())?;
                        s.front.show_page(Page::Microphones);
                    }
                    "system" => s.front.show_page(Page::System),
                    "figures" => s.front.show_page(Page::Figures),
                    "inspector" => s.front.show_page(Page::Inspector),
                    "weather" => {
                        s.tell(json!({"type": "weather_place", "can_locate": true, "problem": "not_found"}))?;
                        s.front.show_page(Page::Weather);
                    }
                    "weather_place" => {
                        s.tell(json!({"type": "weather_place", "name": "Neustadt an der Weinstraße, Rheinland-Pfalz, Deutschland"}))?;
                        s.front.show_page(Page::Weather);
                    }
                    "album" => s.front.show_page(Page::Album),
                    "diary" => s.front.show_page(Page::Diary),
                    "wardrobe" => s.front.show_page(Page::Wardrobe),
                    "tasks" => s.front.show_page(Page::Tasks),
                    "four" => s.front.show_page(Page::Four),
                    "more_figures" => {
                        let figure = |title: &str, fan: bool| json!({"id": title, "title": title, "megabytes": 15, "is_fan_made": fan});
                        s.tell(json!({"type": "online_figures", "items": [
                            figure("Ada Kern", false), figure("Leo Winter", false), figure("Dr. Idris Vale", false),
                            figure("Mira Dämmerfrost", true), figure("Rem", true)]}))?;
                        s.front.show_page(Page::MoreFigures);
                    }
                    _ => s.front.show_page(Page::Home),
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
            // The ring of a middle click: "ring", "ring_food", "ring_games";
            // "_en" for English, "_edge" at the edge of the screen.
            ring if ring.starts_with("ring") => {
                let language = if ring.contains("_en") { "en" } else { "de" };
                s.tell(json!({"type": "stage_settings", "ui_language": language, "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 100,
                    "barge_in": false, "needs_name": false}))?;
                s.tell(json!({"type": "shortcuts", "layer": "Strg+Alt+U"}))?;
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
                let key = if ring.contains("_food") {
                    Some(egui::Key::Num2)
                } else if ring.contains("_games") {
                    Some(egui::Key::Num3)
                } else {
                    None
                };
                if let Some(key) = key {
                    s.press(key);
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
            "keepsakes" | "gifts" => {
                let items = if name == "gifts" { ["lantern", "shell", "cushion"] } else { ["cushion", "plant", "cup"] };
                s.tell(json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": false, "microphone": false,
                    "remembers_talks": false, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 100,
                    "barge_in": false, "needs_name": false}))?;
                let at = s.stage.window().x as f32 + s.stage.ui().figure.center().x;
                s.tell(json!({"type": "keepsakes", "items": items, "spot": {"x": at as i32, "y": 0}}))?;
            }
            // Something to read that is no bubble.
            "letter" | "plane" | "signpost" => {
                let look = if name == "signpost" { "sign" } else { "paper_plane" };
                s.tell(json!({"type": "show_note", "text": "Es ist 15:30 Uhr: Zeit für deinen Tee!", "duration_ms": 8000, "look": look}))?;
                if name == "plane" {
                    // On its way.
                    s.play(0.5);
                    s.save(&folder.join("plane.png"))?;
                    continue;
                }
                s.play(1.5);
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
            "firefly" => {
                s.tell(json!({"type": "chase_pointer", "seconds": 40, "firefly": true}))?;
                s.play(1.2);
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
                s.save(&folder.join(format!("{name}.png")))?;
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
                s.save(&folder.join(format!("{name}.png")))?;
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
                s.save(&folder.join(format!("{name}.png")))?;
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
                s.save(&folder.join(format!("{name}.png")))?;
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
                s.save(&folder.join(format!("{name}.png")))?;
                continue;
            }
            "die_rolls" | "die" | "dice" => {
                let numbers = if name == "dice" { vec![1, 4, 6] } else { vec![5] };
                s.tell(json!({"type": "roll_dice", "numbers": numbers}))?;
                s.play(if name == "die_rolls" { 0.5 } else { 2.6 });
                s.tell(json!({"type": "show_bubble", "text": "Der Würfel zeigt eine 5!", "duration_ms": 8000}))?;
                s.play(0.4);
                s.save(&folder.join(format!("{name}.png")))?;
                continue;
            }
            "fling_wind_up" | "fling_away" => {
                s.tell(json!({"type": "play_gesture", "gesture": "fling_away"}))?;
                s.play(if name == "fling_away" { 0.55 } else { 0.27 });
                s.save(&folder.join(format!("{name}.png")))?;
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
            thing if thing.ends_with(".glb") => {
                let things = json!({"type": "things", "worn": "a", "items": [{"name": "a", "title": "a", "file": thing}]});
                s.tell(things)?;
                s.play(0.5);
                s.save(&folder.join("thing.png"))?;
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
            "ball" | "throw" => {
                s.tell(json!({"type": "play_ball", "skill": 1.0}))?;
                s.play(if name == "ball" { 0.0 } else { 0.9 });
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
            // Pushes the bed in, hops, lies, pulls the blanket up, sleeps, fades.
            "bed" | "hop" | "lie" | "cover" | "sleep" | "asleep" => {
                s.tell(json!({"type": "start_activity", "activity": "sleep"}))?;
                s.play(match name.as_str() {
                    "bed" => 3.8,
                    "hop" => 5.3,
                    "lie" => 5.75,
                    "cover" => 6.5,
                    "sleep" => 26.0,
                    _ => 75.0,
                });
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
            s.save(&folder.join(format!("{name}_falls.png")))?;
            s.play(4.0);
        }
        if !name.contains('@') {
            s.play(1.1);
        }
        if is_photo {
            let mut painter = Painter::new(&s.card, wgpu::TextureFormat::Rgba8Unorm, false);
            let picture = painter.photo(&s.card, &s.stage).picture()?;
            picture.save(&folder.join(format!("photo_{name}.png")))?;
            s.picture.textures.clear();
            continue;
        }
        s.save(&folder.join(format!("{name}.png")))?;
    }
    Ok(())
}

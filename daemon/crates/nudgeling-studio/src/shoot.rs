//! Films one part of the story on the virtual screen.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail, ensure};
use glam::{Vec2, vec2};
use nudgeling_protocol::{FoleySound, Language, MouseButton, ScreenRect, StageToDaemon};
use nudgeling_stage::controller::Fate;
use nudgeling_stage::figures::Figures;
use nudgeling_stage::ui_model::UiEvent;
use nudgeling_stage::{Monitor, Options};
use nudgeling_voice::visemes::LipSync;
use serde_json::{Value, json};

use crate::actor::Actor;
use crate::picture::{Image, Layer, View, compose};
use crate::props::{self, MARGIN};
use crate::sound::Track;
use crate::story::{Action, Part, Shape, Story};

pub const FPS: f32 = 30.0;
/// The virtual screen has this many pixels for each one that a story counts:
/// 3840x2160 with 200 %, so that the camera can go close.
pub const DENSE: f32 = 2.0;
pub const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);
/// Above the taskbar.
const FLOOR: f32 = 1040.0;
/// So long a click is seen.
const CLICK: f32 = 0.45;

/// The size of the film, and which rows of it show the screen.
pub const fn format(shape: Shape) -> (usize, usize, usize, usize) {
    match shape {
        Shape::Wide => (1920, 1080, 0, 1080),
        Shape::Tall => (1080, 1920, 250, 1240),
    }
}

/// Slow at both ends.
fn ease(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * 2.0f32.mul_add(-share, 3.0)
}

/// Something on its way.
#[derive(Debug, Clone, Copy)]
struct Way<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    begins: f32,
    lasts: f32,
}

impl<const N: usize> Way<N> {
    const fn rest(at: [f32; N]) -> Self {
        Self {
            from: at,
            to: at,
            begins: 0.0,
            lasts: 0.0,
        }
    }

    fn at(&self, now: f32) -> [f32; N] {
        if self.lasts <= 0.0 {
            return self.to;
        }
        let share = ease((now - self.begins) / self.lasts);
        std::array::from_fn(|i| (self.to[i] - self.from[i]).mul_add(share, self.from[i]))
    }

    fn go(&mut self, now: f32, to: [f32; N], lasts: f32) {
        *self = Self {
            from: self.at(now),
            to,
            begins: now,
            lasts,
        };
    }
}

struct Window {
    image: Image,
    size: Vec2,
    at: Way<2>,
    /// 0 = closed, 1 = open.
    open: Way<1>,
}

/// What goes on until something else happens.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Link {
    None,
    /// It sits on this window, so far from its left edge.
    Sits(usize, f32),
    /// It runs after this window.
    Follows(usize),
    /// It is squeezed between these two.
    Between(usize, usize),
    /// This window shoves it aside.
    Shoved(usize),
}

/// A window that is being pushed by it.
struct Push {
    window: usize,
    to: f32,
    lasts: f32,
    begins: Option<f32>,
}

struct Shot<'a> {
    part: &'a Part,
    shape: Shape,
    actors: Vec<Actor>,
    windows: Vec<Window>,
    /// The windows lie in front of the figure.
    is_behind: bool,
    settings: Value,
    link: Link,
    is_caught: bool,
    push: Option<Push>,
    now: f32,
    /// What is still to come, with its time.
    due: Vec<(f32, Action)>,
    mouse: Way<2>,
    has_mouse: bool,
    clicked: Option<(f32, Vec2)>,
    camera: Way<3>,
    /// The camera goes along with the figure.
    goes_along: bool,
    track: Track,
    is_rolling: bool,
    frame: u32,
}

/// Turns the pixels of a story into those of the virtual screen.
fn enlarge(value: &mut Value) {
    const PLACES: [&str; 12] = [
        "x",
        "y",
        "width",
        "height",
        "left",
        "right",
        "edge",
        "distance_px",
        "speed_px_per_s",
        "cell_px",
        "radius_px",
        "floor_y",
    ];
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                if PLACES.contains(&name.as_str())
                    && let Some(number) = value.as_f64()
                {
                    let number = number * f64::from(DENSE);
                    *value = if name == "speed_px_per_s" {
                        json!(number)
                    } else {
                        json!(number.round() as i64)
                    };
                } else {
                    enlarge(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(enlarge),
        _ => {}
    }
}

fn number(action: &Action, i: usize) -> Result<f32> {
    let number = action.get(i).and_then(Value::as_f64);
    number
        .map(|n| n as f32)
        .with_context(|| format!("a number is missing in {action:?}"))
}

fn number_or(action: &Action, i: usize, or: f32) -> f32 {
    number(action, i).unwrap_or(or)
}

fn word(action: &Action, i: usize) -> Result<&str> {
    let word = action.get(i).and_then(Value::as_str);
    word.with_context(|| format!("a word is missing in {action:?}"))
}

/// Which window, counted from 1.
fn window(action: &Action, i: usize) -> Result<usize> {
    let n = number(action, i)? as usize;
    ensure!(n > 0, "windows are counted from 1: {action:?}");
    Ok(n - 1)
}

fn point(at: Vec2) -> Value {
    json!({"x": at.x.round() as i32, "y": at.y.round() as i32})
}

fn walk(x: f32, how: &str, speed: f32) -> Value {
    json!({"type": "move_avatar", "action_id": 0, "speed_px_per_s": speed,
        "target": point(vec2(x, FLOOR)), "locomotion": how})
}

impl<'a> Shot<'a> {
    fn new(
        story: &Story,
        part: &'a Part,
        shape: Shape,
        avatars: &Path,
        work: &Path,
    ) -> Result<Self> {
        let size = SCREEN * DENSE;
        let monitor = Monitor {
            rect: ScreenRect::new(0, 0, size.x as i32, size.y as i32),
            floor: FLOOR * DENSE,
            scale: DENSE,
            is_primary: true,
        };
        let mut settings = json!({"type": "stage_settings", "ragdoll_falls": false, "nudges_windows": true, "microphone": true,
            "remembers_talks": true, "quiet_hours": {"from": 0, "to": 0}, "volume": 100, "figure_size": 125, "barge_in": true,
            "needs_name": false, "ui_language": "en", "figure_language": "en", "foley": true, "noises": true,
            "figure_voice": "ono_anna"});
        for (name, value) in &part.settings {
            settings[name] = value.clone();
        }
        let mut actors = Vec::new();
        let count = if part.guest { 2 } else { 1 };
        for (i, role) in story.cast.iter().enumerate().take(count) {
            let options = Options {
                figure: Some(role.figure.clone()),
                figures: Figures::new(avatars.to_owned()),
                guest: i > 0,
                ..Options::default()
            };
            actors.push(Actor::new(options, monitor, &avatars.join(&role.figure))?);
        }
        let windows = part.windows.iter().map(|(what, x, y, width, height)| {
            Ok(Window {
                image: Image::read(&work.join("props").join(props::file(what, *width, *height)))?,
                size: vec2(*width, *height),
                at: Way::rest([*x, *y]),
                open: Way::rest([1.0]),
            })
        });
        let start = match shape {
            Shape::Wide => part.camera,
            Shape::Tall => part.tall.unwrap_or([part.stand, 1080.0, 1.0]),
        };
        let mut shot = Self {
            windows: windows.collect::<Result<_>>()?,
            part,
            shape,
            actors,
            is_behind: false,
            settings,
            link: Link::None,
            is_caught: false,
            push: None,
            now: 0.0,
            due: Vec::new(),
            mouse: Way::rest(part.mouse.unwrap_or([1900.0, 200.0])),
            has_mouse: part.mouse.is_some(),
            clicked: None,
            camera: Way::rest(start),
            goes_along: shape == Shape::Tall && part.tall.is_none(),
            track: Track::default(),
            is_rolling: false,
            frame: 0,
        };
        shot.settle(1.0)?;
        for i in 0..shot.actors.len() {
            let settings = shot.settings.clone();
            shot.tell(i, settings)?;
        }
        shot.tell(
            0,
            json!({"type": "voice_status", "state": "ready", "can_listen": true, "thinks": true}),
        )?;
        shot.tell(
            0,
            json!({"type": "bond", "title": "good friends", "days": 12, "progress": 0.6}),
        )?;
        if !part.wings {
            shot.tell(
                0,
                json!({"type": "switch_garment", "id": "part:snowwhite wings", "on": false}),
            )?;
        }
        shot.tell(0, walk(part.stand, "teleport", 0.0))?;
        shot.tell(0, json!({"type": "look_at", "target": {"kind": "user"}}))?;
        shot.settle(1.5)?;
        Ok(shot)
    }

    /// Says something to one of them, in the pixels of the story.
    fn tell(&mut self, who: usize, mut message: Value) -> Result<()> {
        enlarge(&mut message);
        // The figure is as many pixels high on every screen, whatever its scale.
        if let Some(size) = message.get("figure_size").and_then(Value::as_f64) {
            message["figure_size"] = json!((size * f64::from(DENSE)).min(255.0).round() as u8);
        }
        let actor = self
            .actors
            .get_mut(who)
            .context("the visitor is not here")?;
        actor.tell(message)
    }

    /// Time that is not in the film.
    fn settle(&mut self, seconds: f32) -> Result<()> {
        let frames = (seconds * FPS).round() as u32;
        for _ in 0..frames {
            self.advance()?;
        }
        Ok(())
    }

    fn corner(&self, window: usize) -> Result<Vec2> {
        let window = self
            .windows
            .get(window)
            .context("no window of this number")?;
        Ok(Vec2::from(window.at.at(self.now)))
    }

    fn later(&mut self, seconds: f32, action: Value) {
        if let Value::Array(action) = action {
            self.due.push((self.now + seconds, action));
        }
    }

    /// Where an action means: two numbers, `"head"`, or words of the menu.
    /// Also the place of the next argument.
    fn place(&self, action: &Action, i: usize) -> Result<(Vec2, usize)> {
        let Some(name) = action.get(i).and_then(Value::as_str) else {
            return Ok((vec2(number(action, i)?, number(action, i + 1)?), i + 2));
        };
        let host = &self.actors[0];
        let at = if name == "head" {
            host.head()
        } else {
            host.find(name).with_context(|| {
                format!(
                    "{name:?} is not in the menu, only {:?}",
                    host.words().collect::<Vec<_>>()
                )
            })?
        };
        Ok((at / DENSE, i + 1))
    }

    /// Does what the story wants now. `film/README.md` lists all of it.
    fn act(&mut self, action: &Action) -> Result<()> {
        let what = word(action, 1)?.to_owned();
        let (who, what) = match what.split_once('.') {
            Some(("guest", what)) => (1, what.to_owned()),
            _ => (0, what),
        };
        match what.as_str() {
            "tell" => {
                let message = action.get(2).context("no message")?.clone();
                self.tell(who, message)?;
            }
            "gesture" => self.tell(
                who,
                json!({"type": "play_gesture", "gesture": word(action, 2)?}),
            )?,
            "face" => self.tell(
                who,
                json!({"type": "set_expression", "expression": word(action, 2)?,
                "weight": number_or(action, 3, 0.8), "fade_ms": 200}),
            )?,
            "posture" => self.tell(
                who,
                json!({"type": "set_posture", "posture": word(action, 2)?}),
            )?,
            "attention" => self.tell(
                who,
                json!({"type": "set_attention", "attention": word(action, 2)?}),
            )?,
            "bubble" => self.tell(
                who,
                json!({"type": "show_bubble", "text": word(action, 2)?,
                "duration_ms": (number_or(action, 3, 3.0) * 1000.0) as u32}),
            )?,
            "look" => {
                let target = match action.get(2).and_then(Value::as_str) {
                    Some("friend") => {
                        let friend = self.actors.get(1 - who).context("nobody is here")?;
                        json!({"kind": "friend", "point": point(friend.head() / DENSE)})
                    }
                    Some(kind) => json!({"kind": kind}),
                    None => {
                        json!({"kind": "screen", "point": point(vec2(number(action, 2)?, number(action, 3)?))})
                    }
                };
                self.tell(who, json!({"type": "look_at", "target": target}))?;
            }
            "walk" => {
                self.link = Link::None;
                self.tell(
                    who,
                    walk(number(action, 2)?, "walk", number_or(action, 3, 0.0)),
                )?;
            }
            "place" => {
                self.link = Link::None;
                // A visitor has to come in from the side.
                let (how, speed) = if who == 0 {
                    ("teleport", 0.0)
                } else {
                    ("walk", 720.0)
                };
                self.tell(who, walk(number(action, 2)?, how, speed))?;
            }
            "start" => {
                let mut message = json!({"type": "start_activity", "activity": word(action, 2)?});
                if action.len() > 3 {
                    message["at"] = point(vec2(number(action, 3)?, number_or(action, 4, FLOOR)));
                }
                if let Some(film) = action.get(5) {
                    message["show"] = json!({"film": film, "side": "right"});
                }
                self.tell(who, message)?;
            }
            "stop" => self.tell(who, json!({"type": "stop_activity"}))?,
            "handstand" => {
                let fate = Fate {
                    gets_up: true,
                    holds_s: number_or(action, 2, 2.5),
                    falls: false,
                };
                let actor = self
                    .actors
                    .get_mut(who)
                    .context("the visitor is not here")?;
                actor
                    .stage
                    .stand_on_hands(nudgeling_figure::Gesture::Handstand, fate);
            }
            "settings" => {
                let change = action
                    .get(2)
                    .and_then(Value::as_object)
                    .context("no settings")?;
                for (name, value) in change {
                    self.settings[name] = value.clone();
                }
                let settings = self.settings.clone();
                self.tell(0, settings)?;
            }
            // Windows.
            "sit" | "lie" => {
                let (index, x) = (window(action, 2)?, number(action, 3)?);
                let at = self.corner(index)?;
                self.link = Link::Sits(index, x);
                self.tell(
                    0,
                    json!({"type": "sit_on_window", "window": index + 1,
                    "seat": point(at + vec2(x, 0.0)), "lies": what == "lie"}),
                )?;
            }
            "lean" => {
                let (index, side) = (window(action, 2)?, word(action, 3)?);
                let at = self.corner(index)?;
                let x = if side == "right" {
                    at.x
                } else {
                    at.x + self.windows[index].size.x
                };
                self.tell(0, json!({"type": "lean_on_window", "window": index + 1, "at": point(vec2(x, FLOOR)),
                    "side": side, "sits": action.get(4).is_some()}))?;
            }
            "down" => {
                // From its window to the floor: by "jump", "climb" or "rope".
                let index = window(action, 2)?;
                let at = self.corner(index)?;
                let size = self.windows[index].size;
                let x = number(action, 4)?;
                let edge = if x < size.x / 2.0 {
                    at.x
                } else {
                    at.x + size.x
                };
                self.link = Link::None;
                self.tell(0, json!({"type": "explore_window", "window": index + 1, "seat": point(at + vec2(x, 0.0)),
                    "edge": point(vec2(edge, at.y)), "height": (FLOOR - at.y) as i32, "descent": word(action, 3)?}))?;
            }
            "peek" => {
                let index = window(action, 2)?;
                let (at, size) = (self.corner(index)?, self.windows[index].size);
                self.tell(0, json!({"type": "peek_over_window", "window": index + 1,
                    "rect": {"x": at.x as i32, "y": at.y as i32, "width": size.x as i32, "height": size.y as i32},
                    "spot": point(at + vec2(number(action, 3)?, 0.0))}))?;
            }
            "push" => {
                let (index, distance) = (window(action, 2)?, number(action, 3)?);
                let lasts = number_or(action, 4, 2.0);
                let (at, size) = (self.corner(index)?, self.windows[index].size);
                self.push = Some(Push {
                    window: index,
                    to: at.x + distance,
                    lasts,
                    begins: None,
                });
                self.tell(0, json!({"type": "push_window", "action_id": 2, "window": index + 1,
                    "window_rect": {"x": at.x as i32, "y": at.y as i32, "width": size.x as i32, "height": size.y as i32},
                    "direction": if distance > 0.0 { "right" } else { "left" },
                    "distance_px": distance.abs() as i32, "duration_ms": (lasts * 1000.0) as u32, "effort": 0.6}))?;
            }
            "gone" => {
                // Its window is taken away from under or beside it.
                let index = window(action, 2)?;
                self.link = Link::None;
                self.tell(
                    0,
                    json!({"type": "leave_seat", "window": index + 1, "window_gone": true,
                    "stumbles": action.get(3).is_some()}),
                )?;
            }
            "close" | "open" => {
                let (index, now) = (window(action, 2)?, self.now);
                let to = if what == "open" { 1.0 } else { 0.0 };
                let window = self
                    .windows
                    .get_mut(index)
                    .context("no window of this number")?;
                window.open.go(now, [to], number_or(action, 3, 0.2));
            }
            "move" | "drag" => {
                let (index, now) = (window(action, 2)?, self.now);
                let by = vec2(number(action, 3)?, number(action, 4)?);
                let lasts = number_or(action, 5, 1.0);
                let to = self.corner(index)? + by;
                self.windows[index].at.go(now, to.into(), lasts);
                if what == "drag" {
                    let to = Vec2::from(self.mouse.at(now)) + by;
                    self.mouse.go(now, to.into(), lasts);
                }
            }
            "front" => {
                let index = window(action, 2)?;
                ensure!(
                    index + 1 == self.windows.len(),
                    "only the last window is in front"
                );
            }
            "behind" => self.is_behind = action.get(2).and_then(Value::as_bool).unwrap_or(true),
            "follow" => self.link = Link::Follows(window(action, 2)?),
            "between" => self.link = Link::Between(window(action, 2)?, window(action, 3)?),
            "shoved" => self.link = Link::Shoved(window(action, 2)?),
            "free" => self.link = Link::None,
            // Mouse and keys.
            "mouse" => {
                let (to, next) = self.place(action, 2)?;
                self.has_mouse = true;
                self.mouse
                    .go(self.now, to.into(), number_or(action, next, 0.6));
            }
            "hide_mouse" => self.has_mouse = false,
            "click" | "right_click" | "middle_click" => {
                // Goes there first, if it says where.
                let mut wait = 0.0;
                if action.len() > 2 {
                    let (to, next) = self.place(action, 2)?;
                    self.has_mouse = true;
                    wait = number_or(action, next, 0.5);
                    self.mouse.go(self.now, to.into(), wait);
                }
                let button = match what.as_str() {
                    "click" => "left",
                    "right_click" => "right",
                    _ => "middle",
                };
                self.later(wait + 0.05, json!([0, "press", button]));
                self.later(wait + 0.14, json!([0, "release", button]));
            }
            "press" | "release" => {
                let button: MouseButton =
                    serde_json::from_value(json!(word(action, 2).unwrap_or("left")))?;
                let at = Vec2::from(self.mouse.at(self.now));
                if what == "press" {
                    self.clicked = Some((self.now, at));
                }
                self.actors[0].button(button, what == "press", at * DENSE);
            }
            "type" => {
                let each = number_or(action, 3, 0.05);
                for (i, letter) in word(action, 2)?.to_owned().chars().enumerate() {
                    self.later(i as f32 * each, json!([0, "letter", letter.to_string()]));
                }
            }
            "letter" => self.actors[0].type_text(word(action, 2)?),
            "key" => {
                let name = word(action, 2)?;
                let key = egui::Key::from_name(name).with_context(|| format!("no key {name}"))?;
                self.actors[0].key(key);
            }
            "page" => {
                let name = word(action, 2)?;
                let page = nudgeling_stage_ui::Page::ALL
                    .into_iter()
                    .find(|p| format!("{p:?}") == name);
                let page = page.with_context(|| format!("the menu has no page {name}"))?;
                self.actors[0].stage.on_ui(UiEvent::MenuWanted(page));
            }
            "wheel" => self.actors[0].stage.on_ui(UiEvent::RingWanted),
            "food" => {
                let food = serde_json::from_value(json!(word(action, 2)?))?;
                self.actors[0]
                    .stage
                    .on_message(nudgeling_protocol::DaemonToStage::TakeFood { food });
            }
            "camera" | "tall" => {
                let is_mine = (what == "tall") == (self.shape == Shape::Tall);
                if is_mine {
                    let to = [number(action, 2)?, number(action, 3)?, number(action, 4)?];
                    self.goes_along = false;
                    self.camera.go(self.now, to, number_or(action, 5, 1.2));
                }
            }
            "sound" => {
                let sound: FoleySound = serde_json::from_value(json!(word(action, 2)?))?;
                self.sound(sound);
            }
            _ => bail!("nobody knows how to do {what:?}"),
        }
        Ok(())
    }

    fn sound(&mut self, sound: FoleySound) {
        if self.is_rolling {
            self.track.effect(sound, self.now);
        }
    }

    /// What a connected daemon would answer.
    fn answer(&mut self, who: usize, told: StageToDaemon) -> Result<()> {
        match told {
            StageToDaemon::Foley { sound } => self.sound(sound),
            StageToDaemon::WindowContactReached { .. } => {
                // It has its hands on the window: from now on both move.
                if let Some(push) = self.push.as_mut().filter(|p| p.begins.is_none()) {
                    push.begins = Some(self.now);
                    let (index, to, lasts) = (push.window, push.to, push.lasts);
                    let y = self.corner(index)?.y;
                    self.windows[index].at.go(self.now, [to, y], lasts);
                }
            }
            told @ StageToDaemon::ChangeSettings { .. } if who == 0 => {
                let change = serde_json::to_value(told)?;
                for (name, value) in change.as_object().into_iter().flatten() {
                    if name != "type" && !value.is_null() {
                        self.settings[name] = value.clone();
                    }
                }
                let settings = self.settings.clone();
                self.tell(0, settings)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// The windows that it touches move with it, or it with them.
    fn hold_together(&mut self) -> Result<()> {
        let middle = self.actors[0].stage.anchor() / DENSE;
        if let Some(push) = &self.push
            && let Some(begins) = push.begins
        {
            let (index, to, lasts) = (push.window, push.to, push.lasts);
            let share = (self.now - begins) / lasts;
            let (at, size) = (self.corner(index)?, self.windows[index].size);
            let speed = (to - at.x).abs() / lasts;
            self.tell(0, json!({"type": "window_moved", "action_id": 2, "window": index + 1,
                "window_rect": {"x": at.x as i32, "y": at.y as i32, "width": size.x as i32, "height": size.y as i32},
                "progress": share.clamp(0.0, 1.0), "velocity_px_per_s": speed * DENSE}))?;
            if share >= 1.0 {
                self.push = None;
                self.tell(
                    0,
                    json!({"type": "release_window", "action_id": 2, "outcome": "completed"}),
                )?;
            }
        }
        match self.link {
            Link::None => {}
            Link::Sits(index, x) => {
                let way = self.windows[index].at;
                if way.lasts > 0.0 && self.now <= way.begins + way.lasts + 0.1 {
                    let seat = self.corner(index)? + vec2(x, 0.0);
                    self.tell(
                        0,
                        json!({"type": "seat_moved", "window": index + 1, "seat": point(seat)}),
                    )?;
                }
            }
            Link::Follows(index) => {
                if self.frame.is_multiple_of(8) {
                    let x = self.corner(index)?.x + self.windows[index].size.x / 2.0;
                    self.tell(0, walk(x, "walk", 420.0))?;
                }
            }
            Link::Between(left, right) => {
                let from = self.corner(left)?.x + self.windows[left].size.x;
                let to = self.corner(right)?.x;
                // As wide as it is.
                let room = self.actors[0].stage.height_px() / DENSE * 0.5;
                if to - from < room {
                    self.is_caught = true;
                    self.tell(
                        0,
                        json!({"type": "squeeze_between", "left": from, "right": to}),
                    )?;
                } else if self.is_caught {
                    self.is_caught = false;
                    self.tell(0, json!({"type": "squeeze_ends"}))?;
                }
            }
            Link::Shoved(index) => {
                let (left, width) = (self.corner(index)?.x, self.windows[index].size.x);
                let is_right = left + width / 2.0 < middle.x;
                let edge = if is_right { left + width } else { left };
                let half = self.actors[0].stage.height_px() / DENSE * 0.17;
                if (edge - middle.x).abs() < half {
                    let to = if is_right { "right" } else { "left" };
                    self.tell(0, json!({"type": "shove_aside", "edge": edge, "to": to}))?;
                }
            }
        }
        Ok(())
    }

    /// One picture further.
    fn advance(&mut self) -> Result<()> {
        self.now += 1.0 / FPS;
        self.frame += 1;
        self.due.sort_by(|a, b| a.0.total_cmp(&b.0));
        while self.due.first().is_some_and(|(at, _)| *at <= self.now) {
            let (_, action) = self.due.remove(0);
            self.act(&action)
                .with_context(|| format!("{}: {action:?}", self.part.name))?;
        }
        self.hold_together()?;
        let pointer = Vec2::from(self.mouse.at(self.now)) * DENSE;
        for who in 0..self.actors.len() {
            let is_seen = self.has_mouse && who == 0;
            // As smooth as in the program.
            for _ in 0..2 {
                self.actors[who].step(0.5 / FPS, pointer, is_seen);
            }
            for told in std::mem::take(&mut self.actors[who].told) {
                self.answer(who, told)?;
            }
        }
        if self.goes_along {
            let head = self.actors[0].stage.anchor() / DENSE;
            let [x, y, zoom] = self.camera.to;
            self.camera.to = [(head.x - x).mul_add(0.06, x), y, zoom];
        }
        Ok(())
    }

    fn view(&self) -> View {
        let (width, _, top, height) = format(self.shape);
        let [x, y, zoom] = self.camera.at(self.now);
        // With a zoom of 1 the whole height of the screen is seen.
        let step = SCREEN.y / height as f32 / zoom.max(1.0);
        let half = vec2(width as f32, height as f32) * step / 2.0;
        let middle = vec2(x, y).clamp(half, SCREEN - half);
        View {
            from: (middle - half) * DENSE,
            step: step * DENSE,
            top,
            height,
        }
    }

    fn picture(&mut self, set: &Set, frame: &mut Vec<u8>) -> Result<()> {
        frame.clone_from(&set.frame);
        let mut figures = Vec::new();
        for actor in &mut self.actors {
            figures.push(actor.picture()?);
        }
        let mut layers = vec![Layer {
            image: &set.back,
            at: Vec2::ZERO,
            opacity: 1.0,
            scale: 1.0,
        }];
        let windows = self.windows.iter().map(|w| {
            let [open] = w.open.at(self.now);
            // It grows a little while it opens.
            let scale = 0.06f32.mul_add(open, 0.94);
            let from = Vec2::from(w.at.at(self.now)) - Vec2::splat(MARGIN);
            let whole = w.size + Vec2::splat(2.0 * MARGIN);
            Layer {
                image: &w.image,
                at: (from + whole * (1.0 - scale) / 2.0) * DENSE,
                opacity: open,
                scale,
            }
        });
        let figures = figures.iter().map(|(image, at)| Layer {
            image,
            at: *at,
            opacity: 1.0,
            scale: 1.0,
        });
        if self.is_behind {
            layers.extend(figures);
            layers.extend(windows);
        } else {
            layers.extend(windows);
            layers.extend(figures);
        }
        if self.has_mouse {
            if let Some((begins, at)) = self.clicked {
                let share = (self.now - begins) / CLICK;
                if share < 1.0 {
                    let scale = 0.8f32.mul_add(share, 0.3);
                    let half = set.ring.width as f32 * scale / 2.0;
                    let at = at * DENSE - Vec2::splat(half);
                    layers.push(Layer {
                        image: &set.ring,
                        at,
                        opacity: 1.0 - share,
                        scale,
                    });
                }
            }
            let at = Vec2::from(self.mouse.at(self.now)) - vec2(4.0, 2.0);
            layers.push(Layer {
                image: &set.pointer,
                at: at * DENSE,
                opacity: 1.0,
                scale: 1.0,
            });
        }
        compose(frame, format(self.shape).0, self.view(), &layers);
        Ok(())
    }
}

/// What is the same in all pictures.
struct Set {
    back: Image,
    pointer: Image,
    ring: Image,
    /// What is seen beside the screen in a tall film.
    frame: Vec<u8>,
}

impl Set {
    fn new(work: &Path, shape: Shape) -> Result<Self> {
        let props = work.join("props");
        let (width, height, ..) = format(shape);
        let mut frame = vec![0; width * height * 3];
        if shape == Shape::Tall {
            let around = Image::read(&props.join("around.png"))?;
            let view = View {
                from: Vec2::ZERO,
                step: 1.0,
                top: 0,
                height,
            };
            let layer = Layer {
                image: &around,
                at: Vec2::ZERO,
                opacity: 1.0,
                scale: 1.0,
            };
            compose(&mut frame, width, view, &[layer]);
        }
        Ok(Self {
            back: Image::read(&props.join("back.png"))?,
            pointer: Image::read(&props.join("pointer.png"))?,
            ring: Image::ring(120),
            frame,
        })
    }
}

/// Films a part; with `at` only the picture at that second, as `<part>@<at>.png`.
pub fn shoot(
    story: &Story,
    part: &str,
    shape: Shape,
    (avatars, work): (&Path, &Path),
    at: Option<f32>,
) -> Result<()> {
    let part = story.part(part)?;
    let (lines, seconds) = part.timing(work)?;
    let set = Set::new(work, shape)?;
    let mut shot = Shot::new(story, part, shape, avatars, work)?;
    let begin = shot.now;
    shot.due.extend(
        part.before
            .iter()
            .map(|a| Ok((begin + number(a, 0)?, a.clone())))
            .collect::<Result<Vec<_>>>()?,
    );
    shot.settle(part.settle)?;

    // The clock starts with the first picture.
    let shift = shot.now;
    shot.now = 0.0;
    for (at, _) in &mut shot.due {
        *at -= shift;
    }
    shot.mouse.begins -= shift;
    shot.camera.begins -= shift;
    for window in &mut shot.windows {
        window.at.begins -= shift;
        window.open.begins -= shift;
    }
    if let Some(push) = &mut shot.push {
        push.begins = push.begins.map(|at| at - shift);
    }
    shot.is_rolling = true;
    for action in &part.acts {
        shot.due.push((number(action, 0)?, action.clone()));
    }
    for (id, spoken) in (1u64..).zip(&lines) {
        for action in &spoken.line.acts {
            shot.due
                .push((spoken.at + number(action, 0)?, action.clone()));
        }
        let who = story.role(spoken.line)?;
        let text = spoken.line.en.join(" ");
        let prefix = if who == 0 { "" } else { "guest." };
        let mut add = |at: f32, message: Value| {
            shot.due
                .push((at, vec![json!(0), json!(format!("{prefix}tell")), message]));
        };
        if spoken.sound.exists() {
            let pcm = nudgeling_voice::wav::decode(&std::fs::read(&spoken.sound)?)?;
            let frames = LipSync::new(&text).push(&pcm);
            let beats = nudgeling_daemon::beats::of(&text, Language::En, 100, 1.0);
            add(
                spoken.at,
                json!({"type": "speech_beats", "utterance_id": id, "beats": beats}),
            );
            add(
                spoken.at,
                json!({"type": "speak_viseme", "utterance_id": id, "frames": frames}),
            );
            shot.track.voice(&pcm, spoken.at);
        }
    }

    let (width, height, ..) = format(shape);
    let mut frame = Vec::new();
    if let Some(at) = at {
        shot.settle(at)?;
        shot.picture(&set, &mut frame)?;
        let folder = work.join("look");
        std::fs::create_dir_all(&folder)?;
        let file = folder.join(format!("{}_{}_{at}.png", part.name, shape.name()));
        let image = image::RgbImage::from_raw(width as u32, height as u32, frame);
        image.context("no picture")?.save(&file)?;
        println!("{}", file.display());
        return Ok(());
    }
    let folder = work.join(shape.name());
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{}.mp4", part.name));
    let mut ffmpeg = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
        ])
        .args([
            "-s",
            &format!("{width}x{height}"),
            "-r",
            &FPS.to_string(),
            "-i",
            "-",
        ])
        .args([
            "-c:v", "libx264", "-preset", "fast", "-crf", "15", "-pix_fmt", "yuv420p",
        ])
        .arg(&file)
        .stdin(Stdio::piped())
        .spawn()
        .context("ffmpeg does not start")?;
    let mut pipe = ffmpeg.stdin.take().context("ffmpeg does not listen")?;
    for _ in 0..(seconds * FPS).round() as u32 {
        shot.advance()?;
        shot.picture(&set, &mut frame)?;
        pipe.write_all(&frame)?;
    }
    drop(pipe);
    ensure!(ffmpeg.wait()?.success(), "ffmpeg failed");
    shot.track
        .save(&folder.join(format!("{}.wav", part.name)), seconds)?;
    println!("{} {seconds:.1} s", part.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_is_slow_at_both_ends_and_arrives() {
        let mut way = Way::rest([0.0]);
        way.go(1.0, [10.0], 2.0);
        assert!(way.at(1.2)[0] < 0.5);
        assert!((way.at(2.0)[0] - 5.0).abs() < 0.01);
        assert!((way.at(9.0)[0] - 10.0).abs() < 0.001);
    }

    #[test]
    fn places_get_the_pixels_of_the_screen_but_nothing_else_does() {
        let mut message = json!({"type": "sit_on_window", "window": 1, "seat": {"x": 10, "y": 20}});
        enlarge(&mut message);
        assert_eq!(
            message,
            json!({"type": "sit_on_window", "window": 1, "seat": {"x": 20, "y": 40}})
        );
    }
}

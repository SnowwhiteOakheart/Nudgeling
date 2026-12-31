//! The stage in a room of fixed size.
//!
//! For the behaviour the room is a monitor without any windows, wide enough for
//! bed and sofa. The screen shows the middle of it, where the figure stands and
//! may walk with room for wings and arms; for its furniture the picture steps
//! back. It is drawn as finely as the real screen is.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use egui::{Event, PointerButton, RawInput, pos2};
use glam::{Vec2, vec2};
use jiff::ZonedDateTime;
use nudgeling_brain::companion::Now;
use nudgeling_figure::avatar::Avatar;
use nudgeling_protocol::{
    DaemonToStage, Food, Locomotion, MouseButton, ScreenPoint, ScreenRect, UiLanguage,
};
use nudgeling_render::backdrop::{Backdrop, Look};
use nudgeling_render::gpu::{Card, Gpu, GpuError};
use nudgeling_render::offscreen::{self, Offscreen, Picture};
use nudgeling_stage::app::front::{Fine, Front};
use nudgeling_stage::app::painter::{Painter, UiPicture};
use nudgeling_stage::geom::{Rect, follow};
use nudgeling_stage::ui_model::UiEvent;
use nudgeling_stage::{Monitor, Options, PointerEvent, Stage};
use wgpu::{
    CommandEncoderDescriptor, PowerPreference, SurfaceTarget, TextureFormat, TextureView,
    TextureViewDescriptor,
};

use crate::home::{Home, Order};
use crate::life::{Care, Ground, Life};
use crate::pace::{Pace, Report};
use crate::sound::Sound;

/// The room in pixels of the behaviour, whatever the screen has: bed and sofa
/// with television fit in, wherever the figure stands in the middle.
const ROOM: Vec2 = vec2(900.0, 1000.0);
const FLOOR: f32 = 840.0;
/// Of that the screen shows at least so much: an adult with spread wings, and
/// enough above its head for a jump and a bubble.
const SHOWN: Vec2 = vec2(280.0, 480.0);
/// Where the floor is on the screen, from the top. Below are the buttons.
const FLOOR_SHARE: f32 = 0.82;
/// The figure stands at least so far from the side of the picture, furniture
/// so far.
const ARMS: f32 = 78.0;
const BESIDE: f32 = 28.0;
/// How quickly the picture steps back (1/s).
const STEPS_BACK: f32 = 2.2;
/// So wide is the picture in points of the UI, without furniture: sets how large
/// the letters in the bubble are.
const POINTS: f32 = 300.0;
/// A finger that rests for so long (s) takes hold of the figure; one that moves
/// before, so many pixels, strokes it.
const HOLDS_AFTER: Duration = Duration::from_millis(350);
const STROKES_FROM: f32 = 5.0;
/// Something to eat comes beside the figure, seen from its feet in body heights.
const FOOD_AT: Vec2 = vec2(0.22, -0.62);
/// Where nobody touches anything.
const NOWHERE: Vec2 = vec2(0.0, -1.6);
/// A longer pause (another app in front) is no movement.
const LONGEST_STEP: Duration = Duration::from_millis(100);

/// What the user sees behind the figure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    /// Its room on the phone.
    #[default]
    Room,
    /// For the reflector of the Holo-Pod: on black, turned over.
    Pod { flips_x: bool, flips_y: bool },
}

impl View {
    fn look(self) -> Look {
        match self {
            Self::Room => Look {
                top: [0.13, 0.12, 0.24],
                bottom: [0.36, 0.27, 0.45],
                flips_x: false,
                flips_y: false,
            },
            Self::Pod { flips_x, flips_y } => Look {
                top: [0.0; 3],
                bottom: [0.0; 3],
                flips_x,
                flips_y,
            },
        }
    }
}

/// A finger on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    Down,
    Moved,
    Up,
}

/// What the finger that is down does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Finger {
    /// Nothing yet, since so long; it went down there.
    Rests(Vec2, Duration),
    Strokes,
    /// Holds the figure, or its hand.
    Holds,
    /// Moves what it has to eat.
    Feeds,
    /// It was meant for the bubble.
    Nothing,
}

/// Who lives in the room.
#[derive(Debug, Clone, Copy)]
pub struct Resident<'a> {
    /// The bytes of a GLB or VRM file.
    pub figure: &'a [u8],
    /// Its name: each figure has a character of its own.
    pub file: &'a str,
    /// What [`Room::take_saved`] gave.
    pub saved: Option<&'a str>,
    pub language: UiLanguage,
}

/// Draws the stage onto its background.
struct Easel {
    painter: Painter,
    backdrop: Backdrop,
}

impl Easel {
    fn new(card: &Card, format: TextureFormat, is_lean: bool) -> Self {
        Self {
            painter: Painter::new(card, format, is_lean),
            backdrop: Backdrop::new(card, format),
        }
    }

    fn paint(
        &mut self,
        card: &Card,
        target: &TextureView,
        size: (u32, u32),
        stage: &Stage,
        ui: &UiPicture,
        view: View,
    ) {
        let picture = self.backdrop.picture(card, size);
        self.painter.take_textures(card, &ui.textures);
        self.painter.paint(card, &picture, size, stage, ui);
        let mut encoder = card
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        self.backdrop.draw(card, &mut encoder, target, &view.look());
        card.queue.submit([encoder.finish()]);
    }
}

/// Everything of the figure on the phone. Belongs to the thread that draws.
#[allow(missing_debug_implementations)]
pub struct Room {
    stage: Stage,
    life: Life,
    front: Front,
    ui: UiPicture,
    view: View,
    /// The part of the room that the screen shows: its middle and its width.
    middle: f32,
    width: f32,
    clock: fn() -> Now,
    finger: Option<Finger>,
    /// Where it is or was last, in the room.
    pointer: Vec2,
    /// For the bubble.
    clicks: Vec<Event>,
    /// Of the screen, pixels.
    size: (u32, u32),
    is_lean: bool,
    /// `None` while the app has no screen.
    screen: Option<(Gpu, Easel)>,
    last: Instant,
    pace: Pace,
    /// The user's computer, if the app gave a folder for it.
    home: Option<Home>,
    /// It was sent to its door.
    departs: bool,
    /// It comes in, and does nothing else until it is there.
    arrives: bool,
    /// It was on its way in the last frame.
    walked: bool,
}

impl Room {
    /// # Errors
    /// If the file cannot be read as a figure.
    pub fn new(resident: Resident<'_>, size: (u32, u32), is_lean: bool) -> anyhow::Result<Self> {
        Self::with_clock(resident, size, is_lean, now)
    }

    /// The same with the user's computer: what is known of it is kept in `dir`,
    /// a private folder of the app. `device`: name of the phone. If another
    /// figure lives on the computer, that one is shown.
    ///
    /// # Errors
    /// If the file cannot be read as a figure.
    pub fn with_home(
        resident: Resident<'_>,
        size: (u32, u32),
        is_lean: bool,
        dir: &Path,
        device: &str,
    ) -> anyhow::Result<Self> {
        Self::at_home(resident, size, is_lean, Home::open(dir, device), now)
    }

    fn at_home(
        resident: Resident<'_>,
        size: (u32, u32),
        is_lean: bool,
        mut home: Home,
        clock: fn() -> Now,
    ) -> anyhow::Result<Self> {
        let others = home.figure_file().and_then(|path| std::fs::read(path).ok());
        let others = others.and_then(|bytes| {
            let resident = Resident {
                figure: &bytes,
                ..resident
            };
            let room = Self::with_clock(resident, size, is_lean, clock);
            room.inspect_err(|err| tracing::error!("the figure from the computer: {err:#}"))
                .ok()
                .map(|room| (room, bytes))
        });
        let mut room = if let Some((room, bytes)) = others {
            home.shows(&bytes);
            room
        } else {
            home.shows(resident.figure);
            Self::with_clock(resident, size, is_lean, clock)?
        };
        if !home.is_here() || !home.has_figure() {
            room.stage.goes_outside();
        }
        room.home = Some(home);
        Ok(room)
    }

    fn with_clock(
        resident: Resident<'_>,
        size: (u32, u32),
        is_lean: bool,
        clock: fn() -> Now,
    ) -> anyhow::Result<Self> {
        let model =
            nudgeling_figure::load_bytes(resident.figure).context("the figure cannot be read")?;
        let rig = Box::new(Avatar::new(model)?);
        let options = Options {
            moves_window: false,
            ragdoll_falls: false,
            lean_graphics: is_lean,
            ..Options::default()
        };
        let now = clock();
        let mut stage = Stage::new(options, vec![monitor(size)], rig);
        // Without that it would neither tell anything nor ask for food.
        stage.on_connected();
        let mut room = Self {
            stage,
            life: Life::new(
                resident.saved,
                resident.file,
                resident.language,
                ground(size),
                now.ms.unsigned_abs(),
                now,
            ),
            front: Front::new(),
            ui: UiPicture::default(),
            view: View::default(),
            middle: middle(size),
            width: shown(size).x,
            clock,
            finger: None,
            pointer: Vec2::ZERO,
            clicks: Vec::new(),
            size,
            is_lean,
            screen: None,
            last: Instant::now(),
            pace: Pace::default(),
            home: None,
            departs: false,
            arrives: false,
            walked: false,
        };
        // On the desktop it starts beside the middle, where there is more room.
        room.center();
        Ok(room)
    }

    fn center(&mut self) {
        #[allow(clippy::cast_possible_truncation)]
        let target = ScreenPoint::new(middle(self.size) as i32, FLOOR as i32);
        self.stage.on_message(DaemonToStage::MoveAvatar {
            action_id: 0,
            target,
            locomotion: Locomotion::Teleport,
            speed_px_per_s: 0.0,
        });
    }

    /// The app has a screen to draw on.
    ///
    /// # Errors
    /// If the graphics card cannot draw there.
    pub fn attach(
        &mut self,
        screen: impl Into<SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<(), GpuError> {
        // First, as a screen takes only one.
        self.screen = None;
        self.resize(size);
        let gpu = Gpu::new(screen, size.0, size.1)?;
        let easel = Easel::new(&gpu.card, gpu.format(), self.is_lean);
        self.screen = Some((gpu, easel));
        // The new card has no letters yet.
        self.front = Front::new();
        self.ui.textures.clear();
        self.ui.shapes.clear();
        self.life.opened((self.clock)());
        self.connect();
        // The time without a screen is no slow picture.
        self.last = Instant::now();
        Ok(())
    }

    /// The screen is gone, as when the user leaves the app.
    pub fn detach(&mut self) {
        self.screen = None;
        self.lift_finger();
        if self.departs {
            // Nobody sees the rest of the way.
            self.stage.goes_outside();
            self.is_out();
        }
        if let Some(home) = &mut self.home {
            home.disconnect();
        }
    }

    // --- The user's computer ----------------------------------------------------------

    /// Looks for the computer, if one is paired. [`Self::attach`] does it by
    /// itself.
    pub fn connect(&mut self) {
        if let Some(home) = &mut self.home {
            home.connect();
        }
    }

    /// What the user wants of the computer: `pair` (`text` is the code and, on a
    /// line of its own, the address if the user typed one), `unpair`, `come`,
    /// `go`, `say` (`text`), `hush`, or `microphone` (`on`, `echo` if the phone does
    /// not hear itself, or `off`). `false`: that is not possible now.
    pub fn home(&mut self, what: &str, text: &str) -> bool {
        let now = (self.clock)();
        let Some(home) = &mut self.home else {
            return false;
        };
        match what {
            "pair" => {
                let (code, address) = text.split_once('\n').unwrap_or((text, ""));
                home.pair(code, address)
            }
            "unpair" => {
                home.unpair();
                true
            }
            "come" => home.calls(now.ms),
            "go" => home.sends_home(),
            "hush" => home.hushes(),
            "microphone" => home.listens(text != "off", text == "echo"),
            "say" => {
                let is_said = home.says(text);
                if is_said && home.is_here() {
                    self.life.talked(now);
                    self.pass_on();
                }
                is_said
            }
            _ => false,
        }
    }

    /// Voice and ears of the figure, for the threads that play and record.
    #[must_use]
    pub fn sound(&self) -> Option<Arc<Sound>> {
        self.home.as_ref().map(Home::sound)
    }

    /// Nobody is in the room to play with.
    fn is_empty(&self) -> bool {
        self.stage.is_outside()
    }

    fn hears_home(&mut self, delta: Duration) {
        let Some(home) = &mut self.home else {
            return;
        };
        let now = (self.clock)();
        for order in home.poll(delta) {
            match order {
                Order::Greets => home.greets(self.life.travels()),
                Order::Becomes(life) => {
                    if let Some(points) = self.life.becomes(life, now) {
                        home.is_even(points);
                    }
                }
                Order::Does(message) => self.stage.on_message(message),
                Order::Says(line) => self.life.said(line, now),
                Order::Looks(path, avatar) => self.stage.turns_into(path, avatar),
            }
        }
        if home.sound().is_playing() {
            self.life.talks_on(now);
        }
        if home.is_here() && home.is_curious() {
            home.tells(self.life.travels());
        }
        let is_wanted = home.is_here() && home.has_figure();
        if self.stage.is_outside() {
            if self.departs {
                self.is_out();
            } else if is_wanted {
                self.life.opened(now);
                self.stage.comes_in(vec2(middle(self.size), FLOOR));
                self.arrives = true;
                // The empty room looks the same everywhere: its door is there.
                (self.middle, self.width) = self.wanted();
            }
        } else if !is_wanted && !self.departs {
            (self.departs, self.arrives) = (true, false);
            self.lift_finger();
            self.life.departs(now);
            self.pass_on();
            self.stage.on_message(DaemonToStage::Leave);
        }
    }

    /// It went through its door.
    fn is_out(&mut self) {
        self.departs = false;
        let now = (self.clock)();
        if let Some(home) = &mut self.home {
            home.went(self.life.travels(), now.ms);
        }
    }

    /// The screen was turned or has another size.
    pub fn resize(&mut self, size: (u32, u32)) {
        if size != self.size {
            self.size = size;
            self.stage.set_monitors(vec![monitor(size)]);
            self.life.set_ground(ground(size));
            (self.middle, self.width) = (middle(size), shown(size).x);
        }
        if let Some((gpu, _)) = &mut self.screen {
            gpu.resize(size.0, size.1);
        }
    }

    /// The pod shows only what is in the middle, so the figure goes there,
    /// unless it is in the air.
    pub fn set_view(&mut self, view: View) {
        if view != View::Room && self.view == View::Room {
            self.center();
        }
        self.view = view;
    }

    /// The first finger, `at` in pixels of the screen: a tap touches the figure,
    /// sliding strokes it, and after resting on it for a moment it holds on.
    pub fn touch(&mut self, touch: Touch, at: Vec2) {
        if self.is_empty() || self.departs {
            return;
        }
        let at = self.point_at(at);
        match touch {
            Touch::Down if self.finger.is_some() => {}
            Touch::Down => {
                let begins = self.begins(at);
                self.finger = Some(begins);
            }
            Touch::Moved => match self.finger {
                Some(Finger::Rests(from, _)) if from.distance(at) < STROKES_FROM => {}
                Some(Finger::Rests(..)) => {
                    self.finger = Some(Finger::Strokes);
                    self.stage.on_pointer(PointerEvent::Moved, at);
                }
                Some(Finger::Strokes | Finger::Holds | Finger::Feeds) => {
                    self.stage.on_pointer(PointerEvent::Moved, at);
                }
                Some(Finger::Nothing) | None => {}
            },
            Touch::Up => self.lift_finger(),
        }
    }

    fn begins(&mut self, at: Vec2) -> Finger {
        let local = at - self.shown().min;
        if self.front.catches(local) {
            let points = local / self.front.points();
            let pos = pos2(points.x, points.y);
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let click = [Event::PointerMoved(pos), button(true), button(false)];
            self.clicks.extend(click);
            self.clicks.push(Event::PointerGone);
            return Finger::Nothing;
        }
        self.stage.on_pointer(PointerEvent::Moved, at);
        if self.stage.is_holding_food() {
            Finger::Feeds
        } else {
            Finger::Rests(at, Duration::ZERO)
        }
    }

    fn lift_finger(&mut self) {
        let left = MouseButton::Left;
        match self.finger.take() {
            Some(Finger::Rests(at, _)) => {
                self.stage.on_pointer(PointerEvent::Pressed(left), at);
                self.stage.on_pointer(PointerEvent::Released(left), at);
            }
            Some(Finger::Holds) => {
                let at = self.pointer;
                self.stage.on_pointer(PointerEvent::Released(left), at);
            }
            Some(Finger::Strokes) => {}
            // The snack stays where it is.
            Some(Finger::Feeds | Finger::Nothing) | None => return,
        }
        self.point_nowhere();
    }

    /// There is no pointer without a finger.
    fn point_nowhere(&mut self) {
        let at = self.stage.anchor() + NOWHERE * self.stage.height_px();
        self.stage.on_pointer(PointerEvent::Moved, at);
    }

    /// The user has this for it: what it likes it takes by itself, the rest has
    /// to be brought to its mouth.
    pub fn give(&mut self, food: Food) {
        if self.life.is_asleep() || self.finger.is_some() || self.is_empty() || self.departs {
            return;
        }
        let feet = self.stage.anchor();
        // Where there is more room.
        let side = if feet.x > self.middle { -1.0 } else { 1.0 };
        let at = feet + FOOD_AT * vec2(side, 1.0) * self.stage.height_px();
        self.stage.on_pointer(PointerEvent::Moved, at);
        self.stage.on_ui(UiEvent::FoodChosen(food));
    }

    /// The user does something for it with a button.
    pub fn care(&mut self, care: Care) {
        if self.is_empty() || self.departs {
            return;
        }
        self.life.cares(care, (self.clock)());
        self.pass_on();
    }

    /// A button of the app by its name: something to eat (`apple`, `cake`, ...),
    /// `bed`, `wake` or `dance`. `false`: there is no such thing.
    pub fn act(&mut self, what: &str) -> bool {
        let care = match what {
            "bed" => Care::Bed,
            "wake" => Care::Wake,
            "dance" => Care::Dance,
            _ => {
                let food = serde_json::from_value::<Food>(what.into());
                return food.map(|food| self.give(food)).is_ok();
            }
        };
        self.care(care);
        true
    }

    /// See [`Life::has_lost_state`].
    #[must_use]
    pub const fn has_lost_state(&self) -> bool {
        self.life.has_lost_state()
    }

    /// Something the daemon would tell the stage.
    pub fn tell(&mut self, message: DaemonToStage) {
        self.stage.on_message(message);
    }

    /// How it is and what is known of the computer, as JSON. See [`Life::news`].
    #[must_use]
    pub fn news(&self) -> String {
        let mut news = self.life.news((self.clock)());
        if let Some(home) = &self.home {
            news["home"] = home.news();
            news["is_away"] = self.is_empty().into();
        }
        news.to_string()
    }

    /// Its state to be kept by the app, if it changed. See [`Resident::saved`].
    pub fn take_saved(&mut self) -> Option<String> {
        self.life.take_saved()
    }

    /// Plays a gesture by its name in the protocol (`wave`); `false`: there is none.
    pub fn play(&mut self, gesture: &str) -> bool {
        let name = serde_json::Value::String(gesture.to_owned());
        let Ok(gesture) = serde_json::from_value(name) else {
            return false;
        };
        self.stage
            .on_message(DaemonToStage::PlayGesture { gesture });
        true
    }

    /// Goes on by so much time, without drawing.
    pub fn update(&mut self, delta: Duration) {
        self.hears_home(delta);
        if let Some(Finger::Rests(at, since)) = &mut self.finger {
            *since += delta;
            if *since >= HOLDS_AFTER {
                let press = PointerEvent::Pressed(MouseButton::Left);
                self.stage.on_pointer(press, *at);
                self.finger = Some(Finger::Holds);
            }
        }
        self.look(delta);
        self.stage.update(delta.as_secs_f32(), None);
        // Loading files and the like is for the desktop.
        drop(self.stage.take_requests());
        let happened = self.stage.take_outgoing();
        // Elsewhere somebody else looks after it.
        self.faces_user();
        let is_led = self.is_empty() || self.departs || self.arrives;
        let is_due = !is_led && self.life.pass(delta);
        if is_led {
            // Nothing else comes to its mind on the way from or to its door.
        } else if is_due || !happened.is_empty() {
            let now = (self.clock)();
            for message in &happened {
                self.life.hears(message, now);
            }
            if is_due {
                self.life.tick(now);
            }
        }
        self.pass_on();
        self.write(delta);
    }

    /// There is nothing else to look at than the user: after a walk it turns to
    /// them, and it waves when it comes home.
    fn faces_user(&mut self) {
        let walks = self.stage.is_on_its_way();
        if std::mem::replace(&mut self.walked, walks) && !walks && !self.departs {
            self.stage.turn_to_user();
            if std::mem::take(&mut self.arrives) {
                self.play("wave");
            }
        }
    }

    fn pass_on(&mut self) {
        for message in self.life.take_messages() {
            self.stage.on_message(message);
        }
    }

    /// The bubble and everything else that is not the figure.
    fn write(&mut self, delta: Duration) {
        let home = shown(self.size).x;
        #[allow(clippy::cast_precision_loss)]
        let wide = self.size.0.max(1) as f32;
        let fine = Fine {
            per_pixel: wide / self.width,
            per_point: wide / POINTS * (SHOWN.x / home),
        };
        self.front.fine = Some(fine);
        let size = self.shown().size() * fine.per_pixel / fine.per_point;
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                egui::vec2(size.x, size.y),
            )),
            events: std::mem::take(&mut self.clicks),
            predicted_dt: delta.as_secs_f32(),
            ..RawInput::default()
        };
        let output = self.front.frame(&mut self.stage, input);
        self.ui.shapes = (self.front.ctx).tessellate(output.shapes, output.pixels_per_point);
        self.ui.textures.append(output.textures_delta);
        self.ui.pixels_per_point = output.pixels_per_point;
    }

    /// Follows what belongs into the picture. Not while the finger is down: the
    /// figure would slip away below it.
    fn look(&mut self, delta: Duration) {
        if self.finger.is_none() {
            let (middle, width) = self.wanted();
            let share = follow(STEPS_BACK, delta.as_secs_f32());
            let goes = |from: f32, to: f32| {
                let next = from + (to - from) * share;
                if (next - to).abs() < 0.05 { to } else { next }
            };
            self.middle = goes(self.middle, middle);
            self.width = goes(self.width, width);
        }
        self.stage.show_only(self.shown());
    }

    fn wanted(&self) -> (f32, f32) {
        let home = shown(self.size).x;
        let room = room(self.size);
        let (middle, width) = if let Some(scene) = self.stage.scene() {
            let width = home.max(scene.size().x + 2.0 * BESIDE).min(room);
            (scene.center().x, width)
        } else {
            // Still, unless it stands somewhere else, as at its door.
            let ground = ground(self.size);
            let feet = if self.is_empty() {
                middle(self.size)
            } else {
                self.stage.anchor().x
            };
            let beyond = feet - feet.clamp(ground.from, ground.to);
            (middle(self.size) + beyond, home)
        };
        let half = width * 0.5;
        (middle.clamp(half, room - half), width)
    }

    /// The part of the room on the screen.
    fn shown(&self) -> Rect {
        let height = self.width * aspect(self.size);
        let min = vec2(self.middle - self.width * 0.5, FLOOR - FLOOR_SHARE * height);
        Rect {
            min,
            max: min + vec2(self.width, height),
        }
    }

    /// The finger is at this pixel of the screen; gives the pixel of the room.
    #[allow(clippy::cast_precision_loss)]
    fn point_at(&mut self, at: Vec2) -> Vec2 {
        let size = vec2(self.size.0.max(1) as f32, self.size.1.max(1) as f32);
        let look = self.view.look();
        let turned = vec2(
            if look.flips_x { size.x - at.x } else { at.x },
            if look.flips_y { size.y - at.y } else { at.y },
        );
        let shown = self.shown();
        self.pointer = shown.min + turned / size * shown.size();
        self.pointer
    }

    /// One frame: moves and draws. Without a screen nothing happens.
    ///
    /// # Errors
    /// If the graphics card is gone; [`Self::attach`] starts anew.
    pub fn frame(&mut self) -> Result<(), GpuError> {
        let start = Instant::now();
        let between = start - self.last;
        self.last = start;
        if self.screen.is_none() {
            return Ok(());
        }
        self.update(between.min(LONGEST_STEP));
        let moved = start.elapsed();
        let Some((gpu, easel)) = &mut self.screen else {
            return Ok(());
        };
        // Waits for the screen, which is no work.
        let target = match gpu.acquire() {
            Ok(Some(target)) => target,
            Ok(None) => return Ok(()),
            Err(err) => {
                self.screen = None;
                return Err(err);
            }
        };
        let drawing = Instant::now();
        let size = gpu.size();
        easel.paint(
            &gpu.card,
            &target.view,
            size,
            &self.stage,
            &self.ui,
            self.view,
        );
        self.ui.textures.clear();
        gpu.present(target);
        self.pace.add(between, moved + drawing.elapsed());
        Ok(())
    }

    #[must_use]
    pub fn report(&self) -> Report {
        self.pace.report()
    }

    /// The room as a picture, without a screen.
    ///
    /// # Errors
    /// If there is no graphics card.
    pub fn picture(&self) -> anyhow::Result<Picture> {
        let card = Card::headless(PowerPreference::LowPower)?;
        let format = TextureFormat::Rgba8Unorm;
        let texture = offscreen::target(&card, self.size.0, self.size.1, format);
        let view = texture.create_view(&TextureViewDescriptor::default());
        Easel::new(&card, format, self.is_lean).paint(
            &card,
            &view,
            self.size,
            &self.stage,
            &self.ui,
            self.view,
        );
        Ok(Offscreen::read(&card, &texture)?)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        // egui wants to hear that nobody draws them any more.
        self.ui.textures.clear();
    }
}

/// `de` or the like; English for those it does not speak.
#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
pub(crate) fn language(tag: &str) -> UiLanguage {
    serde_json::from_value(tag.into()).unwrap_or(UiLanguage::En)
}

fn now() -> Now {
    Now::at(&ZonedDateTime::now())
}

/// Height of the screen for a width of 1.
#[allow(clippy::cast_precision_loss)]
fn aspect((width, height): (u32, u32)) -> f32 {
    height.max(1) as f32 / width.max(1) as f32
}

/// How much of the room the screen shows as a rule.
fn shown(size: (u32, u32)) -> Vec2 {
    let height = SHOWN.y.max(SHOWN.x * aspect(size));
    vec2(height / aspect(size), height)
}

/// Width of the room; a screen that lies on its side shows more than usual.
fn room(size: (u32, u32)) -> f32 {
    ROOM.x.max(shown(size).x).round()
}

fn middle(size: (u32, u32)) -> f32 {
    room(size) * 0.5
}

fn ground(size: (u32, u32)) -> Ground {
    let reach = (shown(size).x * 0.5 - ARMS).max(0.0);
    let middle = middle(size);
    Ground {
        from: middle - reach,
        to: middle + reach,
        floor: FLOOR,
    }
}

/// The room as the behaviour sees it.
#[allow(clippy::cast_possible_truncation)]
fn monitor(size: (u32, u32)) -> Monitor {
    Monitor {
        rect: ScreenRect::new(0, 0, room(size) as i32, ROOM.y as i32),
        floor: FLOOR,
        scale: 1.0,
        is_primary: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::tests::{folder, paired};

    const PHONE: (u32, u32) = (1080, 2400);
    const STEP: Duration = Duration::from_millis(16);

    /// At night it would go to bed.
    fn noon() -> Now {
        let noon = "2026-06-10T12:00[Europe/Berlin]".parse::<ZonedDateTime>();
        Now::at(&noon.expect("a time"))
    }

    fn room_with_snowwhite() -> Room {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../avatars/snowwhite_oakheart.vrm"
        );
        let figure = std::fs::read(file).expect("the bundled figure");
        let resident = Resident {
            figure: &figure,
            file: "snowwhite_oakheart.vrm",
            saved: None,
            language: UiLanguage::De,
        };
        let mut room = Room::with_clock(resident, PHONE, false, noon).expect("a room");
        go_on(&mut room, 30);
        room
    }

    fn go_on(room: &mut Room, frames: u32) {
        for _ in 0..frames {
            room.update(STEP);
        }
    }

    /// Pixel of the screen where this is to be seen.
    fn on_screen(room: &Room, at: Vec2) -> Vec2 {
        let shown = room.shown();
        (at - shown.min) / shown.size() * vec2(1080.0, 2400.0)
    }

    fn chest(room: &Room) -> Vec2 {
        room.stage.anchor() - vec2(0.0, room.stage.height_px() * 0.7)
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let resident = Resident {
            figure: b"no figure",
            file: "",
            saved: None,
            language: UiLanguage::En,
        };
        assert!(Room::new(resident, PHONE, false).is_err());
    }

    #[test]
    fn speaks_the_language_of_the_phone() {
        assert_eq!(language("de"), UiLanguage::De);
        assert_eq!(language("tlh"), UiLanguage::En);
    }

    #[test]
    fn every_screen_has_room_for_it() {
        for size in [PHONE, (2400, 1080), (1600, 2560), (1, 1)] {
            let (shown, ground) = (shown(size), ground(size));
            assert!(
                shown.x >= SHOWN.x - 0.1 && shown.y >= SHOWN.y - 0.1,
                "{size:?}"
            );
            assert!((shown.y / shown.x - aspect(size)).abs() < 0.01);
            assert!(ground.to - ground.from > 40.0, "{size:?} {ground:?}");
            assert!(shown.x <= room(size) + 1.0);
        }
    }

    #[test]
    fn the_finger_finds_what_it_sees() {
        let mut room = room_with_snowwhite();
        let chest = chest(&room);
        let at = on_screen(&room, chest);
        assert!(room.point_at(at).distance(chest) < 0.1);
        room.view = View::Pod {
            flips_x: false,
            flips_y: true,
        };
        let turned = vec2(at.x, 2400.0 - at.y);
        assert!(room.point_at(turned).distance(chest) < 0.1);
    }

    #[test]
    fn it_can_be_carried_and_walks_back() {
        let mut room = room_with_snowwhite();
        let feet = room.stage.anchor();
        assert!((feet.x - 450.0).abs() < 2.0, "in the middle: {feet}");
        let shown = room.shown();
        assert!(feet.y < shown.max.y && feet.y - room.stage.height_px() > shown.min.y);

        let from = chest(&room);
        let touch = |room: &mut Room, touch, at| {
            let at = on_screen(room, at);
            room.touch(touch, at);
        };
        touch(&mut room, Touch::Down, from);
        go_on(&mut room, 30);
        assert_eq!(room.finger, Some(Finger::Holds));
        for i in 0_u8..40 {
            let at = from + vec2(f32::from(i) * 2.5, f32::from(i) * -2.0);
            touch(&mut room, Touch::Moved, at);
            go_on(&mut room, 1);
        }
        let carried = room.stage.anchor();
        assert!(carried.y < feet.y - 20.0, "{carried} was {feet}");
        touch(&mut room, Touch::Up, from);
        go_on(&mut room, 60);
        let landed = room.stage.anchor();
        let ground = ground(PHONE);
        assert!((landed.y - feet.y).abs() < 2.0, "it lands: {landed}");
        assert!(landed.x > ground.to + 20.0, "at the side: {landed}");
        go_on(&mut room, 900);
        let back = room.stage.anchor();
        assert!(back.x <= ground.to + 2.0, "back in the picture: {back}");
    }

    #[test]
    fn a_tap_and_a_stroke_are_no_grip() {
        let mut room = room_with_snowwhite();
        let head = room.stage.joint_px(nudgeling_figure::Joint::HeadTop) + vec2(0.0, 18.0);
        let at = on_screen(&room, head);
        room.touch(Touch::Down, at);
        for i in 0..150_u8 {
            let swing = (f32::from(i) * 0.35).sin() * 25.0;
            room.touch(Touch::Moved, at + vec2(swing * 4.0, 0.0));
            go_on(&mut room, 1);
        }
        assert_eq!(room.finger, Some(Finger::Strokes));
        room.touch(Touch::Up, at);
        assert_eq!(room.finger, None);
        let saved = room.take_saved().expect("it liked that");
        assert!(saved.contains("care_points"), "{saved}");
        room.touch(Touch::Down, at);
        room.touch(Touch::Up, at);
        go_on(&mut room, 5);
        assert!((room.stage.anchor().y - FLOOR).abs() < 2.0, "it stands");
    }

    #[test]
    fn it_takes_what_it_likes() {
        let mut room = room_with_snowwhite();
        let before = serde_json::from_str::<serde_json::Value>(&room.news()).expect("JSON");
        assert!(!room.act("stone"));
        assert!(room.act("cake"));
        assert!(room.stage.is_holding_food());
        // It comes, or the user brings it to its mouth.
        go_on(&mut room, 300);
        if room.stage.is_holding_food() {
            let mouth = room.stage.joint_px(nudgeling_figure::Joint::HeadTop) + vec2(0.0, 32.0);
            let at = on_screen(&room, mouth);
            room.touch(Touch::Down, at);
            go_on(&mut room, 200);
            room.touch(Touch::Up, at);
        }
        go_on(&mut room, 900);
        let after = serde_json::from_str::<serde_json::Value>(&room.news()).expect("JSON");
        let food = |news: &serde_json::Value| news["needs"]["food"].as_u64();
        assert!(food(&after) >= food(&before), "{before} {after}");
        assert!(!room.stage.is_holding_food(), "eaten");
    }

    #[test]
    fn the_picture_steps_back_for_the_bed() {
        let mut room = room_with_snowwhite();
        let usual = room.shown();
        room.care(Care::Bed);
        let mut widest = 0.0_f32;
        for _ in 0..2400 {
            room.update(STEP);
            widest = widest.max(room.shown().size().x);
        }
        let bed = room.stage.scene().expect("a bed");
        let shown = room.shown();
        assert!(widest > usual.size().x * 1.5, "{widest}");
        assert!(shown.min.x <= bed.min.x && shown.max.x >= bed.max.x);
        room.care(Care::Wake);
        go_on(&mut room, 1500);
        assert!((room.shown().size().x - usual.size().x).abs() < 1.0);
        let feet = room.stage.anchor().x;
        assert!((feet - 450.0).abs() < 60.0, "back in the middle: {feet}");
    }

    #[test]
    fn the_pod_shows_the_middle() {
        let mut room = room_with_snowwhite();
        assert!(room.play("wave"));
        assert!(!room.play("nonsense"));
        room.set_view(View::Pod {
            flips_x: false,
            flips_y: true,
        });
        room.update(STEP);
        assert!((room.stage.anchor().x - 450.0).abs() < 2.0);
    }

    #[test]
    fn it_comes_in_through_its_door_and_leaves_again() {
        let dir = folder("room");
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../avatars/snowwhite_oakheart.vrm"
        ))
        .expect("the bundled figure");
        let resident = Resident {
            figure: &bytes,
            file: "snowwhite_oakheart.vrm",
            saved: None,
            language: UiLanguage::De,
        };
        let home = paired(&dir, &bytes);
        let mut room = Room::at_home(resident, PHONE, false, home, noon).expect("room");
        go_on(&mut room, 60);
        assert!(room.is_empty(), "it is on the computer");
        room.act("cake");
        assert!(!room.stage.is_holding_food(), "nobody is there to eat it");
        assert!(room.home("come", ""));
        go_on(&mut room, 900);
        let feet = room.stage.anchor();
        assert!(!room.is_empty() && (feet.x - 450.0).abs() < 2.0, "{feet}");
        assert!((room.shown().center().x - 450.0).abs() < 1.0);
        assert!(room.home("go", ""));
        go_on(&mut room, 900);
        assert!(room.is_empty());
        assert!(room.news().contains(r#""place":"home""#));
        let _ = std::fs::remove_dir_all(dir);
    }
}

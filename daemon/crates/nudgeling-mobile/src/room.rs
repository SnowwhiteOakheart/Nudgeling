//! The stage in a room of fixed size.
//!
//! For the behaviour the screen is a small monitor of [`HEIGHT`] pixels without
//! any windows. The picture is drawn as finely as the real screen is.

use std::time::{Duration, Instant};

use anyhow::Context as _;
use glam::{Vec2, vec2};
use nudgeling_figure::avatar::Avatar;
use nudgeling_protocol::{DaemonToStage, Locomotion, MouseButton, ScreenPoint, ScreenRect};
use nudgeling_render::backdrop::{Backdrop, Look};
use nudgeling_render::gpu::{Card, Gpu, GpuError};
use nudgeling_render::offscreen::{self, Offscreen, Picture};
use nudgeling_stage::app::painter::{Painter, UiPicture};
use nudgeling_stage::{Monitor, Options, PointerEvent, Stage};
use wgpu::{
    CommandEncoderDescriptor, PowerPreference, SurfaceTarget, TextureFormat, TextureView,
    TextureViewDescriptor,
};

use crate::pace::{Pace, Report};

/// Of the room in pixels of the behaviour, whatever the screen has. An adult
/// fills about two thirds of it.
const HEIGHT: i32 = 480;
/// Where it stands, from the top.
const FLOOR: f32 = 0.9;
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
        view: View,
    ) {
        let picture = self.backdrop.picture(card, size);
        self.painter
            .paint(card, &picture, size, stage, &UiPicture::default());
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
    view: View,
    /// Of the screen, pixels.
    size: (u32, u32),
    is_lean: bool,
    /// `None` while the app has no screen.
    screen: Option<(Gpu, Easel)>,
    last: Instant,
    pace: Pace,
}

impl Room {
    /// `figure`: the bytes of a GLB or VRM file.
    ///
    /// # Errors
    /// If the file cannot be read as a figure.
    pub fn new(figure: &[u8], size: (u32, u32), is_lean: bool) -> anyhow::Result<Self> {
        let model = nudgeling_figure::load_bytes(figure).context("the figure cannot be read")?;
        let rig = Box::new(Avatar::new(model)?);
        let options = Options {
            // The whole room is always in sight.
            moves_window: false,
            lean_graphics: is_lean,
            ..Options::default()
        };
        let mut room = Self {
            stage: Stage::new(options, vec![monitor(size)], rig),
            view: View::default(),
            size,
            is_lean,
            screen: None,
            last: Instant::now(),
            pace: Pace::default(),
        };
        // On the desktop it starts beside the middle, where there is more room.
        room.center();
        Ok(room)
    }

    fn center(&mut self) {
        let room = monitor(self.size);
        #[allow(clippy::cast_possible_truncation)]
        let target = ScreenPoint::new(room.rect.width / 2, room.floor as i32);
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
        // The time without a screen is no slow picture.
        self.last = Instant::now();
        Ok(())
    }

    /// The screen is gone, as when the user leaves the app.
    pub fn detach(&mut self) {
        self.screen = None;
    }

    /// The screen was turned or has another size.
    pub fn resize(&mut self, size: (u32, u32)) {
        self.size = size;
        self.stage.set_monitors(vec![monitor(size)]);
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

    /// The first finger, `at` in pixels of the screen.
    pub fn touch(&mut self, touch: Touch, at: Vec2) {
        let at = to_room(at, self.size, self.view);
        match touch {
            Touch::Down => {
                // The figure has to know where the finger is before it is down.
                self.stage.on_pointer(PointerEvent::Moved, at);
                self.stage
                    .on_pointer(PointerEvent::Pressed(MouseButton::Left), at);
            }
            Touch::Moved => self.stage.on_pointer(PointerEvent::Moved, at),
            Touch::Up => self
                .stage
                .on_pointer(PointerEvent::Released(MouseButton::Left), at),
        }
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
        self.stage.update(delta.as_secs_f32(), None);
        // Nobody is there to hear or do it yet.
        drop(self.stage.take_outgoing());
        drop(self.stage.take_requests());
        drop(self.stage.take_ui_commands());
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
        easel.paint(&gpu.card, &target.view, size, &self.stage, self.view);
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
            self.view,
        );
        Ok(Offscreen::read(&card, &texture)?)
    }
}

/// The screen as the behaviour sees it.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn monitor((width, height): (u32, u32)) -> Monitor {
    let width = HEIGHT as f32 * width.max(1) as f32 / height.max(1) as f32;
    Monitor {
        rect: ScreenRect::new(0, 0, width.round().max(1.0) as i32, HEIGHT),
        floor: HEIGHT as f32 * FLOOR,
        scale: 1.0,
        is_primary: true,
    }
}

/// Pixel of the screen -> pixel of the room.
#[allow(clippy::cast_precision_loss)]
fn to_room(at: Vec2, size: (u32, u32), view: View) -> Vec2 {
    let size = vec2(size.0.max(1) as f32, size.1.max(1) as f32);
    let look = view.look();
    let turned = vec2(
        if look.flips_x { size.x - at.x } else { at.x },
        if look.flips_y { size.y - at.y } else { at.y },
    );
    turned * (HEIGHT as f32 / size.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: (u32, u32) = (1080, 2400);

    #[test]
    fn the_finger_finds_what_it_sees() {
        let at = vec2(270.0, 600.0);
        assert_eq!(to_room(at, PHONE, View::Room), vec2(54.0, 120.0));
        let pod = View::Pod {
            flips_x: false,
            flips_y: true,
        };
        assert_eq!(to_room(at, PHONE, pod), vec2(54.0, 360.0));
        assert_eq!(monitor(PHONE).rect, ScreenRect::new(0, 0, 216, 480));
    }

    #[test]
    fn a_broken_file_is_an_error() {
        assert!(Room::new(b"no figure", PHONE, false).is_err());
    }

    #[test]
    fn it_can_be_carried_and_played_with() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../avatars/snowwhite_oakheart.vrm"
        );
        let figure = std::fs::read(file).expect("the bundled figure");
        let mut room = Room::new(&figure, PHONE, false).expect("a room");
        let step = Duration::from_millis(16);
        for _ in 0..30 {
            room.update(step);
        }
        assert!(room.play("wave"));
        assert!(!room.play("nonsense"));
        let feet = room.stage.anchor();
        assert!((feet.x - 108.0).abs() < 2.0, "in the middle: {feet}");
        // Head and feet are in the picture.
        assert!(feet.y <= 480.0 && feet.y - room.stage.height_px() > 0.0);
        let to_screen = |p: Vec2| p * 5.0;
        let chest = feet - vec2(0.0, room.stage.height_px() * 0.7);
        room.touch(Touch::Down, to_screen(chest));
        for i in 0_u8..40 {
            let at = chest - vec2(0.0, f32::from(i) * 2.0);
            room.touch(Touch::Moved, to_screen(at));
            room.update(step);
        }
        let carried = room.stage.anchor();
        assert!(carried.y < feet.y - 20.0, "{carried} was {feet}");
        room.touch(Touch::Up, to_screen(chest));
        for _ in 0..200 {
            room.update(step);
        }
        assert!((room.stage.anchor().y - feet.y).abs() < 2.0, "it lands");

        let beside = chest + vec2(60.0, 0.0);
        room.touch(Touch::Down, to_screen(chest));
        for at in [chest.lerp(beside, 0.5), beside] {
            room.touch(Touch::Moved, to_screen(at));
            room.update(step);
        }
        room.touch(Touch::Up, to_screen(beside));
        // Nothing moves it before it has landed.
        for _ in 0..200 {
            room.update(step);
        }
        assert!(room.stage.anchor().x > 130.0);
        room.set_view(View::Pod {
            flips_x: false,
            flips_y: true,
        });
        room.update(step);
        let feet = room.stage.anchor();
        assert!(
            (feet.x - 108.0).abs() < 2.0,
            "the pod shows the middle: {feet}"
        );
    }
}

//! The overlay window: transparent, without a frame, above all others or, if
//! the user wants that, below them.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::inspecting::{self, Job, Outcome};
use crate::ipc::{Client, IpcEvent};
use crate::{Options, PointerEvent, Request, Stage};
use anyhow::Context as _;
use egui_winit::winit;
use glam::Vec2;
use nudgeling_figure::avatar::Avatar;
use nudgeling_protocol::{MouseButton, ScreenRect, StageToDaemon};
use nudgeling_render::gpu::{Gpu, GpuError};
use nudgeling_render::offscreen::Picture;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId, WindowLevel};

use super::front::Front;
use super::painter::{Painter, UiPicture};
use super::photo::Photo;
use super::platform;
use super::portrait::Portrait;

/// How often to look for other monitors.
const LOOK_FOR_MONITORS: Duration = Duration::from_secs(2);
/// The click switch is repeated, in case somebody else changed the window.
const REPEAT_CLICKS: Duration = Duration::from_secs(1);
/// Behind the windows it is put to the very back this often.
const SINK_AGAIN: Duration = Duration::from_millis(300);
/// So often it tries to get to the front before it leaves it at that.
const RAISES: u32 = 10;
/// A longer pause (standby) is no movement.
const LONGEST_STEP_S: f32 = 0.1;
/// Between two frames that nobody sees, like while the screen is locked (s).
const HIDDEN_S: f32 = 0.1;
/// The graphics card may come back this often (driver update).
const NEW_CARDS: u32 = 5;

/// Wakes the loop.
#[derive(Debug)]
enum Wake {
    Message,
    Loaded(PathBuf, Option<Box<Avatar>>),
    Inspected(Outcome),
    /// A PNG in base64.
    Portrait(String),
    /// What for, and the picture.
    Photo(String, String),
    /// For the settings.
    Face(Picture),
}

pub fn run(options: Options) -> anyhow::Result<()> {
    let event_loop = EventLoop::<Wake>::with_user_event().build()?;
    let mut app = App {
        proxy: event_loop.create_proxy(),
        options: Some(options),
        running: None,
        failure: None,
    };
    event_loop.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}

struct App {
    proxy: EventLoopProxy<Wake>,
    options: Option<Options>,
    running: Option<Running>,
    failure: Option<anyhow::Error>,
}

struct Running {
    stage: Stage,
    front: Front,
    client: Client,
    window: Arc<Window>,
    /// `None` while the graphics card is gone.
    graphics: Option<(Gpu, Painter)>,
    input: egui_winit::State,
    is_lean: bool,
    cards: u32,
    only_monitor: Option<ScreenRect>,
    /// Where the window was told to be.
    placed: Option<ScreenRect>,
    passes_clicks: Option<bool>,
    clicks_told: Instant,
    is_behind: bool,
    sunk: Instant,
    /// Tries to get to the front since it was put there.
    raises: u32,
    monitors_seen: Instant,
    last: Instant,
    next: Instant,
    /// Buttons the UI got.
    held_by_ui: Vec<MouseButton>,
    is_shown: bool,
}

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(options) = self.options.take() else {
            return;
        };
        match Running::start(event_loop, options, &self.proxy) {
            Ok(running) => self.running = Some(running),
            Err(err) => self.fail(event_loop, err),
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, _: StartCause) {
        let Some(running) = &mut self.running else {
            return;
        };
        if Instant::now() >= running.next
            && let Err(err) = running.frame(event_loop, &self.proxy)
        {
            self.fail(event_loop, err);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(running) = &self.running {
            event_loop.set_control_flow(ControlFlow::WaitUntil(running.next));
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Wake) {
        let Some(running) = &mut self.running else {
            return;
        };
        match event {
            Wake::Message => running.receive(),
            Wake::Inspected(outcome) => running.stage.inspected(outcome),
            Wake::Loaded(path, avatar) => {
                running.stage.model_loaded(&path, avatar.map(|a| a as _));
            }
            Wake::Photo(id, png) => running.client.send(StageToDaemon::Photo { id, png }),
            Wake::Face(picture) => running.front.set_face(&picture),
            Wake::Portrait(png) => running.client.send(StageToDaemon::Portrait { png }),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(running) = &mut self.running {
            running.on_window(event_loop, &event);
        }
    }
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, err: anyhow::Error) {
        tracing::error!("{err:#}");
        self.failure = Some(err);
        event_loop.exit();
    }
}

impl Running {
    fn start(
        event_loop: &ActiveEventLoop,
        mut options: Options,
        proxy: &EventLoopProxy<Wake>,
    ) -> anyhow::Result<Self> {
        options.moves_window = !platform::on_wayland();
        let rig = super::first_rig(options.start_model().as_deref())?;
        let (url, is_lean) = (options.url.clone(), options.lean_graphics);
        let only_monitor = options.monitor;
        let stage = Stage::new(options, platform::monitors(event_loop, only_monitor), rig);

        let place = stage.window();
        let attributes = Window::default_attributes()
            .with_title("Nudgeling")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_active(false)
            .with_visible(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(place.x, place.y))
            .with_inner_size(size_of(place));
        let window = Arc::new(event_loop.create_window(platform::decorate(attributes))?);
        // Nothing may be clicked before the first picture.
        platform::pass_clicks(&window, true);
        let graphics = graphics(&window, is_lean)?;

        let wake = proxy.clone();
        let client = Client::start(
            &url,
            stage.hello(),
            Box::new(move || drop(wake.send_event(Wake::Message))),
        )
        .context("no thread for the connection")?;
        let front = Front::new();
        let input = egui_winit::State::new(
            front.ctx.clone(),
            egui::ViewportId::ROOT,
            &*window,
            None,
            None,
            None,
        );
        let now = Instant::now();
        Ok(Self {
            stage,
            front,
            client,
            window,
            graphics: Some(graphics),
            input,
            is_lean,
            cards: 0,
            only_monitor,
            placed: None,
            passes_clicks: Some(true),
            clicks_told: now,
            is_behind: false,
            sunk: now,
            raises: 0,
            monitors_seen: now,
            last: now,
            next: now,
            held_by_ui: Vec::new(),
            is_shown: false,
        })
    }

    fn receive(&mut self) {
        for event in self.client.poll() {
            match event {
                IpcEvent::Connected => self.stage.on_connected(),
                IpcEvent::Disconnected => self.stage.on_disconnected(),
                IpcEvent::Message(message) => self.stage.on_message(message),
            }
        }
    }

    fn on_window(&mut self, event_loop: &ActiveEventLoop, event: &WindowEvent) {
        let answer = self.input.on_window_event(&self.window, event);
        if answer.repaint {
            self.next = Instant::now();
        }
        match event {
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    winit::event::MouseButton::Left => MouseButton::Left,
                    winit::event::MouseButton::Right => MouseButton::Right,
                    winit::event::MouseButton::Middle => MouseButton::Middle,
                    _ => return,
                };
                self.on_button(button, *state == ElementState::Pressed);
            }
            WindowEvent::CursorMoved { .. } => {
                if let Some(at) = self.pointer() {
                    self.stage.on_pointer(PointerEvent::Moved, at);
                }
            }
            // Windows resizes it on a monitor with another scale.
            WindowEvent::ScaleFactorChanged { .. } => self.placed = None,
            // Mostly the answer to its own wish.
            WindowEvent::Resized(size) => {
                self.placed.take_if(|place| size_of(*place) != *size);
            }
            WindowEvent::Moved(at) => {
                self.placed
                    .take_if(|place| (place.x, place.y) != (at.x, at.y));
            }
            WindowEvent::DroppedFile(path) => self.stage.on_drop(path),
            WindowEvent::CloseRequested => event_loop.exit(),
            _ => {}
        }
    }

    fn on_button(&mut self, button: MouseButton, is_down: bool) {
        let Some(at) = self.pointer() else { return };
        if is_down {
            let window = self.stage.window();
            #[allow(clippy::cast_precision_loss)]
            let local = at - Vec2::new(window.x as f32, window.y as f32);
            if self.front.catches(local) {
                self.held_by_ui.push(button);
                self.stage.hold_pointer(button, true);
            } else {
                self.stage.on_pointer(PointerEvent::Pressed(button), at);
            }
        } else if self.held_by_ui.contains(&button) {
            self.held_by_ui.retain(|b| *b != button);
            self.stage.hold_pointer(button, false);
        } else {
            self.stage.on_pointer(PointerEvent::Released(button), at);
        }
    }

    /// Desktop pixels.
    fn pointer(&self) -> Option<Vec2> {
        if platform::on_wayland() {
            let at = self.front.ctx.pointer_latest_pos()?;
            let window = self.stage.window();
            #[allow(clippy::cast_precision_loss)]
            let corner = Vec2::new(window.x as f32, window.y as f32);
            return Some(corner + Vec2::new(at.x, at.y) * self.front.ctx.pixels_per_point());
        }
        platform::pointer()
    }

    fn frame(
        &mut self,
        event_loop: &ActiveEventLoop,
        proxy: &EventLoopProxy<Wake>,
    ) -> anyhow::Result<()> {
        let now = Instant::now();
        if now - self.monitors_seen > LOOK_FOR_MONITORS {
            self.monitors_seen = now;
            self.stage
                .set_monitors(platform::monitors(event_loop, self.only_monitor));
        }
        let delta = (now - self.last).as_secs_f32().min(LONGEST_STEP_S);
        self.last = now;
        let pointer = if platform::on_wayland() {
            None
        } else {
            platform::pointer()
        };
        self.stage.update(delta, pointer);
        if let Some(at) = pointer
            && self.stage.is_ring_open()
            && platform::is_button_down()
        {
            self.stage.pressed_anywhere(at);
        }
        // Another size comes together with its picture.
        let waits = self.changes_size();
        if !waits {
            self.place();
        }
        self.switch_clicks(now);
        self.switch_layer(now);

        let mut raw = self.input.take_egui_input(&self.window);
        if waits {
            let (size, points) = (
                size_of(self.stage.window()).cast::<f32>(),
                egui_winit::pixels_per_point(&self.front.ctx, &self.window),
            );
            let size = egui::vec2(size.width, size.height) / points;
            raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
        }
        let output = self.front.frame(&mut self.stage, raw);
        self.input
            .handle_platform_output(&self.window, output.platform_output);
        let picture = UiPicture {
            shapes: self
                .front
                .ctx
                .tessellate(output.shapes, output.pixels_per_point),
            textures: output.textures_delta,
            pixels_per_point: output.pixels_per_point,
        };
        let is_seen = self.paint(&picture, waits)?;
        // Unless it came with the picture.
        self.place();

        for message in self.stage.take_outgoing() {
            self.client.send(message);
        }
        for request in self.stage.take_requests() {
            match request {
                Request::LoadModel(path) => load(path, proxy.clone()),
                Request::Inspect(job) => inspect(job, proxy.clone()),
                Request::TakePortrait => {
                    if let Some((gpu, painter)) = &mut self.graphics {
                        let portrait = painter.portrait(&gpu.card, &self.stage);
                        send_portrait(portrait, proxy.clone());
                    }
                }
                Request::TakePhoto(id) => {
                    if let Some((gpu, painter)) = &mut self.graphics {
                        let photo = painter.photo(&gpu.card, &self.stage);
                        send_photo(id, photo, proxy.clone());
                    }
                }
                Request::TakeFace => {
                    if let Some((gpu, painter)) = &mut self.graphics {
                        send_face(painter.face(&gpu.card, &self.stage), proxy.clone());
                    }
                }
                Request::OpenFolder(path) => {
                    let opened =
                        std::fs::create_dir_all(&path).and_then(|()| platform::open_folder(&path));
                    if let Err(err) = opened {
                        tracing::warn!(%err, path = %path.display(), "folder not opened");
                    }
                }
                Request::OpenPage(page) => {
                    // The address tells what the user asked about: not logged.
                    if let Err(err) = platform::open_page(page) {
                        tracing::warn!(%err, "page not opened");
                    }
                }
                // Pressed beside the figure, where the stage does not see it.
                Request::MovePointer(_) if platform::is_button_down() => {
                    self.stage.let_go_of_pointer();
                }
                Request::MovePointer(at) => {
                    let window = self.stage.window();
                    let at = PhysicalPosition::new(at.x - window.x, at.y - window.y);
                    // Wayland does not allow it; then only the hand moves.
                    if let Err(err) = self.window.set_cursor_position(at) {
                        tracing::debug!(%err, "pointer not pushed");
                    }
                }
                Request::Quit => event_loop.exit(),
            }
        }
        let pause = if !is_seen {
            // Nothing waits for the monitor then.
            HIDDEN_S
        } else if self.front.is_lively() {
            0.0
        } else {
            self.stage.frame_time()
        };
        // Drawing waits for the monitor; a bit early is right on time.
        self.next = now + Duration::from_secs_f32((pause - 0.002).max(0.004));
        Ok(())
    }

    /// Whether there was something to draw on.
    /// `with_place`: the window moves to its new place in the same moment.
    fn paint(&mut self, picture: &UiPicture, with_place: bool) -> anyhow::Result<bool> {
        if self.graphics.is_none() {
            self.renew_graphics()?;
            // The new card knows no font yet; the next frame brings all of it.
            return Ok(true);
        }
        let Some((gpu, painter)) = &mut self.graphics else {
            return Ok(true);
        };
        let place = size_of(self.stage.window());
        gpu.resize(place.width, place.height);
        // Told only once, so also while there is nothing to draw on.
        painter.take_textures(&gpu.card, &picture.textures);
        let target = gpu.acquire();
        let is_seen = !matches!(target, Ok(None));
        if !matches!(target, Ok(Some(_))) {
            painter.free_textures(&picture.textures);
        }
        match target {
            Ok(Some(target)) => {
                painter.paint(&gpu.card, &target.view, gpu.size(), &self.stage, picture);
                if with_place {
                    // Otherwise the old picture is at the new place, or the
                    // other way round, until the next one comes.
                    gpu.finish();
                    platform::wait_for_desktop();
                }
                gpu.present(target);
                if with_place {
                    self.place();
                }
                if !self.is_shown {
                    self.is_shown = true;
                    self.window.set_visible(true);
                }
            }
            Ok(None) => {}
            Err(err @ (GpuError::DeviceLost | GpuError::SurfaceLost)) => {
                tracing::warn!(%err, "drawing starts anew");
                self.graphics = None;
            }
            Err(err) => return Err(err.into()),
        }
        Ok(is_seen)
    }

    /// After a driver update or when the card was unplugged.
    fn renew_graphics(&mut self) -> anyhow::Result<()> {
        self.cards += 1;
        anyhow::ensure!(
            self.cards <= NEW_CARDS,
            "the graphics card fails again and again"
        );
        self.graphics = Some(graphics(&self.window, self.is_lean)?);
        // egui only sends changes of its textures: it has to start over.
        let ui = std::mem::replace(&mut self.front, Front::new());
        drop(ui);
        self.input = egui_winit::State::new(
            self.front.ctx.clone(),
            egui::ViewportId::ROOT,
            &*self.window,
            None,
            None,
            None,
        );
        Ok(())
    }

    /// It gets another size now, and so its picture another corner.
    fn changes_size(&self) -> bool {
        let place = self.stage.window();
        (self.placed).is_some_and(|b| (b.width, b.height) != (place.width, place.height))
    }

    fn place(&mut self) {
        let place = self.stage.window();
        if self.placed == Some(place) {
            return;
        }
        let before = self.placed.replace(place);
        if before.is_none_or(|b| (b.width, b.height) != (place.width, place.height))
            && self.window.inner_size() != size_of(place)
        {
            let _ = self.window.request_inner_size(size_of(place));
        }
        self.window
            .set_outer_position(PhysicalPosition::new(place.x, place.y));
    }

    /// In front of all windows or behind them. A click on the figure raises it
    /// again, therefore it sinks again and again. Windows does not always bring
    /// it to the front while another program is in use, so that is checked.
    /// A visitor has a window of its own: of the two, the one that spoke last
    /// lies in front, so that its bubble can be read.
    fn switch_layer(&mut self, now: Instant) {
        let behind = self.stage.is_behind() && !self.front.is_asking();
        if self.is_behind != behind {
            self.is_behind = behind;
            self.sunk = now;
            self.raises = 0;
            self.window.set_window_level(if behind {
                WindowLevel::AlwaysOnBottom
            } else {
                WindowLevel::AlwaysOnTop
            });
            let is_in_front = platform::is_in_front(&self.window);
            tracing::info!(behind, is_in_front, "changed its place among the windows");
        } else if now - self.sunk > SINK_AGAIN {
            self.sunk = now;
            if behind {
                // The other one goes below it meanwhile.
                if !self.front.shows_something() {
                    platform::sink(&self.window);
                }
            } else if platform::is_in_front(&self.window) {
                self.raises = 0;
            } else if self.raises < RAISES {
                self.raises += 1;
                platform::raise(&self.window);
                let is_in_front = platform::is_in_front(&self.window);
                tracing::info!(is_in_front, "was covered and came to the front again");
            }
        }
        if self.front.takes_front() && !behind {
            platform::raise(&self.window);
        }
    }

    fn switch_clicks(&mut self, now: Instant) {
        let pass = !self.stage.takes_clicks();
        if self.passes_clicks != Some(pass) || now - self.clicks_told > REPEAT_CLICKS {
            platform::pass_clicks(&self.window, pass);
            self.passes_clicks = Some(pass);
            self.clicks_told = now;
        }
    }
}

fn graphics(window: &Arc<Window>, is_lean: bool) -> anyhow::Result<(Gpu, Painter)> {
    let size = window.inner_size();
    let gpu = Gpu::new(Arc::clone(window), size.width, size.height)?;
    let painter = Painter::new(&gpu.card, gpu.format(), is_lean);
    Ok((gpu, painter))
}

fn size_of(place: ScreenRect) -> PhysicalSize<u32> {
    PhysicalSize::new(
        place.width.max(1).unsigned_abs(),
        place.height.max(1).unsigned_abs(),
    )
}

/// Waits for the card and packs the picture.
fn send_portrait(portrait: Portrait, proxy: EventLoopProxy<Wake>) {
    std::thread::spawn(move || match portrait.encoded() {
        Ok(png) => drop(proxy.send_event(Wake::Portrait(png))),
        Err(err) => tracing::warn!(%err, "no portrait"),
    });
}

/// The same for the album.
fn send_photo(id: String, photo: Photo, proxy: EventLoopProxy<Wake>) {
    std::thread::spawn(move || match photo.encoded() {
        Ok(png) => drop(proxy.send_event(Wake::Photo(id, png))),
        Err(err) => tracing::warn!(%err, "no photo"),
    });
}

fn send_face(face: Photo, proxy: EventLoopProxy<Wake>) {
    std::thread::spawn(move || match face.picture() {
        Ok(picture) => drop(proxy.send_event(Wake::Face(picture))),
        Err(err) => tracing::warn!(%err, "no picture of its face"),
    });
}

/// Looking into files takes a moment too. A file that trips up the reader
/// leaves the menu without an answer, nothing else.
fn inspect(job: Job, proxy: EventLoopProxy<Wake>) {
    std::thread::spawn(move || {
        let outcome = inspecting::run(&job);
        drop(proxy.send_event(Wake::Inspected(outcome)));
    });
}

/// Reading a figure takes a moment, she goes on moving meanwhile.
fn load(path: PathBuf, proxy: EventLoopProxy<Wake>) {
    std::thread::spawn(move || {
        let avatar = match super::load(&path) {
            Ok(avatar) => Some(Box::new(avatar)),
            Err(err) => {
                tracing::error!(path = %path.display(), "the figure cannot be read: {err:#}");
                None
            }
        };
        drop(proxy.send_event(Wake::Loaded(path, avatar)));
    });
}

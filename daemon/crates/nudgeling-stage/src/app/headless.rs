//! The stage without a window: for tests of the whole program.

use std::time::{Duration, Instant};

use crate::ipc::{Client, IpcEvent};
use crate::{Monitor, Options, Request, Stage};
use anyhow::Context as _;
use nudgeling_protocol::{ScreenRect, StageToDaemon};
use nudgeling_render::gpu::Card;
use wgpu::{PowerPreference, TextureFormat};

use super::front::Front;
use super::painter::Painter;

const FRAME: Duration = Duration::from_millis(16);

pub fn run(options: Options) -> anyhow::Result<()> {
    let model = options.start_model();
    let url = options.url.clone();
    let monitor = Monitor {
        rect: ScreenRect::new(0, 0, 1920, 1080),
        floor: 1040.0,
        scale: 1.0,
        is_primary: true,
    };
    let rig = super::first_rig(model.as_deref())?;
    let mut stage = Stage::new(options, vec![monitor], rig);
    let mut front = Front::new();
    let client = Client::start(&url, stage.hello(), Box::new(|| {})).context("no thread")?;
    let mut graphics = None;
    let mut last = Instant::now();
    loop {
        for event in client.poll() {
            match event {
                IpcEvent::Connected => stage.on_connected(),
                IpcEvent::Disconnected => stage.on_disconnected(),
                IpcEvent::Message(message) => stage.on_message(message),
            }
        }
        let now = Instant::now();
        stage.update((now - last).as_secs_f32(), None);
        last = now;
        let mut output = front.frame(&mut stage, egui::RawInput::default());
        // Nobody draws it; egui wants to hear that.
        output.textures_delta.clear();
        for message in stage.take_outgoing() {
            client.send(message);
        }
        for request in stage.take_requests() {
            match request {
                Request::LoadModel(path) => {
                    let rig = super::load(&path).ok().map(|a| Box::new(a) as _);
                    stage.model_loaded(&path, rig);
                }
                Request::OpenFolder(_)
                | Request::OpenPage(_)
                | Request::MovePointer(_)
                | Request::TakeFace => {}
                // Without a window nobody waits for the menu.
                Request::Inspect(job) => stage.inspected(crate::inspecting::run(&job)),
                Request::TakePhoto(id) => {
                    let photo = open(&mut graphics)
                        .and_then(|(card, painter)| Ok(painter.photo(card, &stage).encoded()?));
                    match photo {
                        Ok(png) => client.send(StageToDaemon::Photo { id, png }),
                        Err(err) => tracing::warn!("no photo: {err:#}"),
                    }
                }
                Request::TakePortrait => match portrait(&mut graphics, &stage) {
                    Ok(png) => client.send(StageToDaemon::Portrait { png }),
                    Err(err) => tracing::warn!("no portrait: {err:#}"),
                },
                Request::Quit => return Ok(()),
            }
        }
        std::thread::sleep(FRAME);
    }
}

/// Pictures of the figure are the only thing it draws, so the card is opened
/// for the first one.
fn open(graphics: &mut Option<(Card, Painter)>) -> anyhow::Result<&mut (Card, Painter)> {
    if graphics.is_none() {
        let card = Card::headless(PowerPreference::LowPower)?;
        let painter = Painter::new(&card, TextureFormat::Rgba8Unorm, false);
        *graphics = Some((card, painter));
    }
    graphics.as_mut().context("no card")
}

fn portrait(graphics: &mut Option<(Card, Painter)>, stage: &Stage) -> anyhow::Result<String> {
    let (card, painter) = open(graphics)?;
    Ok(painter.portrait(card, stage).encoded()?)
}

//! The stage without a window: for tests of the whole program.

use std::time::{Duration, Instant};

use crate::ipc::{Client, IpcEvent};
use crate::{Monitor, Options, Request, Stage};
use anyhow::Context as _;
use nudgeling_protocol::ScreenRect;

use super::front::Front;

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
        let _ = front.frame(&mut stage, egui::RawInput::default());
        for message in stage.take_outgoing() {
            client.send(message);
        }
        for request in stage.take_requests() {
            match request {
                Request::LoadModel(path) => {
                    let rig = super::load(&path).ok().map(|a| Box::new(a) as _);
                    stage.model_loaded(&path, rig);
                }
                Request::OpenFolder(_) | Request::MovePointer(_) => {}
                Request::Quit => return Ok(()),
            }
        }
        std::thread::sleep(FRAME);
    }
}

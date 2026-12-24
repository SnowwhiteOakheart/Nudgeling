//! Plays a second stage whose user chooses "Beenden", or with `--invite` first
//! invites a friend and leaves it at that (for `test-package.ps1`).

use std::time::{Duration, Instant};

use nudgeling_protocol::{ScreenRect, StageToDaemon, Together};
use nudgeling_stage::ipc::{Client, IpcEvent};
use nudgeling_stage::{Monitor, Options, Stage};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let invites = std::env::args().any(|a| a == "--invite");
    let options = Options::parse(std::env::args().skip(1));
    let url = options.url.clone();
    let monitor = Monitor {
        rect: ScreenRect::new(0, 0, 1920, 1080),
        floor: 1040.0,
        scale: 1.0,
        is_primary: true,
    };
    let rig = nudgeling_figure::avatar::Avatar::new(nudgeling_figure::placeholder::model())?;
    let stage = Stage::new(options, vec![monitor], Box::new(rig));
    let client = Client::start(&url, stage.hello(), Box::new(|| {}))?;
    let end = Instant::now() + Duration::from_secs(20);
    let mut told = false;
    while Instant::now() < end {
        for event in client.poll() {
            match event {
                IpcEvent::Connected if invites => {
                    let what = Together::Invite;
                    client.send(StageToDaemon::DoTogether { what });
                    // The client says goodbye once it is out.
                    return Ok(());
                }
                IpcEvent::Connected => {
                    client.send(StageToDaemon::QuitRequested);
                    told = true;
                }
                IpcEvent::Disconnected if told => return Ok(()),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("the daemon did not end".into())
}
